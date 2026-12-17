//! fonttest: Theos's own font-file reader (`src/fontfile/`) against the library it took the
//! place of (`ttf-parser`), on every font at hand.
//!
//! Usage: cargo run --release --target <this computer> -- [fonts or folders...]
//!   With nothing given: Theos's own fonts (`fonts/`), the computer's (`/usr/share/fonts`),
//!   and fonts taken out of PDFs (`~/.cache/theos-fonts-test/pdf`, made by `pdf_fonts.py`).
//!   .ttf, .otf and .ttc files are read as fonts (each font of a collection), .cff files as
//!   CFF on its own (as a PDF carries it); an OpenType font's CFF table is read both ways.
//!
//! For each: whether it opens; its measures; the glyph for every character Unicode has; each
//! glyph's width, extent and outline, every number to the last bit; each glyph's name and
//! the standard names; each character map on its own (as a PDF asks for them). For CFF: the
//! glyph for each code, each glyph's CID, names, outlines (and where drawing stopped). Then
//! damaged copies: never a stop. Then how quick, beside the library.

extern crate alloc;

#[path = "../../../src/fontfile/mod.rs"]
#[allow(dead_code)]
mod fontfile;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

use fontfile::GlyphId as G;
use ttf_parser::GlyphId as T;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Cmd {
    M(u32, u32),
    L(u32, u32),
    Q(u32, u32, u32, u32),
    C(u32, u32, u32, u32, u32, u32),
    Z,
}

/// An outline written down, each number as its bits.
#[derive(Default)]
struct Rec(Vec<Cmd>);

impl ttf_parser::OutlineBuilder for Rec {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push(Cmd::M(x.to_bits(), y.to_bits()));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push(Cmd::L(x.to_bits(), y.to_bits()));
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.push(Cmd::Q(a.to_bits(), b.to_bits(), x.to_bits(), y.to_bits()));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.push(Cmd::C(a.to_bits(), b.to_bits(), c.to_bits(), d.to_bits(), x.to_bits(), y.to_bits()));
    }
    fn close(&mut self) {
        self.0.push(Cmd::Z);
    }
}

impl fontfile::OutlineBuilder for Rec {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push(Cmd::M(x.to_bits(), y.to_bits()));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push(Cmd::L(x.to_bits(), y.to_bits()));
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.push(Cmd::Q(a.to_bits(), b.to_bits(), x.to_bits(), y.to_bits()));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.push(Cmd::C(a.to_bits(), b.to_bits(), c.to_bits(), d.to_bits(), x.to_bits(), y.to_bits()));
    }
    fn close(&mut self) {
        self.0.push(Cmd::Z);
    }
}

/// An outline that goes nowhere (for timing).
struct Nowhere(u32);
impl ttf_parser::OutlineBuilder for Nowhere {
    fn move_to(&mut self, _: f32, _: f32) {
        self.0 += 1;
    }
    fn line_to(&mut self, _: f32, _: f32) {
        self.0 += 1;
    }
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {
        self.0 += 1;
    }
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
        self.0 += 1;
    }
    fn close(&mut self) {}
}
impl fontfile::OutlineBuilder for Nowhere {
    fn move_to(&mut self, _: f32, _: f32) {
        self.0 += 1;
    }
    fn line_to(&mut self, _: f32, _: f32) {
        self.0 += 1;
    }
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {
        self.0 += 1;
    }
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
        self.0 += 1;
    }
    fn close(&mut self) {}
}

fn rect(r: Option<ttf_parser::Rect>) -> Option<(i16, i16, i16, i16)> {
    r.map(|r| (r.x_min, r.y_min, r.x_max, r.y_max))
}
fn ours(r: Option<fontfile::Rect>) -> Option<(i16, i16, i16, i16)> {
    r.map(|r| (r.x_min, r.y_min, r.x_max, r.y_max))
}

/// What differed, by kind, with a few examples each.
#[derive(Default)]
struct Diffs {
    kinds: std::collections::BTreeMap<&'static str, (usize, usize, Vec<String>)>,
}

impl Diffs {
    /// One comparison of a kind: the same, or not (with what to say).
    fn check(&mut self, kind: &'static str, same: bool, say: impl FnOnce() -> String) {
        let e = self.kinds.entry(kind).or_default();
        e.0 += 1;
        if !same {
            e.1 += 1;
            if e.2.len() < 4 {
                e.2.push(say());
            }
        }
    }
}

struct Tally {
    checks: usize,
    failed: usize,
}

impl Tally {
    fn ok(&mut self, what: &str, good: bool) {
        self.checks += 1;
        if !good {
            self.failed += 1;
        }
        println!("{}  {}", if good { "ok   " } else { "FAIL " }, what);
    }
}

/// Every font file under the places given.
fn fonts(args: &[String]) -> Vec<std::path::PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    let places: Vec<String> = if args.is_empty() { vec!["../../fonts".into(), "/usr/share/fonts".into(), format!("{}/.cache/theos-fonts-test/pdf", home)] } else { args.to_vec() };
    let mut out = Vec::new();
    let mut todo: Vec<std::path::PathBuf> = places.iter().map(std::path::PathBuf::from).collect();
    while let Some(p) = todo.pop() {
        if p.is_dir() {
            if let Ok(list) = std::fs::read_dir(&p) {
                todo.extend(list.flatten().map(|e| e.path()));
            }
        } else if p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc" | "cff")) {
            out.push(p);
        }
    }
    out.sort();
    out
}

/// Names worth asking for: each glyph's own (by the library), the standard ones, made-up ones.
fn names_to_try(theirs: &[String]) -> Vec<String> {
    let mut v: Vec<String> = theirs.to_vec();
    v.extend(fontfile::names::MACINTOSH.iter().map(|s| s.to_string()));
    v.extend(fontfile::names::CFF_STANDARD.iter().map(|s| s.to_string()));
    v.extend(["", "a.sc", "uni0041", "notaname", "A", ".notdef", "space"].iter().map(|s| s.to_string()));
    v
}

fn compare_face(data: &[u8], index: u32, name: &str, d: &mut Diffs) {
    let a = ttf_parser::Face::parse(data, index);
    let b = fontfile::Face::parse(data, index);
    d.check("opens alike", a.is_ok() == b.is_ok(), || format!("{}: library {:?}, Theos {:?}", name, a.as_ref().err(), b.as_ref().err()));
    let (Ok(a), Ok(b)) = (a, b) else { return };
    let m1 = (a.units_per_em(), a.ascender(), a.descender(), a.line_gap(), a.number_of_glyphs());
    let m2 = (b.units_per_em(), b.ascender(), b.descender(), b.line_gap(), b.number_of_glyphs());
    d.check("measures", m1 == m2, || format!("{}: {:?} against {:?}", name, m1, m2));
    // Every character.
    let mut wrong = None;
    let mut n = 0;
    for c in (0..=0x10FFFFu32).filter_map(char::from_u32) {
        let (x, y) = (a.glyph_index(c).map(|g| g.0), b.glyph_index(c).map(|g| g.0));
        n += 1;
        if x != y && wrong.is_none() {
            wrong = Some((c as u32, x, y));
        }
    }
    d.check("glyph for every character", wrong.is_none(), || format!("{}: U+{:04X}: library {:?}, Theos {:?} (of {})", name, wrong.unwrap().0, wrong.unwrap().1, wrong.unwrap().2, n));
    // Every glyph (and one past the end).
    for g in 0..=a.number_of_glyphs() {
        let (x, y) = (a.glyph_hor_advance(T(g)), b.glyph_hor_advance(G(g)));
        d.check("widths", x == y, || format!("{} glyph {}: {:?} against {:?}", name, g, x, y));
        let (x, y) = (rect(a.glyph_bounding_box(T(g))), ours(b.glyph_bounding_box(G(g))));
        d.check("extents", x == y, || format!("{} glyph {}: {:?} against {:?}", name, g, x, y));
        let (mut r1, mut r2) = (Rec::default(), Rec::default());
        let (x, y) = (rect(a.outline_glyph(T(g), &mut r1)), ours(b.outline_glyph(G(g), &mut r2)));
        let first = r1.0.iter().zip(&r2.0).position(|(p, q)| p != q).unwrap_or(r1.0.len().min(r2.0.len()));
        d.check("outlines, to the bit", x == y && r1.0 == r2.0, || format!("{} glyph {}: {} and {} steps, first different: {:?} against {:?}", name, g, r1.0.len(), r2.0.len(), r1.0.get(first), r2.0.get(first)));
    }
    // Names.
    let own: Vec<String> = (0..a.number_of_glyphs()).filter_map(|g| a.glyph_name(T(g)).map(String::from)).collect();
    for n in names_to_try(&own) {
        let (x, y) = (a.glyph_index_by_name(&n).map(|g| g.0), b.glyph_index_by_name(&n).map(|g| g.0));
        d.check("glyphs by name", x == y, || format!("{} {:?}: {:?} against {:?}", name, n, x, y));
    }
    // Each character map on its own.
    if let Some(cmap) = a.tables().cmap {
        let mut pairs: Vec<(u16, u16)> = cmap.subtables.into_iter().map(|s| (s.platform_id as u16, s.encoding_id)).collect();
        pairs.extend([(3, 0), (1, 0), (3, 1), (0, 3), (3, 10), (0, 4)]);
        pairs.sort();
        pairs.dedup();
        for (p, e) in pairs {
            let theirs = cmap.subtables.into_iter().find(|s| s.platform_id as u16 == p && s.encoding_id == e);
            let mine = b.subtable(p, e);
            d.check("character maps found", theirs.is_some() == mine.is_some(), || format!("{} ({},{}): {} against {}", name, p, e, theirs.is_some(), mine.is_some()));
            if let (Some(t), Some(m)) = (theirs, mine) {
                let codes = (0..0x1_0000u32).chain([0x1_0000, 0x1_F600, 0x2_0000, 0x10_FFFF, 0x11_0000, u32::MAX]);
                let bad = codes.map(|c| (c, t.glyph_index(c).map(|g| g.0), m.glyph_index(c).map(|g| g.0))).find(|(_, x, y)| x != y);
                d.check("character maps, code by code", bad.is_none(), || format!("{} ({},{}) code {:?}", name, p, e, bad));
                d.check("character maps: Unicode or not", t.is_unicode() == m.is_unicode(), || format!("{} ({},{})", name, p, e));
            }
        }
    } else {
        d.check("character maps found", !b.has_cmap(), || format!("{}: Theos found one, the library none", name));
    }
}

fn compare_cff(data: &[u8], name: &str, d: &mut Diffs) {
    let a = ttf_parser::cff::Table::parse(data);
    let b = fontfile::cff::Table::parse(data);
    d.check("CFF: opens alike", a.is_some() == b.is_some(), || format!("{}: library {}, Theos {}", name, a.is_some(), b.is_some()));
    let (Some(a), Some(b)) = (a, b) else { return };
    d.check("CFF: how many glyphs", a.number_of_glyphs() == b.number_of_glyphs(), || name.to_string());
    let m = a.matrix();
    let m1 = [m.sx, m.ky, m.kx, m.sy, m.tx, m.ty].map(f32::to_bits);
    let m2 = b.matrix().map(f32::to_bits);
    d.check("CFF: matrix", m1 == m2, || format!("{}: {:?} against {:?}", name, m1, m2));
    for code in 0..=255u8 {
        let (x, y) = (a.glyph_index(code).map(|g| g.0), b.glyph_index(code).map(|g| g.0));
        d.check("CFF: glyph for each code", x == y, || format!("{} code {}: {:?} against {:?}", name, code, x, y));
    }
    for g in 0..=a.number_of_glyphs() {
        let (x, y) = (a.glyph_cid(T(g)), b.glyph_cid(G(g)));
        d.check("CFF: CIDs", x == y, || format!("{} glyph {}: {:?} against {:?}", name, g, x, y));
        let (mut r1, mut r2) = (Rec::default(), Rec::default());
        let (x, y) = (a.outline(T(g), &mut r1), b.outline(G(g), &mut r2));
        let (x, y) = (x.map(|r| (r.x_min, r.y_min, r.x_max, r.y_max)).map_err(|e| format!("{:?}", e)), y.map(|r| (r.x_min, r.y_min, r.x_max, r.y_max)).map_err(|e| format!("{:?}", e)));
        let first = r1.0.iter().zip(&r2.0).position(|(p, q)| p != q).unwrap_or(r1.0.len().min(r2.0.len()));
        d.check("CFF: outlines, to the bit", r1.0 == r2.0 && x.is_ok() == y.is_ok() && (x.is_err() || x == y), || format!("{} glyph {}: {:?} / {:?}; {} and {} steps, first different: {:?} against {:?}", name, g, x, y, r1.0.len(), r2.0.len(), r1.0.get(first), r2.0.get(first)));
    }
    let own: Vec<String> = (0..a.number_of_glyphs()).filter_map(|g| a.glyph_name(T(g)).map(String::from)).collect();
    for n in names_to_try(&own) {
        let (x, y) = (a.glyph_index_by_name(&n).map(|g| g.0), b.glyph_index_by_name(&n).map(|g| g.0));
        d.check("CFF: glyphs by name", x == y, || format!("{} {:?}: {:?} against {:?}", name, n, x, y));
    }
}

/// Everything Theos asks of a font, done to a (damaged) file; a panic is caught by the caller.
fn use_ours(data: &[u8]) -> u64 {
    let mut sum = std::num::Wrapping(0u64);
    if let Ok(f) = fontfile::Face::parse(data, 0) {
        sum += std::num::Wrapping((f.ascender() as i64 + f.descender() as i64 + f.line_gap() as i64) as u64);
        for c in ['A', 'g', 'é', '∑', '中', '\u{1F600}', ' '] {
            sum += std::num::Wrapping(f.glyph_index(c).map_or(0, |g| g.0 as u64));
        }
        for g in (0..f.number_of_glyphs().saturating_add(1)).step_by(3) {
            let mut r = Rec::default();
            let e = f.outline_glyph(G(g), &mut r);
            sum += std::num::Wrapping(r.0.len() as u64) + std::num::Wrapping(e.map_or(0, |r| r.x_max as i64 as u64)) + std::num::Wrapping(f.glyph_hor_advance(G(g)).unwrap_or(0) as u64);
        }
        sum += std::num::Wrapping(f.glyph_index_by_name("A").map_or(0, |g| g.0 as u64));
        for p in [(3, 0), (1, 0), (3, 1)] {
            if let Some(s) = f.subtable(p.0, p.1) {
                sum += std::num::Wrapping((0..300).filter_map(|c| s.glyph_index(c)).count() as u64);
            }
        }
    }
    if let Some(t) = fontfile::cff::Table::parse(data) {
        for g in 0..t.number_of_glyphs().saturating_add(1) {
            let mut r = Rec::default();
            sum += std::num::Wrapping(t.outline(G(g), &mut r).map_or(1, |_| 2) + r.0.len() as u64 + t.glyph_cid(G(g)).unwrap_or(0) as u64);
        }
        sum += std::num::Wrapping((0..=255u8).filter_map(|c| t.glyph_index(c)).count() as u64 + t.glyph_index_by_name("a").map_or(0, |g| g.0 as u64));
    }
    sum.0
}

/// A simple random number source (the same numbers every run).
struct Rand(u64);
impl Rand {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let files = fonts(&args);
    let mut t = Tally { checks: 0, failed: 0 };
    let mut d = Diffs::default();
    let (mut faces, mut cffs) = (0, 0);
    for path in &files {
        let Ok(data) = std::fs::read(path) else { continue };
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.to_ascii_lowercase().ends_with(".cff") {
            compare_cff(&data, &name, &mut d);
            cffs += 1;
            continue;
        }
        let count = if data.starts_with(b"ttcf") { u32::from_be_bytes([data[8], data[9], data[10], data[11]]).min(16) } else { 1 };
        for i in 0..count {
            compare_face(&data, i, &format!("{}#{}", name, i), &mut d);
            faces += 1;
            if let Ok(raw) = ttf_parser::RawFace::parse(&data, i) {
                if let Some(cff) = raw.table(ttf_parser::Tag::from_bytes(b"CFF ")) {
                    compare_cff(cff, &format!("{}#{} CFF", name, i), &mut d);
                    cffs += 1;
                }
            }
        }
    }
    println!("{} fonts ({} files), {} CFF fonts on their own", faces, files.len(), cffs);
    for (kind, (n, bad, eg)) in &d.kinds {
        let what = format!("{}: the same {} times of {}{}", kind, n - bad, n, if eg.is_empty() { String::new() } else { format!(": e.g. {:#?}", eg) });
        t.ok(&what, *bad == 0);
    }

    // Damaged copies: never a stop.
    let mut r = Rand(0x5EED);
    let (mut tried, mut stopped) = (0, Vec::new());
    let picks: Vec<&std::path::PathBuf> = files.iter().filter(|p| std::fs::metadata(p).map_or(false, |m| m.len() < 700_000)).step_by(3).collect();
    for path in &picks {
        let Ok(data) = std::fs::read(path) else { continue };
        for k in 0..60 {
            let mut bad = data.clone();
            match k % 3 {
                0 => bad.truncate(r.below(bad.len() as u64) as usize),
                1 => {
                    // A few bytes anywhere, most in the first 4 KB (where the tables say where things are).
                    for _ in 0..1 + r.below(6) {
                        let span = if r.below(2) == 0 { bad.len().min(4096) } else { bad.len() } as u64;
                        let at = r.below(span) as usize;
                        bad[at] = r.next() as u8;
                    }
                }
                _ => {
                    // A run of noise inside.
                    let at = r.below(bad.len() as u64) as usize;
                    for i in at..(at + 1 + r.below(64) as usize).min(bad.len()) {
                        bad[i] = r.next() as u8;
                    }
                }
            }
            tried += 1;
            if catch_unwind(AssertUnwindSafe(|| use_ours(&bad))).is_err() {
                stopped.push(path.display().to_string());
            }
        }
    }
    t.ok(&format!("{} damaged fonts: an answer or none, never a stop{}", tried, if stopped.is_empty() { String::new() } else { format!(" BUT {} stopped, e.g. {:?}", stopped.len(), &stopped[..stopped.len().min(3)]) }), stopped.is_empty());

    // How quick: every glyph of Theos's own fonts, outlined.
    let own: Vec<Vec<u8>> = fonts(&["../../fonts".to_string()]).iter().filter_map(|p| std::fs::read(p).ok()).collect();
    let mut steps = (0u32, 0u32);
    let at = Instant::now();
    for _ in 0..3 {
        for data in &own {
            let f = ttf_parser::Face::parse(data, 0).unwrap();
            let mut n = Nowhere(0);
            for g in 0..f.number_of_glyphs() {
                f.outline_glyph(T(g), &mut n);
            }
            steps.0 += n.0;
        }
    }
    let theirs = at.elapsed().as_secs_f64();
    let at = Instant::now();
    for _ in 0..3 {
        for data in &own {
            let f = fontfile::Face::parse(data, 0).unwrap();
            let mut n = Nowhere(0);
            for g in 0..f.number_of_glyphs() {
                f.outline_glyph(G(g), &mut n);
            }
            steps.1 += n.0;
        }
    }
    let mine = at.elapsed().as_secs_f64();
    println!("      Theos's fonts' outlines, all glyphs three times: Theos {:.0} ms, the library {:.0} ms ({} steps each)", mine * 1000.0, theirs * 1000.0, steps.1);
    println!("{} checks, {} failed", t.checks, t.failed);
    if t.failed > 0 {
        std::process::exit(1);
    }
}
