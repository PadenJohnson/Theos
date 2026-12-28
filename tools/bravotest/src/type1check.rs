//! Type 1 fonts (`src/pdf/type1.bravo`, asked by `src/pdf/type1.rs`), held to the Rust they
//! were until 27 December 2026 (`reference/pdf/type1.rs`): whether a file is a font at all,
//! its letters' names, which letter each code is, and for every letter its width and its
//! outline, bit for bit. On the Type 1 fonts this computer has (URW's thirty-five, as
//! Ghostscript and ReportLab carry them), on fonts made up (letters' programs of every word
//! there is, routines that call routines, slight curves, letters built of two, numbers of
//! every size, programs cut short; the font's own text in every way it's written, and
//! damaged), and on fonts written to go at each word's edges.

use std::path::PathBuf;

use crate::fontfile::OutlineBuilder;
use crate::pdf_new::type1::Type1 as New;
use crate::reference::pdf::fontnames::std_glyph_name;
use crate::reference::pdf::type1::Type1 as Old;
use crate::six::Dice;
use crate::Score;

/// What a letter's outline was drawn with: each stroke and its numbers' bits.
#[derive(Default, PartialEq, Debug)]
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

fn shown(d: &Drawn) -> String {
    d.0.iter().map(|(op, n)| format!("{}{:?}", op, n.iter().map(|b| f32::from_bits(*b)).collect::<Vec<_>>())).collect::<Vec<_>>().join(" ")
}

/// A font both ways: how many letters were compared, whether it's a font at all, whether
/// the Rust stopped, and what differs if anything does.
fn both(data: &[u8]) -> (usize, bool, bool, Option<String>) {
    let was = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Old::parse(data)));
    crate::host_parts::stops_taken();
    let now = New::parse(data);
    let stopped = |what: &str| crate::host_parts::stops_taken().first().map(|stop| format!("the program in Bravo stopped at {}: {}", what, stop));
    if let Some(why) = stopped("the font's reading") {
        return (0, now.is_some(), was.is_err(), Some(why));
    }
    let Ok(was) = was else {
        // (The Rust stopped: the program in Bravo must still give the letters it found.)
        if let Some(now) = &now {
            for gid in 0..300 {
                let _ = now.width(gid);
                now.outline(gid, &mut Drawn::default());
                if let Some(why) = stopped(&format!("letter {}", gid)) {
                    return (0, true, true, Some(why));
                }
            }
        }
        return (0, now.is_some(), true, None);
    };
    let (was, now) = match (was, now) {
        (None, None) => return (0, false, false, None),
        (Some(was), Some(now)) => (was, now),
        (was, _) => return (0, false, false, Some(format!("it is {} where the Rust had {}", if was.is_some() { "no font" } else { "a font" }, if was.is_some() { "a font" } else { "none" }))),
    };
    // Its letters by their names, and the letter each code is.
    for name in was.names.iter().chain([String::from("no such letter"), String::new()].iter()) {
        let (a, b) = (was.glyph_index(name), now.glyph_index(name));
        if a != b {
            return (0, true, false, Some(format!("the letter named {:?} is {:?} where the Rust had {:?}", name, b, a)));
        }
    }
    for code in 0..258usize {
        let (a, b) = (was.encoding.get(code).cloned().flatten(), now.encoded(code));
        if a != b {
            return (0, true, false, Some(format!("code {} is the letter {:?} where the Rust had {:?}", code, b, a)));
        }
    }
    if let Some(why) = stopped("the letters' names") {
        return (0, true, false, Some(why));
    }
    // Every letter, and two past the last: how wide, and its outline. (Where the Rust stops
    // at a letter, the program in Bravo must still draw it; the letters after it are held to
    // the Rust as before.)
    let (mut compared, mut rust_stopped) = (0, false);
    for gid in 0..was.names.len() + 2 {
        let name = was.names.get(gid).cloned().unwrap_or_default();
        let old = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut drawn = Drawn::default();
            was.outline(gid, &mut drawn);
            (was.width(gid), drawn)
        }));
        let mut drawn = Drawn::default();
        now.outline(gid, &mut drawn);
        let (wide, again) = (now.width(gid), now.width(gid));
        if let Some(why) = stopped(&format!("letter {} ({:?})", gid, name)) {
            return (compared, true, old.is_err(), Some(why));
        }
        let Ok((old_wide, old_drawn)) = old else {
            rust_stopped = true;
            continue;
        };
        if wide.to_bits() != old_wide.to_bits() || again.to_bits() != wide.to_bits() {
            return (compared, true, false, Some(format!("letter {} ({:?}) is {} wide (asked again: {}) where the Rust had {}", gid, name, wide, again, old_wide)));
        }
        if drawn != old_drawn {
            return (compared, true, false, Some(format!("letter {} ({:?}) is drawn\n  {}\nwhere the Rust drew\n  {}", gid, name, shown(&drawn), shown(&old_drawn))));
        }
        compared += 1;
    }
    (compared, true, rust_stopped, None)
}

// ---- fonts made up -----------------------------------------------------------------------------

/// Bytes scrambled as a Type 1 font scrambles them, `lead` bytes of anything first.
fn scrambled(d: &mut Dice, plain: &[u8], key: u16, lead: usize) -> Vec<u8> {
    let before: Vec<u8> = (0..lead).map(|_| d.below(256) as u8).collect();
    scrambled_after(&before, plain, key, None)
}

/// The same with the bytes that come first given; or, with `comes_out`, whatever bytes make
/// the scrambled ones begin with those.
fn scrambled_after(before: &[u8], plain: &[u8], key: u16, comes_out: Option<&[u8]>) -> Vec<u8> {
    let mut r = key;
    before
        .iter()
        .chain(plain)
        .enumerate()
        .map(|(k, p)| {
            let c = match comes_out.and_then(|c| c.get(k)) {
                Some(c) if k < before.len() => *c,
                _ => p ^ (r >> 8) as u8,
            };
            r = (c as u16).wrapping_add(r).wrapping_mul(52845).wrapping_add(22719);
            c
        })
        .collect()
}

/// A number as a letter's program writes one.
fn number(out: &mut Vec<u8>, n: i32) {
    match n {
        -107..=107 => out.push((n + 139) as u8),
        108..=1131 => out.extend_from_slice(&[((n - 108) / 256 + 247) as u8, ((n - 108) % 256) as u8]),
        -1131..=-108 => out.extend_from_slice(&[((-n - 108) / 256 + 251) as u8, ((-n - 108) % 256) as u8]),
        _ => {
            out.push(255);
            out.extend_from_slice(&n.to_be_bytes());
        }
    }
}

/// A number made up: small as a rule, now and then one that fills two bytes or five.
fn any_number(d: &mut Dice) -> i32 {
    match d.below(12) {
        0 => d.below(2400) as i32 - 1200,
        1 => (d.below(1 << 32) as u32) as i32,
        2 => [0, 1, -1, 107, 108, -107, -108, 1131, 1132, -1131, -1132, i32::MAX, i32::MIN, 16777217, -16777217][d.below(15) as usize],
        _ => d.below(215) as i32 - 107,
    }
}

/// Numbers and a word: as many numbers as the word takes, or now and then fewer or more.
fn step(d: &mut Dice, out: &mut Vec<u8>, takes: usize, word: &[u8]) {
    let many = match d.below(14) {
        0 => takes.saturating_sub(1 + d.below(2) as usize),
        1 => takes + 1 + d.below(2) as usize,
        _ => takes,
    };
    for _ in 0..many {
        let n = any_number(d);
        number(out, n);
    }
    out.extend_from_slice(word);
}

/// A program made up: a letter's (it sets the letter's width first and ends with "finished"),
/// or a routine's (it ends with "return"). `routines`: how many routines the font has;
/// `built_of`: codes of the standard table's letters it may be built of.
fn program(d: &mut Dice, letter: bool, routines: usize, built_of: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if letter {
        match d.below(12) {
            0 => step(d, &mut out, 4, &[12, 7]),
            1 => {}
            _ => step(d, &mut out, 2, &[13]),
        }
    }
    for _ in 0..d.below(if letter { 26 } else { 9 }) {
        match d.below(34) {
            0..=3 => step(d, &mut out, 2, &[21]),
            4 => step(d, &mut out, 1, &[22]),
            5 => step(d, &mut out, 1, &[4]),
            6..=8 => step(d, &mut out, 2, &[5]),
            9 => step(d, &mut out, 1, &[6]),
            10 => step(d, &mut out, 1, &[7]),
            11..=13 => step(d, &mut out, 6, &[8]),
            14 => step(d, &mut out, 4, &[30]),
            15 => step(d, &mut out, 4, &[31]),
            16 => step(d, &mut out, 0, &[9]),
            17 => {
                let hint = [1u8, 3][d.below(2) as usize];
                step(d, &mut out, 2, &[hint]);
            }
            18 => step(d, &mut out, 2, &[12, 12]),
            // (One number divided by another, and what comes of it moved by.)
            19 => {
                number(&mut out, any_number(d));
                number(&mut out, [0, 1, 2, 3, 7, 1000, -3][d.below(7) as usize]);
                out.extend_from_slice(&[12, 12]);
                number(&mut out, any_number(d));
                out.push(21);
            }
            20 | 21 if routines > 0 => {
                // (A routine called: one there is, as a rule.)
                let which = if d.below(8) == 0 { any_number(d) } else { d.below(routines as u64) as i32 };
                number(&mut out, which);
                out.push(10);
            }
            // A slight curve, as fonts write one: begun, seven points, ended, and the pen
            // told where it is.
            22 | 23 => {
                out.extend_from_slice(&[139, 139 + 1, 12, 16]);
                for _ in 0..(if d.below(6) == 0 { d.below(9) } else { 7 }) {
                    step(d, &mut out, 2, &[21]);
                    out.extend_from_slice(&[139, 139 + 2, 12, 16]);
                }
                for _ in 0..3 {
                    number(&mut out, any_number(d));
                }
                out.extend_from_slice(&[139 + 3, 139, 12, 16]);
                if d.below(5) != 0 {
                    out.extend_from_slice(&[12, 17, 12, 17, 12, 33]);
                }
            }
            // One of PostScript's own routines, any of them, with any numbers; and numbers
            // taken back.
            24 => {
                let many = d.below(5) as i32;
                for _ in 0..many {
                    number(&mut out, any_number(d));
                }
                number(&mut out, if d.below(4) == 0 { any_number(d) } else { many });
                number(&mut out, if d.below(3) == 0 { any_number(d) } else { d.below(5) as i32 });
                out.extend_from_slice(&[12, 16]);
            }
            25 => out.extend_from_slice(&[12, 17]),
            26 => step(d, &mut out, 2, &[12, 33]),
            // (A word there's no such thing as, and one that's two bytes long.)
            27 => out.push([0u8, 2, 15, 16, 17, 18, 19, 20, 23, 24, 25, 26, 27, 28, 29][d.below(15) as usize]),
            28 => out.extend_from_slice(&[12, [0u8, 1, 2, 8, 99, 255][d.below(6) as usize]]),
            29 if !built_of.is_empty() && d.below(3) == 0 => {
                // A letter built of two.
                for _ in 0..3 {
                    number(&mut out, any_number(d));
                }
                for _ in 0..2 {
                    number(&mut out, if d.below(6) == 0 { any_number(d) } else { built_of[d.below(built_of.len() as u64) as usize] as i32 });
                }
                out.extend_from_slice(&[12, 6]);
            }
            30 if d.below(4) == 0 => out.push(11),
            31 if d.below(6) == 0 => out.push(14),
            _ => number(&mut out, any_number(d)),
        }
    }
    if d.below(10) != 0 {
        out.push(if letter { 14 } else { 11 });
    }
    // (Now and then cut short, in the middle of a number as likely as not.)
    if d.below(12) == 0 && !out.is_empty() {
        out.truncate(out.len() - 1 - d.below(out.len().min(4) as u64) as usize);
    }
    out
}

/// A font made up, as bytes: letters with names the standard table knows and names it
/// doesn't, their programs and routines, its text written one of the ways fonts write it.
fn made_font(d: &mut Dice) -> Vec<u8> {
    let pool = ["A", "B", "a", "e", "o", "acute", "dieresis", "grave", "space", "period", "comma", "hyphen", "one", "zero", "quoteright"];
    let codes: Vec<u8> = (0..=255u8).filter(|c| std_glyph_name(*c).is_some_and(|n| pool.contains(&n.as_str()))).collect();
    let routines = if d.below(4) == 0 { 0 } else { 1 + d.below(7) as usize };
    let lead = [4usize, 4, 4, 0, 1, 7][d.below(6) as usize];
    let (read, no_def, no_put) = [("RD", "ND", "NP"), ("-|", "|-", "|")][d.below(2) as usize];
    // (What stands between the font's words: a space or a line's end as a rule, now and then
    // a tab, a PC's line end, or two of them.)
    let odd_gaps = d.below(3) == 0;
    let gap = |d: &mut Dice| if odd_gaps { [" ", " ", "\t", "  ", "\r\n", "\n", " \t "][d.below(7) as usize] } else { " " };
    let line = |d: &mut Dice| if odd_gaps { ["\n", "\n", "\r\n", "\r", "\t\n", "\n\n"][d.below(6) as usize] } else { "\n" };
    let mut inside: Vec<u8> = Vec::new();
    let text = |inside: &mut Vec<u8>, t: &str| inside.extend_from_slice(t.as_bytes());
    text(&mut inside, "dup /Private 8 dict dup begin\n/RD {string currentfile exch readstring pop} executeonly def\n/BlueValues [-15 0 463 478] def\n");
    match d.below(8) {
        0 => {}
        1 => text(&mut inside, &format!("/lenIV {} def\n", ["x", "300", "+4", "99999999999999999999", "18446744073709551616", "18446744073709551615", "100000000000000000000", "0000000000000000000000004", "018446744073709551616", "+", "4x"][d.below(11) as usize])),
        _ if lead != 4 || d.below(2) == 0 => text(&mut inside, &format!("/lenIV {} def\n", lead)),
        _ => {}
    }
    // (With a lead that the font doesn't say, the Rust and Bravo both take four: the
    // programs are written with whatever was said, or four.)
    let said = String::from_utf8_lossy(&inside).contains("/lenIV");
    let lead = if said { lead } else { 4 };
    if routines > 0 || d.below(8) == 0 {
        text(&mut inside, &format!("/Subrs {} {}\n", if d.below(12) == 0 { routines + 3 } else { routines }, if d.below(10) == 0 { "" } else { "array" }));
        for k in 0..routines {
            let p = program(d, false, routines, &[]);
            let hidden = scrambled(d, &p, 4330, lead);
            let which = if d.below(20) == 0 { d.below(12) as usize } else { k };
            let (g1, g2, g3) = (gap(d), gap(d), gap(d));
            text(&mut inside, &format!("dup{}{}{}{}{}{} ", g1, which, g2, hidden.len(), g3, read));
            inside.extend_from_slice(&hidden);
            let ending = if d.below(4) == 0 { format!("{}noaccess{}put{}", gap(d), gap(d), line(d)) } else { format!("{}{}{}", gap(d), no_put, line(d)) };
            text(&mut inside, &ending);
        }
        text(&mut inside, &format!("{}\n", no_def));
    }
    let letters = 1 + d.below(14) as usize;
    text(&mut inside, &format!("2 index /CharStrings {} dict dup {}\n", letters, if d.below(15) == 0 { "" } else { "begin" }));
    for k in 0..letters {
        // Letters the standard table knows are built of nothing; the others may be built
        // of those.
        let known = d.below(3) != 0;
        let name = if known { pool[d.below(pool.len() as u64) as usize].to_string() } else { ["Aacute", "eacute", "odieresis", ".notdef", "made up", "x(1)", "", "caf\u{e9}", "x[1]", "a{b}", "r]"][d.below(11) as usize].to_string() };
        let p = program(d, true, routines, if known { &[] } else { &codes });
        let hidden = scrambled(d, &p, 4330, lead);
        // (A length now and then written oddly: with a plus, with noughts before it.)
        let length = match d.below(30) {
            0 => format!("+{}", hidden.len()),
            1 => format!("000000000000000000000000{}", hidden.len()),
            _ => hidden.len().to_string(),
        };
        let (g1, g2) = (gap(d), gap(d));
        text(&mut inside, &format!("/{}{}{}{}{} ", name, g1, length, g2, read));
        inside.extend_from_slice(&hidden);
        // (The last letter's program now and then the very end of the font.)
        if k + 1 == letters && d.below(12) == 0 {
            break;
        }
        text(&mut inside, &format!("{}{}{}", gap(d), no_def, line(d)));
        if k + 1 == letters {
            text(&mut inside, "end\nend\nreadonly put\nnoaccess put\ndup /FontName get exch definefont pop\nmark currentfile closefile\n");
        }
    }
    // Damage, now and then: a byte of the font's own text changed, taken out or put in.
    for _ in 0..(if d.below(5) == 0 { 1 + d.below(3) } else { 0 }) {
        let at = d.below(inside.len() as u64) as usize;
        match d.below(3) {
            0 => inside[at] = d.below(256) as u8,
            1 => {
                inside.remove(at);
            }
            _ => inside.insert(at, [b' ', b'/', b'9', b'd', 0][d.below(5) as usize]),
        }
    }
    let mut clear = String::from("%!PS-AdobeFont-1.0: Made 001.000\n11 dict begin\n/FontName /Made def\n");
    let named = d.below(6);
    match named {
        0 => clear.push_str("/Encoding StandardEncoding def\n"),
        1 => {}
        _ => {
            // (Now and then the standard table is named and codes are given names too.)
            clear.push_str(if named == 2 { "/Encoding StandardEncoding def\n" } else { "/Encoding 256 array\n0 1 255 {1 index exch /.notdef put} for\n" });
            for _ in 0..d.below(12) {
                let code = match d.below(12) {
                    0 => String::from("300"),
                    1 => String::from("+7"),
                    2 => String::from("x"),
                    3 => String::from("255"),
                    4 => String::from("256"),
                    _ => d.below(256).to_string(),
                };
                clear.push_str(&format!("dup {}{}/{}{}put{}", code, gap(d), [pool[d.below(pool.len() as u64) as usize], "Aacute", "", "odd]name", "x[1]", "a{b}"][if d.below(5) == 0 { 1 + d.below(5) as usize } else { 0 }], gap(d), line(d)));
            }
            clear.push_str("readonly def\n");
        }
    }
    // (And now and then the last thing before the scrambled part is a code with a name
    // that never comes.)
    if d.below(12) == 0 {
        clear.push_str(&format!("currentdict end\ndup {} /{}eexec\n", d.below(256), ["", " ", "\n"][d.below(3) as usize]));
    } else {
        clear.push_str("currentdict end\ncurrentfile eexec\n");
    }
    if d.below(25) == 0 {
        clear = clear.replace("eexec", "exec");
    }
    let before: Vec<u8> = (0..4).map(|_| d.below(256) as u8).collect();
    let hex = d.below(4) == 0;
    // (Scrambled bytes that begin with three hex figures and one that isn't are still bytes.)
    let begins: Option<&[u8]> = if !hex && d.below(8) == 0 { Some([&b"a1Fz"[..], b"00 0", b"cafe", b"12g4"][d.below(4) as usize]) } else { None };
    let hidden = scrambled_after(&before, &inside, 55665, begins);
    let mut font = clear.into_bytes();
    if hex {
        for (k, b) in hidden.iter().enumerate() {
            font.extend_from_slice(if d.below(2) == 0 { format!("{:02x}", b) } else { format!("{:02X}", b) }.as_bytes());
            if k % 32 == 31 {
                font.push(b'\n');
            }
        }
        if d.below(6) == 0 {
            font.push(b'7');
        }
    } else {
        font.extend_from_slice(&hidden);
    }
    font.extend_from_slice(b"\n0000000000000000000000000000000000000000000000000000000000000000\ncleartomark\n");
    // As a PC keeps one, now and then: in pieces, six bytes before each.
    if d.below(5) == 0 {
        let cut = font.len() / 2;
        let mut pieces = Vec::new();
        for (kind, piece) in [(1u8, &font[..cut]), (2, &font[cut..])] {
            pieces.extend_from_slice(&[0x80, kind]);
            pieces.extend_from_slice(&((piece.len() as u32).wrapping_add(if d.below(12) == 0 { 1000 } else { 0 })).to_le_bytes());
            pieces.extend_from_slice(piece);
        }
        pieces.extend_from_slice(&[0x80, 3]);
        // (Now and then with more after the piece that says it's the last.)
        if d.below(3) == 0 {
            pieces.extend_from_slice(&[9, 0, 0, 0, b'j', b'u', b'n', b'k', b' ', b'e', b'e', b'x', b'e', b'c', 0x80, 1, 2, 0, 0, 0, b'/', b'A']);
        }
        return pieces;
    }
    font
}

/// A font with a letter of the name given whose program is `steps`; with the letters "B" (a
/// square, or the program given for it) and "acute" (a stroke) for it to be built of, and
/// the routines given.
fn font_of(name: &str, steps: &[u8], routines: &[Vec<u8>]) -> Vec<u8> {
    font_with(name, steps, routines, None)
}

fn font_with(name: &str, steps: &[u8], routines: &[Vec<u8>], other: Option<&[u8]>) -> Vec<u8> {
    let mut d = Dice(7);
    let mut inside: Vec<u8> = Vec::new();
    let text = |inside: &mut Vec<u8>, t: &str| inside.extend_from_slice(t.as_bytes());
    text(&mut inside, &format!("dup /Private 8 dict dup begin\n/Subrs {} array\n", routines.len()));
    for (k, r) in routines.iter().enumerate() {
        let hidden = scrambled(&mut d, r, 4330, 4);
        text(&mut inside, &format!("dup {} {} RD ", k, hidden.len()));
        inside.extend_from_slice(&hidden);
        text(&mut inside, " NP\n");
    }
    text(&mut inside, "ND\n2 index /CharStrings 3 dict dup begin\n");
    let square = [139 + 10, 248, 136, 13, 139 + 10, 139, 21, 139 + 100, 6, 139 + 100, 7, 139 - 100, 6, 9, 14];
    let stroke = [139, 139 + 50, 13, 139 + 5, 139 + 90, 21, 139 + 20, 139 + 30, 5, 139 + 7, 139, 5, 9, 14];
    for (name, p) in [(name, steps), ("B", other.unwrap_or(&square[..])), ("acute", &stroke[..])] {
        let hidden = scrambled(&mut d, p, 4330, 4);
        text(&mut inside, &format!("/{} {} RD ", name, hidden.len()));
        inside.extend_from_slice(&hidden);
        text(&mut inside, " ND\n");
    }
    text(&mut inside, "end\nend\n");
    let mut font = b"%!PS-AdobeFont-1.0: Edges 001.000\n/Encoding StandardEncoding def\ncurrentfile eexec\n".to_vec();
    font.extend_from_slice(&scrambled(&mut d, &inside, 55665, 4));
    font
}

/// A program from words: numbers, and the words' own names.
fn steps_of(words: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for w in words.split_whitespace() {
        match w {
            "hsbw" => out.push(13),
            "sbw" => out.extend_from_slice(&[12, 7]),
            "rmoveto" => out.push(21),
            "hmoveto" => out.push(22),
            "vmoveto" => out.push(4),
            "rlineto" => out.push(5),
            "hlineto" => out.push(6),
            "vlineto" => out.push(7),
            "rrcurveto" => out.push(8),
            "vhcurveto" => out.push(30),
            "hvcurveto" => out.push(31),
            "closepath" => out.push(9),
            "callsubr" => out.push(10),
            "return" => out.push(11),
            "endchar" => out.push(14),
            "hstem" => out.push(1),
            "vstem" => out.push(3),
            "div" => out.extend_from_slice(&[12, 12]),
            "callothersubr" => out.extend_from_slice(&[12, 16]),
            "pop" => out.extend_from_slice(&[12, 17]),
            "setcurrentpoint" => out.extend_from_slice(&[12, 33]),
            "seac" => out.extend_from_slice(&[12, 6]),
            "dotsection" => out.extend_from_slice(&[12, 0]),
            "cut" => {
                out.pop();
            }
            n => number(&mut out, n.parse().unwrap_or(0)),
        }
    }
    out
}

/// Fonts written to go at each word's edges: a letter's program, and the routines it has.
const EDGES: [(&str, &[&str]); 41] = [
    // (Numbers that don't fit 32 bits of a real number exactly, added up.)
    ("0 500 hsbw 16777217 3 rmoveto 1 16777217 rlineto -16777217 2147483647 rlineto closepath endchar", &[]),
    ("0 500 hsbw 2147483647 2147483647 rmoveto 2147483647 2147483647 rlineto -2147483648 -2147483648 rlineto endchar", &[]),
    ("0 500 hsbw 1 3 div 2 3 div rmoveto 100 7 div 22 7 div rlineto 1 3 div 1 3 div 1 3 div 1 3 div 1 3 div 1 3 div rrcurveto endchar", &[]),
    ("0 500 hsbw 5 0 div 7 rmoveto 1 0 div 0 0 div rlineto endchar", &[]),
    // (A quotient too big for a number of 32 bits, and then what's made of it.)
    ("0 500 hsbw 2147483647 1 2147483647 div div 1 2147483647 div div 1 2147483647 div div 1 2147483647 div div 5 rmoveto 3 4 rlineto endchar", &[]),
    ("0 500 hsbw 2147483647 1 2147483647 div div 1 2147483647 div div 1 2147483647 div div 1 2147483647 div div callsubr 10 20 rmoveto endchar", &["5 6 rlineto return"]),
    ("0 500 hsbw 2147483647 1 2147483647 div div 1 2147483647 div div 1 2147483647 div div 1 2147483647 div div 2147483647 1 2147483647 div div 1 2147483647 div div 1 2147483647 div div 1 2147483647 div div div 1 callothersubr pop 3 4 rmoveto endchar", &[]),
    // (Words with fewer numbers than they take, and with more.)
    ("0 500 hsbw 5 rmoveto rlineto 1 2 3 rrcurveto 4 vhcurveto 5 6 hvcurveto 9 9 9 9 9 9 9 rlineto 1 2 3 4 5 6 7 8 9 rrcurveto endchar", &[]),
    ("500 hsbw 10 10 rmoveto 5 5 rlineto endchar", &[]),
    ("1 2 3 sbw 10 10 rmoveto endchar", &[]),
    ("1 2 3 4 5 sbw 10 10 rmoveto 5 5 rlineto endchar", &[]),
    // (Shapes begun and not closed, closed twice, and a line with no shape begun.)
    ("0 500 hsbw 10 10 rmoveto 5 5 rlineto 20 20 rmoveto 5 5 rlineto closepath closepath 7 hlineto 9 vlineto endchar", &[]),
    ("0 500 hsbw 5 5 rlineto 10 hmoveto 20 vmoveto 3 hlineto 3 vlineto", &[]),
    // (Routines: one that finishes the letter, one that returns, one that calls itself,
    // one there isn't, one called by a number that isn't a count.)
    ("0 500 hsbw 10 10 rmoveto 0 callsubr 99 99 rlineto endchar", &["5 5 rlineto endchar"]),
    ("0 500 hsbw 10 10 rmoveto 0 callsubr 99 99 rlineto endchar", &["5 5 rlineto return 7 7 rlineto"]),
    ("0 500 hsbw 10 10 rmoveto 0 callsubr 99 99 rlineto endchar", &["1 1 rlineto 0 callsubr 2 2 rlineto return"]),
    ("0 500 hsbw 10 10 rmoveto 1 callsubr 0 callsubr 99 99 rlineto endchar", &["1 1 rlineto 1 callsubr return", "2 2 rlineto 0 callsubr return"]),
    ("0 500 hsbw 10 10 rmoveto 7 callsubr -1 callsubr 1 2 div callsubr callsubr 99 99 rlineto endchar", &["3 3 rlineto return"]),
    ("0 500 hsbw 10 10 rmoveto 0 callsubr 99 99 rlineto endchar", &["4 4 rlineto 1000 cut"]),
    ("0 500 hsbw 10 10 rmoveto 0 callsubr 99 99 rlineto return 8 8 rlineto endchar", &["4 4 rlineto"]),
    // (A slight curve, as it should be; with too few points; never ended; ended twice; and
    // the numbers handed back.)
    ("0 500 hsbw 10 10 rmoveto 0 1 callothersubr 5 0 rmoveto 0 2 callothersubr 5 1 rmoveto 0 2 callothersubr 5 2 rmoveto 0 2 callothersubr 5 0 rmoveto 0 2 callothersubr 5 -1 rmoveto 0 2 callothersubr 5 -2 rmoveto 0 2 callothersubr 5 0 rmoveto 0 2 callothersubr 50 40 10 3 0 callothersubr pop pop setcurrentpoint 9 9 rlineto endchar", &[]),
    ("0 500 hsbw 10 10 rmoveto 0 1 callothersubr 5 0 rmoveto 5 1 rmoveto 5 2 rmoveto 50 40 10 3 0 callothersubr pop pop setcurrentpoint 9 9 rlineto endchar", &[]),
    ("0 500 hsbw 10 10 rmoveto 0 1 callothersubr 5 0 rmoveto 5 1 rmoveto 9 9 rlineto closepath endchar", &[]),
    ("0 500 hsbw 10 10 rmoveto 50 40 10 3 0 callothersubr 50 40 10 3 0 callothersubr pop pop pop pop pop setcurrentpoint 9 9 rlineto endchar", &[]),
    ("0 500 hsbw 10 10 rmoveto 0 1 callothersubr 1 1 rmoveto 2 2 rmoveto 3 3 rmoveto 4 4 rmoveto 5 5 rmoveto 6 6 rmoveto 7 7 rmoveto 8 8 rmoveto 9 9 rmoveto 2 0 callothersubr 1 rlineto endchar", &[]),
    // (PostScript's other routines: numbers handed over and taken back, more asked for
    // than there are, a count that isn't one.)
    ("0 500 hsbw 1 2 3 4 4 3 callothersubr pop pop pop pop rmoveto rlineto endchar", &[]),
    ("0 500 hsbw 1 2 3 99 7 callothersubr pop pop pop pop pop rmoveto 5 6 rlineto endchar", &[]),
    ("0 500 hsbw 1 2 -3 12 callothersubr 5 5 rmoveto 1 2 1 2 div 12 callothersubr pop 6 rlineto endchar", &[]),
    ("0 500 hsbw callothersubr pop 5 rmoveto 7 callothersubr 5 5 rlineto endchar", &[]),
    ("0 500 hsbw 0 2 callothersubr 0 0 callothersubr 1 2 0 callothersubr 4 5 6 7 4 0 callothersubr pop pop pop rmoveto 5 5 rlineto endchar", &[]),
    // (Where the pen is, said outright.)
    ("0 500 hsbw 30 40 setcurrentpoint 5 5 rlineto 7 setcurrentpoint 5 5 rlineto endchar", &[]),
    // (Letters built of two: the letter and the stroke; moved; with codes that are no
    // letter, that aren't codes, and with too few numbers.)
    ("0 500 hsbw 0 0 0 66 194 seac", &[]),
    ("0 500 hsbw 10 10 rmoveto 3 3 rlineto 20 150 30 66 194 seac 99 99 rlineto endchar", &[]),
    ("0 500 hsbw 16777217 16777216 3 66 194 seac", &[]),
    ("0 500 hsbw 1 2 3 1 1 seac", &[]),
    ("0 500 hsbw 1 2 3 -5 2000 seac", &[]),
    ("0 500 hsbw 1 2 3 65 1 3 div seac", &[]),
    ("0 500 hsbw 66 194 seac 5 5 rmoveto endchar", &[]),
    ("0 500 hsbw 1 2 66 194 seac", &[]),
    // (Words there aren't, hints, and a program that ends in the middle of a number.)
    ("0 500 hsbw 1 2 hstem 3 4 vstem dotsection 5 5 rmoveto 1 2 3 4 5 6 7 8 9 dotsection 3 3 rlineto endchar", &[]),
    ("0 500 hsbw 5 5 rmoveto 3 3 rlineto 1000 cut", &[]),
];

/// Type 1 fonts both ways: how many fonts were tried, how many letters compared, on how many
/// fonts the Rust stopped or couldn't be given the font, and how many of this computer's own.
fn fonts(rounds: usize, own: &[(String, Vec<u8>)]) -> Result<(usize, usize, usize, usize), String> {
    let (mut tried, mut letters, mut stopped) = (0, 0, 0);
    let mut count = |what: &str, data: &[u8]| -> Result<(usize, bool, bool), String> {
        let (compared, font, stop, wrong) = both(data);
        if let Some(why) = wrong {
            return Err(format!("{}: {}", what, why));
        }
        tried += 1;
        letters += compared;
        stopped += stop as usize;
        Ok((compared, font, stop))
    };
    for (name, data) in own {
        let (compared, font, stop) = count(name, data)?;
        if !font || compared < 20 || stop {
            return Err(format!("{}: a font of this computer's, and {}", name, if !font { "it isn't taken for one" } else if stop { "the Rust stopped at it" } else { "it has hardly a letter" }));
        }
    }
    for (k, (steps, routines)) in EDGES.iter().enumerate() {
        let routines: Vec<Vec<u8>> = routines.iter().map(|r| steps_of(r)).collect();
        if count(&format!("the font at a word's edge, {} ({})", k + 1, steps), &font_of("Aacute", &steps_of(steps), &routines))?.0 != 5 {
            return Err(format!("the font at a word's edge, {} ({}): its letters weren't all compared", k + 1, steps));
        }
    }
    // A letter built of a letter that's built of letters: each one's place worked out in
    // two sums of 32 bits, not one.
    let nested = font_with("Aacute", &steps_of("0 500 hsbw 0 1 3 div 0 66 66 seac"), &[], Some(&steps_of("0 500 hsbw 16777215 16777216 0 194 194 seac")));
    if count("a letter built of a letter built of letters", &nested)?.0 != 5 {
        return Err(String::from("a letter built of a letter built of letters: its letters weren't all compared"));
    }
    // Letters built of themselves, and of each other round and round: the Rust follows
    // them until its stack runs out (the copy kept here stops at the fifth); the program
    // in Bravo cuts them off four deep and draws the rest.
    for (name, steps) in [("A", "0 500 hsbw 5 5 rmoveto 9 9 rlineto 1 2 3 65 65 seac"), ("B", "0 500 hsbw 5 5 rmoveto 9 9 rlineto 1 2 3 66 194 seac"), ("acute", "0 500 hsbw 5 5 rmoveto 9 9 rlineto 0 10 20 194 66 seac")] {
        let data = font_of(name, &steps_of(steps), &[]);
        let (_, font, stop) = count(&format!("a letter built of itself ({})", name), &data)?;
        if !font || !stop {
            return Err(format!("a letter built of itself ({}): {}", name, if font { "the Rust didn't stop at it: is it still what it was?" } else { "not taken for a font" }));
        }
        // ("A" is built of itself twice over: 31 letters four deep, three strokes each.)
        if name == "A" {
            let mut drawn = Drawn::default();
            New::parse(&data).ok_or("a letter built of itself: not a font")?.outline(0, &mut drawn);
            if drawn.0.len() != 93 {
                return Err(format!("a letter built of itself twice over is drawn with {} strokes, not the 93 of four deep", drawn.0.len()));
            }
        }
    }
    // A font whose scrambled part begins with four bytes of anything and then its letters
    // at once: the four are taken off, whatever they are.
    {
        let hidden = scrambled(&mut Dice(3), &[139, 248, 136, 13, 14], 4330, 4);
        let mut inside = b"CharStrings 1 dict dup begin\n/A 9 RD ".to_vec();
        inside.extend_from_slice(&hidden);
        let mut font = b"%!PS-AdobeFont-1.0: Lead 001.000\ncurrentfile eexec\n".to_vec();
        font.extend_from_slice(&scrambled_after(b"abc/", &inside, 55665, None));
        if count("a font whose letters come at once", &font)?.1 {
            return Err(String::from("a font whose letters come at once: the fourth byte wasn't taken off"));
        }
        let mut font = b"%!PS-AdobeFont-1.0: Lead 001.000\ncurrentfile eexec\n".to_vec();
        let mut whole = b"/".to_vec();
        whole.extend_from_slice(&inside);
        font.extend_from_slice(&scrambled_after(b"abcd", &whole, 55665, None));
        if count("a font whose letters come at once, the last one's program its very end", &font)?.0 != 3 {
            return Err(String::from("a font whose letters come at once: its letter wasn't compared"));
        }
        // A PC's font whose pieces end before its scrambled part, with the rest of a font
        // after the piece that says it's the last: nothing after that piece is read.
        let after = font[font.iter().position(|b| *b == b'e').unwrap_or(0)..].to_vec();
        let begins = b"%!PS-AdobeFont-1.0: Lead 001.000\ncurrentfile ";
        let mut pieces = vec![0x80, 1];
        pieces.extend_from_slice(&(begins.len() as u32).to_le_bytes());
        pieces.extend_from_slice(begins);
        pieces.extend_from_slice(&[0x80, 3]);
        pieces.extend_from_slice(&(after.len() as u32).to_le_bytes());
        pieces.extend_from_slice(&after);
        if count("a PC's font with the rest of it after its last piece", &pieces)?.1 {
            return Err(String::from("a PC's font with the rest of it after its last piece: read past the last piece"));
        }
    }
    let mut d = Dice(0x7e1 + rounds as u64);
    for round in 0..rounds {
        let font = made_font(&mut d);
        if let Err(why) = count(&format!("made-up font {}", round), &font) {
            if let Some(folder) = std::env::var_os("TYPE1_KEEP") {
                let _ = std::fs::write(PathBuf::from(folder).join(format!("made-{}.pfa", round)), &font);
            }
            return Err(why);
        }
    }
    // What isn't a font at all.
    for (what, data) in [("nothing", &b""[..]), ("a word", b"eexec"), ("a PC's font of no pieces", &[0x80, 3]), ("a PC's font cut short", &[0x80, 1, 9, 0, 0])] {
        count(what, data)?;
    }
    Ok((tried, letters, stopped, own.len()))
}

/// The Type 1 fonts this computer has (`TYPE1_FONTS`: another folder of them; "0": none).
fn own_fonts() -> Vec<(String, Vec<u8>)> {
    let mut folders = vec![PathBuf::from("/usr/share/fonts/type1"), PathBuf::from("/usr/lib/python3/dist-packages/reportlab/fonts")];
    match std::env::var("TYPE1_FONTS") {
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
            } else if p.extension().is_some_and(|x| x == "pfb" || x == "pfa" || x == "t1") {
                if let Ok(b) = std::fs::read(&p) {
                    files.push((p.to_string_lossy().to_string(), b));
                }
            }
        }
    }
    files.sort();
    files
}

/// The check, as the suite runs it (`bravotest pdf type1 [ROUNDS]` by itself).
pub fn exact(score: &mut Score, rounds: usize) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    crate::six::part(score, &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/pdf"), "type1");
    let own = own_fonts();
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fonts(rounds, &own))).unwrap_or_else(|_| Err(String::from("something stopped the program")));
    std::panic::set_hook(quiet);
    let (tried, letters, stopped, real) = done.clone().unwrap_or((0, 0, 0, 0));
    if own.is_empty() {
        println!("      (pdf: this computer has no Type 1 fonts of its own to try)");
    }
    score.check(
        &format!("pdf: Type 1 fonts' letters are the letters, widths and outlines the Rust gave, bit for bit ({} fonts, {} of them this computer's own, {} letters; the Rust stopped on {}, the program in Bravo on none)", tried, real, letters, stopped),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}

/// `bravotest pdf type1 speed`: how long each side takes over this computer's fonts.
pub fn speed() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let own = own_fonts();
    // (A font read once before anything is timed or counted: the first thing asked of the
    // program is what has it read, turned into instructions and given its machine code,
    // which is no part of reading a font. Until 27 December's evening that was counted in
    // the first font's reading, and the figure for a font read was the bigger for it.)
    if let Some((_, data)) = own.first() {
        let _ = Old::parse(data);
        let _ = New::parse(data);
    }
    // (`BRAVO_TAKERS=N`: who takes memory in the first font's reading and its letters'
    // outlines, by how often, in place of the timings.)
    if crate::takers_on() {
        let Some((_, data)) = own.first() else { return };
        let now = crate::taken(|| New::parse(data)).0;
        crate::takers_said("a font read in Bravo", 24);
        let Some(now) = now else { return };
        crate::takers_on();
        crate::taken(|| {
            for gid in 0..200 {
                now.outline(gid, &mut Drawn::default());
            }
        });
        crate::takers_said("200 letters' outlines in Bravo", 24);
        return;
    }
    let (mut old_read, mut new_read, mut old_draw, mut new_draw, mut letters) = (0.0, 0.0, 0.0, 0.0, 0usize);
    // (And how many times each side takes memory: for a font read, and for its letters.)
    let (mut old_read_took, mut new_read_took, mut old_draw_took, mut new_draw_took) = (0usize, 0usize, 0usize, 0usize);
    // (`SPEED_ROUNDS=N`: the twelve fonts gone through N times, for a profiler: the
    // program's own compiling is then a small part of what it sees. `SPEED_ONLY=fonts`:
    // only the Bravo's reading of them, again and again.)
    let rounds = std::env::var("SPEED_ROUNDS").ok().and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).max(1);
    if std::env::var("SPEED_ONLY").is_ok_and(|only| only == "fonts") {
        let t = std::time::Instant::now();
        let mut done = 0usize;
        for (_, data) in own.iter().cycle().take(12 * rounds) {
            if New::parse(data).is_some() {
                done += 1;
            }
        }
        println!("fonts only, in Bravo: {:.2} thousandths of a second each ({} of them)", t.elapsed().as_secs_f64() / done.max(1) as f64 * 1e3, done);
        return;
    }
    for (_, data) in own.iter().cycle().take(12 * rounds) {
        let t = std::time::Instant::now();
        let (was, took) = crate::taken(|| Old::parse(data));
        let Some(was) = was else { continue };
        old_read += t.elapsed().as_secs_f64();
        old_read_took += took;
        let t = std::time::Instant::now();
        let (now, took) = crate::taken(|| New::parse(data));
        let Some(now) = now else { continue };
        new_read += t.elapsed().as_secs_f64();
        new_read_took += took;
        let many = was.names.len().min(200);
        let t = std::time::Instant::now();
        old_draw_took += crate::taken(|| {
            for gid in 0..many {
                was.outline(gid, &mut Drawn::default());
            }
        })
        .1;
        old_draw += t.elapsed().as_secs_f64();
        let t = std::time::Instant::now();
        new_draw_took += crate::taken(|| {
            for gid in 0..many {
                now.outline(gid, &mut Drawn::default());
            }
        })
        .1;
        new_draw += t.elapsed().as_secs_f64();
        letters += many;
    }
    let fonts = (own.len().min(12).max(1) * rounds) as f64;
    println!(
        "memory taken: {:.0} times a font read in Rust, {:.0} in Bravo; {:.1} times a letter's outline in Rust, {:.1} in Bravo",
        old_read_took as f64 / fonts,
        new_read_took as f64 / fonts,
        old_draw_took as f64 / letters.max(1) as f64,
        new_draw_took as f64 / letters.max(1) as f64
    );
    println!("a font read: {:.2} ms in Rust, {:.2} ms in Bravo; a letter's outline: {:.1} millionths of a second in Rust, {:.1} in Bravo ({} letters)", old_read / fonts * 1e3, new_read / fonts * 1e3, old_draw / letters.max(1) as f64 * 1e6, new_draw / letters.max(1) as f64 * 1e6, letters);
}
