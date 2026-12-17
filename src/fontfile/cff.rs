//! CFF ("Compact Font Format"): outlines the PostScript way, cubic curves drawn by a small
//! program for each glyph (a "charstring"), with shared pieces of program (subroutines).
//! Inside an OpenType font (its `CFF ` table), and on its own in a PDF (`FontFile3`, as
//! `Type1C` or, for large character sets keyed by number, `CIDFontType0C`).
//!
//! Read: the header, the dictionaries that say where everything is, the character set
//! (glyph to name, or to number for a CID font), the encoding (code to glyph), and the
//! charstrings of Type 2 with their subroutines, hints skipped, `seac` accented letters
//! built from two glyphs. Not read (nor were they by the library): CFF2 (variable fonts),
//! the Expert character sets' own names.
//!
//! As `mod.rs` says, the outlines come out as the library drew them, number for number:
//! the sums are done in 32-bit fractions in the same order.

use super::names::{CFF_STANDARD, STANDARD_ENCODING};
use super::{Bytes, Extent, GlyphId, OutlineBuilder, Rect};

/// Why a glyph's charstring couldn't be drawn to its end (what was drawn before stays drawn).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrong {
    NoGlyph,
    CutShort,
    BadOperator,
    UnknownOperator,
    NoEnd,
    AfterEnd,
    TooDeep,
    TooManyNumbers,
    WrongNumbers,
    NothingDrawn,
    TooBig,
    NoMoveFirst,
    BadSubroutine,
    NoLocalSubroutines,
    BadAccent,
}

/// The most numbers a charstring may have waiting, and how deep subroutines may call.
const MOST_NUMBERS: usize = 48;
const DEEPEST: u8 = 10;

// ---- indexes ----------------------------------------------------------------------------------

/// A CFF index: a count, then offsets (1 to 4 bytes each, counting from 1), then the items.
#[derive(Clone, Copy, Default)]
struct Index<'a> {
    data: &'a [u8],
    offsets: &'a [u8],
    size: usize,
}

impl<'a> Index<'a> {
    fn read(b: &mut Bytes<'a>) -> Option<Index<'a>> {
        let count = b.u16()? as u32;
        if count == 0 {
            return Some(Index::default());
        }
        let size = b.u8()? as usize;
        if !(1..=4).contains(&size) {
            return None;
        }
        let offsets = b.take((count as usize + 1) * size)?;
        let i = Index { data: &[], offsets, size };
        match i.offset(i.offset_count() - 1) {
            Some(last) => Some(Index { data: b.take(last as usize)?, offsets, size }),
            None => Some(Index::default()),
        }
    }

    /// Past an index without keeping it.
    fn skip(b: &mut Bytes) -> Option<()> {
        let count = b.u16()? as usize;
        if count == 0 {
            return Some(());
        }
        let size = b.u8()? as usize;
        if !(1..=4).contains(&size) {
            return None;
        }
        let offsets = b.take((count + 1) * size)?;
        let i = Index { data: &[], offsets, size };
        if let Some(last) = i.offset(i.offset_count() - 1) {
            b.skip(last as usize);
        }
        Some(())
    }

    fn offset_count(&self) -> u32 {
        if self.size == 0 {
            0
        } else {
            (self.offsets.len() / self.size) as u32
        }
    }

    /// An offset, from 0 (none if it's 0 in the file, which can't be).
    fn offset(&self, i: u32) -> Option<u32> {
        if i >= self.offset_count() {
            return None;
        }
        let at = i as usize * self.size;
        let b = self.offsets.get(at..at + self.size)?;
        b.iter().fold(0u32, |v, &x| v << 8 | x as u32).checked_sub(1)
    }

    fn len(&self) -> u32 {
        self.offset_count().saturating_sub(1)
    }

    fn get(&self, i: u32) -> Option<&'a [u8]> {
        let start = self.offset(i)? as usize;
        let end = self.offset(i.checked_add(1)?)? as usize;
        self.data.get(start..end)
    }

    /// The items in order, up to the first that can't be read.
    fn items(self) -> impl Iterator<Item = &'a [u8]> {
        let n = self.len();
        (0..n).map_while(move |i| self.get(i))
    }
}

// ---- dictionaries -----------------------------------------------------------------------------

/// A dictionary: numbers, then the operator they're for.
struct Dict<'a> {
    data: &'a [u8],
    at: usize,
    numbers_at: usize,
    numbers: [f64; MOST_NUMBERS],
    count: usize,
}

fn is_operator(b: u8) -> bool {
    matches!(b, 0..=27 | 31 | 255)
}

/// A dictionary's number (none for a byte that can't start one).
fn dict_number(b0: u8, b: &mut Bytes) -> Option<f64> {
    Some(match b0 {
        28 => b.i16()? as f64,
        29 => b.i32()? as f64,
        30 => return real(b),
        32..=246 => (b0 as i32 - 139) as f64,
        247..=250 => ((b0 as i32 - 247) * 256 + b.u8()? as i32 + 108) as f64,
        251..=254 => (-(b0 as i32 - 251) * 256 - b.u8()? as i32 - 108) as f64,
        _ => return None,
    })
}

/// A number written in decimal, a digit to half a byte, read as Rust reads one.
fn real(b: &mut Bytes) -> Option<f64> {
    let mut text = [0u8; 64];
    let mut n = 0;
    let mut put = |nibble: u8, n: &mut usize| -> Option<()> {
        if *n == text.len() {
            return None;
        }
        match nibble {
            0..=9 => text[*n] = b'0' + nibble,
            10 => text[*n] = b'.',
            11 => text[*n] = b'E',
            12 => {
                if *n + 1 == text.len() {
                    return None;
                }
                text[*n] = b'E';
                *n += 1;
                text[*n] = b'-';
            }
            14 => text[*n] = b'-',
            _ => return None,
        }
        *n += 1;
        Some(())
    };
    loop {
        let byte = b.u8()?;
        let (hi, lo) = (byte >> 4, byte & 15);
        if hi == 15 {
            break;
        }
        put(hi, &mut n)?;
        if lo == 15 {
            break;
        }
        put(lo, &mut n)?;
    }
    core::str::from_utf8(&text[..n]).ok()?.parse().ok()
}

fn skip_number(b0: u8, b: &mut Bytes) -> Option<()> {
    match b0 {
        28 => b.skip(2),
        29 => b.skip(4),
        30 => {
            while !b.at_end() {
                let byte = b.u8()?;
                if byte >> 4 == 15 || byte & 15 == 15 {
                    break;
                }
            }
        }
        32..=246 => {}
        247..=254 => b.skip(1),
        _ => return None,
    }
    Some(())
}

impl<'a> Dict<'a> {
    fn new(data: &'a [u8]) -> Self {
        Dict { data, at: 0, numbers_at: 0, numbers: [0.0; MOST_NUMBERS], count: 0 }
    }

    /// The next operator (two-byte ones as 1200 and the second byte).
    fn next(&mut self) -> Option<u16> {
        let mut b = Bytes::new_at(self.data, self.at)?;
        self.numbers_at = self.at;
        while !b.at_end() {
            let byte = b.u8()?;
            if is_operator(byte) {
                let op = if byte == 12 { 1200 + b.u8()? as u16 } else { byte as u16 };
                self.at = b.at;
                return Some(op);
            }
            skip_number(byte, &mut b)?;
        }
        None
    }

    /// The numbers before the operator just read.
    fn numbers(&mut self) -> Option<&[f64]> {
        let mut b = Bytes::new_at(self.data, self.numbers_at)?;
        self.count = 0;
        while !b.at_end() {
            let byte = b.u8()?;
            if is_operator(byte) {
                break;
            }
            self.numbers[self.count] = dict_number(byte, &mut b)?;
            self.count += 1;
            if self.count >= MOST_NUMBERS {
                break;
            }
        }
        Some(&self.numbers[..self.count])
    }

    fn offset(&mut self) -> Option<usize> {
        match *self.numbers()? {
            [n] => usize::try_from(n as i32).ok(),
            _ => None,
        }
    }

    /// A size and where it starts, as a range.
    fn range(&mut self) -> Option<core::ops::Range<usize>> {
        match *self.numbers()? {
            [len, start] => {
                let (len, start) = (usize::try_from(len as i32).ok()?, usize::try_from(start as i32).ok()?);
                Some(start..start.checked_add(len)?)
            }
            _ => None,
        }
    }
}

/// The private dictionary's local subroutines: where they start, from its own start.
fn local_subrs_at(private: &[u8]) -> Option<usize> {
    let mut d = Dict::new(private);
    let mut at = None;
    while let Some(op) = d.next() {
        if op == 19 {
            at = d.offset();
        }
    }
    at
}

/// The local subroutines given a private dictionary's place (none if they can't be read;
/// `Err` where the library gave up on the whole font).
fn local_subrs<'a>(data: &'a [u8], private: core::ops::Range<usize>) -> Option<Option<Index<'a>>> {
    let at = local_subrs_at(data.get(private.clone())?);
    let Some(start) = at.and_then(|a| private.start.checked_add(a)) else { return Some(None) };
    let mut b = Bytes::new(data.get(start..)?);
    Some(Some(Index::read(&mut b)?))
}

// ---- character sets and encodings -------------------------------------------------------------

/// Each glyph's name (a string number) or, in a CID font, its CID.
#[derive(Clone, Copy)]
enum Charset<'a> {
    IsoAdobe,
    Expert,
    ExpertSubset,
    /// A number for each glyph after the first.
    Each(&'a [u8]),
    /// Runs: a first number and how many more follow it (one byte, or two).
    Runs(&'a [u8], bool),
}

impl<'a> Charset<'a> {
    fn read(glyphs: u16, b: &mut Bytes<'a>) -> Option<Self> {
        match b.u8()? {
            0 => Some(Charset::Each(b.take((glyphs - 1) as usize * 2)?)),
            f @ (1 | 2) => {
                let wide = f == 2;
                let mut count = 0usize;
                let mut probe = *b;
                let mut left = glyphs - 1;
                while left > 0 {
                    probe.skip(2);
                    let more = if wide { probe.u16()?.checked_add(1)? } else { probe.u8()? as u16 + 1 };
                    left = left.checked_sub(more)?;
                    count += 1;
                }
                Some(Charset::Runs(b.take(count * if wide { 4 } else { 3 })?, wide))
            }
            _ => None,
        }
    }

    fn runs(data: &'a [u8], wide: bool) -> impl Iterator<Item = (u16, u16)> + 'a {
        let size = if wide { 4 } else { 3 };
        data.chunks_exact(size).map(move |r| (u16::from_be_bytes([r[0], r[1]]), if wide { u16::from_be_bytes([r[2], r[3]]) } else { r[2] as u16 }))
    }

    fn sid_to_gid(&self, sid: u16) -> Option<GlyphId> {
        if sid == 0 {
            return Some(GlyphId(0));
        }
        match *self {
            Charset::IsoAdobe | Charset::Expert | Charset::ExpertSubset => None,
            Charset::Each(d) => d.chunks_exact(2).position(|c| u16::from_be_bytes([c[0], c[1]]) == sid).map(|i| GlyphId(i as u16 + 1)),
            Charset::Runs(d, wide) => {
                let mut gid = 1u16;
                for (first, more) in Self::runs(d, wide) {
                    if first <= sid && sid as u32 <= first as u32 + more as u32 {
                        return Some(GlyphId(gid.wrapping_add(sid - first)));
                    }
                    gid = gid.wrapping_add(more).wrapping_add(1);
                }
                None
            }
        }
    }

    fn gid_to_sid(&self, gid: GlyphId) -> Option<u16> {
        match *self {
            Charset::IsoAdobe => (gid.0 <= 228).then_some(gid.0),
            // (The Expert sets' names aren't kept: nothing Theos asks of a CID font needs them.)
            Charset::Expert | Charset::ExpertSubset => None,
            _ if gid.0 == 0 => Some(0),
            Charset::Each(d) => super::be16(d, (gid.0 as usize - 1) * 2),
            Charset::Runs(d, wide) => {
                let mut sid = gid.0 - 1;
                for (first, more) in Self::runs(d, wide) {
                    if sid <= more {
                        return sid.checked_add(first);
                    }
                    sid = sid.checked_sub(more.checked_add(1)?)?;
                }
                None
            }
        }
    }
}

/// Character codes (0 to 255) to glyphs, for a font that isn't keyed by CID.
#[derive(Clone, Copy)]
struct Encoding<'a> {
    /// None: Adobe's Standard Encoding (which the library also used for the Expert one).
    own: Option<Own<'a>>,
    /// Extra codes: a code and a string number each.
    extra: &'a [u8],
}

#[derive(Clone, Copy)]
enum Own<'a> {
    /// The code of each glyph after the first.
    Each(&'a [u8]),
    /// Runs of codes: a first and how many more.
    Runs(&'a [u8]),
}

impl<'a> Encoding<'a> {
    const STANDARD: Encoding<'static> = Encoding { own: None, extra: &[] };

    fn read(b: &mut Bytes<'a>) -> Option<Self> {
        let format = b.u8()?;
        let count = b.u8()? as usize;
        let own = match format & 0x7F {
            0 => Own::Each(b.take(count)?),
            1 => Own::Runs(b.take(count * 2)?),
            _ => return None,
        };
        let extra = if format & 0x80 != 0 {
            let n = b.u8()? as usize;
            b.take(n * 3)?
        } else {
            &[]
        };
        Some(Encoding { own: Some(own), extra })
    }

    fn glyph(&self, charset: &Charset, code: u8) -> Option<GlyphId> {
        if let Some(e) = self.extra.chunks_exact(3).find(|e| e[0] == code) {
            return charset.sid_to_gid(u16::from_be_bytes([e[1], e[2]]));
        }
        match self.own {
            None => charset.sid_to_gid(STANDARD_ENCODING[code as usize]),
            Some(Own::Each(codes)) => codes.iter().position(|&c| c == code).map(|i| GlyphId((i + 1) as u16)),
            Some(Own::Runs(runs)) => {
                let mut gid = 1u16;
                for r in runs.chunks_exact(2) {
                    let (first, more) = (r[0], r[1]);
                    if (first..=first.saturating_add(more)).contains(&code) {
                        return Some(GlyphId(gid.wrapping_add((code - first) as u16)));
                    }
                    gid = gid.wrapping_add(more as u16 + 1);
                }
                None
            }
        }
    }
}

// ---- the table --------------------------------------------------------------------------------

/// A CID font: which font dictionary (and with it which private dictionary and local
/// subroutines) each glyph uses.
#[derive(Clone, Copy)]
struct Cid<'a> {
    fonts: Index<'a>,
    select: Select<'a>,
}

#[derive(Clone, Copy)]
enum Select<'a> {
    /// A byte for each glyph.
    Each(&'a [u8]),
    /// Ranges: a first glyph and its font dictionary, then the next first glyph...
    Ranges(&'a [u8]),
}

impl Select<'_> {
    fn font(&self, gid: GlyphId) -> Option<u8> {
        match *self {
            Select::Each(d) => d.get(gid.0 as usize).copied(),
            Select::Ranges(d) => {
                let mut b = Bytes::new(d);
                let n = b.u16()?;
                if n == 0 {
                    return None;
                }
                let mut first = b.u16()?;
                let mut font = b.u8()?;
                for _ in 1..n.checked_add(1)? {
                    let next = b.u16()?;
                    if (first..next).contains(&gid.0) {
                        return Some(font);
                    }
                    font = b.u8()?;
                    first = next;
                }
                None
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Kind<'a> {
    /// Glyphs with names (a font's own local subroutines, its encoding).
    Named { local: Index<'a>, encoding: Encoding<'a> },
    Cid(Cid<'a>),
}

/// A CFF font.
pub struct Table<'a> {
    data: &'a [u8],
    strings: Index<'a>,
    global: Index<'a>,
    charset: Charset<'a>,
    glyphs: u16,
    matrix: [f32; 6],
    charstrings: Index<'a>,
    kind: Kind<'a>,
}

impl<'a> Table<'a> {
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        let mut b = Bytes::new(data);
        let major = b.u8()?;
        b.skip(1);
        let header = b.u8()?;
        b.skip(1);
        if major != 1 {
            return None;
        }
        if header > 4 {
            b.skip(header as usize - 4);
        }
        Index::skip(&mut b)?; // (the font's name)
        // The top dictionary: where everything else is.
        let top = Index::read(&mut b)?;
        let mut d = Dict::new(top.get(0)?);
        let (mut charset_at, mut encoding_at, mut charstrings_at, mut private) = (None, None, 0usize, None);
        let (mut matrix, mut cid, mut fonts_at, mut select_at) = ([0.001, 0.0, 0.0, 0.001, 0.0, 0.0], false, None, None);
        while let Some(op) = d.next() {
            match op {
                15 => charset_at = d.offset(),
                16 => encoding_at = d.offset(),
                17 => charstrings_at = d.offset()?,
                18 => private = d.range(),
                1207 => {
                    d.numbers()?;
                    if let [a, b2, c, dd, e, f] = d.numbers[..d.count] {
                        matrix = [a as f32, b2 as f32, c as f32, dd as f32, e as f32, f as f32];
                    }
                }
                1230 => cid = true,
                1236 => fonts_at = d.offset(),
                1237 => select_at = d.offset(),
                _ => {}
            }
        }
        if charstrings_at == 0 {
            return None;
        }
        let strings = Index::read(&mut b)?;
        let global = Index::read(&mut b)?;
        let charstrings = Index::read(&mut Bytes::new_at(data, charstrings_at)?)?;
        let glyphs = u16::try_from(charstrings.len()).ok().filter(|&n| n > 0)?;
        let charset = match charset_at {
            Some(0) | None => Charset::IsoAdobe,
            Some(1) => Charset::Expert,
            Some(2) => Charset::ExpertSubset,
            Some(at) => Charset::read(glyphs, &mut Bytes::new_at(data, at)?)?,
        };
        let kind = if cid {
            let (Some(c), Some(f), Some(s)) = (charset_at, fonts_at, select_at) else { return None };
            if c <= 2 {
                return None;
            }
            let fonts = Index::read(&mut Bytes::new_at(data, f)?)?;
            let mut b = Bytes::new_at(data, s)?;
            let select = match b.u8()? {
                0 => Select::Each(b.take(glyphs as usize)?),
                3 => Select::Ranges(b.tail()?),
                _ => return None,
            };
            Kind::Cid(Cid { fonts, select })
        } else {
            let encoding = match encoding_at {
                Some(0 | 1) | None => Encoding::STANDARD,
                Some(at) => Encoding::read(&mut Bytes::new_at(data, at)?)?,
            };
            let local = match private {
                Some(range) => local_subrs(data, range)?.unwrap_or_default(),
                None => Index::default(),
            };
            Kind::Named { local, encoding }
        };
        Some(Table { data, strings, global, charset, glyphs, matrix, charstrings, kind })
    }

    pub fn number_of_glyphs(&self) -> u16 {
        self.glyphs
    }

    /// The font's matrix: glyph units to text space (usually 1/1000).
    pub fn matrix(&self) -> [f32; 6] {
        self.matrix
    }

    /// The glyph for a character code, by the font's encoding (else the standard one).
    pub fn glyph_index(&self, code: u8) -> Option<GlyphId> {
        match &self.kind {
            Kind::Named { encoding, .. } => encoding.glyph(&self.charset, code).or_else(|| Encoding::STANDARD.glyph(&self.charset, code)),
            Kind::Cid(_) => None,
        }
    }

    /// A glyph by its name (not in a CID font, whose glyphs have numbers instead).
    pub fn glyph_index_by_name(&self, name: &str) -> Option<GlyphId> {
        if let Kind::Cid(_) = self.kind {
            return None;
        }
        let sid = match CFF_STANDARD.iter().position(|n| *n == name) {
            Some(i) => i,
            None => CFF_STANDARD.len() + self.strings.items().position(|s| s == name.as_bytes())?,
        };
        self.charset.sid_to_gid(sid as u16)
    }

    /// A CID font's glyph's CID.
    pub fn glyph_cid(&self, gid: GlyphId) -> Option<u16> {
        match self.kind {
            Kind::Cid(_) => self.charset.gid_to_sid(gid),
            Kind::Named { .. } => None,
        }
    }

    /// A glyph's outline, drawn into `to`, and its extent.
    pub fn outline(&self, gid: GlyphId, to: &mut dyn OutlineBuilder) -> Result<Rect, Wrong> {
        let program = self.charstrings.get(gid.0 as u32).ok_or(Wrong::NoGlyph)?;
        let local = match self.kind {
            Kind::Named { local, .. } => Some(local),
            Kind::Cid(_) => None,
        };
        let mut run = Run { table: self, gid, local, width_seen: false, stems: 0, ended: false, accented: false };
        let mut pen = Pen { to, extent: Extent::new(), x: 0.0, y: 0.0, moved: false, first_move: true, stack: [0.0; MOST_NUMBERS], len: 0 };
        run.program(program, 0, &mut pen)?;
        if !run.ended {
            return Err(Wrong::NoEnd);
        }
        if pen.extent.none() {
            return Err(Wrong::NothingDrawn);
        }
        pen.extent.rect().ok_or(Wrong::TooBig)
    }

    /// A CID font's local subroutines for a glyph (through its font dictionary).
    fn cid_local(&self, cid: &Cid<'a>, gid: GlyphId) -> Option<Index<'a>> {
        let font = cid.fonts.get(cid.select.font(gid)? as u32)?;
        let mut d = Dict::new(font);
        let mut private = None;
        while let Some(op) = d.next() {
            if op == 18 {
                private = d.range();
                break;
            }
        }
        local_subrs(self.data, private?)?
    }
}

// ---- charstrings ------------------------------------------------------------------------------

/// Where a charstring has got to: what's carried through its subroutines.
struct Run<'t, 'a> {
    table: &'t Table<'a>,
    gid: GlyphId,
    local: Option<Index<'a>>,
    /// Whether the glyph's width (an extra first number) has been seen: it decides how
    /// some operators' numbers are counted.
    width_seen: bool,
    /// Hints so far (their masks are a bit each).
    stems: u32,
    ended: bool,
    accented: bool,
}

/// The pen, and the numbers waiting for an operator.
struct Pen<'o> {
    to: &'o mut dyn OutlineBuilder,
    extent: Extent,
    x: f32,
    y: f32,
    moved: bool,
    first_move: bool,
    stack: [f32; MOST_NUMBERS],
    len: usize,
}

impl Pen<'_> {
    fn push(&mut self, v: f32) -> Result<(), Wrong> {
        if self.len == MOST_NUMBERS {
            return Err(Wrong::TooManyNumbers);
        }
        self.stack[self.len] = v;
        self.len += 1;
        Ok(())
    }
    fn pop(&mut self) -> f32 {
        self.len -= 1;
        self.stack[self.len]
    }
    fn at(&self, i: usize) -> f32 {
        self.stack[i]
    }
    fn move_to(&mut self, x: f32, y: f32) {
        self.extent.add(x, y);
        self.to.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.extent.add(x, y);
        self.to.line_to(x, y);
    }
    fn curve(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.extent.add(x1, y1);
        self.extent.add(x2, y2);
        self.extent.add(x, y);
        self.to.curve_to(x1, y1, x2, y2, x, y);
    }
    /// A move: the contour before it is closed.
    fn moved_by(&mut self, at: usize, dx: bool, dy: bool) -> Result<(), Wrong> {
        if self.len != at + dx as usize + dy as usize {
            return Err(Wrong::WrongNumbers);
        }
        if self.first_move {
            self.first_move = false;
        } else {
            self.to.close();
        }
        self.moved = true;
        if dx {
            self.x += self.at(at);
        }
        if dy {
            self.y += self.at(at + dx as usize);
        }
        self.move_to(self.x, self.y);
        self.len = 0;
        Ok(())
    }
    fn drawing(&self) -> Result<(), Wrong> {
        if self.moved {
            Ok(())
        } else {
            Err(Wrong::NoMoveFirst)
        }
    }
    /// One curve from six numbers at `i`, each relative to the point before.
    fn curve_at(&mut self, i: usize) {
        let x1 = self.x + self.at(i);
        let y1 = self.y + self.at(i + 1);
        let x2 = x1 + self.at(i + 2);
        let y2 = y1 + self.at(i + 3);
        self.x = x2 + self.at(i + 4);
        self.y = y2 + self.at(i + 5);
        self.curve(x1, y1, x2, y2, self.x, self.y);
    }
    /// Lines that turn by turns (horizontal first if `across`).
    fn turning_lines(&mut self, mut across: bool) -> Result<(), Wrong> {
        self.drawing()?;
        if self.len == 0 {
            return Err(Wrong::WrongNumbers);
        }
        for i in 0..self.len {
            if across {
                self.x += self.at(i);
            } else {
                self.y += self.at(i);
            }
            self.line_to(self.x, self.y);
            across = !across;
        }
        self.len = 0;
        Ok(())
    }
    /// Curves that start horizontal and end vertical, and back (`hvcurveto`, or
    /// `vhcurveto` starting the other way).
    fn turning_curves(&mut self, mut across: bool) -> Result<(), Wrong> {
        self.drawing()?;
        if self.len < 4 {
            return Err(Wrong::WrongNumbers);
        }
        self.stack[..self.len].reverse();
        while self.len > 0 {
            if self.len < 4 {
                return Err(Wrong::WrongNumbers);
            }
            if across {
                let x1 = self.x + self.pop();
                let y1 = self.y;
                let x2 = x1 + self.pop();
                let y2 = y1 + self.pop();
                self.y = y2 + self.pop();
                self.x = x2;
                if self.len == 1 {
                    self.x += self.pop();
                }
                self.curve(x1, y1, x2, y2, self.x, self.y);
            } else {
                let x1 = self.x;
                let y1 = self.y + self.pop();
                let x2 = x1 + self.pop();
                let y2 = y1 + self.pop();
                self.x = x2 + self.pop();
                self.y = y2;
                if self.len == 1 {
                    self.y += self.pop();
                }
                self.curve(x1, y1, x2, y2, self.x, self.y);
            }
            across = !across;
        }
        Ok(())
    }
}

/// A subroutine's number, made a place in its index (the number is counted from minus a bias
/// that depends on how many there are).
fn subroutine(n: f32, count: u32) -> Result<u32, Wrong> {
    let bias = if count < 1240 {
        107
    } else if count < 33900 {
        1131
    } else {
        32768
    };
    let n = if n >= i32::MIN as f32 && n < i32::MAX as f32 { n as i32 } else { return Err(Wrong::BadSubroutine) };
    n.checked_add(bias).and_then(|v| u32::try_from(v).ok()).ok_or(Wrong::BadSubroutine)
}

impl<'t, 'a> Run<'t, 'a> {
    /// One charstring (or subroutine) to its end.
    fn program(&mut self, code: &[u8], depth: u8, p: &mut Pen) -> Result<(), Wrong> {
        let mut b = Bytes::new(code);
        while !b.at_end() {
            let op = b.u8().ok_or(Wrong::CutShort)?;
            match op {
                0 | 2 | 9 | 13 | 15 | 16 | 17 => return Err(Wrong::BadOperator),
                // Hints (their places don't change the outline: counted, not kept).
                1 | 3 | 18 | 23 => {
                    let len = if p.len % 2 == 1 && !self.width_seen {
                        self.width_seen = true;
                        p.len - 1
                    } else {
                        p.len
                    };
                    self.stems += len as u32 >> 1;
                    p.len = 0;
                }
                19 | 20 => {
                    let mut len = p.len;
                    p.len = 0;
                    if len % 2 == 1 {
                        len -= 1;
                        self.width_seen = true;
                    }
                    self.stems += len as u32 >> 1;
                    b.skip(((self.stems + 7) >> 3) as usize);
                }
                // Moves (a first extra number is the width).
                21 | 22 | 4 => {
                    let wants = if op == 21 { 3 } else { 2 };
                    let mut at = 0;
                    if p.len == wants {
                        at = 1;
                        self.width_seen = true;
                    }
                    p.moved_by(at, op != 4, op != 22)?;
                }
                5 => {
                    p.drawing()?;
                    if p.len % 2 == 1 {
                        return Err(Wrong::WrongNumbers);
                    }
                    for i in (0..p.len).step_by(2) {
                        p.x += p.at(i);
                        p.y += p.at(i + 1);
                        p.line_to(p.x, p.y);
                    }
                    p.len = 0;
                }
                6 => p.turning_lines(true)?,
                7 => p.turning_lines(false)?,
                8 => {
                    p.drawing()?;
                    if p.len % 6 != 0 {
                        return Err(Wrong::WrongNumbers);
                    }
                    for i in (0..p.len).step_by(6) {
                        p.curve_at(i);
                    }
                    p.len = 0;
                }
                // Curves, then a line.
                24 => {
                    p.drawing()?;
                    if p.len < 8 || (p.len - 2) % 6 != 0 {
                        return Err(Wrong::WrongNumbers);
                    }
                    let mut i = 0;
                    while i < p.len - 2 {
                        p.curve_at(i);
                        i += 6;
                    }
                    p.x += p.at(i);
                    p.y += p.at(i + 1);
                    p.line_to(p.x, p.y);
                    p.len = 0;
                }
                // Lines, then a curve.
                25 => {
                    p.drawing()?;
                    if p.len < 8 || (p.len - 6) % 2 == 1 {
                        return Err(Wrong::WrongNumbers);
                    }
                    let mut i = 0;
                    while i < p.len - 6 {
                        p.x += p.at(i);
                        p.y += p.at(i + 1);
                        p.line_to(p.x, p.y);
                        i += 2;
                    }
                    p.curve_at(i);
                    p.len = 0;
                }
                // Curves that start and end vertical (26) or horizontal (27).
                26 | 27 => {
                    p.drawing()?;
                    let mut i = 0;
                    if p.len % 2 == 1 {
                        if op == 26 {
                            p.x += p.at(0);
                        } else {
                            p.y += p.at(0);
                        }
                        i = 1;
                    }
                    if (p.len - i) % 4 != 0 {
                        return Err(Wrong::WrongNumbers);
                    }
                    while i < p.len {
                        let (x1, y1, x2, y2);
                        if op == 26 {
                            x1 = p.x;
                            y1 = p.y + p.at(i);
                            x2 = x1 + p.at(i + 1);
                            y2 = y1 + p.at(i + 2);
                            p.x = x2;
                            p.y = y2 + p.at(i + 3);
                        } else {
                            x1 = p.x + p.at(i);
                            y1 = p.y;
                            x2 = x1 + p.at(i + 1);
                            y2 = y1 + p.at(i + 2);
                            p.x = x2 + p.at(i + 3);
                            p.y = y2;
                        }
                        p.curve(x1, y1, x2, y2, p.x, p.y);
                        i += 4;
                    }
                    p.len = 0;
                }
                31 => p.turning_curves(true)?,
                30 => p.turning_curves(false)?,
                // Subroutines: local (10) and global (29).
                10 | 29 => {
                    if p.len == 0 {
                        return Err(Wrong::WrongNumbers);
                    }
                    if depth == DEEPEST {
                        return Err(Wrong::TooDeep);
                    }
                    let subrs = if op == 29 {
                        self.table.global
                    } else {
                        if self.local.is_none() {
                            if let Kind::Cid(cid) = &self.table.kind {
                                self.local = self.table.cid_local(cid, self.gid);
                            }
                        }
                        self.local.ok_or(Wrong::NoLocalSubroutines)?
                    };
                    let n = subroutine(p.pop(), subrs.len())?;
                    let sub = subrs.get(n).ok_or(Wrong::BadSubroutine)?;
                    self.program(sub, depth + 1, p)?;
                    if self.ended && !self.accented {
                        if !b.at_end() {
                            return Err(Wrong::AfterEnd);
                        }
                        break;
                    }
                }
                11 => break,
                12 => {
                    let op2 = b.u8().ok_or(Wrong::CutShort)?;
                    match op2 {
                        34 => flex(p, 7, Flex::H)?,
                        35 => flex(p, 13, Flex::Full)?,
                        36 => flex(p, 9, Flex::H1)?,
                        37 => flex(p, 11, Flex::One)?,
                        _ => return Err(Wrong::UnknownOperator),
                    }
                }
                14 => {
                    if p.len == 4 || (!self.width_seen && p.len == 5) {
                        // An accented letter: a base glyph, and an accent moved by (dx, dy),
                        // each named by its code in the Standard Encoding.
                        let accent = self.accent_glyph(p.pop()).ok_or(Wrong::BadAccent)?;
                        let base = self.accent_glyph(p.pop()).ok_or(Wrong::BadAccent)?;
                        let dy = p.pop();
                        let dx = p.pop();
                        if !self.width_seen && p.len > 0 {
                            p.pop();
                            self.width_seen = true;
                        }
                        self.accented = true;
                        if depth == DEEPEST {
                            return Err(Wrong::TooDeep);
                        }
                        let program = self.table.charstrings.get(base.0 as u32).ok_or(Wrong::BadAccent)?;
                        self.program(program, depth + 1, p)?;
                        p.x = dx;
                        p.y = dy;
                        let program = self.table.charstrings.get(accent.0 as u32).ok_or(Wrong::BadAccent)?;
                        self.program(program, depth + 1, p)?;
                    } else if p.len == 1 && !self.width_seen {
                        p.pop();
                        self.width_seen = true;
                    }
                    if !p.first_move {
                        p.first_move = true;
                        p.to.close();
                    }
                    if !b.at_end() {
                        return Err(Wrong::AfterEnd);
                    }
                    self.ended = true;
                    break;
                }
                28 => {
                    let n = b.i16().ok_or(Wrong::CutShort)?;
                    p.push(n as f32)?;
                }
                32..=246 => p.push((op as i16 - 139) as f32)?,
                247..=250 => {
                    let b1 = b.u8().ok_or(Wrong::CutShort)?;
                    p.push(((op as i16 - 247) * 256 + b1 as i16 + 108) as f32)?;
                }
                251..=254 => {
                    let b1 = b.u8().ok_or(Wrong::CutShort)?;
                    p.push((-(op as i16 - 251) * 256 - b1 as i16 - 108) as f32)?;
                }
                255 => {
                    let n = b.i32().ok_or(Wrong::CutShort)?;
                    p.push(n as f32 / 65536.0)?;
                }
            }
        }
        Ok(())
    }

    /// The glyph an accented letter names by its Standard Encoding code.
    fn accent_glyph(&self, n: f32) -> Option<GlyphId> {
        let code = if n >= i32::MIN as f32 && n < i32::MAX as f32 { u8::try_from(n as i32).ok()? } else { return None };
        let sid = STANDARD_ENCODING[code as usize];
        match self.table.charset {
            // (In the standard set a glyph's number is its name's.)
            Charset::IsoAdobe => (code <= 228).then_some(GlyphId(sid)),
            Charset::Expert | Charset::ExpertSubset => None,
            c => c.sid_to_gid(sid),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Flex {
    Full,
    One,
    H,
    H1,
}

/// Two curves meant to look flat at small sizes: `flex` (all twelve numbers), `flex1` (the
/// last of either x or y left out), `hflex` and `hflex1` (some of the ys left out).
fn flex(p: &mut Pen, want: usize, kind: Flex) -> Result<(), Wrong> {
    p.drawing()?;
    if p.len != want {
        return Err(Wrong::WrongNumbers);
    }
    let s = p.stack;
    let (x1, y1, x2, y2, x3, y3, x4, y4, x5, y5);
    match kind {
        Flex::Full | Flex::One => {
            x1 = p.x + s[0];
            y1 = p.y + s[1];
            x2 = x1 + s[2];
            y2 = y1 + s[3];
            x3 = x2 + s[4];
            y3 = y2 + s[5];
            x4 = x3 + s[6];
            y4 = y3 + s[7];
            x5 = x4 + s[8];
            y5 = y4 + s[9];
            if kind == Flex::Full {
                p.x = x5 + s[10];
                p.y = y5 + s[11];
            } else if abs(x5 - p.x) > abs(y5 - p.y) {
                p.x = x5 + s[10];
            } else {
                p.y = y5 + s[10];
            }
        }
        Flex::H => {
            x1 = p.x + s[0];
            y1 = p.y;
            x2 = x1 + s[1];
            y2 = y1 + s[2];
            x3 = x2 + s[3];
            y3 = y2;
            x4 = x3 + s[4];
            y4 = y2;
            x5 = x4 + s[5];
            y5 = p.y;
            p.x = x5 + s[6];
        }
        Flex::H1 => {
            x1 = p.x + s[0];
            y1 = p.y + s[1];
            x2 = x1 + s[2];
            y2 = y1 + s[3];
            x3 = x2 + s[4];
            y3 = y2;
            x4 = x3 + s[5];
            y4 = y2;
            x5 = x4 + s[6];
            y5 = y4 + s[7];
            p.x = x5 + s[8];
        }
    }
    p.curve(x1, y1, x2, y2, x3, y3);
    p.curve(x4, y4, x5, y5, p.x, p.y);
    p.len = 0;
    Ok(())
}

fn abs(v: f32) -> f32 {
    if v.is_sign_negative() {
        -v
    } else {
        v
    }
}
