//! A TrueType font cut down to the shapes a new PDF uses (`src/parts/ttf.bravo`, asked by
//! `src/pdf/ttf.rs`), held to the Rust it was until 28 December 2026
//! (`reference/pdf/ttf.rs`), byte for byte: on this computer's TrueType fonts with shapes
//! picked every way (none, one, a few, all, numbers the font hasn't), on the same fonts cut
//! short and damaged where it matters (the list of tables, the head, the count of shapes,
//! the table of places, shapes built from others), and on small fonts made up. And by
//! itself, apart from the Rust: what's made is a font Theos's own reader reads, in which
//! every shape asked for is drawn as it was and the rest are empty.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::fontfile::OutlineBuilder;
use crate::host_parts::{ask, Val};
use crate::reference::pdf::ttf as old;
use crate::six::Dice;
use crate::Score;

/// The font cut down by the part in Bravo: its bytes, or nothing.
fn cut(font: &[u8], used: &BTreeSet<u16>) -> Result<Option<Vec<u8>>, String> {
    match ask("ttf", "subset", vec![Val::Bytes(font.to_vec()), Val::List(used.iter().map(|g| Val::Whole(*g as i64)).collect())]) {
        Some(Val::Bytes(b)) => Ok(Some(b)),
        Some(Val::Nothing) => Ok(None),
        // (An empty row comes back as a list with nothing in it.)
        Some(Val::List(l)) if l.is_empty() => Ok(Some(Vec::new())),
        Some(_) => Err(String::from("the part in Bravo gave something that isn't bytes")),
        None => Err(String::from("the part in Bravo stopped")),
    }
}

/// One font and one choice of shapes both ways. Whether the Rust stopped (the Bravo must
/// then say it can't be read), or what differs.
fn both(what: &str, font: &[u8], used: &BTreeSet<u16>) -> Result<bool, String> {
    let was = std::panic::catch_unwind(|| old::subset(font, used));
    let now = cut(font, used).map_err(|e| format!("{}: {}", what, e))?;
    match was {
        Ok(was) if was == now => Ok(false),
        Ok(was) => {
            let said = |f: &Option<Vec<u8>>| f.as_ref().map_or(String::from("nothing"), |b| format!("{} bytes", b.len()));
            let at = match (&was, &now) {
                (Some(a), Some(b)) => a.iter().zip(b).position(|(x, y)| x != y).map_or(String::new(), |k| format!(", first differing at byte {}", k)),
                _ => String::new(),
            };
            Err(format!("{} ({} shapes asked for): the part made {} where the Rust made {}{}", what, used.len(), said(&now), said(&was), at))
        }
        Err(_) if now.is_none() => Ok(true),
        Err(_) => Err(format!("{}: the Rust stopped, and the part made {} bytes", what, now.map_or(0, |b| b.len()))),
    }
}

/// What a shape's outline was drawn with: each stroke and its numbers' bits.
#[derive(Default, PartialEq)]
struct Drawn(Vec<(u8, Vec<u32>)>);

impl OutlineBuilder for Drawn {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push((1, vec![x.to_bits(), y.to_bits()]));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push((2, vec![x.to_bits(), y.to_bits()]));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.push((3, vec![x1.to_bits(), y1.to_bits(), x.to_bits(), y.to_bits()]));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.push((4, vec![x1.to_bits(), y1.to_bits(), x2.to_bits(), y2.to_bits(), x.to_bits(), y.to_bits()]));
    }
    fn close(&mut self) {
        self.0.push((5, Vec::new()));
    }
}

/// This computer's TrueType fonts (`TTF_FONTS=folder`, or `0` for none).
fn own_fonts() -> Vec<(String, Vec<u8>)> {
    let mut folders = vec![PathBuf::from("/usr/share/fonts/truetype")];
    match std::env::var("TTF_FONTS") {
        Ok(v) if v == "0" => return Vec::new(),
        Ok(v) => folders = vec![PathBuf::from(v)],
        _ => {}
    }
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        let mut inside: Vec<PathBuf> = std::fs::read_dir(&folder).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect()).unwrap_or_default();
        inside.sort();
        for p in inside {
            if p.is_dir() {
                folders.push(p);
            } else if p.extension().is_some_and(|x| x == "ttf") {
                if let Ok(b) = std::fs::read(&p) {
                    files.push((p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), b));
                }
            }
        }
    }
    files.sort();
    files
}

fn two(b: &[u8], o: usize) -> usize {
    b.get(o..o + 2).map_or(0, |s| u16::from_be_bytes([s[0], s[1]]) as usize)
}

fn four(b: &[u8], o: usize) -> usize {
    b.get(o..o + 4).map_or(0, |s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize)
}

/// Where a table of a font is (its place and its length), by its name.
fn table(font: &[u8], name: &[u8; 4]) -> Option<(usize, usize)> {
    (0..two(font, 4)).find_map(|i| {
        let r = 12 + i * 16;
        (font.get(r..r + 4)? == name).then(|| (four(font, r + 8), four(font, r + 12)))
    })
}

/// Shapes picked from a font of `n`: every way a PDF might, and ways it wouldn't.
fn picked(d: &mut Dice, n: usize, round: usize) -> BTreeSet<u16> {
    let n = n.max(1) as u64;
    match round {
        0 => BTreeSet::new(),
        1 => (0..n.min(65536)).map(|g| g as u16).collect(),
        // (With the count of shapes itself, and the number after: shapes the font hasn't.)
        2 => [0u16, 1, 2, 3, n as u16, n as u16 + 1].into_iter().collect(),
        3 => (0..1 + d.below(12)).map(|_| d.below(65536) as u16).collect(),
        4 => (0..40 + d.below(400)).map(|_| d.below(n) as u16).collect(),
        _ => (0..1 + d.below(60)).map(|_| if d.below(9) == 0 { d.below(65536) } else { d.below(n + 2) } as u16).collect(),
    }
}

/// A font damaged where the cutting looks: the list of tables, the head, the count of
/// shapes, the table of places, a shape built from others; or cut short; or anywhere.
fn damaged(d: &mut Dice, font: &[u8]) -> Vec<u8> {
    let mut f = font.to_vec();
    let within = |d: &mut Dice, at: usize, long: usize| at + d.below(long.max(1) as u64) as usize;
    let tables = two(&f, 4).max(1);
    for _ in 0..1 + d.below(3) {
        let at = match d.below(11) {
            // The list of tables: a name, a place, a length.
            0 | 1 => 12 + d.below(tables as u64) as usize * 16 + d.below(16) as usize,
            // How many tables there are.
            2 => 4 + d.below(2) as usize,
            3 => table(&f, b"head").map_or(0, |(at, _)| at + 50 + d.below(2) as usize),
            4 => table(&f, b"maxp").map_or(0, |(at, _)| at + 4 + d.below(2) as usize),
            5 | 6 => table(&f, b"loca").map_or(0, |(at, long)| within(d, at, long)),
            // The beginning of a shape (its count of outlines, and what it's built from).
            7 | 8 => {
                let (glyf, loca) = (table(&f, b"glyf").unwrap_or((0, 0)), table(&f, b"loca").unwrap_or((0, 0)));
                let long = two(&f, table(&f, b"head").map_or(0, |(at, _)| at + 50)) != 0;
                let g = d.below((loca.1 / if long { 4 } else { 2 }).max(1) as u64) as usize;
                let begins = if long { four(&f, loca.0 + g * 4) } else { two(&f, loca.0 + g * 2) * 2 };
                glyf.0 + begins + d.below(24) as usize
            }
            _ => d.below(f.len().max(1) as u64) as usize,
        };
        if let Some(b) = f.get_mut(at) {
            *b = match d.below(4) {
                0 => 0,
                1 => 0xFF,
                2 => *b ^ (1 << d.below(8)),
                _ => d.below(256) as u8,
            };
        }
    }
    match d.below(10) {
        0 => f.truncate(d.below(f.len() as u64 + 1) as usize),
        1 => f.truncate(12 + d.below(tables as u64 * 16 + 40) as usize),
        _ => {}
    }
    f
}

/// A small font made up: a list of tables (some missing, some twice, some said to lie past
/// the file's end), a head of some length, a few shapes of which some are built from
/// others (themselves, each other, shapes there aren't), and places of two bytes or four.
fn made(d: &mut Dice) -> Vec<u8> {
    let long = d.below(2) == 0;
    let n = d.below(14) as usize;
    // The shapes: plain ones of a few bytes, and ones built from others.
    let mut glyf: Vec<u8> = Vec::new();
    let mut places: Vec<usize> = Vec::new();
    for _ in 0..n {
        places.push(glyf.len());
        match d.below(6) {
            0 => {}
            // (A plain shape: its count of outlines nought or more, then bytes that would be
            // other shapes' numbers if it were taken for one built from others.)
            1 | 2 => {
                glyf.extend_from_slice(*d.pick(&[&[0u8, 1], &[0, 1], &[0x7F, 0xFF], &[0, 0]]));
                glyf.extend((0..2 * d.below(12)).map(|_| if d.below(3) == 0 { d.below(256) } else { d.below(n as u64 + 1) } as u8));
            }
            _ => {
                // (One built from others: its count is anything below nought.)
                glyf.extend_from_slice(*d.pick(&[&[0xFFu8, 0xFF], &[0xFF, 0xFF], &[0x80, 0x00], &[0xFF, 0xFE], &[0x80, 0x01]]));
                glyf.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0]);
                for part in 0..1 + d.below(4) {
                    let more = d.below(3) != 0;
                    let flags = (d.below(2) | [0u64, 8, 0x40, 0x80, 0x48, 0xC0][d.below(6) as usize] | if more { 0x20 } else { 0 }) as u16;
                    let which = if d.below(8) == 0 { d.below(65536) } else { d.below(n as u64 + 2) } as u16;
                    glyf.extend_from_slice(&flags.to_be_bytes());
                    glyf.extend_from_slice(&which.to_be_bytes());
                    // (What follows is as long as the flags say, or shorter, or missing.)
                    let follows = (if flags & 1 != 0 { 4 } else { 2 }) + if flags & 8 != 0 { 2 } else if flags & 0x40 != 0 { 4 } else if flags & 0x80 != 0 { 8 } else { 0 };
                    let given = match d.below(8) {
                        0 => 0,
                        1 => d.below(follows as u64) as usize,
                        _ => follows,
                    };
                    glyf.extend((0..given).map(|_| d.below(256) as u8));
                    if !more || part == 3 {
                        break;
                    }
                }
            }
        }
        if !long && glyf.len() % 2 != 0 {
            glyf.push(0);
        }
    }
    places.push(glyf.len());
    // (Now and then a place that goes back, or past the shapes' end.)
    if d.below(5) == 0 && !places.is_empty() {
        let k = d.below(places.len() as u64) as usize;
        places[k] = d.below(glyf.len() as u64 + 40) as usize & !1;
    }
    let loca: Vec<u8> = places.iter().flat_map(|p| if long { (*p as u32).to_be_bytes().to_vec() } else { ((*p / 2) as u16).to_be_bytes().to_vec() }).collect();
    let mut head = vec![0u8; *d.pick(&[54usize, 54, 54, 52, 51, 50, 12, 11, 0])];
    if head.len() >= 52 {
        head[51] = long as u8;
        head[8..12].copy_from_slice(&[1, 2, 3, 4]);
    }
    let mut maxp = vec![0, 1, 0, 0];
    // (As many shapes as there are, or more, or fewer.)
    maxp.extend_from_slice(&((n as i64 + [0i64, 0, 0, 1, -1, 300][d.below(6) as usize]).max(0) as u16).to_be_bytes());
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![(b"head", head), (b"maxp", maxp), (b"loca", loca), (b"glyf", glyf)];
    for name in [b"cvt ", b"fpgm", b"hhea", b"hmtx", b"prep", b"cmap", b"name"] {
        if d.below(2) == 0 {
            tables.push((name, (0..d.below(23)).map(|_| d.below(256) as u8).collect()));
        }
    }
    // (One left out, one there twice, in any order.)
    if d.below(6) == 0 {
        let k = d.below(tables.len() as u64) as usize;
        tables.remove(k);
    }
    if d.below(5) == 0 {
        let k = d.below(tables.len() as u64) as usize;
        let again = (tables[k].0, (0..d.below(60)).map(|_| d.below(256) as u8).collect());
        let at = d.below(tables.len() as u64 + 1) as usize;
        tables.insert(at, again);
    }
    for k in (1..tables.len()).rev() {
        let other = d.below(k as u64 + 1) as usize;
        tables.swap(k, other);
    }
    let mut out = vec![0, 1, 0, 0];
    out.extend_from_slice(&(tables.len() as u16).to_be_bytes());
    out.extend_from_slice(&[0; 6]);
    let mut at = 12 + tables.len() * 16;
    let mut body = Vec::new();
    for (name, data) in &tables {
        out.extend_from_slice(*name);
        out.extend_from_slice(&[0; 4]);
        // (A table said to lie past the file's end, now and then, or to be longer than it is.)
        let (said_at, said_long) = match d.below(14) {
            0 => (at + 1_000_000, data.len()),
            1 => (at, data.len() + 1_000_000),
            _ => (at, data.len()),
        };
        out.extend_from_slice(&(said_at as u32).to_be_bytes());
        out.extend_from_slice(&(said_long as u32).to_be_bytes());
        body.extend_from_slice(data);
        at += data.len();
    }
    out.extend_from_slice(&body);
    // (And the list of tables itself cut short.)
    if d.below(12) == 0 {
        out.truncate(d.below(out.len() as u64 + 1) as usize);
    }
    out
}

/// Every font every way: fonts tried, cuttings held together, and how often the Rust stopped.
fn all(rounds: usize, own: &[(String, Vec<u8>)]) -> Result<(usize, usize, usize, usize), String> {
    let mut d = Dice(0x77F_2026_1228);
    let (mut fonts, mut cuts, mut stopped, mut drawn) = (0, 0, 0, 0);
    for (name, font) in own {
        let n = table(font, b"maxp").map_or(0, |(at, _)| two(font, at + 4));
        for round in 0..6 {
            let used = picked(&mut d, n, round);
            stopped += both(name, font, &used)? as usize;
            cuts += 1;
            // What's made, by itself: a font in which the shapes asked for are drawn as they
            // were, and one not asked for (nor built into one that was) is empty.
            if round == 4 {
                let Some(made) = cut(font, &used)? else { continue };
                let (Ok(whole), Ok(less)) = (crate::fontfile::Face::parse(font, 0), crate::fontfile::Face::parse(&made, 0)) else {
                    return Err(format!("{}: what the part made isn't a font Theos's own reader reads", name));
                };
                for g in used.iter().copied().take(120) {
                    let (mut a, mut b) = (Drawn::default(), Drawn::default());
                    whole.outline_glyph(crate::fontfile::GlyphId(g), &mut a);
                    less.outline_glyph(crate::fontfile::GlyphId(g), &mut b);
                    if a != b {
                        return Err(format!("{}: shape {} is drawn with {} strokes in what the part made, and with {} in the font", name, g, b.0.len(), a.0.len()));
                    }
                    drawn += 1;
                }
                if made.len() >= font.len() {
                    return Err(format!("{}: {} shapes of {} asked for, and what the part made is {} bytes where the font is {}", name, used.len(), n, made.len(), font.len()));
                }
            }
        }
        // The same font damaged.
        for k in 0..rounds / 10 + 2 {
            let f = damaged(&mut d, font);
            let n = table(&f, b"maxp").map_or(0, |(at, _)| two(&f, at + 4));
            let used = picked(&mut d, n, 3 + k % 3);
            stopped += both(&format!("{} damaged", name), &f, &used)? as usize;
            cuts += 1;
        }
        fonts += 1;
    }
    for k in 0..rounds * 20 {
        let f = made(&mut d);
        let n = table(&f, b"maxp").map_or(0, |(at, _)| two(&f, at + 4));
        let used = picked(&mut d, n, 1 + k % 5);
        let said = both("a font made up", &f, &used).map_err(|e| {
            if let Ok(folder) = std::env::var("TTF_KEEP") {
                let _ = std::fs::write(format!("{}/made-{}.ttf", folder, k), &f);
            }
            format!("{} (font {}, shapes {:?})", e, k, used.iter().take(12).collect::<Vec<_>>())
        })?;
        stopped += said as usize;
        cuts += 1;
        fonts += 1;
    }
    // Not a font at all.
    for junk in [&b""[..], b"\0", b"\0\x01\0\0", b"\0\x01\0\0\0", b"\0\x01\0\0\0\x09", b"\0\x01\0\0\0\x09\0\0\0\0\0\0", b"\0\x01\0\0\0\x01\0\0\0\0\0\0hea", b"OTTO\0\x01\0\0\0\0\0\0head"] {
        stopped += both("what isn't a font", junk, &[0u16, 5].into_iter().collect())? as usize;
        cuts += 1;
    }
    Ok((fonts, cuts, stopped, drawn))
}

/// `bravotest ttf [ROUNDS]`, and a part of the whole run.
pub fn exact(score: &mut Score, rounds: usize) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    crate::six::part(score, &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/parts"), "ttf");
    let own = own_fonts();
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let done = std::panic::catch_unwind(|| all(rounds, &own)).unwrap_or_else(|_| Err(String::from("something stopped the check itself")));
    std::panic::set_hook(quiet);
    let (fonts, cuts, stopped, drawn) = done.clone().unwrap_or((0, 0, 0, 0));
    if own.is_empty() {
        println!("      (ttf: this computer has no TrueType fonts of its own to try)");
    }
    score.check(
        &format!(
            "ttf: a font cut down to the shapes used is what the Rust made, byte for byte ({} fonts, {} of them this computer's own, whole and damaged, {} cuttings; the Rust stopped on {}, where the part says the font can't be read; {} shapes drawn from what was made as from the font itself)",
            fonts,
            own.len(),
            cuts,
            stopped,
            drawn
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}

/// `bravotest ttf speed`: how long each side takes over this computer's bigger fonts.
pub fn speed() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let mut own = own_fonts();
    own.sort_by_key(|(_, f)| std::cmp::Reverse(f.len()));
    let mut d = Dice(0x5EED);
    // (Something asked first: the part read and given its machine code, no part of a cutting.)
    let _ = cut(b"", &BTreeSet::new());
    for (name, font) in own.iter().take(6) {
        let n = table(font, b"maxp").map_or(0, |(at, _)| two(font, at + 4));
        // (The shapes of a page or two of words: 150 of them.)
        let used: BTreeSet<u16> = (0..150).map(|_| d.below(n.max(1) as u64) as u16).collect();
        let (mut was, mut now, mut long) = (f64::MAX, f64::MAX, 0);
        let (mut was_took, mut now_took) = (0, 0);
        for _ in 0..5 {
            let t = std::time::Instant::now();
            let (made, took) = crate::taken(|| old::subset(font, &used));
            was = was.min(t.elapsed().as_secs_f64());
            was_took = took;
            long = made.map_or(0, |m| m.len());
            let t = std::time::Instant::now();
            let (_, took) = crate::taken(|| cut(font, &used));
            now = now.min(t.elapsed().as_secs_f64());
            now_took = took;
        }
        println!(
            "{} ({} bytes, {} shapes, 150 kept, {} bytes made): the Rust {:.2} thousandths of a second (memory taken {} times), the part {:.2} ({} times)",
            name,
            font.len(),
            n,
            long,
            was * 1e3,
            was_took,
            now * 1e3,
            now_took
        );
    }
}
