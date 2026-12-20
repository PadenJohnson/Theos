//! The Notes file, the notes' order and the search box, as Theos's kernel did them in Rust
//! (`src/notes.rs`, until 20 December 2026), kept here to hold the Bravo part
//! (`src/parts/notes.bravo`) against. (`COLORS.len()` was 6.)

use super::fuzzy;

#[derive(Clone, Debug)]
pub struct Note {
    pub text: String,
    pub color: u8,
    /// When it was last changed: (year, month, day, hour, minute).
    pub changed: (u16, u8, u8, u8, u8),
    /// Kept at the top of the list.
    pub pinned: bool,
}

const COLORS: [u32; 6] = [0; 6];

impl Note {
    /// The first line that has something on it (the note's title in the list).
    pub fn title(&self) -> &str {
        self.text.lines().map(|l| l.trim()).find(|l| !l.is_empty()).unwrap_or("New note")
    }
}

/// The notes file: each note starts with a line "~~~ note <colour> <yyyy-mm-dd hh:mm>", then its
/// lines (a line of the note that starts with "~~~" gets a backslash in front).
pub fn parse(text: &str) -> Vec<Note> {
    let mut out: Vec<Note> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("~~~ note") {
            let mut parts = rest.split_whitespace();
            let color = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0u8).min(COLORS.len() as u8 - 1);
            let date = parts.next().unwrap_or("");
            let time = parts.next().unwrap_or("");
            let num = |s: &str| s.parse::<u16>().unwrap_or(0);
            let d: Vec<u16> = date.split('-').map(num).collect();
            let t: Vec<u16> = time.split(':').map(num).collect();
            let changed = (*d.first().unwrap_or(&2026), *d.get(1).unwrap_or(&1) as u8, *d.get(2).unwrap_or(&1) as u8, *t.first().unwrap_or(&0) as u8, *t.get(1).unwrap_or(&0) as u8);
            out.push(Note { text: String::new(), color, changed, pinned: parts.next() == Some("pin") });
        } else if let Some(n) = out.last_mut() {
            let line = line.strip_prefix('\\').filter(|l| l.starts_with("~~~")).unwrap_or(line);
            if !n.text.is_empty() || !line.is_empty() {
                if !n.text.is_empty() {
                    n.text.push('\n');
                }
                n.text.push_str(line);
            }
        }
    }
    for n in &mut out {
        let trimmed = n.text.trim_end_matches('\n').len();
        n.text.truncate(trimmed);
    }
    out
}

pub fn to_text(notes: &[Note]) -> String {
    let mut s = String::new();
    for n in notes {
        let (y, mo, d, h, mi) = n.changed;
        s += &format!("~~~ note {} {:04}-{:02}-{:02} {:02}:{:02}{}\n", n.color, y, mo, d, h, mi, if n.pinned { " pin" } else { "" });
        for line in n.text.lines() {
            if line.starts_with("~~~") {
                s.push('\\');
            }
            s += line;
            s.push('\n');
        }
    }
    s
}

/// Pinned notes first, then the most recently changed (`NotesApp::sort`).
pub fn sort(notes: &mut [Note]) {
    notes.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.changed.cmp(&a.changed)));
}

/// The notes listed (those with every word typed in the search box somewhere in them):
/// their places in `notes` (`NotesApp::shown`).
pub fn shown(notes: &[Note], search: &str) -> Vec<usize> {
    let words: Vec<String> = search.to_lowercase().split_whitespace().map(String::from).collect();
    (0..notes.len())
        .filter(|&i| {
            if words.is_empty() {
                return true;
            }
            let t = notes[i].text.to_lowercase();
            // Every word in it, or near a word of its title but for a slip (`math::fuzzy`).
            words.iter().all(|w| t.contains(w.as_str())) || fuzzy::near_all(&notes[i].title().to_lowercase(), &words).is_some()
        })
        .collect()
}
