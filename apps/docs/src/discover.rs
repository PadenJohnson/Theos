//! Discover's own parts: learning for children from an encyclopedia. What each child has read
//! and the stars they've won (kept in "Discoveries.txt", each person their own), the quiz made
//! from an article, the fact of the day, a topic's pictures, and stars drawn.
//!
//! The quiz is made from the article just read, so any article has one, in any encyclopedia:
//! a sentence from its first paragraphs with a word taken out (something the article links
//! to, or a number such as a year), and three answers to choose from: the word, and two
//! others from the same article (or numbers near it), so all three sound right to someone who
//! hasn't read it.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::html::{Block, Doc};

// ---- what's been read -------------------------------------------------------------------------

/// The articles read, each with the most stars its quiz has won (0 to 3), most recent last.
#[derive(Default)]
pub struct Progress {
    stars: BTreeMap<String, u8>,
    order: Vec<String>,
    pub changed: bool,
}

impl Progress {
    pub const FILE: &'static str = "Discoveries.txt";

    /// From the file: a line for each article, its title and its stars, a tab between.
    pub fn parse(text: &str) -> Progress {
        let mut p = Progress::default();
        for line in text.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let (title, stars) = line.rsplit_once('\t').unwrap_or((line, "0"));
            let s = stars.trim().parse::<u8>().unwrap_or(0).min(3);
            p.stars.insert(title.to_string(), s);
            p.order.retain(|t| t != title);
            p.order.push(title.to_string());
        }
        p
    }

    pub fn text(&self) -> String {
        let mut out = String::from("# Discover: the articles read, and the stars each quiz won\n");
        for t in &self.order {
            out.push_str(&format!("{}\t{}\n", t, self.stars.get(t).copied().unwrap_or(0)));
        }
        out
    }

    pub fn read(&mut self, title: &str) {
        if !self.stars.contains_key(title) {
            self.stars.insert(title.to_string(), 0);
        }
        self.order.retain(|t| t != title);
        self.order.push(title.to_string());
        self.changed = true;
    }

    /// A quiz finished: its stars kept if they beat the last try's.
    pub fn won(&mut self, title: &str, stars: u8) {
        self.read(title);
        let s = self.stars.entry(title.to_string()).or_insert(0);
        *s = (*s).max(stars.min(3));
    }

    pub fn has_read(&self, title: &str) -> bool {
        self.stars.contains_key(title)
    }

    pub fn stars_for(&self, title: &str) -> u8 {
        self.stars.get(title).copied().unwrap_or(0)
    }

    pub fn total_stars(&self) -> u32 {
        self.stars.values().map(|&s| s as u32).sum()
    }

    pub fn count(&self) -> usize {
        self.stars.len()
    }

    /// The last few read, newest first.
    pub fn recent(&self, n: usize) -> Vec<String> {
        self.order.iter().rev().take(n).cloned().collect()
    }
}

// ---- reading an article for its words --------------------------------------------------------

/// A paragraph's text, and where its links' words are in it (byte ranges).
fn para_text(spans: &[crate::html::Span]) -> (String, Vec<(usize, usize)>) {
    let mut text = String::new();
    let mut links = Vec::new();
    for s in spans {
        let start = text.len();
        text.push_str(&s.text);
        if s.link.is_some() && !s.text.trim().is_empty() {
            links.push((start, text.len()));
        }
    }
    (text, links)
}

/// Where sentences end in a paragraph (byte offsets just past each one's last mark): at
/// ". ", "! " or "? " before a capital letter, not after a lone capital ("J. R.") or a
/// short word that ends with a full stop more often than a sentence does.
fn sentences(text: &str) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < b.len() {
        if matches!(b[i], b'.' | b'!' | b'?') && i + 2 < b.len() && b[i + 1] == b' ' && b[i + 2].is_ascii_uppercase() {
            let word_start = text[..i].rfind(' ').map_or(0, |k| k + 1);
            let word = &text[word_start..i];
            let abbreviation = word.len() == 1 && word.as_bytes()[0].is_ascii_uppercase() || matches!(word, "Mr" | "Mrs" | "Dr" | "St" | "e.g" | "i.e" | "etc" | "approx" | "No" | "vs");
            if !abbreviation {
                out.push((start, i + 1));
                start = i + 2;
            }
        }
        i += 1;
    }
    if start < b.len() {
        out.push((start, b.len()));
    }
    out
}

/// The article's first real paragraphs (not captions, one-liners, or a fact box's "Habitat:
/// \u{b7} Savannah"), with their links.
fn paragraphs(doc: &Doc, most: usize) -> Vec<(String, Vec<(usize, usize)>)> {
    doc.blocks
        .iter()
        .filter_map(|b| match b {
            Block::Para { spans, center: false, .. } => Some(para_text(spans)),
            _ => None,
        })
        .filter(|(t, _)| t.trim().len() >= 60 && is_prose(t) && !about_the_page(t))
        .take(most)
        .collect()
}

/// The words at an article's foot about where it came from and its licence.
fn about_the_page(t: &str) -> bool {
    ["Creative Commons", "This page is issued from", "has been adapted from", "This article is issued from", "GNU Free Documentation"].iter().any(|w| t.contains(w))
}

/// Whether text is written in sentences: it ends as a sentence does, with no list dots in it.
fn is_prose(t: &str) -> bool {
    let t = t.trim().trim_end_matches(['"', '\'', ')', '\u{201d}', '\u{2019}']);
    !t.contains('\u{b7}') && t.ends_with(['.', '!', '?'])
}

/// The fact of the day: the article's first sentence or two, up to about 220 letters.
pub fn fact(doc: &Doc) -> Option<String> {
    let (text, _) = paragraphs(doc, 1).into_iter().next()?;
    let mut out = String::new();
    for (s, e) in sentences(&text) {
        let sentence = text[s..e].trim();
        if !out.is_empty() && out.len() + sentence.len() > 220 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(sentence);
        if out.len() > 120 {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The article's first real picture (not an icon or a flag in a box): its source as written.
pub fn first_picture(doc: &Doc) -> Option<String> {
    doc.blocks.iter().find_map(|b| match b {
        Block::Image { src, w, h, .. } if (*w == 0 || *w >= 80) && (*h == 0 || *h >= 60) && !src.ends_with(".svg") => Some(src.clone()),
        _ => None,
    })
}

// ---- the quiz ---------------------------------------------------------------------------------

pub struct Question {
    /// The sentence, before and after the missing word.
    pub before: String,
    pub after: String,
    /// The three answers in the order shown, and which is right.
    pub choices: Vec<String>,
    pub right: usize,
}

pub struct Quiz {
    pub title: String,
    pub questions: Vec<Question>,
    pub at: usize,
    /// The answer chosen for the question shown (once chosen).
    pub chosen: Option<usize>,
    pub score: u32,
}

impl Quiz {
    pub fn done(&self) -> bool {
        self.at >= self.questions.len()
    }
}

/// A word worth asking about: one a link was made of (two to three words at most, not the
/// article's own name), or a number.
fn worth_asking(word: &str, title: &str) -> bool {
    let w = word.trim();
    let words = w.split_whitespace().count();
    (3..=28).contains(&w.chars().count()) && (1..=3).contains(&words) && !w.to_lowercase().contains(&title.to_lowercase()) && !title.to_lowercase().contains(&w.to_lowercase()) && w.chars().any(|c| c.is_alphabetic())
}

/// Numbers in a sentence a child could be asked: years, and whole numbers of one to four
/// figures (with their byte range).
fn numbers(s: &str) -> Vec<(usize, usize, u32)> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'.' || b[i - 1] == b',')) {
            let mut j = i;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            // (Not part of a bigger number, a decimal, a range like 1914-1918 is fine.)
            let whole = j - i <= 4 && !(j < b.len() && (b[j] == b'.' || b[j] == b',') && j + 1 < b.len() && b[j + 1].is_ascii_digit()) && !(j < b.len() && b[j].is_ascii_alphabetic());
            if whole {
                if let Ok(v) = s[i..j].parse::<u32>() {
                    if v >= 2 {
                        out.push((i, j, v));
                    }
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// Two numbers near `v` that would sound as likely (years ten to a hundred off, small numbers
/// a little off), never `v`.
fn near_numbers(v: u32, rng: &mut crate::math::rand::Rng) -> [u32; 2] {
    let year = (1000..=2100).contains(&v);
    let steps: &[i64] = if year {
        &[-100, -50, -30, -20, -10, 10, 20, 30, 50, 100]
    } else if v <= 12 {
        &[-3, -2, -1, 1, 2, 3, 4]
    } else if v <= 100 {
        &[-20, -10, -5, 5, 10, 20]
    } else {
        &[-500, -200, -100, 100, 200, 500]
    };
    let mut pick = || loop {
        let d = steps[rng.below(steps.len() as u64) as usize];
        let n = v as i64 + d;
        if n >= 1 && (!year || n <= 2030) {
            return n as u32;
        }
    };
    let a = pick();
    let mut b = pick();
    for _ in 0..20 {
        if b != a {
            break;
        }
        b = pick();
    }
    if b == a {
        b = a + 1;
    }
    [a, b]
}

/// A quiz of up to three questions from an article, or none if it hasn't enough to ask.
/// `kin`: other articles' titles of the same kind (its topic's), wrong answers for when the
/// article itself has too few (a short one).
pub fn make_quiz(doc: &Doc, title: &str, seed: u64, kin: &[&str]) -> Option<Quiz> {
    let mut rng = crate::math::rand::Rng::new(seed);
    let paras = paragraphs(doc, 8);
    // Every link's words in the article, for the wrong answers.
    let mut pool: Vec<String> = Vec::new();
    for (text, links) in &paras {
        for &(s, e) in links {
            let w = text[s..e].trim().to_string();
            if worth_asking(&w, title) && !pool.iter().any(|p| p.eq_ignore_ascii_case(&w)) {
                pool.push(w);
            }
        }
    }
    // Then the topic's other titles (after the article's own words, which fit better).
    let own_words = pool.len();
    for k in kin {
        if worth_asking(k, title) && !pool.iter().any(|p| p.eq_ignore_ascii_case(k)) {
            pool.push(k.to_string());
        }
    }
    // Every question there could be: (paragraph, sentence's range, the word's range, kind).
    struct Can {
        sentence: (usize, usize),
        word: (usize, usize),
        para: usize,
        number: Option<u32>,
    }
    let mut cans: Vec<Can> = Vec::new();
    for (p, (text, links)) in paras.iter().enumerate() {
        for (s, e) in sentences(text) {
            let len = text[s..e].chars().count();
            if !(30..=240).contains(&len) || text[s..e].split_whitespace().count() < 6 || !is_prose(&text[s..e]) {
                continue;
            }
            for &(ls, le) in links.iter().filter(|&&(ls, le)| ls >= s && le <= e) {
                let w = text[ls..le].trim();
                if worth_asking(w, title) && pool.iter().filter(|o| !o.eq_ignore_ascii_case(w) && !text[s..e].contains(o.as_str())).count() >= 2 {
                    // (Its own words, without the spaces round them.)
                    let lead = text[ls..le].len() - text[ls..le].trim_start().len();
                    cans.push(Can { sentence: (s, e), word: (ls + lead, ls + lead + w.len()), para: p, number: None });
                }
            }
            for (ns, ne, v) in numbers(&text[s..e]) {
                cans.push(Can { sentence: (s, e), word: (s + ns, s + ne), para: p, number: Some(v) });
            }
        }
    }
    if cans.is_empty() {
        return None;
    }
    // Up to three, from different sentences, the earlier paragraphs first, one about a number
    // where there is one.
    let mut questions = Vec::new();
    let mut used: Vec<(usize, usize, usize)> = Vec::new();
    let mut had_number = false;
    for round in 0..40 {
        if questions.len() >= 3 {
            break;
        }
        // (Mostly from the first paragraphs, sometimes further on.)
        let limit = if round < 20 { cans.iter().filter(|c| c.para < 3).count().max(1) } else { cans.len() };
        let k = rng.below(limit.min(cans.len()) as u64) as usize;
        let c = &cans[k];
        if used.iter().any(|&(p, s, _)| p == c.para && s == c.sentence.0) {
            continue;
        }
        if c.number.is_some() && had_number && round < 30 {
            continue;
        }
        let text = &paras[c.para].0;
        let answer = text[c.word.0..c.word.1].to_string();
        let sentence = &text[c.sentence.0..c.sentence.1];
        let wrong: Vec<String> = match c.number {
            Some(v) => near_numbers(v, &mut rng).iter().map(|n| n.to_string()).collect(),
            None => {
                // Two others, of about the same length and starting the same way (a capital
                // or not), not in this sentence.
                let cap = answer.chars().next().is_some_and(char::is_uppercase);
                // (Each one's place worked out once, a little chance in it: a sort must see the
                // same order every time it compares two.)
                // A topic's title takes the answer's capital or none ("Bone" for "blood": "bone").
                let mut others: Vec<(i64, String)> = pool
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| !o.eq_ignore_ascii_case(&answer) && !sentence.to_lowercase().contains(&o.to_lowercase()))
                    .map(|(i, o)| {
                        let kin = i >= own_words;
                        let o = if kin && !cap { o.to_lowercase() } else { o.clone() };
                        let same_case = o.chars().next().is_some_and(char::is_uppercase) == cap;
                        ((!same_case as i64 * 100) + kin as i64 * 40 + (o.len() as i64 - answer.len() as i64).abs() + rng.below(6) as i64, o)
                    })
                    .collect();
                others.sort_by_key(|o| o.0);
                others.into_iter().take(2).map(|o| o.1).collect()
            }
        };
        if wrong.len() < 2 || wrong.iter().any(|w| w.eq_ignore_ascii_case(&answer)) {
            continue;
        }
        used.push((c.para, c.sentence.0, c.word.0));
        had_number |= c.number.is_some();
        let right = rng.below(3) as usize;
        let mut choices = wrong;
        choices.insert(right, answer);
        questions.push(Question { before: text[c.sentence.0..c.word.0].trim_start().to_string(), after: text[c.word.1..c.sentence.1].to_string(), choices, right });
    }
    if questions.is_empty() {
        return None;
    }
    Some(Quiz { title: title.to_string(), questions, at: 0, chosen: None, score: 0 })
}
