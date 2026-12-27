//! The names Adobe's tables give letters, as `src/pdf/fonts.rs` has them (copied on 27
//! December 2026: that file is still the kernel's own, in Rust): what the Type 1 fonts of
//! either side are handed, for the letters the standard table's codes are.
#![allow(dead_code)]

use alloc::string::String;

// ---- encodings --------------------------------------------------------------------------------

const CP1252_HI: [u16; 32] = [
    0x20AC, 0x2022, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x2022, 0x017D, 0x2022, 0x2022, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x2022, 0x017E, 0x0178,
];

const MAC_HI: [u16; 128] = [
    0xC4, 0xC5, 0xC7, 0xC9, 0xD1, 0xD6, 0xDC, 0xE1, 0xE0, 0xE2, 0xE4, 0xE3, 0xE5, 0xE7, 0xE9, 0xE8, 0xEA, 0xEB, 0xED, 0xEC, 0xEE, 0xEF, 0xF1, 0xF3, 0xF2, 0xF4, 0xF6, 0xF5, 0xFA, 0xF9, 0xFB, 0xFC, 0x2020, 0xB0, 0xA2, 0xA3, 0xA7, 0x2022, 0xB6, 0xDF, 0xAE, 0xA9, 0x2122, 0xB4, 0xA8, 0x2260, 0xC6, 0xD8, 0x221E, 0xB1, 0x2264, 0x2265, 0xA5, 0xB5, 0x2202, 0x2211, 0x220F, 0x3C0, 0x222B, 0xAA, 0xBA, 0x3A9, 0xE6, 0xF8, 0xBF, 0xA1, 0xAC, 0x221A, 0x192, 0x2248, 0x2206, 0xAB, 0xBB, 0x2026, 0xA0, 0xC0, 0xC3, 0xD5, 0x152, 0x153, 0x2013, 0x2014, 0x201C, 0x201D,
    0x2018, 0x2019, 0xF7, 0x25CA, 0xFF, 0x178, 0x2044, 0x20AC, 0x2039, 0x203A, 0xFB01, 0xFB02, 0x2021, 0xB7, 0x201A, 0x201E, 0x2030, 0xC2, 0xCA, 0xC1, 0xCB, 0xC8, 0xCD, 0xCE, 0xCF, 0xCC, 0xD3, 0xD4, 0xF8FF, 0xD2, 0xDA, 0xDB, 0xD9, 0x131, 0x2C6, 0x2DC, 0xAF, 0x2D8, 0x2D9, 0x2DA, 0xB8, 0x2DD, 0x2DB, 0x2C7,
];

/// Adobe StandardEncoding's upper half (0 = unused).
const STD_HI: [(u8, u16); 51] = [
    (0xA1, 0xA1), (0xA2, 0xA2), (0xA3, 0xA3), (0xA4, 0x2044), (0xA5, 0xA5), (0xA6, 0x192), (0xA7, 0xA7), (0xA8, 0xA4), (0xA9, 0x27), (0xAA, 0x201C), (0xAB, 0xAB), (0xAC, 0x2039), (0xAD, 0x203A), (0xAE, 0xFB01), (0xAF, 0xFB02), (0xB1, 0x2013), (0xB2, 0x2020), (0xB3, 0x2021), (0xB4, 0xB7), (0xB6, 0xB6), (0xB7, 0x2022), (0xB8, 0x201A), (0xB9, 0x201E), (0xBA, 0x201D), (0xBB, 0xBB), (0xBC, 0x2026), (0xBD, 0x2030), (0xBF, 0xBF), (0xC1, 0x60), (0xC2, 0xB4), (0xC3, 0x2C6), (0xC4, 0x2DC), (0xC5, 0xAF), (0xC6, 0x2D8), (0xC7, 0x2D9), (0xC8, 0xA8), (0xCA, 0x2DA), (0xCB, 0xB8), (0xCD, 0x2DD), (0xCE, 0x2DB), (0xCF, 0x2C7), (0xD0, 0x2014), (0xE1, 0xC6), (0xE3, 0xAA), (0xE8, 0x141), (0xE9, 0xD8), (0xEA, 0x152), (0xEB, 0xBA), (0xF1, 0xE6), (0xF5, 0x131), (0xF8, 0x142),
];
const STD_HI2: [(u8, u16); 3] = [(0xF9, 0xF8), (0xFA, 0x153), (0xFB, 0xDF)];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Base {
    Standard,
    WinAnsi,
    MacRoman,
    Symbol,
}

fn base_char(b: Base, code: u8) -> Option<char> {
    let u = match b {
        Base::WinAnsi => match code {
            0x80..=0x9F => CP1252_HI[(code - 0x80) as usize] as u32,
            0x20..=0x7E | 0xA0..=0xFF => code as u32,
            _ => return None,
        },
        Base::MacRoman => match code {
            0x80..=0xFF => MAC_HI[(code - 0x80) as usize] as u32,
            0x20..=0x7E => code as u32,
            _ => return None,
        },
        Base::Standard => match code {
            0x27 => 0x2019,
            0x60 => 0x2018,
            0x20..=0x7E => code as u32,
            _ => STD_HI.iter().chain(STD_HI2.iter()).find(|(c, _)| *c == code).map(|(_, u)| *u as u32)?,
        },
        Base::Symbol => match code {
            0x20..=0x7E => code as u32,
            _ => return None,
        },
    };
    char::from_u32(u)
}

/// Glyph names that aren't just their character (the rest are worked out below).
const NAMES: &[(&str, u16)] = &[
    ("space", 0x20), ("exclam", 0x21), ("quotedbl", 0x22), ("numbersign", 0x23), ("dollar", 0x24), ("percent", 0x25), ("ampersand", 0x26), ("quotesingle", 0x27), ("quoteright", 0x2019), ("parenleft", 0x28), ("parenright", 0x29), ("asterisk", 0x2A), ("plus", 0x2B), ("comma", 0x2C), ("hyphen", 0x2D), ("period", 0x2E), ("slash", 0x2F),
    ("zero", 0x30), ("one", 0x31), ("two", 0x32), ("three", 0x33), ("four", 0x34), ("five", 0x35), ("six", 0x36), ("seven", 0x37), ("eight", 0x38), ("nine", 0x39), ("colon", 0x3A), ("semicolon", 0x3B), ("less", 0x3C), ("equal", 0x3D), ("greater", 0x3E), ("question", 0x3F), ("at", 0x40),
    ("bracketleft", 0x5B), ("backslash", 0x5C), ("bracketright", 0x5D), ("asciicircum", 0x5E), ("underscore", 0x5F), ("grave", 0x60), ("quoteleft", 0x2018), ("braceleft", 0x7B), ("bar", 0x7C), ("braceright", 0x7D), ("asciitilde", 0x7E),
    ("exclamdown", 0xA1), ("cent", 0xA2), ("sterling", 0xA3), ("currency", 0xA4), ("yen", 0xA5), ("brokenbar", 0xA6), ("section", 0xA7), ("dieresis", 0xA8), ("copyright", 0xA9), ("ordfeminine", 0xAA), ("guillemotleft", 0xAB), ("logicalnot", 0xAC), ("registered", 0xAE), ("macron", 0xAF), ("degree", 0xB0), ("plusminus", 0xB1), ("twosuperior", 0xB2), ("threesuperior", 0xB3), ("acute", 0xB4), ("mu", 0xB5), ("paragraph", 0xB6), ("periodcentered", 0xB7), ("cedilla", 0xB8), ("onesuperior", 0xB9), ("ordmasculine", 0xBA), ("guillemotright", 0xBB), ("onequarter", 0xBC), ("onehalf", 0xBD), ("threequarters", 0xBE), ("questiondown", 0xBF),
    ("AE", 0xC6), ("Eth", 0xD0), ("multiply", 0xD7), ("Oslash", 0xD8), ("Thorn", 0xDE), ("germandbls", 0xDF), ("ae", 0xE6), ("eth", 0xF0), ("divide", 0xF7), ("oslash", 0xF8), ("thorn", 0xFE), ("dotlessi", 0x131), ("Lslash", 0x141), ("lslash", 0x142), ("OE", 0x152), ("oe", 0x153), ("florin", 0x192),
    ("circumflex", 0x2C6), ("caron", 0x2C7), ("breve", 0x2D8), ("dotaccent", 0x2D9), ("ring", 0x2DA), ("ogonek", 0x2DB), ("tilde", 0x2DC), ("hungarumlaut", 0x2DD),
    ("endash", 0x2013), ("emdash", 0x2014), ("quotesinglbase", 0x201A), ("quotedblleft", 0x201C), ("quotedblright", 0x201D), ("quotedblbase", 0x201E), ("dagger", 0x2020), ("daggerdbl", 0x2021), ("bullet", 0x2022), ("ellipsis", 0x2026), ("perthousand", 0x2030), ("guilsinglleft", 0x2039), ("guilsinglright", 0x203A), ("fraction", 0x2044), ("Euro", 0x20AC), ("trademark", 0x2122), ("minus", 0x2212),
    ("fi", 0xFB01), ("fl", 0xFB02), ("ff", 0xFB00), ("ffi", 0xFB03), ("ffl", 0xFB04), ("nbspace", 0xA0), ("sfthyphen", 0xAD), ("arrowright", 0x2192), ("arrowleft", 0x2190), ("arrowup", 0x2191), ("arrowdown", 0x2193), ("checkmark", 0x2713), ("infinity", 0x221E), ("lessequal", 0x2264), ("greaterequal", 0x2265), ("notequal", 0x2260), ("approxequal", 0x2248), ("summation", 0x2211), ("product", 0x220F), ("radical", 0x221A), ("integral", 0x222B), ("partialdiff", 0x2202), ("pi", 0x3C0), ("alpha", 0x3B1), ("beta", 0x3B2), ("gamma", 0x3B3), ("delta", 0x3B4), ("epsilon", 0x3B5), ("theta", 0x3B8), ("lambda", 0x3BB), ("sigma", 0x3C3), ("omega", 0x3C9), ("Omega", 0x3A9), ("Delta", 0x394),
];

/// Latin letters with accents: base letter + accent name.
const ACCENTS: &[(&str, &str)] = &[
    ("grave", "\u{300}"), ("acute", "\u{301}"), ("circumflex", "\u{302}"), ("tilde", "\u{303}"), ("dieresis", "\u{308}"), ("ring", "\u{30A}"), ("cedilla", "\u{327}"), ("caron", "\u{30C}"), ("macron", "\u{304}"), ("breve", "\u{306}"), ("ogonek", "\u{328}"), ("dotaccent", "\u{307}"), ("hungarumlaut", "\u{30B}"),
];

const LATIN: &[(char, [char; 6])] = &[
    ('A', ['À', 'Á', 'Â', 'Ã', 'Ä', 'Å']),
    ('E', ['È', 'É', 'Ê', '\0', 'Ë', '\0']),
    ('I', ['Ì', 'Í', 'Î', '\0', 'Ï', '\0']),
    ('O', ['Ò', 'Ó', 'Ô', 'Õ', 'Ö', '\0']),
    ('U', ['Ù', 'Ú', 'Û', '\0', 'Ü', '\0']),
    ('Y', ['\0', 'Ý', '\0', '\0', 'Ÿ', '\0']),
    ('a', ['à', 'á', 'â', 'ã', 'ä', 'å']),
    ('e', ['è', 'é', 'ê', '\0', 'ë', '\0']),
    ('i', ['ì', 'í', 'î', '\0', 'ï', '\0']),
    ('o', ['ò', 'ó', 'ô', 'õ', 'ö', '\0']),
    ('u', ['ù', 'ú', 'û', '\0', 'ü', '\0']),
    ('y', ['\0', 'ý', '\0', '\0', 'ÿ', '\0']),
];

fn compose(base: char, accent: &str) -> Option<char> {
    let order = ["grave", "acute", "circumflex", "tilde", "dieresis", "ring"];
    if let Some(k) = order.iter().position(|a| *a == accent) {
        if let Some((_, v)) = LATIN.iter().find(|(b, _)| *b == base) {
            if v[k] != '\0' {
                return Some(v[k]);
            }
        }
    }
    match (base, accent) {
        ('C', "cedilla") => Some('Ç'),
        ('c', "cedilla") => Some('ç'),
        ('N', "tilde") => Some('Ñ'),
        ('n', "tilde") => Some('ñ'),
        ('S', "caron") => Some('Š'),
        ('s', "caron") => Some('š'),
        ('Z', "caron") => Some('Ž'),
        ('z', "caron") => Some('ž'),
        _ => None,
    }
}

pub fn name_to_char(name: &str) -> Option<char> {
    let name = name.split('.').next().unwrap_or(name);
    let name = name.split('_').next().unwrap_or(name);
    if name.chars().count() == 1 {
        return name.chars().next();
    }
    if let Some(&(_, u)) = NAMES.iter().find(|(n, _)| *n == name) {
        return char::from_u32(u as u32);
    }
    if let Some(h) = name.strip_prefix("uni") {
        if h.len() >= 4 {
            return u32::from_str_radix(&h[..4], 16).ok().and_then(char::from_u32);
        }
    }
    if let Some(h) = name.strip_prefix('u') {
        if (4..=6).contains(&h.len()) {
            if let Ok(v) = u32::from_str_radix(h, 16) {
                return char::from_u32(v);
            }
        }
    }
    let mut cs = name.chars();
    let first = cs.next()?;
    let rest: String = cs.collect();
    if first.is_ascii_alphabetic() {
        if let Some(c) = compose(first, &rest) {
            return Some(c);
        }
        if ACCENTS.iter().any(|(a, _)| *a == rest) {
            return Some(first);
        }
    }
    None
}

fn char_to_name(c: char) -> Option<String> {
    if c.is_ascii_alphabetic() {
        return Some(String::from(c));
    }
    NAMES.iter().find(|(_, u)| *u as u32 == c as u32).map(|(n, _)| String::from(*n))
}

/// The glyph name StandardEncoding gives a code (for Type 1 "seac" and encodings).
pub fn std_glyph_name(code: u8) -> Option<String> {
    base_char(Base::Standard, code).and_then(|c| match c {
        '\u{2019}' => Some(String::from("quoteright")),
        '\u{2018}' => Some(String::from("quoteleft")),
        c => char_to_name(c),
    })
}
