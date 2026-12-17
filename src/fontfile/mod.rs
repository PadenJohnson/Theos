//! Font files, read by Theos itself (until December 2026, by the `ttf-parser` library).
//!
//! A TrueType or OpenType file ("sfnt") is a list of tables, each named by four letters:
//! `head` (how many units a letter's square is, and how `loca` is kept), `hhea` and `OS/2`
//! (how far letters reach above and below the line), `maxp` (how many glyphs), `cmap`
//! (which glyph each character is), `hmtx` (how far each glyph moves the pen), `loca` and
//! `glyf` (TrueType outlines: straight lines and quadratic curves), `CFF ` (outlines the
//! PostScript way instead: cubic curves, read by `cff.rs`, which a PDF may also carry on
//! its own), and `post` (the glyphs' names, which a PDF may use to find them).
//!
//! What Theos asks of a font is all here: the line's measures, a character's glyph, a
//! glyph's width and outline, a glyph by name. Hinting, kerning, ligatures and variable
//! fonts aren't read (nor were they).
//!
//! **The same answers as the library**, checked for every character, glyph, width, outline
//! point and name of every font at hand (`tools/fonttest`): down to how an outline is
//! started and closed, the order its sums are done in, and what's given up on in a damaged
//! file. A glyph's outline is the same to the last bit of every number, so a letter is
//! drawn as it was.

pub mod cff;
pub(crate) mod names;

/// A glyph's number in its font.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub struct GlyphId(pub u16);

/// Where an outline is drawn to: font units, y up.
pub trait OutlineBuilder {
    fn move_to(&mut self, x: f32, y: f32);
    fn line_to(&mut self, x: f32, y: f32);
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32);
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32);
    fn close(&mut self);
}

/// A glyph's extent, in font units.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x_min: i16,
    pub y_min: i16,
    pub x_max: i16,
    pub y_max: i16,
}

/// An outline that goes nowhere (for a glyph's extent alone).
struct Nowhere;

impl OutlineBuilder for Nowhere {
    fn move_to(&mut self, _: f32, _: f32) {}
    fn line_to(&mut self, _: f32, _: f32) {}
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
    fn close(&mut self) {}
}

// ---- bytes ------------------------------------------------------------------------------------

/// Bytes read from the front, numbers big-endian as fonts keep them. A read that would go
/// past the end gives nothing and stays where it was; `skip` moves on without looking.
#[derive(Clone, Copy)]
pub(crate) struct Bytes<'a> {
    pub d: &'a [u8],
    pub at: usize,
}

impl<'a> Bytes<'a> {
    pub fn new(d: &'a [u8]) -> Self {
        Bytes { d, at: 0 }
    }
    pub fn new_at(d: &'a [u8], at: usize) -> Option<Self> {
        (at <= d.len()).then_some(Bytes { d, at })
    }
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let v = self.d.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(v)
    }
    pub fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    pub fn i8(&mut self) -> Option<i8> {
        self.u8().map(|b| b as i8)
    }
    pub fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }
    pub fn i16(&mut self) -> Option<i16> {
        self.u16().map(|v| v as i16)
    }
    pub fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }
    pub fn skip(&mut self, n: usize) {
        self.at = self.at.saturating_add(n);
    }
    pub fn tail(&self) -> Option<&'a [u8]> {
        self.d.get(self.at..)
    }
    pub fn at_end(&self) -> bool {
        self.at >= self.d.len()
    }
}

pub(crate) fn be16(d: &[u8], at: usize) -> Option<u16> {
    let b = d.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

pub(crate) fn be32(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// The extent of an outline as it's drawn, in fractions.
#[derive(Clone, Copy)]
pub(crate) struct Extent {
    x_min: f32,
    y_min: f32,
    x_max: f32,
    y_max: f32,
}

impl Extent {
    pub fn new() -> Self {
        Extent { x_min: f32::MAX, y_min: f32::MAX, x_max: f32::MIN, y_max: f32::MIN }
    }
    /// Nothing drawn yet.
    pub fn none(&self) -> bool {
        self.x_min == f32::MAX && self.y_min == f32::MAX && self.x_max == f32::MIN && self.y_max == f32::MIN
    }
    pub fn add(&mut self, x: f32, y: f32) {
        self.x_min = self.x_min.min(x);
        self.y_min = self.y_min.min(y);
        self.x_max = self.x_max.max(x);
        self.y_max = self.y_max.max(y);
    }
    /// In whole units (each cut towards nothing), if each fits.
    pub fn rect(&self) -> Option<Rect> {
        let unit = |v: f32| -> Option<i16> {
            // (Only what fits in 32 bits is cut down; then only what fits in 16 is kept.)
            if v >= i32::MIN as f32 && v < i32::MAX as f32 {
                i16::try_from(v as i32).ok()
            } else {
                None
            }
        };
        Some(Rect { x_min: unit(self.x_min)?, y_min: unit(self.y_min)?, x_max: unit(self.x_max)?, y_max: unit(self.y_max)? })
    }
}

// ---- the file ---------------------------------------------------------------------------------

/// Why a file isn't a font Theos can read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bad {
    /// It doesn't start as a font does.
    NotAFont,
    /// Its list of tables is damaged.
    Damaged,
    /// There's no such font in the collection.
    NoSuchFace,
    /// A table every font must have is missing or damaged.
    NoHead,
    NoHhea,
    NoMaxp,
}

/// One font, read from its file (in place: nothing is copied).
pub struct Face<'a> {
    units_per_em: u16,
    hhea: Hhea,
    #[allow(dead_code)] // (`tools/fonttest` asks)
    glyphs: u16,
    os2: Option<Os2<'a>>,
    hmtx: Option<Hmtx<'a>>,
    glyf: Option<Glyf<'a>>,
    cmap: Option<Cmap<'a>>,
    post: Option<Post<'a>>,
    cff: Option<cff::Table<'a>>,
}

#[derive(Clone, Copy)]
struct Hhea {
    ascender: i16,
    descender: i16,
    line_gap: i16,
    metrics: u16,
}

impl<'a> Face<'a> {
    /// The font in a file (`index`: which one, in a collection of several).
    pub fn parse(data: &'a [u8], index: u32) -> Result<Face<'a>, Bad> {
        // 1 TrueType, 2 OpenType (CFF outlines), 3 a collection.
        let kind = |v: u32| match v {
            0x0001_0000 | 0x7472_7565 => Some(1),
            0x4F54_544F => Some(2),
            0x7474_6366 => Some(3),
            _ => None,
        };
        let mut b = Bytes::new(data);
        if kind(b.u32().ok_or(Bad::NotAFont)?).ok_or(Bad::NotAFont)? == 3 {
            b.skip(4);
            let count = b.u32().ok_or(Bad::Damaged)? as usize;
            let offsets = b.take(count.checked_mul(4).ok_or(Bad::Damaged)?).ok_or(Bad::Damaged)?;
            let at = be32(offsets, (index as usize).checked_mul(4).ok_or(Bad::NoSuchFace)?).ok_or(Bad::NoSuchFace)? as usize;
            let further = at.checked_sub(b.at).ok_or(Bad::Damaged)?;
            if b.at + further > data.len() {
                return Err(Bad::Damaged);
            }
            b.skip(further);
            // (Each font in a collection starts as a font does, and can't be a collection.)
            if !matches!(kind(b.u32().ok_or(Bad::NotAFont)?), Some(1 | 2)) {
                return Err(Bad::NotAFont);
            }
        } else if index != 0 {
            return Err(Bad::NoSuchFace);
        }
        let count = b.u16().ok_or(Bad::Damaged)? as usize;
        b.skip(6);
        let records = b.take(count * 16).ok_or(Bad::Damaged)?;
        // The tables (a name given twice: the later).
        let (mut head, mut hhea, mut maxp): (&[u8], &[u8], &[u8]) = (&[], &[], &[]);
        let (mut hmtx, mut loca, mut glyf, mut cmap, mut os2, mut post, mut cff) = (None, None, None, None, None, None, None);
        for r in records.chunks_exact(16) {
            let (at, len) = (be32(r, 8).unwrap_or(0) as usize, be32(r, 12).unwrap_or(0) as usize);
            let Some(end) = at.checked_add(len) else { continue };
            let table = data.get(at..end);
            match &r[0..4] {
                b"head" => head = table.unwrap_or_default(),
                b"hhea" => hhea = table.unwrap_or_default(),
                b"maxp" => maxp = table.unwrap_or_default(),
                b"hmtx" => hmtx = table,
                b"loca" => loca = table,
                b"glyf" => glyf = table,
                b"cmap" => cmap = table,
                b"OS/2" => os2 = table,
                b"post" => post = table,
                b"CFF " => cff = table,
                _ => {}
            }
        }
        // head: units to the letter's square, and whether `loca` is kept in 16 bits or 32.
        let (units_per_em, long) = {
            let (upem, form) = (be16(head, 18), be16(head, 50));
            match (head.len() >= 54, upem, form) {
                (true, Some(u @ 16..=16384), Some(f @ 0..=1)) => (u, f == 1),
                _ => return Err(Bad::NoHead),
            }
        };
        if hhea.len() < 36 {
            return Err(Bad::NoHhea);
        }
        let hhea = Hhea {
            ascender: be16(hhea, 4).unwrap_or(0) as i16,
            descender: be16(hhea, 6).unwrap_or(0) as i16,
            line_gap: be16(hhea, 8).unwrap_or(0) as i16,
            metrics: be16(hhea, 34).unwrap_or(0),
        };
        let glyphs = match (be32(maxp, 0), be16(maxp, 4)) {
            (Some(0x5000 | 0x0001_0000), Some(n)) if n > 0 => n,
            _ => return Err(Bad::NoMaxp),
        };
        let hmtx = hmtx.and_then(|d| Hmtx::parse(hhea.metrics, glyphs, d));
        let glyf = loca.and_then(|l| Loca::parse(glyphs, long, l)).and_then(|loca| glyf.map(|data| Glyf { loca, data }));
        Ok(Face {
            units_per_em,
            hhea,
            glyphs,
            os2: os2.and_then(Os2::parse),
            hmtx,
            glyf,
            cmap: cmap.and_then(Cmap::parse),
            post: post.and_then(Post::parse),
            cff: cff.and_then(cff::Table::parse),
        })
    }

    pub fn units_per_em(&self) -> u16 {
        self.units_per_em
    }

    #[allow(dead_code)] // (`tools/fonttest` asks)
    pub fn number_of_glyphs(&self) -> u16 {
        self.glyphs
    }

    /// How far letters reach above the line (font units): the typographic figure when the
    /// font asks for it, else `hhea`'s, else (where that's 0) the typographic or Windows one.
    pub fn ascender(&self) -> i16 {
        if let Some(o) = &self.os2 {
            if o.typographic() {
                return o.i16(68);
            }
        }
        let mut v = self.hhea.ascender;
        if v == 0 {
            if let Some(o) = &self.os2 {
                v = o.i16(68);
                if v == 0 {
                    v = o.i16(74);
                }
            }
        }
        v
    }

    /// How far below the line (negative), chosen the same way.
    pub fn descender(&self) -> i16 {
        if let Some(o) = &self.os2 {
            if o.typographic() {
                return o.i16(70);
            }
        }
        let mut v = self.hhea.descender;
        if v == 0 {
            if let Some(o) = &self.os2 {
                v = o.i16(70);
                if v == 0 {
                    // (Windows keeps it as a positive number.)
                    v = o.i16(76).wrapping_neg();
                }
            }
        }
        v
    }

    /// The gap between one line's bottom and the next's top.
    pub fn line_gap(&self) -> i16 {
        if let Some(o) = &self.os2 {
            if o.typographic() {
                return o.i16(72);
            }
        }
        let mut v = self.hhea.line_gap;
        if self.hhea.ascender == 0 || self.hhea.descender == 0 {
            if let Some(o) = &self.os2 {
                v = if o.i16(68) != 0 || o.i16(70) != 0 { o.i16(72) } else { 0 };
            }
        }
        v
    }

    /// The glyph for a character: from the first of the font's Unicode maps that has it.
    pub fn glyph_index(&self, ch: char) -> Option<GlyphId> {
        let cmap = self.cmap.as_ref()?;
        cmap.subtables().filter(|s| s.is_unicode()).find_map(|s| s.glyph_index(ch as u32))
    }

    /// The font's first character map for a platform and encoding (as a PDF may ask for the
    /// Windows symbol map, 3,0, or the Macintosh one, 1,0).
    pub fn subtable(&self, platform: u16, encoding: u16) -> Option<Subtable<'a>> {
        self.cmap.as_ref()?.subtables().find(|s| s.platform == platform && s.encoding == encoding)
    }

    /// Whether the font has character maps at all.
    pub fn has_cmap(&self) -> bool {
        self.cmap.is_some()
    }

    /// A glyph by its name: from `post`, else from the CFF outlines' own list.
    pub fn glyph_index_by_name(&self, name: &str) -> Option<GlyphId> {
        self.post.as_ref().and_then(|p| p.glyph_index_by_name(name)).or_else(|| self.cff.as_ref().and_then(|c| c.glyph_index_by_name(name)))
    }

    /// How far a glyph moves the pen, in font units.
    pub fn glyph_hor_advance(&self, gid: GlyphId) -> Option<u16> {
        self.hmtx.as_ref()?.advance(gid.0)
    }

    /// A glyph's outline, drawn into `to`; its extent, if it has one.
    pub fn outline_glyph(&self, gid: GlyphId, to: &mut dyn OutlineBuilder) -> Option<Rect> {
        if let Some(g) = &self.glyf {
            return g.outline(gid, to);
        }
        if let Some(c) = &self.cff {
            return c.outline(gid, to).ok();
        }
        None
    }

    /// A glyph's extent (from its outline as drawn, not from what the file says of it).
    pub fn glyph_bounding_box(&self, gid: GlyphId) -> Option<Rect> {
        self.outline_glyph(gid, &mut Nowhere)
    }
}

// ---- metrics ----------------------------------------------------------------------------------

/// `OS/2`: a font's measures as Windows keeps them.
struct Os2<'a> {
    version: u16,
    data: &'a [u8],
}

impl<'a> Os2<'a> {
    fn parse(data: &'a [u8]) -> Option<Self> {
        let version = be16(data, 0)?;
        // (Not shorter than its version makes it; longer is common.)
        let need = [78, 86, 96, 96, 96, 100].get(version as usize)?;
        (data.len() >= *need).then_some(Os2 { version, data })
    }
    fn i16(&self, at: usize) -> i16 {
        be16(self.data, at).unwrap_or(0) as i16
    }
    /// Whether the font asks for its typographic measures to be used (from version 4).
    fn typographic(&self) -> bool {
        self.version >= 4 && be16(self.data, 62).unwrap_or(0) & 1 << 7 != 0
    }
}

/// `hmtx`: each glyph's advance (the last given goes on for the rest).
struct Hmtx<'a> {
    metrics: &'a [u8],
    count: u16,
}

impl<'a> Hmtx<'a> {
    fn parse(given: u16, glyphs: u16, data: &'a [u8]) -> Option<Self> {
        if given == 0 {
            return None;
        }
        let metrics = Bytes::new(data).take(given as usize * 4)?;
        Some(Hmtx { metrics, count: given.max(glyphs) })
    }
    fn advance(&self, gid: u16) -> Option<u16> {
        if gid >= self.count {
            return None;
        }
        let given = self.metrics.len() / 4;
        be16(self.metrics, (gid as usize).min(given - 1) * 4)
    }
}

// ---- TrueType outlines ------------------------------------------------------------------------

/// `loca`: where each glyph's outline is in `glyf`.
#[derive(Clone, Copy)]
struct Loca<'a> {
    data: &'a [u8],
    long: bool,
}

impl<'a> Loca<'a> {
    fn parse(glyphs: u16, long: bool, data: &'a [u8]) -> Option<Self> {
        let want = if glyphs == u16::MAX { glyphs } else { glyphs + 1 };
        let have = u16::try_from(data.len() / if long { 4 } else { 2 }).ok()?;
        let n = want.min(have) as usize;
        Some(Loca { data: &data[..n * if long { 4 } else { 2 }], long })
    }
    fn len(&self) -> usize {
        self.data.len() / if self.long { 4 } else { 2 }
    }
    fn at(&self, i: usize) -> Option<usize> {
        if self.long {
            be32(self.data, i * 4).map(|v| v as usize)
        } else {
            be16(self.data, i * 2).map(|v| v as usize * 2)
        }
    }
    /// A glyph's bytes' place (none for a glyph with no outline).
    fn range(&self, gid: GlyphId) -> Option<core::ops::Range<usize>> {
        let g = gid.0 as usize;
        if gid.0 == u16::MAX || g + 1 >= self.len() {
            return None;
        }
        let (start, end) = (self.at(g)?, self.at(g + 1)?);
        (start < end).then_some(start..end)
    }
}

struct Glyf<'a> {
    loca: Loca<'a>,
    data: &'a [u8],
}

/// How deep a glyph made of glyphs may go.
const DEEPEST: u8 = 32;

/// x' = a x + c y + e, y' = b x + d y + f.
#[derive(Clone, Copy, PartialEq)]
struct Turn {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Turn {
    const NONE: Turn = Turn { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    /// `outer` after `inner`.
    fn then(outer: Turn, inner: Turn) -> Turn {
        Turn {
            a: outer.a * inner.a + outer.c * inner.b,
            b: outer.b * inner.a + outer.d * inner.b,
            c: outer.a * inner.c + outer.c * inner.d,
            d: outer.b * inner.c + outer.d * inner.d,
            e: outer.a * inner.e + outer.c * inner.f + outer.e,
            f: outer.b * inner.e + outer.d * inner.f + outer.f,
        }
    }
    fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
}

/// A point of an outline, and whether it's on the curve or pulls it.
#[derive(Clone, Copy)]
struct Pt {
    x: f32,
    y: f32,
}

impl Pt {
    fn halfway(self, to: Pt) -> Pt {
        Pt { x: self.x + 0.5 * (to.x - self.x), y: self.y + 0.5 * (to.y - self.y) }
    }
}

/// TrueType's points made lines and curves: two points that pull the curve in a row have
/// an unwritten point on the curve halfway between them; a contour may start with points
/// that pull, and closes back to where it started.
struct Pen<'p> {
    to: &'p mut dyn OutlineBuilder,
    turn: Turn,
    turned: bool,
    extent: Extent,
    first_on: Option<Pt>,
    first_off: Option<Pt>,
    last_off: Option<Pt>,
}

impl<'p> Pen<'p> {
    fn new(turn: Turn, extent: Extent, to: &'p mut dyn OutlineBuilder) -> Self {
        Pen { to, turn, turned: turn != Turn::NONE, extent, first_on: None, first_off: None, last_off: None }
    }
    fn place(&self, x: f32, y: f32) -> (f32, f32) {
        if self.turned {
            self.turn.apply(x, y)
        } else {
            (x, y)
        }
    }
    fn move_to(&mut self, p: Pt) {
        let (x, y) = self.place(p.x, p.y);
        self.extent.add(x, y);
        self.to.move_to(x, y);
    }
    fn line_to(&mut self, p: Pt) {
        let (x, y) = self.place(p.x, p.y);
        self.extent.add(x, y);
        self.to.line_to(x, y);
    }
    fn quad_to(&mut self, c: Pt, p: Pt) {
        let (x1, y1) = self.place(c.x, c.y);
        let (x, y) = self.place(p.x, p.y);
        self.extent.add(x1, y1);
        self.extent.add(x, y);
        self.to.quad_to(x1, y1, x, y);
    }
    fn point(&mut self, p: Pt, on: bool, last: bool) {
        match self.first_on {
            None if on => {
                self.first_on = Some(p);
                self.move_to(p);
            }
            None => match self.first_off {
                // (Two that pull before any on the curve: start halfway between them.)
                Some(off) => {
                    let mid = off.halfway(p);
                    self.first_on = Some(mid);
                    self.last_off = Some(p);
                    self.move_to(mid);
                }
                None => self.first_off = Some(p),
            },
            Some(_) => match (self.last_off, on) {
                (Some(off), true) => {
                    self.last_off = None;
                    self.quad_to(off, p);
                }
                (Some(off), false) => {
                    self.last_off = Some(p);
                    self.quad_to(off, off.halfway(p));
                }
                (None, true) => self.line_to(p),
                (None, false) => self.last_off = Some(p),
            },
        }
        if last {
            self.end_contour();
        }
    }
    fn end_contour(&mut self) {
        if let (Some(first), Some(last)) = (self.first_off, self.last_off) {
            self.last_off = None;
            self.quad_to(last, last.halfway(first));
        }
        match (self.first_on, self.first_off, self.last_off) {
            (Some(p), Some(off), _) => self.quad_to(off, p),
            (Some(p), None, Some(off)) => self.quad_to(off, p),
            (Some(p), None, None) => self.line_to(p),
            _ => {}
        }
        self.first_on = None;
        self.first_off = None;
        self.last_off = None;
        self.to.close();
    }
}

impl<'a> Glyf<'a> {
    fn outline(&self, gid: GlyphId, to: &mut dyn OutlineBuilder) -> Option<Rect> {
        let mut pen = Pen::new(Turn::NONE, Extent::new(), to);
        let data = self.data.get(self.loca.range(gid)?)?;
        self.draw(data, 0, &mut pen)?
    }

    /// One glyph's outline (its own points, or the glyphs it's made of, each moved, scaled
    /// or turned). Nothing at all if it's damaged; no extent if it draws nothing.
    fn draw(&self, data: &[u8], depth: u8, pen: &mut Pen) -> Option<Option<Rect>> {
        if depth >= DEEPEST {
            return None;
        }
        let mut b = Bytes::new(data);
        let contours = b.i16()?;
        b.skip(8); // (the extent the file gives: the one drawn is used)
        if contours > 0 {
            let points = Points::new(b.tail()?, contours as u16)?;
            for (x, y, on, last) in points {
                pen.point(Pt { x: x as f32, y: y as f32 }, on, last);
            }
        } else if contours < 0 {
            for part in Parts(Bytes::new(b.tail()?)) {
                if let Some(range) = self.loca.range(part.0) {
                    if let Some(bytes) = self.data.get(range) {
                        let turn = Turn::then(pen.turn, part.1);
                        let mut inner = Pen::new(turn, pen.extent, &mut *pen.to);
                        self.draw(bytes, depth + 1, &mut inner)?;
                        pen.extent = inner.extent;
                    }
                }
            }
        }
        if pen.extent.none() {
            return Some(None);
        }
        Some(pen.extent.rect())
    }
}

/// The glyphs a glyph is made of: each one's number and how it's placed.
struct Parts<'a>(Bytes<'a>);

impl Iterator for Parts<'_> {
    type Item = (GlyphId, Turn);
    fn next(&mut self) -> Option<Self::Item> {
        let b = &mut self.0;
        let flags = b.u16()?;
        let gid = GlyphId(b.u16()?);
        let mut t = Turn::NONE;
        // (A part placed by matching points rather than by an offset has its two numbers
        // left unread, as the library leaves them.)
        if flags & 0x0002 != 0 {
            if flags & 0x0001 != 0 {
                t.e = b.i16()? as f32;
                t.f = b.i16()? as f32;
            } else {
                t.e = b.i8()? as f32;
                t.f = b.i8()? as f32;
            }
        }
        // (Numbers of 2.14 bits.)
        let mut n = || b.i16().map(|v| v as f32 / 16384.0);
        if flags & 0x0080 != 0 {
            t.a = n()?;
            t.b = n()?;
            t.c = n()?;
            t.d = n()?;
        } else if flags & 0x0040 != 0 {
            t.a = n()?;
            t.d = n()?;
        } else if flags & 0x0008 != 0 {
            t.a = n()?;
            t.d = t.a;
        }
        if flags & 0x0020 == 0 {
            self.0.at = self.0.d.len();
        }
        Some((gid, t))
    }
}

/// A glyph's own points: (x, y, on the curve, last of its contour).
struct Points<'a> {
    ends: &'a [u8],
    contour: usize,
    left_in_contour: u16,
    left: u16,
    flags: Bytes<'a>,
    flag: u8,
    repeats: u8,
    xs: Bytes<'a>,
    ys: Bytes<'a>,
    x: i16,
    y: i16,
}

impl<'a> Points<'a> {
    fn new(data: &'a [u8], contours: u16) -> Option<Self> {
        let mut b = Bytes::new(data);
        let ends = b.take(contours as usize * 2)?;
        let total = be16(ends, ends.len() - 2)?.checked_add(1)?;
        let none = Points { ends: &[], contour: 0, left_in_contour: 0, left: 0, flags: Bytes::new(&[]), flag: 0, repeats: 0, xs: Bytes::new(&[]), ys: Bytes::new(&[]), x: 0, y: 0 };
        // (A glyph of one point draws nothing.)
        if total == 1 {
            return Some(none);
        }
        let instructions = b.u16()? as usize;
        b.skip(instructions);
        let flags_at = b.at;
        // How many bytes the xs and the ys take, from the flags.
        let (mut x_len, mut y_len, mut left) = (0usize, 0usize, total as u32);
        while left > 0 {
            let f = b.u8()?;
            let times = if f & 0x08 != 0 { b.u8()? as u32 + 1 } else { 1 };
            if times > left {
                return None;
            }
            let (t, t2) = (times as usize, times as usize * 2);
            x_len += if f & 0x02 != 0 { t } else if f & 0x10 == 0 { t2 } else { 0 };
            y_len += if f & 0x04 != 0 { t } else if f & 0x20 == 0 { t2 } else { 0 };
            left -= times;
        }
        let x_at = b.at;
        let (y_at, y_end) = (x_at + x_len, x_at + x_len + y_len);
        Some(Points {
            ends,
            contour: 1,
            left_in_contour: be16(ends, 0)?,
            left: total,
            flags: Bytes::new(data.get(flags_at..x_at)?),
            flag: 0,
            repeats: 0,
            xs: Bytes::new(data.get(x_at..y_at)?),
            ys: Bytes::new(data.get(y_at..y_end)?),
            x: 0,
            y: 0,
        })
    }

    /// Whether this point ends its contour.
    fn ends_contour(&mut self) -> bool {
        if self.left_in_contour > 0 {
            self.left_in_contour -= 1;
            return false;
        }
        if let Some(end) = be16(self.ends, self.contour * 2) {
            let before = be16(self.ends, (self.contour - 1) * 2).unwrap_or(0);
            self.left_in_contour = end.saturating_sub(before).saturating_sub(1);
        }
        self.contour = self.contour.saturating_add(1).min(u16::MAX as usize);
        true
    }
}

/// The next coordinate: a byte (with its sign in the flags), the same as before, or two bytes.
fn coordinate(b: &mut Bytes, prev: &mut i16, short: bool, same_or_plus: bool) {
    let mut n = 0i16;
    if short {
        n = b.u8().unwrap_or(0) as i16;
        if !same_or_plus {
            n = -n;
        }
    } else if !same_or_plus {
        n = b.i16().unwrap_or(0);
    }
    *prev = prev.wrapping_add(n);
}

impl Iterator for Points<'_> {
    type Item = (i16, i16, bool, bool);
    fn next(&mut self) -> Option<Self::Item> {
        self.left = self.left.checked_sub(1)?;
        let last = self.ends_contour();
        if self.repeats == 0 {
            self.flag = self.flags.u8().unwrap_or(0);
            if self.flag & 0x08 != 0 {
                self.repeats = self.flags.u8().unwrap_or(0);
            }
        } else {
            self.repeats -= 1;
        }
        let f = self.flag;
        coordinate(&mut self.xs, &mut self.x, f & 0x02 != 0, f & 0x10 != 0);
        coordinate(&mut self.ys, &mut self.y, f & 0x04 != 0, f & 0x20 != 0);
        Some((self.x, self.y, f & 0x01 != 0, last))
    }
}

// ---- characters to glyphs ---------------------------------------------------------------------

/// `cmap`: the font's character maps, each for a platform and encoding.
struct Cmap<'a> {
    data: &'a [u8],
    records: &'a [u8],
}

impl<'a> Cmap<'a> {
    fn parse(data: &'a [u8]) -> Option<Self> {
        let mut b = Bytes::new(data);
        b.skip(2);
        let count = b.u16()? as usize;
        Some(Cmap { data, records: b.take(count * 8)? })
    }

    /// The maps in the file's order, up to the first that can't be read (as the library
    /// stops there).
    fn subtables(&self) -> impl Iterator<Item = Subtable<'a>> + '_ {
        self.records.chunks_exact(8).map_while(|r| {
            let platform = be16(r, 0)?;
            if platform > 4 {
                return None;
            }
            let data = self.data.get(be32(r, 4)? as usize..)?;
            Some(Subtable { platform, encoding: be16(r, 2)?, map: Map::parse(data)? })
        })
    }
}

/// One character map.
pub struct Subtable<'a> {
    pub platform: u16,
    pub encoding: u16,
    map: Map<'a>,
}

/// The ways a map is kept.
enum Map<'a> {
    /// 0: a byte for each of 256 codes.
    Bytes(&'a [u8]),
    /// 2: high bytes that start two-byte codes (Chinese, Japanese and Korean encodings).
    HighByte { data: &'a [u8], keys: &'a [u8], headers: &'a [u8], headers_at: usize },
    /// 4: runs of codes, each a sum or a look-up (the usual one for Unicode's first 65,536).
    Segments { data: &'a [u8], ends: &'a [u8], starts: &'a [u8], deltas: &'a [u8], offsets: &'a [u8], offsets_at: usize },
    /// 6 and 10: one run of codes, a glyph for each (6: codes of 16 bits).
    Run { first: u32, glyphs: &'a [u8], short: bool },
    /// 12 and 13: runs of codes, the glyphs counting up with them (12) or all the same (13).
    Groups { groups: &'a [u8], same: bool },
    /// 8 and 14: kept, not read (mixed 16 and 32 bits; variation sequences).
    Unread,
}

impl<'a> Map<'a> {
    fn parse(data: &'a [u8]) -> Option<Self> {
        let mut b = Bytes::new(data);
        Some(match be16(data, 0)? {
            0 => {
                b.skip(6);
                Map::Bytes(b.take(256)?)
            }
            2 => {
                b.skip(6);
                let keys = b.take(512)?;
                let count = keys.chunks_exact(2).map(|k| u16::from_be_bytes([k[0], k[1]]) / 8).max()? as usize + 1;
                let headers_at = b.at;
                Map::HighByte { data, keys, headers: b.take(count * 8)?, headers_at }
            }
            4 => {
                b.skip(6);
                let x2 = b.u16()?;
                if x2 < 2 {
                    return None;
                }
                let n = (x2 / 2) as usize * 2;
                b.skip(6);
                let ends = b.take(n)?;
                b.skip(2);
                let starts = b.take(n)?;
                let deltas = b.take(n)?;
                let offsets_at = b.at;
                let offsets = b.take(n)?;
                Map::Segments { data, ends, starts, deltas, offsets, offsets_at }
            }
            6 => {
                b.skip(6);
                let first = b.u16()? as u32;
                let count = b.u16()? as usize;
                Map::Run { first, glyphs: b.take(count * 2)?, short: true }
            }
            8 => Map::Unread,
            10 => {
                b.skip(12);
                let first = b.u32()?;
                let count = b.u32()? as usize;
                Map::Run { first, glyphs: b.take(count.checked_mul(2)?)?, short: false }
            }
            f @ (12 | 13) => {
                b.skip(12);
                let count = b.u32()? as usize;
                Map::Groups { groups: b.take(count.checked_mul(12)?)?, same: f == 13 }
            }
            14 => {
                b.skip(6);
                let count = b.u32()? as usize;
                b.take(count.checked_mul(11)?)?;
                Map::Unread
            }
            _ => return None,
        })
    }
}

impl Subtable<'_> {
    /// A Unicode map: platform Unicode; Windows' for the first 65,536; Windows' for all of
    /// Unicode, if kept in 32 bits.
    pub fn is_unicode(&self) -> bool {
        match (self.platform, self.encoding) {
            (0, _) | (3, 1) => true,
            (3, 10) => matches!(self.map, Map::Groups { .. }),
            _ => false,
        }
    }

    /// The glyph for a code.
    pub fn glyph_index(&self, code: u32) -> Option<GlyphId> {
        match self.map {
            Map::Bytes(ids) => ids.get(code as usize).filter(|&&g| g != 0).map(|&g| GlyphId(g as u16)),
            Map::HighByte { data, keys, headers, headers_at } => {
                let code = u16::try_from(code).ok()?;
                let (high, low) = (code >> 8, code & 0xFF);
                let i = if code < 0xFF { 0 } else { be16(keys, high as usize * 2)? / 8 } as usize;
                if i >= headers.len() / 8 {
                    return None;
                }
                let h = &headers[i * 8..i * 8 + 8];
                let (first, count) = (be16(h, 0)?, be16(h, 2)?);
                let (delta, range_offset) = (be16(h, 4)? as i16, be16(h, 6)?);
                if low < first || low >= first.checked_add(count)? {
                    return None;
                }
                let at = headers_at + 8 * (i + 1) - 2 + range_offset as usize + (low - first) as usize * 2;
                let g = be16(data, at)?;
                if g == 0 {
                    return None;
                }
                u16::try_from((g as i32 + delta as i32) % 65536).ok().map(GlyphId)
            }
            Map::Segments { data, ends, starts, deltas, offsets, offsets_at } => {
                let code = u16::try_from(code).ok()?;
                let (mut lo, mut hi) = (0usize, starts.len() / 2);
                while hi > lo {
                    let i = (lo + hi) / 2;
                    if be16(ends, i * 2)? >= code {
                        let start = be16(starts, i * 2)?;
                        if start > code {
                            hi = i;
                            continue;
                        }
                        let offset = be16(offsets, i * 2)?;
                        let delta = be16(deltas, i * 2)?;
                        if offset == 0 {
                            return Some(GlyphId(code.wrapping_add(delta)));
                        } else if offset == 0xFFFF {
                            return None;
                        }
                        // (The offset counts from where it's kept itself, in 16 bits.)
                        let into = u16::try_from((code - start) as u32 * 2).ok()?;
                        let at = ((offsets_at + i * 2) as u16).wrapping_add(into).wrapping_add(offset);
                        let g = be16(data, at as usize)?;
                        if g == 0 {
                            return None;
                        }
                        return u16::try_from((g as i16).wrapping_add(delta as i16)).ok().map(GlyphId);
                    }
                    lo = i + 1;
                }
                None
            }
            Map::Run { first, glyphs, short } => {
                if short && code > 0xFFFF {
                    return None;
                }
                let i = code.checked_sub(first)? as usize;
                be16(glyphs, i.checked_mul(2)?).map(GlyphId)
            }
            Map::Groups { groups, same } => {
                let group = |i: usize| -> Option<(u32, u32, u32)> { Some((be32(groups, i * 12)?, be32(groups, i * 12 + 4)?, be32(groups, i * 12 + 8)?)) };
                let n = groups.len() / 12;
                if same {
                    for i in 0..n {
                        let (start, end, gid) = group(i)?;
                        if code >= start && code <= end {
                            return u16::try_from(gid).ok().map(GlyphId);
                        }
                    }
                    return None;
                }
                // (Halving the way the library halves, so that runs out of order find the
                // same one.)
                if n == 0 {
                    return None;
                }
                let order = |g: (u32, u32, u32)| {
                    if g.0 > code {
                        core::cmp::Ordering::Greater
                    } else if g.1 < code {
                        core::cmp::Ordering::Less
                    } else {
                        core::cmp::Ordering::Equal
                    }
                };
                let (mut base, mut size) = (0usize, n);
                while size > 1 {
                    let half = size / 2;
                    let mid = base + half;
                    if order(group(mid)?) != core::cmp::Ordering::Greater {
                        base = mid;
                    }
                    size -= half;
                }
                let g = group(base)?;
                if order(g) != core::cmp::Ordering::Equal {
                    return None;
                }
                let id = g.2.checked_add(code)?.checked_sub(g.0)?;
                u16::try_from(id).ok().map(GlyphId)
            }
            Map::Unread => None,
        }
    }
}

// ---- names ------------------------------------------------------------------------------------

/// `post`: glyph names (version 2: a standard name's number or a name of the font's own for
/// each glyph). Version 1's glyphs, named in the standard order, aren't found by name, as
/// the library didn't find them.
struct Post<'a> {
    numbers: &'a [u8],
    names: &'a [u8],
}

impl<'a> Post<'a> {
    fn parse(data: &'a [u8]) -> Option<Self> {
        if data.len() < 32 {
            return None;
        }
        let version = be32(data, 0)?;
        if !matches!(version, 0x0001_0000 | 0x0002_0000 | 0x0002_5000 | 0x0003_0000 | 0x0004_0000) {
            return None;
        }
        let (mut numbers, mut names): (&[u8], &[u8]) = (&[], &[]);
        if version == 0x0002_0000 {
            let mut b = Bytes::new_at(data, 32)?;
            let count = b.u16()? as usize;
            numbers = b.take(count * 2)?;
            names = b.tail()?;
        }
        Some(Post { numbers, names })
    }

    /// The font's own names, in order (up to the first that's empty or isn't UTF-8).
    fn own_names(&self) -> impl Iterator<Item = &'a str> {
        let mut b = Bytes::new(self.names);
        core::iter::from_fn(move || {
            let len = b.u8()? as usize;
            if len == 0 {
                return None;
            }
            core::str::from_utf8(b.take(len)?).ok()
        })
    }

    fn glyph_index_by_name(&self, name: &str) -> Option<GlyphId> {
        let number = match names::MACINTOSH.iter().position(|n| *n == name) {
            Some(i) => i,
            None => self.own_names().position(|n| n == name)? + names::MACINTOSH.len(),
        };
        let gid = self.numbers.chunks_exact(2).position(|c| u16::from_be_bytes([c[0], c[1]]) as usize == number)?;
        Some(GlyphId(gid as u16))
    }
}
