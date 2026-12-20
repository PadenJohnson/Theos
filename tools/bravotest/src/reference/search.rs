//! How the Applications menu's search ranked what matched, as Theos's kernel did it in Rust
//! (`src/search.rs`, until 20 December 2026), kept here to hold the Bravo part
//! (`src/parts/search.bravo`) against.

use super::fuzzy;

/// What was typed, as words in small letters.
pub fn words(q: &str) -> Vec<String> {
    q.to_lowercase().split_whitespace().map(String::from).collect()
}

/// How well `hay` (small letters) matches: every word must be in it. 0: it starts with the
/// first word; 1: one of its words starts with it; 2: it's somewhere inside.
pub fn rank(hay: &str, words: &[String]) -> Option<u8> {
    let first = words.first()?;
    if !words.iter().all(|w| hay.contains(w.as_str())) {
        return None;
    }
    Some(if hay.starts_with(first.as_str()) {
        0
    } else if hay.split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(first.as_str())) {
        1
    } else {
        2
    })
}

/// `rank`, or else, when every word is near one in `hay` but for a slip or two (a name or
/// title, `math::fuzzy`): 4 with one slip, 5 with more (after everything found as typed).
pub fn rank_near(hay: &str, words: &[String]) -> Option<u8> {
    rank(hay, words).or_else(|| fuzzy::near_all(hay, words).map(|slips| if slips <= 1 { 4 } else { 5 }))
}
