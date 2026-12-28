//! Fonts inside PDFs: which glyph each character code means, how wide it is, and its outline.
//!
//! What a font's dictionary says (which letter each of its codes is and what the font calls
//! it, the widths, a two-byte font's table of codes, where the font's program is) is the
//! program's in Bravo to say (`fonts.bravo`, since 28 December 2026). Here that's kept; the
//! font's program is taken from what the dictionary offers (a TrueType or OpenType font or a
//! compact one, read by `crate::fontfile`; a PostScript one, `type1.bravo`; else Noto Sans or
//! Serif stands in, matching bold and italic); each code's glyph is looked up in it; and the
//! page's drawing asks here for codes, widths and outlines. Type 3 fonts are drawn from their
//! own content streams.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::file::{thing, PdfFile};
use super::obj::{Dict, Obj};
use crate::font::Face;
use crate::fontfile::{GlyphId, OutlineBuilder};
use crate::pdfpart::Value;

// ---- the font -------------------------------------------------------------------------------

pub enum Prog {
    /// TrueType/OpenType data (parsed on use).
    Sfnt(Vec<u8>),
    /// A bare CFF font.
    Cff(Vec<u8>),
    Type1(super::type1::Type1),
    /// Not embedded: a Noto stand-in.
    Noto(Face),
}

pub struct Type3 {
    pub matrix: [f32; 6],
    pub procs: BTreeMap<u32, Obj>,
    pub resources: Option<Dict>,
}

pub struct PdfFont {
    pub prog: Prog,
    pub two_byte: bool,
    /// Code -> CID for CID fonts with a custom CMap (code lengths from the codespace).
    pub cmap: Option<Vec<(u32, u32, u32, u8)>>,
    pub cid_to_gid: Option<Vec<u16>>,
    /// Simple fonts: glyph for each code (resolved when loading).
    pub code_gid: Vec<u16>,
    /// Unicode for each simple-font code (for the Noto stand-in).
    pub code_char: Vec<Option<char>>,
    /// Widths in 1/1000 em.
    pub first: u32,
    pub widths: Vec<f32>,
    pub cid_widths: BTreeMap<u32, f32>,
    pub default_w: f32,
    /// Font units per em of the program (1000 for Type 1 and CFF).
    pub upem: f32,
    pub type3: Option<Type3>,
    /// CFF font matrix scale (glyph units to em), if not 1/1000.
    pub cff_scale: f32,
}

/// What the program said, by its place in what it gave (`fonts.bravo`: `FontBegun`).
const KIND: usize = 0;
const DESCRIBED: usize = 2;
const HAS2: usize = 3;
const HAS3: usize = 5;
const OPEN_TYPE: usize = 7;
const HAS1: usize = 8;
const STANDS_IN: usize = 10;
const USUAL_WIDE: usize = 12;
const SPANS: usize = 13;
const HAS_RANGES: usize = 15;
const HAS_GIDS: usize = 17;
const FIRST: usize = 19;
const WIDE: usize = 20;
const MATRIX: usize = 21;
const DRAWN_CODES: usize = 22;
const HAS_RESOURCES: usize = 24;

fn numbers(v: &Value) -> Vec<f32> {
    v.items().iter().map(|n| if let Value::Number(x) = n { *x as f32 } else { 0.0 }).collect()
}

impl PdfFont {
    pub fn load(file: &PdfFile, fd: &Dict) -> PdfFont {
        let mut f = PdfFont {
            prog: Prog::Noto(Face::Sans),
            two_byte: false,
            cmap: None,
            cid_to_gid: None,
            code_gid: vec![0; 256],
            code_char: vec![None; 256],
            first: 0,
            widths: Vec::new(),
            cid_widths: BTreeMap::new(),
            default_w: 500.0,
            upem: 1000.0,
            type3: None,
            cff_scale: 1.0,
        };
        // (Nothing said: the program couldn't be asked, and Noto Sans stands in.)
        let Some(asked) = thing(&Obj::Dict(fd.clone())) else { return f };
        let said = file.told("font_begun", vec![asked.clone()]);
        if matches!(said, Value::Nothing) {
            return f;
        }
        let at = |k: usize| said.field(k).unwrap_or(&Value::Nothing);
        if let Value::Number(wide) = at(USUAL_WIDE) {
            f.default_w = *wide as f32;
        }
        match at(KIND).whole() {
            // Two-byte codes.
            1 => {
                f.two_byte = true;
                for (span, wide) in at(SPANS).items().chunks_exact(2).zip(numbers(at(SPANS + 1))) {
                    for c in span[0].whole() as u32..=span[1].whole() as u32 {
                        f.cid_widths.insert(c, wide);
                    }
                }
                if at(HAS_RANGES).truth() {
                    f.cmap = Some(at(HAS_RANGES + 1).items().chunks_exact(4).map(|q| (q[0].whole() as u32, q[1].whole() as u32, q[2].whole() as u32, q[3].whole() as u8)).collect());
                }
                if at(HAS_GIDS).truth() {
                    f.cid_to_gid = Some(at(HAS_GIDS + 1).bytes().chunks_exact(2).map(|p| u16::from_be_bytes([p[0], p[1]])).collect());
                }
                f.take_program(&said);
                if let Prog::Cff(data) = &f.prog {
                    // CID-keyed CFF: CID -> glyph through the charset.
                    if let Some(t) = crate::fontfile::cff::Table::parse(data) {
                        let mut map = Vec::new();
                        for g in 0..t.number_of_glyphs() {
                            if let Some(cid) = t.glyph_cid(GlyphId(g)) {
                                let cid = cid as usize;
                                if map.len() <= cid {
                                    map.resize(cid + 1, 0);
                                }
                                map[cid] = g;
                            }
                        }
                        if map.iter().any(|&g| g != 0) && f.cid_to_gid.is_none() {
                            f.cid_to_gid = Some(map);
                        }
                    }
                }
                return f;
            }
            // Type 3: drawn by instructions like a page's.
            2 => {
                f.first = at(FIRST).whole() as u32;
                f.widths = numbers(at(WIDE));
                let m = numbers(at(MATRIX));
                let matrix = if m.len() == 6 { [m[0], m[1], m[2], m[3], m[4], m[5]] } else { [0.001, 0.0, 0.0, 0.001, 0.0, 0.0] };
                let procs = at(DRAWN_CODES).items().iter().zip(at(DRAWN_CODES + 1).items()).map(|(code, drawing)| (code.whole() as u32, file.obj_of(drawing))).collect();
                let resources = at(HAS_RESOURCES).truth().then(|| file.dict_of(at(HAS_RESOURCES + 1)));
                f.type3 = Some(Type3 { matrix, procs, resources });
                return f;
            }
            _ => {}
        }
        // One-byte codes: the program, then the glyph each code is in it.
        f.first = at(FIRST).whole() as u32;
        f.widths = numbers(at(WIDE));
        f.take_program(&said);
        let program = match f.prog {
            Prog::Noto(_) => 0,
            Prog::Sfnt(_) => 1,
            Prog::Cff(_) => 2,
            Prog::Type1(_) => 3,
        };
        let letters = file.told("font_letters", vec![asked, Value::Whole(program)]);
        let of = |k: usize| letters.field(k).map_or(&[][..], Value::items);
        let (has_enc, symbolic) = (letters.field(0).is_some_and(Value::truth), letters.field(1).is_some_and(Value::truth));
        // (The font's program read once for the 256 codes.)
        let sfnt = match &f.prog {
            Prog::Sfnt(data) => crate::fontfile::Face::parse(data, 0).ok(),
            _ => None,
        };
        let cff = match &f.prog {
            Prog::Cff(data) => crate::fontfile::cff::Table::parse(data),
            _ => None,
        };
        for code in 0..256usize {
            // The name the font gives the code itself, the letter the code is, and the
            // name that letter goes by.
            let name: Option<&str> = of(2).get(code).is_some_and(Value::truth).then(|| of(3).get(code).map_or("", Value::text));
            let ch = of(4).get(code).map(Value::whole).filter(|c| *c >= 0).and_then(|c| char::from_u32(c as u32));
            let known: Option<&str> = of(5).get(code).is_some_and(Value::truth).then(|| of(6).get(code).map_or("", Value::text));
            f.code_char[code] = ch;
            f.code_gid[code] = match &f.prog {
                Prog::Sfnt(_) => match &sfnt {
                    Some(face) => sfnt_gid(face, code as u8, ch, name, symbolic || !has_enc),
                    None => 0,
                },
                Prog::Cff(_) => match &cff {
                    Some(t) => {
                        let nm = name.or(if has_enc { known } else { None });
                        nm.and_then(|n| t.glyph_index_by_name(n)).or_else(|| t.glyph_index(code as u8)).map(|g| g.0).unwrap_or(0)
                    }
                    None => 0,
                },
                Prog::Type1(t1) => {
                    let nm = name.map(String::from).or_else(|| if has_enc { known.map(String::from) } else { t1.encoded(code) });
                    nm.and_then(|n| t1.glyph_index(&n)).unwrap_or(0) as u16
                }
                Prog::Noto(_) => 0,
            };
        }
        f
    }

    /// The font's program, of those its descriptor offers (each unpacked by the program in
    /// Bravo): a TrueType font, then a compact or OpenType one, then a PostScript one, the
    /// first that can be read; else one of Theos's own stands in.
    fn take_program(&mut self, said: &Value) {
        let at = |k: usize| said.field(k).unwrap_or(&Value::Nothing);
        let stands_in = || {
            let s = at(STANDS_IN).items();
            let so = |k: usize| s.get(k).is_some_and(Value::truth);
            Prog::Noto(Face::new(so(0), so(1), so(2)))
        };
        if !at(DESCRIBED).truth() {
            self.prog = stands_in();
            return;
        }
        if at(HAS2).truth() {
            let data = at(HAS2 + 1).bytes();
            if let Ok(face) = crate::fontfile::Face::parse(data, 0) {
                self.upem = face.units_per_em() as f32;
                self.prog = Prog::Sfnt(data.to_vec());
                return;
            }
        }
        if at(HAS3).truth() {
            let data = at(HAS3 + 1).bytes();
            if at(OPEN_TYPE).truth() {
                if let Ok(face) = crate::fontfile::Face::parse(data, 0) {
                    self.upem = face.units_per_em() as f32;
                    self.prog = Prog::Sfnt(data.to_vec());
                    return;
                }
            }
            if let Some(t) = crate::fontfile::cff::Table::parse(data) {
                let sx = t.matrix()[0];
                self.cff_scale = if sx != 0.0 { sx * 1000.0 } else { 1.0 };
                self.prog = Prog::Cff(data.to_vec());
                return;
            }
        }
        if at(HAS1).truth() {
            if let Some(t1) = super::type1::Type1::parse(at(HAS1 + 1).bytes()) {
                self.prog = Prog::Type1(t1);
                return;
            }
        }
        self.prog = stands_in();
    }

    /// Split a string into character codes.
    pub fn codes(&self, s: &[u8]) -> Vec<u32> {
        if !self.two_byte {
            return s.iter().map(|&b| b as u32).collect();
        }
        match &self.cmap {
            None => s.chunks(2).map(|p| if p.len() == 2 { (p[0] as u32) << 8 | p[1] as u32 } else { p[0] as u32 }).collect(),
            Some(ranges) => {
                // Match code lengths 1-4 against the ranges.
                let mut out = Vec::new();
                let mut i = 0;
                while i < s.len() {
                    let mut done = false;
                    for len in 1..=4usize {
                        if i + len > s.len() {
                            break;
                        }
                        let code = s[i..i + len].iter().fold(0u32, |a, &b| a << 8 | b as u32);
                        if ranges.iter().any(|&(lo, hi, _, l)| l as usize == len && code >= lo && code <= hi) {
                            out.push(code | (len as u32) << 28);
                            i += len;
                            done = true;
                            break;
                        }
                    }
                    if !done {
                        let len = 2.min(s.len() - i);
                        out.push(s[i..i + len].iter().fold(0u32, |a, &b| a << 8 | b as u32) | (len as u32) << 28);
                        i += len;
                    }
                }
                out
            }
        }
    }

    pub fn cid(&self, code: u32) -> u32 {
        match &self.cmap {
            None => code,
            Some(ranges) => {
                let len = (code >> 28) as u8;
                let c = code & 0x0FFF_FFFF;
                // (Past what 32 bits hold the sum goes round, as it always has in the
                // documents program, whose build doesn't check its sums.)
                ranges.iter().find(|&&(lo, hi, _, l)| (l == len || len == 0) && c >= lo && c <= hi).map(|&(lo, _, cid, _)| cid.wrapping_add(c - lo)).unwrap_or(0)
            }
        }
    }

    /// Is this code a single-byte space (for word spacing)?
    pub fn is_space(&self, code: u32) -> bool {
        if self.two_byte {
            (code >> 28) == 1 && (code & 0xFF) == 32
        } else {
            code == 32
        }
    }

    /// Width in 1/1000 em (text space units x1000).
    pub fn width(&self, code: u32) -> f32 {
        if self.two_byte {
            let cid = self.cid(code);
            return *self.cid_widths.get(&cid).unwrap_or(&self.default_w);
        }
        if code >= self.first {
            if let Some(&w) = self.widths.get((code - self.first) as usize) {
                if w > 0.0 || self.type3.is_some() {
                    return w;
                }
            }
        }
        if !self.widths.is_empty() && self.type3.is_none() {
            return self.default_w.max(0.0);
        }
        // No widths: measure the program.
        match &self.prog {
            Prog::Noto(face) => {
                let ch = self.code_char.get(code as usize).copied().flatten().unwrap_or(' ');
                let mut f = crate::font::FONTS.lock();
                let (upem, ..) = f.vmetrics(*face);
                f.char_units(*face, ch) as f32 * 1000.0 / upem as f32
            }
            Prog::Sfnt(data) => crate::fontfile::Face::parse(data, 0).ok().and_then(|face| face.glyph_hor_advance(GlyphId(self.code_gid[code as usize & 255]))).map(|a| a as f32 * 1000.0 / self.upem).unwrap_or(500.0),
            Prog::Type1(t1) => t1.width(self.code_gid[code as usize & 255] as usize),
            _ => 500.0,
        }
    }

    /// Draw a glyph's outline into `b`, in em units (1.0 = font size), y up.
    pub fn outline(&self, code: u32, b: &mut dyn OutlineBuilder) {
        let mut sc = Scale { inner: b, s: 1.0 / self.upem, sx: 1.0 };
        match &self.prog {
            Prog::Sfnt(data) => {
                let Ok(face) = crate::fontfile::Face::parse(data, 0) else { return };
                let gid = if self.two_byte {
                    let cid = self.cid(code);
                    match &self.cid_to_gid {
                        Some(m) => m.get(cid as usize).copied().unwrap_or(0),
                        None => cid as u16,
                    }
                } else {
                    self.code_gid[code as usize & 255]
                };
                face.outline_glyph(GlyphId(gid), &mut sc);
            }
            Prog::Cff(data) => {
                let Some(t) = crate::fontfile::cff::Table::parse(data) else { return };
                let gid = if self.two_byte {
                    let cid = self.cid(code);
                    match &self.cid_to_gid {
                        Some(m) => m.get(cid as usize).copied().unwrap_or(cid as u16),
                        None => cid as u16,
                    }
                } else {
                    self.code_gid[code as usize & 255]
                };
                sc.s = self.cff_scale / 1000.0;
                let _ = t.outline(GlyphId(gid), &mut sc);
            }
            Prog::Type1(t1) => {
                sc.s = 1.0 / 1000.0;
                t1.outline(self.code_gid[code as usize & 255] as usize, &mut sc);
            }
            Prog::Noto(face) => {
                let ch = if self.two_byte { char::from_u32(self.cid(code)).unwrap_or('?') } else { self.code_char.get(code as usize).copied().flatten().unwrap_or(' ') };
                if ch == ' ' {
                    return;
                }
                // Squeeze or stretch the stand-in to the width the PDF expects (measured before
                // taking the font lock: width() may need it too).
                let want = self.width(code);
                let mut fonts = crate::font::FONTS.lock();
                let (upem, ..) = fonts.vmetrics(*face);
                // Squeeze or stretch the stand-in to the width the PDF expects.
                let have = fonts.char_units(*face, ch) as f32 * 1000.0 / upem as f32;
                let ttf = fonts.face(*face);
                let Some(gid) = ttf.glyph_index(ch) else { return };
                sc.s = 1.0 / upem as f32;
                sc.sx = if have > 1.0 && want > 1.0 { (want / have).clamp(0.5, 1.6) } else { 1.0 };
                ttf.outline_glyph(gid, &mut sc);
            }
        }
    }
}

struct Scale<'a> {
    inner: &'a mut dyn OutlineBuilder,
    s: f32,
    sx: f32,
}

impl OutlineBuilder for Scale<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.inner.move_to(x * self.s * self.sx, y * self.s);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.inner.line_to(x * self.s * self.sx, y * self.s);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (s, sx) = (self.s, self.sx);
        self.inner.quad_to(x1 * s * sx, y1 * s, x * s * sx, y * s);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (s, sx) = (self.s, self.sx);
        self.inner.curve_to(x1 * s * sx, y1 * s, x2 * s * sx, y2 * s, x * s * sx, y * s);
    }
    fn close(&mut self) {
        self.inner.close();
    }
}

fn sfnt_gid(face: &crate::fontfile::Face, code: u8, ch: Option<char>, name: Option<&str>, symbolic: bool) -> u16 {
    // (Platforms: 0 Unicode, 1 Macintosh, 3 Windows.)
    if !face.has_cmap() {
        return name.and_then(|n| face.glyph_index_by_name(n)).map(|g| g.0).unwrap_or(code as u16);
    }
    let sub = |platform: u16, encoding: u16, c: u32| face.subtable(platform, encoding).and_then(|s| s.glyph_index(c)).map(|g| g.0);
    if !symbolic {
        if let Some(c) = ch {
            if let Some(g) = sub(3, 1, c as u32).or_else(|| sub(0, 3, c as u32)).or_else(|| face.glyph_index(c).map(|g| g.0)) {
                return g;
            }
        }
        if let Some(g) = name.and_then(|n| face.glyph_index_by_name(n)) {
            return g.0;
        }
    }
    // Symbolic: (3,0) at F000+code, then (1,0) by code.
    sub(3, 0, 0xF000 + code as u32)
        .or_else(|| sub(3, 0, code as u32))
        .or_else(|| sub(1, 0, code as u32))
        .or_else(|| ch.and_then(|c| face.glyph_index(c)).map(|g| g.0))
        .unwrap_or(0)
}
