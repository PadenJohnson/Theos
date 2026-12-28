//! What a font's dictionary says (`src/pdf/fonts.bravo`, asked by `src/pdf/fonts.rs`), held to
//! the Rust it was until 28 December 2026 (`reference/pdf/fonts.rs`).
//!
//! First each of its functions by itself: the letter a name means, the name a letter goes
//! by, the usual tables' letters, the stand-in for a font a file doesn't carry, a two-byte
//! font's table of codes, a name's bytes as words. Then whole fonts, loaded both ways and
//! held together field by field (the program taken, the letters and glyphs of the 256 codes,
//! the widths, a two-byte font's tables, a Type 3 font's drawings), with what the page's
//! drawing asks of them after (a row of bytes' codes, each one's width and outline): the
//! fonts of the PDFs this computer has, and fonts made up, with this computer's own
//! TrueType, compact and PostScript fonts in them, or rubbish. And the one thing mended on
//! the way (letters with accents had no names), looked at by itself.

use std::path::PathBuf;

use crate::fontfile::OutlineBuilder;
use crate::pdf_new::{file as new, fonts as new_fonts, obj as new_obj};
use crate::pdfpart::{ask, Counted, Value};
use crate::reference::pdf::{file as old, fonts as old_fonts, obj as old_obj};
use crate::six::Dice;
use crate::Score;

fn text(t: &str) -> Value {
    Value::Text(Counted::new(String::from(t)))
}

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

// ---- each function by itself ------------------------------------------------------------------

/// The letters with accents that had no name until the mend, each with the name Adobe's
/// list of glyph names gives it: written out here, apart from both the Rust and the Bravo.
const ACCENTED: &[(char, &str)] = &[
    ('À', "Agrave"), ('Á', "Aacute"), ('Â', "Acircumflex"), ('Ã', "Atilde"), ('Ä', "Adieresis"), ('Å', "Aring"), ('Ç', "Ccedilla"), ('È', "Egrave"), ('É', "Eacute"), ('Ê', "Ecircumflex"), ('Ë', "Edieresis"), ('Ì', "Igrave"), ('Í', "Iacute"), ('Î', "Icircumflex"), ('Ï', "Idieresis"), ('Ñ', "Ntilde"), ('Ò', "Ograve"),
    ('Ó', "Oacute"), ('Ô', "Ocircumflex"), ('Õ', "Otilde"), ('Ö', "Odieresis"), ('Ù', "Ugrave"), ('Ú', "Uacute"), ('Û', "Ucircumflex"), ('Ü', "Udieresis"), ('Ý', "Yacute"), ('à', "agrave"), ('á', "aacute"), ('â', "acircumflex"), ('ã', "atilde"), ('ä', "adieresis"), ('å', "aring"), ('ç', "ccedilla"), ('è', "egrave"),
    ('é', "eacute"), ('ê', "ecircumflex"), ('ë', "edieresis"), ('ì', "igrave"), ('í', "iacute"), ('î', "icircumflex"), ('ï', "idieresis"), ('ñ', "ntilde"), ('ò', "ograve"), ('ó', "oacute"), ('ô', "ocircumflex"), ('õ', "otilde"), ('ö', "odieresis"), ('ù', "ugrave"), ('ú', "uacute"), ('û', "ucircumflex"), ('ü', "udieresis"),
    ('ý', "yacute"), ('ÿ', "ydieresis"), ('Ÿ', "Ydieresis"), ('Š', "Scaron"), ('š', "scaron"), ('Ž', "Zcaron"), ('ž', "zcaron"),
];

const NAME_PARTS: &[&str] = &[
    "A", "e", "E", "a", "o", "Y", "N", "c", "s", "Z", "uni", "u", "U", "00E9", "0041", "D800", "DFFF", "1F600", "10FFFF", "110000", "+41", "+0041", "-041", "00e9", "00G9", "+", "eacute", "Eacute", "ntilde", "Ydieresis", "aring", "Atilde", "ccedilla", "scaron", "Zcaron", "space", "quoteright", "quoteleft", "germandbls", "fi",
    "Euro", "minus", "bullet", "nbspace", "grave", "acute", "circumflex", "tilde", "dieresis", "ring", "cedilla", "caron", "macron", "breve", "ogonek", "dotaccent", "hungarumlaut", ".alt", ".sc", "_x", "_", ".", "é", "ü", "€", "𝄞", "\u{FFFD}", "0", "9", "f", "F", "g", "x", "q", " ", "#",
];

/// A glyph's name made up: of the pieces names are made of, sometimes damaged.
fn made_name(d: &mut Dice) -> String {
    let mut s = String::new();
    for _ in 0..1 + d.below(4) {
        s.push_str(d.pick(NAME_PARTS));
    }
    if d.below(6) == 0 {
        s = crate::six::damaged(&s, d);
    }
    s
}

/// The letter a name means, both ways. Whether the Rust stopped (the Bravo must then say
/// there's none), or what differs.
fn name_both(name: &str) -> Result<bool, String> {
    let was = std::panic::catch_unwind(|| old_fonts::name_to_char(name));
    let now = ask("letter_of_name", vec![text(name)]);
    let now = match now {
        Some(Value::Whole(c)) => Some(c),
        Some(Value::Nothing) => None,
        other => return Err(format!("the name {:?}: the program in Bravo gave {}", name, if other.is_none() { "no answer" } else { "something that isn't a letter's number" })),
    };
    match was {
        Ok(was) if was.map(|c| c as i64) == now => Ok(false),
        Ok(was) => Err(format!("the name {:?} means {:?} where the Rust had {:?}", name, now, was.map(|c| c as u32))),
        Err(_) if now.is_none() => Ok(true),
        Err(_) => Err(format!("the name {:?}, at which the Rust stopped, means {:?}", name, now)),
    }
}

/// A two-byte font's table of codes made up: the words such a table is made of, and others.
fn made_ranges(d: &mut Dice) -> Vec<u8> {
    const WORDS: &[&str] = &[
        "begincidrange", "endcidrange", "begincidchar", "endcidchar", "begincodespacerange", "endcodespacerange", "<00>", "<FFFF>", "<0000>", "<8140>", "<FFFFFFFF>", "<0102030405>", "<1>", "<>", "<a B c>", "0", "1", "65535", "-1", "4294967296", "1.5", "/Name", "(str)", "[", "]", "<<", ">>", "true", "null", "def",
        "%note\n", "{", "}", ")", ">", "usecmap", "(\\101\\(x\\))", "<7f", "12 0 R",
    ];
    let mut out = Vec::new();
    for _ in 0..d.below(40) {
        match d.below(12) {
            0 => out.extend_from_slice(b"begincidrange"),
            1 => out.extend_from_slice(b"begincidchar"),
            2 => {
                // (A stretch as it should be.)
                let long = 1 + d.below(4) as usize;
                let low = d.below(1 << (8 * long.min(3)));
                out.extend_from_slice(format!("<{:0w$X}> <{:0w$X}> {}", low, low + d.below(300), d.below(70000), w = long * 2).as_bytes());
            }
            _ => out.extend_from_slice(d.pick(WORDS).as_bytes()),
        }
        out.extend_from_slice(d.pick(&[" ", "\n", "\r\n", "\t", "", " "]).as_bytes());
    }
    if d.below(8) == 0 {
        for _ in 0..1 + d.below(4) {
            let at = d.below(out.len() as u64 + 1) as usize;
            out.insert(at, d.below(256) as u8);
        }
    }
    out
}

/// Every function by itself: how many answers were held together, and how often the Rust
/// stopped.
fn pieces(rounds: usize) -> Result<(usize, usize), String> {
    let mut d = Dice(0x5EED_F047_2026_1228);
    let (mut compared, mut stopped) = (0, 0);
    // The usual tables' letters, and the names Adobe's own gives its codes.
    for (base, which) in [(old_fonts::Base::Standard, 0), (old_fonts::Base::WinAnsi, 1), (old_fonts::Base::MacRoman, 2), (old_fonts::Base::Symbol, 3)] {
        for code in 0..=255u8 {
            let was = old_fonts::base_char(base, code).map(|c| c as i64);
            let now = match ask("base_letter", vec![Value::Whole(which), Value::Whole(code as i64)]) {
                Some(Value::Whole(c)) => Some(c),
                _ => None,
            };
            if was != now {
                return Err(format!("table {}, code {}: the letter is {:?} where the Rust had {:?}", which, code, now, was));
            }
            compared += 1;
        }
    }
    let names = ask("standard_names", Vec::new()).ok_or("the program in Bravo gave no standard names")?;
    for code in 0..=255u8 {
        let was = old_fonts::std_glyph_name(code).unwrap_or_default();
        let now = ask("standard_name", vec![Value::Whole(code as i64)]).ok_or("no standard name")?;
        if was != now.text() || names.items().get(code as usize).map(Value::text) != Some(was.as_str()) {
            return Err(format!("Adobe's table, code {}: the name is {:?} where the Rust had {:?}", code, now.text(), was));
        }
        compared += 1;
    }
    // The name of every letter there is up to U+3100, and of some past it.
    let mut letters: Vec<u32> = (0..0x3100).collect();
    letters.extend([0xFB00, 0xFB01, 0xFB02, 0xFB03, 0xFB04, 0xFFFD, 0x1F600, 0x10FFFF, 0xF8FF]);
    for c in letters {
        let Some(ch) = char::from_u32(c) else { continue };
        let was = old_fonts::char_to_name(ch);
        let now = match ask("name_of_letter", vec![Value::Whole(c as i64)]) {
            Some(Value::Text(t)) => Some(String::from(t.as_str())),
            _ => None,
        };
        if was != now {
            return Err(format!("the letter U+{:04X} goes by {:?} where the Rust had {:?}", c, now, was));
        }
        compared += 1;
    }
    // The letter a name means: every name the list has, every letter's own, those written as
    // numbers at the edges, and names made up.
    let mut names: Vec<String> = (0x20..0x3100u32).filter_map(char::from_u32).filter_map(old_fonts::char_to_name).collect();
    names.extend((0x20..0x400u32).filter_map(char::from_u32).map(String::from));
    for hex in ["0041", "00e9", "00E9", "D7FF", "D800", "DFFF", "E000", "FFFF", "+041", "+00E", "-041", "004", "00411", "0041.x", "0041_y", "004G", "004g", "00g1", "g041", "00é", "0é1", "aé", "éa", "aaé", "aaaé", "aaaaé", "éééé", "", "+", "++41", "0x41", " 041"] {
        names.push(format!("uni{}", hex));
    }
    for hex in ["0041", "1F600", "10FFFF", "110000", "FFFFFF", "D800", "+041", "+1F60", "+10FFF", "041", "0041000", "00G1", "00g1", "0g41", "g0041", "1F60é", "éééé", "é", "", "+", "-0041", "0041.alt", "0041_x"] {
        names.push(format!("u{}", hex));
    }
    names.extend(["", ".", "_", "._", "a.", ".a", "a_b", "f_f_i", "A.sc", "é", "é.x", "\u{FFFD}", "Yacute", "Ytilde", "Yring", "Qacute", "Ncaron", "ccaron", "zcedilla", "Atildes", "Agrave.alt", "agrave_x", "1acute", "éacute"].map(String::from));
    for _ in 0..rounds * 40 {
        names.push(made_name(&mut d));
    }
    for name in &names {
        stopped += name_both(name)? as usize;
        compared += 1;
    }
    // Figures in hex as a number, as Rust reads them (up to seven, which is more than a
    // name ever has: past eight Rust says the number's too big, and this doesn't look).
    for _ in 0..rounds * 6 {
        let figures: String = (0..1 + d.below(7)).map(|_| *d.pick(&['0', '1', '4', '9', 'a', 'f', 'A', 'F', 'g', 'G', '+', '-', ' ', 'x'])).collect();
        let was = u32::from_str_radix(&figures, 16).ok().map(|v| v as i64);
        let now = match ask("hex_number", vec![Value::of_bytes(figures.clone().into_bytes()), Value::Whole(1), Value::Whole(figures.len() as i64)]) {
            Some(Value::Whole(v)) => Some(v),
            Some(Value::Nothing) => None,
            _ => return Err(format!("the figures {:?}: the program in Bravo gave no answer", figures)),
        };
        if was != now {
            return Err(format!("the figures {:?} in hex are {:?} where Rust reads {:?}", figures, now, was));
        }
        compared += 1;
    }
    // A name's bytes as words.
    for _ in 0..rounds * 4 {
        let mut bytes: Vec<u8> = Vec::new();
        for _ in 0..d.below(12) {
            match d.below(5) {
                0 => bytes.push(d.below(256) as u8),
                1 => bytes.extend_from_slice(d.pick(&["é", "ü", "€", "𝄞", "ÿ"]).as_bytes()),
                _ => bytes.push(b' ' + d.below(95) as u8),
            }
        }
        let was = String::from_utf8_lossy(&bytes).into_owned();
        let lettered: String = bytes.iter().map(|b| *b as char).collect();
        let now = ask("name_said", vec![text(&lettered)]).ok_or("no words for a name")?;
        if was != now.text() {
            return Err(format!("the name of bytes {:?} is said {:?} where the Rust had {:?}", bytes, now.text(), was));
        }
        compared += 1;
    }
    // Which of Theos's own fonts stands in.
    const FONT_PARTS: &[&str] = &["Times", "Bold", "Italic", "Oblique", "Sans", "Arial", "Helvetica", "Courier", "Book", "Roman", "Serif", "Georgia", "Garamond", "Cambria", "Minion", "Palatino", "Black", "Heavy", "Semibold", ",Bold", "-", "MT", "PS", "BOO\u{212A}", "TİMES", "é", "Symbol", "bold", "ITALIC", "sans", "New", ""];
    for _ in 0..rounds * 6 {
        let mut name = String::new();
        for _ in 0..d.below(5) {
            name.push_str(d.pick(FONT_PARTS));
        }
        let flags = *d.pick(&[0i64, 2, 4, 32, 34, 64, 66, 96, 98, -1, 1 << 40, 262144]) + d.below(2) as i64 * 64;
        let was = old_fonts::noto_for(&name, flags);
        let now = ask("stand_in", vec![text(&name), Value::Whole(flags)]).ok_or("no stand-in")?;
        let so = |k: usize| now.items().get(k).is_some_and(Value::truth);
        if crate::font::Face::new(so(0), so(1), so(2)) != was {
            return Err(format!("the font named {:?}, with flags {}: its stand-in is serifs {}, bold {}, slanted {} where the Rust had {:?}", name, flags, so(0), so(1), so(2), was));
        }
        compared += 1;
    }
    // A two-byte font's table of codes.
    for _ in 0..rounds * 6 {
        let data = made_ranges(&mut d);
        let was: Vec<i64> = old_fonts::parse_cmap(&data).iter().flat_map(|&(lo, hi, cid, long)| [lo as i64, hi as i64, cid as i64, long as i64]).collect();
        let now = ask("code_ranges", vec![Value::of_bytes(data.clone())]).ok_or("no table of codes")?;
        let now: Vec<i64> = now.items().iter().map(Value::whole).collect();
        if was != now {
            return Err(format!("the table of codes {:?} gives {:?} where the Rust had {:?}", String::from_utf8_lossy(&data), now, was));
        }
        compared += 1;
    }
    Ok((compared, stopped))
}

// ---- whole fonts ------------------------------------------------------------------------------

/// How many fonts of each kind were held together: those of one-byte codes by their program
/// (a stand-in, TrueType, compact, PostScript), those of drawings, and those of two-byte
/// codes by their program.
#[derive(Default, Clone, Copy)]
struct Kinds([usize; 9]);

impl Kinds {
    fn said(&self) -> String {
        let k = self.0;
        format!("of one-byte codes {} with a TrueType program, {} compact, {} PostScript and {} with a stand-in; {} of drawings; of two-byte codes {} TrueType, {} compact, {} with a stand-in", k[1], k[2], k[3], k[0], k[4], k[6], k[7], k[5] + k[8])
    }
}

/// A font loaded both ways, held together. `None`: the same (`stop`: the Rust stopped, and
/// then nothing is held together but that the Bravo didn't).
fn same_font(old_file: &old::PdfFile, new_file: &new::PdfFile, was: &old_obj::Dict, now: &new_obj::Dict, d: &mut Dice, kinds: &mut Kinds) -> (bool, Option<String>) {
    use new_fonts::Prog as N;
    use old_fonts::Prog as O;
    let loaded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| old_fonts::PdfFont::load(old_file, was)));
    crate::host_parts::stops_taken();
    let b = new_fonts::PdfFont::load(new_file, now);
    if let Some(stop) = crate::host_parts::stops_taken().first() {
        return (loaded.is_err(), Some(format!("the program in Bravo stopped: {}", stop)));
    }
    let Ok(a) = loaded else { return (true, None) };
    // (What kind of font it turned out to be, for the count of what was tried.)
    let program = match a.prog {
        O::Noto(_) => 0,
        O::Sfnt(_) => 1,
        O::Cff(_) => 2,
        O::Type1(_) => 3,
    };
    kinds.0[if a.type3.is_some() { 4 } else if a.two_byte { 5 + program } else { program }] += 1;
    let program = match (&a.prog, &b.prog) {
        (O::Sfnt(x), N::Sfnt(y)) | (O::Cff(x), N::Cff(y)) => x == y,
        (O::Type1(_), N::Type1(_)) => true,
        (O::Noto(x), N::Noto(y)) => x == y,
        _ => false,
    };
    let kind = |sfnt: bool, cff: bool, type1: bool| if sfnt { "a TrueType font" } else if cff { "a compact font" } else if type1 { "a PostScript font" } else { "a stand-in" };
    if !program {
        let (x, y) = (kind(matches!(a.prog, O::Sfnt(_)), matches!(a.prog, O::Cff(_)), matches!(a.prog, O::Type1(_))), kind(matches!(b.prog, N::Sfnt(_)), matches!(b.prog, N::Cff(_)), matches!(b.prog, N::Type1(_))));
        let faces = match (&a.prog, &b.prog) {
            (O::Noto(x), N::Noto(y)) => format!(" ({:?}, {:?})", y, x),
            _ => String::new(),
        };
        return (false, Some(format!("its program is {} where the Rust had {}{}", y, x, faces)));
    }
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();
    macro_rules! same {
        ($what:expr, $x:expr, $y:expr) => {
            if $x != $y {
                return (false, Some(crate::pdfcheck::short(format!("{}: {:?} where the Rust had {:?}", $what, $y, $x))));
            }
        };
    }
    same!("whether its codes are two bytes", a.two_byte, b.two_byte);
    same!("its table of codes", a.cmap, b.cmap);
    same!("which glyph each of its numbers is", a.cid_to_gid, b.cid_to_gid);
    same!("the letter each code is", a.code_char, b.code_char);
    if let Some(code) = (0..256).find(|c| a.code_gid[*c] != b.code_gid[*c]) {
        return (false, Some(format!("code {} (the letter {:?}) is glyph {} where the Rust had {}", code, b.code_char[code], b.code_gid[code], a.code_gid[code])));
    }
    same!("the first code with a width", a.first, b.first);
    same!("the widths", bits(&a.widths), bits(&b.widths));
    same!("the widths of its numbers", a.cid_widths.iter().map(|(k, v)| (*k, v.to_bits())).collect::<Vec<_>>(), b.cid_widths.iter().map(|(k, v)| (*k, v.to_bits())).collect::<Vec<_>>());
    same!("the width where none is said", a.default_w.to_bits(), b.default_w.to_bits());
    same!("how many units its letters are tall", a.upem.to_bits(), b.upem.to_bits());
    same!("its compact font's scale", a.cff_scale.to_bits(), b.cff_scale.to_bits());
    match (&a.type3, &b.type3) {
        (None, None) => {}
        (Some(x), Some(y)) => {
            same!("its drawings' matrix", bits(&x.matrix), bits(&y.matrix));
            same!("which codes have drawings", x.procs.keys().collect::<Vec<_>>(), y.procs.keys().collect::<Vec<_>>());
            if let Some(code) = x.procs.iter().zip(&y.procs).find(|((_, p), (_, q))| !crate::pdfcheck::same_thing(p, q)).map(|((k, _), _)| *k) {
                return (false, Some(format!("the drawing of code {} isn't the thing the Rust had", code)));
            }
            let resources = match (&x.resources, &y.resources) {
                (None, None) => true,
                (Some(p), Some(q)) => crate::pdfcheck::same_dict(p, q),
                _ => false,
            };
            if !resources {
                return (false, Some(String::from("what its drawings use isn't what the Rust had")));
            }
        }
        _ => return (false, Some(format!("it is {} where the Rust had {}", if b.type3.is_some() { "a font of drawings" } else { "not a font of drawings" }, if a.type3.is_some() { "one" } else { "none" }))),
    }
    // What the page's drawing asks of it: a row of bytes' codes, and of each code whether
    // it's a space, the font's number for it, its width and its outline. (Not the width or
    // the outline a stand-in would be asked for: the tool has none of Theos's own fonts.
    // Where the Rust stops, a sum past what its numbers hold, nothing is held together.)
    let stand_in = !a.two_byte && matches!(a.prog, O::Noto(_));
    let drawn = !matches!(a.prog, O::Noto(_));
    for round in 0..4 {
        let row: Vec<u8> = match round {
            0 => (0..=255).collect(),
            1 => b"A\x00\x41\x81\x40\xff\xff".to_vec(),
            _ => (0..d.below(12)).map(|_| d.below(256) as u8).collect(),
        };
        let (codes_were, codes_now) = (a.codes(&row), b.codes(&row));
        same!(format!("the codes of the bytes {:?}", row), codes_were, codes_now);
        for (k, code) in codes_now.into_iter().enumerate() {
            same!(format!("whether code {} is a space", code), a.is_space(code), b.is_space(code));
            let Some(number) = tried(|| a.cid(code)) else { continue };
            same!(format!("the font's number for code {}", code), Some(number), tried(|| b.cid(code)));
            // (A stand-in is measured only where the file says the width itself.)
            let said = if a.type3.is_some() { code >= a.first && ((code - a.first) as usize) < a.widths.len() } else { !a.widths.is_empty() };
            if !stand_in || said {
                if let Some(wide) = tried(|| a.width(code).to_bits()) {
                    same!(format!("the width of code {}", code), Some(wide), tried(|| b.width(code).to_bits()));
                }
            }
            if drawn && (round > 0 || k % 16 == 0) {
                let (mut x, mut y) = (Drawn::default(), Drawn::default());
                let fine = tried(|| a.outline(code, &mut x)).is_some();
                let fine_now = tried(|| b.outline(code, &mut y)).is_some();
                if fine && !fine_now {
                    return (false, Some(format!("the outline of code {} stopped the new, and not the Rust", code)));
                }
                if fine && x != y {
                    return (false, Some(format!("the outline of code {} has {} strokes where the Rust's had {}", code, y.0.len(), x.0.len())));
                }
            }
        }
    }
    (false, None)
}

/// What something gives, or nothing if it stopped.
fn tried<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

/// Is a dictionary a font's, as far as can be told?
fn is_font(d: &old_obj::Dict) -> bool {
    d.is("Type", "Font") || (d.get("BaseFont").is_some() && d.name("Subtype").is_some()) || ["Type1", "TrueType", "Type0", "Type3", "MMType1", "CIDFontType0", "CIDFontType2"].iter().any(|s| d.is("Subtype", s))
}

/// The fonts of one file, both ways: how many were held together, how often the Rust stopped.
fn fonts_of(name: &str, most: u32, data: &[u8], d: &mut Dice, kinds: &mut Kinds) -> Result<(usize, usize), String> {
    let (Ok(old_file), Ok(new_file)) = (old::PdfFile::open(data.to_vec()), new::PdfFile::open(data.to_vec())) else { return Ok((0, 0)) };
    let (mut fonts, mut stopped) = (0, 0);
    for number in 1..=most.min(60000) {
        let (old_obj::Obj::Dict(was), new_obj::Obj::Dict(now)) = (old_file.get(number), new_file.get(number)) else { continue };
        if !is_font(&was) {
            continue;
        }
        let (stop, wrong) = same_font(&old_file, &new_file, &was, &now, d, kinds);
        if let Some(why) = wrong {
            return Err(format!("{}, thing {}: {}", name, number, why));
        }
        fonts += 1;
        stopped += stop as usize;
        if fonts >= 400 {
            break;
        }
    }
    Ok((fonts, stopped))
}

// ---- fonts made up ----------------------------------------------------------------------------

/// A file of these things (each a thing's own bytes), numbered from 1.
fn made_file(things: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::from(&b"%PDF-1.4\n"[..]);
    let mut at = Vec::new();
    for (k, t) in things.iter().enumerate() {
        at.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", k + 1).as_bytes());
        out.extend_from_slice(t);
        out.extend_from_slice(b"\nendobj\n");
    }
    let table = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", things.len() + 1).as_bytes());
    for a in at {
        out.extend_from_slice(format!("{:010} 00000 n \n", a).as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", things.len() + 1, table).as_bytes());
    out
}

fn stream_of(about: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!("<< {} /Length {} >>\nstream\n", about, body.len()).into_bytes();
    out.extend_from_slice(body);
    out.extend_from_slice(b"\nendstream");
    out
}

/// A name as a PDF writes one: what isn't a plain letter as # and two figures.
fn name_written(name: &[u8]) -> String {
    let mut out = String::from("/");
    for &b in name {
        if b.is_ascii_alphanumeric() || b"._-+,".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("#{:02X}", b));
        }
    }
    out
}

fn number_written(d: &mut Dice) -> String {
    match d.below(14) {
        0 => String::from("0"),
        1 => String::from("-1"),
        2 => String::from("4294967295"),
        3 => String::from("4294967296"),
        4 => String::from(*d.pick(&["70000", "16777217", "33554435", "16777219"])),
        5 => format!("{}.{}", d.below(1200), d.below(100)),
        6 => String::from(".5"),
        7 => String::from("-250.75"),
        8 => String::from("0.001"),
        9 => String::from("65535"),
        _ => format!("{}", d.below(1100)),
    }
}

/// A thing written where it's used, or as a thing of the file's own and referred to.
fn maybe_apart(d: &mut Dice, things: &mut Vec<Vec<u8>>, written: String) -> String {
    if d.below(4) == 0 {
        things.push(written.into_bytes());
        format!("{} 0 R", things.len())
    } else {
        written
    }
}

/// This computer's own font programs, for the fonts made up to carry: TrueType fonts,
/// compact fonts (the table of an OpenType font's that is one), OpenType fonts whole, and
/// PostScript fonts.
struct Programs {
    sfnt: Vec<Vec<u8>>,
    cff: Vec<Vec<u8>>,
    open: Vec<Vec<u8>>,
    type1: Vec<Vec<u8>>,
}

fn files_under(folder: &str, ends: &[&str], most: usize, biggest: u64) -> Vec<Vec<u8>> {
    let mut folders = vec![PathBuf::from(folder)];
    let mut found: Vec<PathBuf> = Vec::new();
    while let Some(f) = folders.pop() {
        let mut inside: Vec<PathBuf> = std::fs::read_dir(&f).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect()).unwrap_or_default();
        inside.sort();
        for p in inside {
            if p.is_dir() {
                folders.push(p);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| ends.contains(&x)) && std::fs::metadata(&p).is_ok_and(|m| m.len() <= biggest) {
                found.push(p);
            }
        }
    }
    found.sort();
    // (Spread over what there is, not the first few of one family.)
    let step = (found.len() / most.max(1)).max(1);
    found.iter().step_by(step).take(most).filter_map(|p| std::fs::read(p).ok()).collect()
}

fn programs() -> Programs {
    if std::env::var("FONTS_OWN").is_ok_and(|v| v == "0") {
        return Programs { sfnt: Vec::new(), cff: Vec::new(), open: Vec::new(), type1: Vec::new() };
    }
    let sfnt = files_under("/usr/share/fonts/truetype", &["ttf"], 6, 400_000);
    let open = files_under("/usr/share/fonts/opentype", &["otf"], 4, 300_000);
    // (The compact font inside an OpenType one: its table "CFF ".)
    let cff = open
        .iter()
        .filter_map(|f| {
            let tables = u16::from_be_bytes([*f.get(4)?, *f.get(5)?]) as usize;
            (0..tables).find_map(|k| {
                let r = f.get(12 + k * 16..28 + k * 16)?;
                let (at, long) = (u32::from_be_bytes([r[8], r[9], r[10], r[11]]) as usize, u32::from_be_bytes([r[12], r[13], r[14], r[15]]) as usize);
                (&r[..4] == b"CFF ").then(|| f.get(at..at + long).map(Vec::from)).flatten()
            })
        })
        .collect();
    let mut type1 = files_under("/usr/share/fonts/type1", &["t1", "pfb"], 3, 300_000);
    type1.extend(files_under("/usr/lib/python3/dist-packages/reportlab/fonts", &["pfb"], 2, 300_000));
    Programs { sfnt, cff, open, type1 }
}

/// A font's program for a made-up font: one of this computer's, sometimes cut short or
/// damaged, or rubbish, as a stream; the thing's number.
fn program_apart(d: &mut Dice, of: &[Vec<u8>], about: &str, things: &mut Vec<Vec<u8>>) -> usize {
    let mut body: Vec<u8> = if of.is_empty() || d.below(8) == 0 { (0..d.below(300)).map(|_| d.below(256) as u8).collect() } else { d.pick(of).clone() };
    match d.below(12) {
        0 if !body.is_empty() => body.truncate(d.below(body.len() as u64) as usize),
        1 if !body.is_empty() => {
            for _ in 0..1 + d.below(6) {
                let at = d.below(body.len() as u64) as usize;
                body[at] = d.below(256) as u8;
            }
        }
        _ => {}
    }
    things.push(stream_of(about, &body));
    things.len()
}

/// An Encoding for a font of one-byte codes: a table's name, a dictionary with a list of
/// names, or something else.
fn encoding_written(d: &mut Dice, things: &mut Vec<Vec<u8>>) -> Option<String> {
    let table = |d: &mut Dice| *d.pick(&["/WinAnsiEncoding", "/MacRomanEncoding", "/StandardEncoding", "/MacExpertEncoding", "/Identity-H", "/winansiencoding", "/Win#41nsiEncoding"]);
    Some(match d.below(10) {
        0 => return None,
        1 | 2 => String::from(table(d)),
        3 => String::from("null"),
        4 => String::from("42"),
        _ => {
            let mut about = String::from("<< /Type /Encoding ");
            match d.below(5) {
                0 => {}
                1 => {
                    // (A table's name referred to, which the Rust didn't follow.)
                    things.push(table(d).as_bytes().to_vec());
                    about.push_str(&format!("/BaseEncoding {} 0 R ", things.len()));
                }
                _ => about.push_str(&format!("/BaseEncoding {} ", table(d))),
            }
            if d.below(6) != 0 {
                let mut list = String::from("[");
                for _ in 0..d.below(30) {
                    match d.below(10) {
                        0 | 1 => list.push_str(&format!("{} ", [0i64, 32, 65, 128, 200, 250, 255, 256, 300, -5, 4294967296][d.below(11) as usize] + d.below(8) as i64)),
                        2 => list.push_str("12.5 "),
                        3 => {
                            let apart = name_written(made_name(d).as_bytes());
                            list.push_str(&maybe_apart(d, things, apart));
                            list.push(' ');
                        }
                        4 => list.push_str(&format!("{} ", name_written(ACCENTED[d.below(ACCENTED.len() as u64) as usize].1.as_bytes()))),
                        5 => {
                            // (A name of bytes that aren't letters.)
                            let odd: Vec<u8> = (0..1 + d.below(5)).map(|_| d.below(256) as u8).collect();
                            list.push_str(&format!("{} ", name_written(&odd)));
                        }
                        6 => list.push_str("[ /a ] "),
                        _ => list.push_str(&format!("{} ", name_written(made_name(d).as_bytes()))),
                    }
                }
                list.push(']');
                about.push_str(&format!("/Differences {} ", maybe_apart(d, things, list)));
            }
            about.push_str(">>");
            maybe_apart(d, things, about)
        }
    })
}

/// A font's descriptor: flags, the width of what's missing, and a program.
fn descriptor_written(d: &mut Dice, own: &Programs, things: &mut Vec<Vec<u8>>, which: u64) -> Option<String> {
    if d.below(9) == 0 {
        return None;
    }
    let mut about = String::from("<< /Type /FontDescriptor ");
    if d.below(5) != 0 {
        let flags = *d.pick(&["0", "2", "4", "6", "32", "34", "36", "64", "68", "96", "98", "262144", "-1", "4.5", "/Odd"]);
        about.push_str(&format!("/Flags {} ", maybe_apart(d, things, String::from(flags))));
    }
    if d.below(3) == 0 {
        about.push_str(&format!("/MissingWidth {} ", number_written(d)));
    }
    // (One program, now and then two, now and then one of the wrong kind for its place.)
    for _ in 0..1 + (d.below(7) == 0) as usize {
        let kind = if d.below(8) == 0 { d.below(5) } else { which };
        let other = d.below(12) == 0;
        match kind {
            0 => {}
            1 => about.push_str(&format!("/FontFile2 {} 0 R ", program_apart(d, if other { &own.type1 } else { &own.sfnt }, "", things))),
            2 => {
                let said = *d.pick(&["/Subtype /Type1C", "/Subtype /CIDFontType0C", "", "/Subtype /OpenType"]);
                about.push_str(&format!("/FontFile3 {} 0 R ", program_apart(d, if other { &own.sfnt } else { &own.cff }, said, things)));
            }
            3 => {
                let said = *d.pick(&["/Subtype /OpenType", "/Subtype /OpenType", "/Subtype /Type1C", ""]);
                about.push_str(&format!("/FontFile3 {} 0 R ", program_apart(d, if other { &own.cff } else { &own.open }, said, things)));
            }
            _ => about.push_str(&format!("/FontFile {} 0 R ", program_apart(d, if other { &own.sfnt } else { &own.type1 }, "", things))),
        }
    }
    about.push_str(">>");
    Some(maybe_apart(d, things, about))
}

/// A font made up, the things it's made of added to the file's; its own number.
fn made_font(d: &mut Dice, own: &Programs, things: &mut Vec<Vec<u8>>) -> usize {
    const NAMES: &[&str] = &["Helvetica", "Times-Roman", "Times-BoldItalic", "Courier-Oblique", "Symbol", "ZapfDingbats", "ArialMT,Bold", "ABCDEF+NotoSans-Black", "Georgia-Semibold", "MinionPro-It", "Book", "Sym#62ol", "N#C3#A9o-Sans", "#FF#FEodd", ""];
    let base = |d: &mut Dice| if d.below(8) == 0 { String::new() } else { format!("/BaseFont /{} ", d.pick(NAMES)) };
    let kind = d.below(10);
    let mut about = String::from("<< /Type /Font ");
    if kind <= 5 {
        // One-byte codes: a TrueType, a PostScript or a compact font, or none carried.
        let (subtype, which) = match kind {
            0 | 1 => ("/TrueType", 1),
            2 | 3 => ("/Type1", 4),
            4 => ("/Type1", 2),
            _ => (*d.pick(&["/Type1", "/TrueType", "/MMType1", "/Odd", ""]), *d.pick(&[0u64, 0, 3])),
        };
        if !subtype.is_empty() {
            about.push_str(&format!("/Subtype {} ", subtype));
        }
        about.push_str(&base(d));
        if d.below(6) != 0 {
            let first = *d.pick(&["0", "32", "65", "255", "256", "-3", "40.7", "/No"]);
            about.push_str(&format!("/FirstChar {} ", maybe_apart(d, things, String::from(first))));
        }
        if d.below(5) != 0 {
            let mut widths = String::from("[");
            for _ in 0..d.below(40) {
                let w = if d.below(12) == 0 { String::from("/x") } else { number_written(d) };
                widths.push_str(&maybe_apart(d, things, w));
                widths.push(' ');
            }
            widths.push(']');
            about.push_str(&format!("/Widths {} ", if d.below(15) == 0 { String::from("7") } else { maybe_apart(d, things, widths) }));
        }
        if let Some(descriptor) = descriptor_written(d, own, things, which) {
            about.push_str(&format!("/FontDescriptor {} ", descriptor));
        }
        if let Some(encoding) = encoding_written(d, things) {
            about.push_str(&format!("/Encoding {} ", encoding));
        }
    } else if kind <= 7 {
        // Two-byte codes.
        about.push_str("/Subtype /Type0 ");
        about.push_str(&base(d));
        let mut under = String::from("<< /Type /Font /Subtype /CIDFontType2 ");
        if d.below(4) != 0 {
            under.push_str(&format!("/DW {} ", number_written(d)));
        }
        if d.below(5) != 0 {
            let mut w = String::from("[");
            for _ in 0..d.below(12) {
                match d.below(8) {
                    0..=2 => {
                        let mut list = String::from("[");
                        for _ in 0..d.below(6) {
                            let x = if d.below(10) == 0 { String::from("/x") } else { number_written(d) };
                            list.push_str(&maybe_apart(d, things, x));
                            list.push(' ');
                        }
                        list.push(']');
                        w.push_str(&format!("{} {} ", number_written(d), maybe_apart(d, things, list)));
                    }
                    3..=5 => w.push_str(&format!("{} {} {} ", d.below(70000), [0u64, 5, 300, 70000, 4294967295, 4294967296][d.below(6) as usize] + d.below(40), number_written(d))),
                    6 => w.push_str(&format!("{} ", number_written(d))),
                    _ => w.push_str("/odd "),
                }
            }
            w.push(']');
            under.push_str(&format!("/W {} ", maybe_apart(d, things, w)));
        }
        match d.below(4) {
            0 => under.push_str("/CIDToGIDMap /Identity "),
            1 => {
                let map: Vec<u8> = (0..d.below(41)).map(|_| d.below(256) as u8).collect();
                things.push(stream_of("", &map));
                under.push_str(&format!("/CIDToGIDMap {} 0 R ", things.len()));
            }
            _ => {}
        }
        let which = *d.pick(&[1u64, 1, 2, 3, 0]);
        if let Some(descriptor) = descriptor_written(d, own, things, which) {
            under.push_str(&format!("/FontDescriptor {} ", descriptor));
        }
        under.push_str(">>");
        match d.below(8) {
            0 => {}
            1 => about.push_str("/DescendantFonts [] "),
            2 => about.push_str("/DescendantFonts 5 "),
            _ => {
                things.push(under.into_bytes());
                about.push_str(&format!("/DescendantFonts [{} 0 R] ", things.len()));
            }
        }
        match d.below(4) {
            0 => about.push_str("/Encoding /Identity-H "),
            1 | 2 => {
                things.push(stream_of("/Type /CMap", &made_ranges(d)));
                about.push_str(&format!("/Encoding {} 0 R ", things.len()));
            }
            _ => {}
        }
    } else {
        // Letters drawn by instructions like a page's.
        about.push_str("/Subtype /Type3 ");
        if d.below(5) != 0 {
            let matrix = match d.below(6) {
                0 => String::from("[1 0 0 1 0 0]"),
                1 => String::from(*d.pick(&["[0.001 0 0 0.001]", "[0.5 0 0 0.5 0]", "[2 0 0 2 0 0 0]", "[]"])),
                2 => {
                    things.push(b"0.002".to_vec());
                    format!("[{} 0 R 0 0 0.002 0 0]", things.len())
                }
                3 => String::from("7"),
                _ => format!("[{} 0 0 {} 0 0]", number_written(d), number_written(d)),
            };
            about.push_str(&format!("/FontMatrix {} ", maybe_apart(d, things, matrix)));
        }
        let mut drawings = String::from("<< ");
        let mut named: Vec<String> = Vec::new();
        for _ in 0..d.below(10) {
            let name = match d.below(6) {
                0 => String::from(ACCENTED[d.below(ACCENTED.len() as u64) as usize].1),
                1 => String::from(*d.pick(&["A", "B", "space", "quoteright", "fi", "a", "germandbls", "bullet"])),
                _ => made_name(d),
            };
            let written = if d.below(8) == 0 { name_written(&(0..1 + d.below(4)).map(|_| d.below(256) as u8).collect::<Vec<u8>>()) } else { name_written(name.as_bytes()) };
            things.push(stream_of("", b"0 0 d0"));
            drawings.push_str(&format!("{} {} ", written, if d.below(8) == 0 { String::from("null") } else { format!("{} 0 R", things.len()) }));
            named.push(written);
        }
        drawings.push_str(">>");
        if d.below(8) != 0 {
            about.push_str(&format!("/CharProcs {} ", maybe_apart(d, things, drawings)));
        }
        if d.below(3) != 0 {
            about.push_str(&format!("/Resources {} ", maybe_apart(d, things, String::from("<< /ProcSet [/PDF] /Font << >> >>"))));
        }
        if d.below(6) != 0 {
            about.push_str(&format!("/FirstChar {} ", d.below(70)));
            let mut widths = String::from("[");
            for _ in 0..d.below(30) {
                widths.push_str(&number_written(d));
                widths.push(' ');
            }
            widths.push(']');
            about.push_str(&format!("/Widths {} ", widths));
        }
        // (Its drawings named from some code on, among other names.)
        if d.below(5) != 0 {
            let mut list = format!("[{} ", d.below(200));
            for n in &named {
                if d.below(3) != 0 {
                    list.push_str(n);
                    list.push(' ');
                }
                if d.below(6) == 0 {
                    list.push_str(&format!("{} ", d.below(256)));
                }
            }
            list.push(']');
            about.push_str(&format!("/Encoding << /Type /Encoding /Differences {} >> ", list));
        } else if let Some(encoding) = encoding_written(d, things) {
            about.push_str(&format!("/Encoding {} ", encoding));
        }
    }
    about.push_str(">>");
    things.push(about.into_bytes());
    things.len()
}

/// Fonts made up, a few to a file: how many files, fonts held together, and how often the
/// Rust stopped.
fn made_up(rounds: usize, own: &Programs) -> Result<(usize, usize, usize, Kinds), String> {
    let mut d = Dice(0xF047_5EED_2812_2026);
    let (mut fonts, mut stopped) = (0, 0);
    let mut kinds = Kinds::default();
    for round in 0..rounds {
        // (A file is one only with a page in it.)
        let mut things: Vec<Vec<u8>> = vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(), b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(), b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>".to_vec()];
        let numbers: Vec<usize> = (0..1 + d.below(4)).map(|_| made_font(&mut d, own, &mut things)).collect();
        let data = made_file(&things);
        let (Ok(old_file), Ok(new_file)) = (old::PdfFile::open(data.clone()), new::PdfFile::open(data.clone())) else { return Err(format!("made-up file {}: it couldn't be opened", round + 1)) };
        for number in numbers {
            let (old_obj::Obj::Dict(was), new_obj::Obj::Dict(now)) = (old_file.get(number as u32), new_file.get(number as u32)) else { return Err(format!("made-up file {}: thing {} isn't a font's dictionary", round + 1, number)) };
            let (stop, wrong) = same_font(&old_file, &new_file, &was, &now, &mut d, &mut kinds);
            if let Some(why) = wrong {
                if let Ok(folder) = std::env::var("FONTS_KEEP") {
                    let _ = std::fs::write(format!("{}/font-{}.pdf", folder, round + 1), &data);
                }
                return Err(format!("made-up file {}, thing {} ({}): {}", round + 1, number, crate::pdfcheck::short(String::from_utf8_lossy(&things[number - 1]).into_owned()), why));
            }
            fonts += 1;
            stopped += stop as usize;
        }
    }
    Ok((rounds, fonts, stopped, kinds))
}

// ---- the mend ---------------------------------------------------------------------------------

/// The names the mend gave letters with accents, looked at apart from the Rust and the
/// Bravo: each is the name Adobe's list has (`ACCENTED`), the name means the letter again,
/// and this computer's PostScript fonts have a glyph of that name. And nothing else changed:
/// every other letter up to U+3100 goes by what it went by.
fn mended() -> Result<(usize, usize), String> {
    for (c, name) in ACCENTED {
        let now = ask("name_of_letter", vec![Value::Whole(*c as i64)]).ok_or("no name")?;
        if now.text() != *name {
            return Err(format!("{} goes by {:?}, and Adobe's list has {:?}", c, now.text(), name));
        }
        if ask("letter_of_name", vec![text(name)]).map(|v| v.whole()) != Some(*c as i64) {
            return Err(format!("the name {:?} doesn't mean {} again", name, c));
        }
        if old_fonts::char_to_name_was(*c).is_some() {
            return Err(format!("{} had a name before the mend, {:?}", c, old_fonts::char_to_name_was(*c)));
        }
    }
    for c in (0..0x3100u32).filter_map(char::from_u32) {
        let (was, now) = (old_fonts::char_to_name_was(c), old_fonts::char_to_name(c));
        if was != now && !ACCENTED.iter().any(|(a, _)| *a == c) {
            return Err(format!("U+{:04X} went by {:?} and goes by {:?}, and it isn't a letter the mend was for", c as u32, was, now));
        }
    }
    let mut folders = vec![PathBuf::from("/usr/share/fonts/type1")];
    let (mut fonts, mut found) = (0, 0);
    while let Some(folder) = folders.pop() {
        for p in std::fs::read_dir(&folder).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default() {
            if p.is_dir() {
                folders.push(p);
            } else if p.extension().is_some_and(|x| x == "t1") {
                let Some(font) = std::fs::read(&p).ok().and_then(|b| crate::reference::pdf::type1::Type1::parse(&b)) else { continue };
                // (Fonts of signs have no letters.)
                if font.glyph_index("A").is_none() {
                    continue;
                }
                fonts += 1;
                for (c, name) in ACCENTED {
                    if font.glyph_index(name).is_none() {
                        return Err(format!("{}: it has no glyph called {:?} ({})", p.display(), name, c));
                    }
                    found += 1;
                }
            }
        }
    }
    Ok((fonts, found))
}

/// `bravotest pdf fonts [ROUNDS]`, and a part of the whole run.
pub fn exact(score: &mut Score, rounds: usize) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    crate::six::part(score, &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/pdf"), "fonts");
    let quiet = std::panic::take_hook();
    // (What stops is noted, by where and why, to be said after: `FONTS_STOPS=1`.)
    std::panic::set_hook(Box::new(|info| {
        let at = info.location().map_or(String::new(), |l| format!("{}:{}", l.file().rsplit('/').next().unwrap_or(""), l.line()));
        let said = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let said: String = said.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect();
        if let Ok(mut stops) = STOPS.lock() {
            *stops.entry(format!("{} ({})", said, at)).or_insert(0) += 1;
        }
    }));
    let caught = |what: &str| format!("something stopped the check itself ({})", what);
    let done = std::panic::catch_unwind(|| pieces(rounds)).unwrap_or_else(|_| Err(caught("its functions")));
    let (compared, stopped) = done.clone().unwrap_or((0, 0));
    score.check(
        &format!("pdf fonts: each function gives what the Rust gave (the usual tables' letters, the names of letters and the letters of names, figures in hex, a name's bytes as words, the stand-in, a table of codes: {} answers; the Rust stopped on {} names, where the Bravo says there's no such letter)", compared, stopped),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
    let done = std::panic::catch_unwind(mended).unwrap_or_else(|_| Err(caught("the mend")));
    let (fonts, found) = done.clone().unwrap_or((0, 0));
    score.check(
        &format!("pdf fonts: the {} letters with accents go by the names Adobe's list gives them, which mean them again, and nothing else is named otherwise ({} of this computer's PostScript fonts have a glyph of every such name: {} glyphs)", ACCENTED.len(), fonts, found),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
    let files = crate::pdfcheck::own_files();
    let done = std::panic::catch_unwind(|| {
        let mut d = Dice(0x0F0E_0D0C_0B0A_0908);
        let (mut fonts, mut stopped, mut with) = (0, 0, 0);
        let mut kinds = Kinds::default();
        for (name, most, data) in &files {
            let (f, s) = fonts_of(name, *most, data, &mut d, &mut kinds)?;
            fonts += f;
            stopped += s;
            with += (f > 0) as usize;
        }
        Ok((fonts, stopped, with, kinds))
    })
    .unwrap_or_else(|_| Err(caught("this computer's files")));
    let (fonts, stopped, with, kinds) = done.clone().unwrap_or((0, 0, 0, Kinds::default()));
    score.check(
        &format!("pdf fonts: the fonts of this computer's PDFs are what the Rust made of them, and give the page's drawing the same codes, widths and outlines ({} fonts of {} files: {}; the Rust stopped on {})", fonts, with, kinds.said(), stopped),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
    let own = programs();
    let done = std::panic::catch_unwind(|| made_up(rounds, &own)).unwrap_or_else(|_| Err(caught("made-up fonts")));
    let (made, fonts, stopped, kinds) = done.clone().unwrap_or((0, 0, 0, Kinds::default()));
    score.check(
        &format!(
            "pdf fonts: fonts made up are what the Rust made of them ({} fonts in {} files, carrying {} TrueType, {} compact, {} OpenType and {} PostScript fonts of this computer's, whole, cut short and damaged: {}; the Rust stopped on {}, the program in Bravo on none)",
            fonts,
            made,
            own.sfnt.len(),
            own.cff.len(),
            own.open.len(),
            own.type1.len(),
            kinds.said(),
            stopped
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
    std::panic::set_hook(quiet);
    if std::env::var_os("FONTS_STOPS").is_some() {
        if let Ok(stops) = STOPS.lock() {
            for (why, times) in stops.iter() {
                println!("      (stopped {} times: {})", times, why);
            }
        }
    }
}

/// `bravotest pdf fonts speed`: how long a font's dictionary takes to read each way, over
/// the fonts of this computer's PDFs (their programs unpacked and looked through with
/// them, as a page's first drawing has it), and how many times each takes memory.
pub fn speed() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let files = crate::pdfcheck::own_files();
    let rounds = std::env::var("SPEED_ROUNDS").ok().and_then(|n| n.parse::<usize>().ok()).unwrap_or(3).max(1);
    // (By kind: fonts of one-byte codes, of two-byte codes, and of drawings: how many, then
    // each side's seconds and takings of memory.)
    let mut sums = [(0usize, 0.0f64, 0.0f64, 0usize, 0usize); 3];
    let mut first = true;
    for (_, most, data) in &files {
        let (Ok(old_file), Ok(new_file)) = (old::PdfFile::open(data.clone()), new::PdfFile::open(data.clone())) else { continue };
        for number in 1..=(*most).min(60000) {
            let (old_obj::Obj::Dict(was), new_obj::Obj::Dict(now)) = (old_file.get(number), new_file.get(number)) else { continue };
            if !is_font(&was) {
                continue;
            }
            // (The first thing asked of the program has it read and given its machine
            // code, which is no part of reading a font.)
            if first {
                let _ = new_fonts::PdfFont::load(&new_file, &now);
                first = false;
            }
            // (The best of a few goes each: a file's things are kept once they're read, so
            // the first go at a font would have its program's unpacking in it.)
            let (mut old_best, mut new_best, mut old_took, mut new_took) = (f64::MAX, f64::MAX, 0, 0);
            let mut kind = 0;
            for _ in 0..rounds {
                let t = std::time::Instant::now();
                let (a, took) = crate::taken(|| old_fonts::PdfFont::load(&old_file, &was));
                old_best = old_best.min(t.elapsed().as_secs_f64());
                old_took = took;
                kind = if a.type3.is_some() { 2 } else if a.two_byte { 1 } else { 0 };
                let t = std::time::Instant::now();
                let (_, took) = crate::taken(|| new_fonts::PdfFont::load(&new_file, &now));
                new_best = new_best.min(t.elapsed().as_secs_f64());
                new_took = took;
            }
            let s = &mut sums[kind];
            *s = (s.0 + 1, s.1 + old_best, s.2 + new_best, s.3 + old_took, s.4 + new_took);
        }
    }
    for (what, s) in ["of one-byte codes", "of two-byte codes", "of drawings"].iter().zip(sums) {
        let n = s.0.max(1) as f64;
        println!(
            "a font {} read ({} of this computer's PDFs'): the Rust {:.0} millionths of a second (memory taken {} times), with the program in Bravo {:.0} ({} times)",
            what,
            s.0,
            s.1 / n * 1e6,
            s.3 / s.0.max(1),
            s.2 / n * 1e6,
            s.4 / s.0.max(1)
        );
    }
}

/// Where and why anything stopped during the check, and how many times.
static STOPS: std::sync::Mutex<std::collections::BTreeMap<String, usize>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
