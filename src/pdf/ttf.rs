//! Shrinking a TrueType font to just the glyphs a PDF uses (glyph numbers stay the same, the
//! unused glyphs become empty), keeping only the tables a PDF reader needs.
//!
//! The work is the part in Bravo's (`parts/ttf.bravo`, since 28 December 2026: Theos's own,
//! which the documents program asks as Theos does); here it's asked.

use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;

use crate::parts::Val;

/// Keep `used` glyphs (and anything they're built from). None if the font can't be read.
pub fn subset(font: &[u8], used: &BTreeSet<u16>) -> Option<Vec<u8>> {
    match crate::parts::ask("ttf", "subset", vec![Val::Bytes(font.to_vec()), Val::List(used.iter().map(|g| Val::Whole(*g as i64)).collect())])? {
        Val::Bytes(made) => Some(made),
        _ => None,
    }
}
