//! Notes, as the desktop reads them: the notes file ("Notes.txt", each person's own), for the
//! Applications menu's search, which opens Notes at a note it finds. The Notes app itself is
//! written in Bravo (`apps/bravo/notes_app.bravo`); both read and write the file with the
//! kernel's part in Bravo, `parts/notes.bravo`.

use alloc::string::String;
use alloc::vec::Vec;

use crate::parts::Val;

#[derive(Clone)]
pub struct Note {
    pub text: String,
    pub color: u8,
    /// When it was last changed: (year, month, day, hour, minute).
    pub changed: (u16, u8, u8, u8, u8),
    /// Kept at the top of the list.
    pub pinned: bool,
}

impl Note {
    /// The first line that has something on it (the note's title in the list).
    pub fn title(&self) -> &str {
        self.text.lines().map(|l| l.trim()).find(|l| !l.is_empty()).unwrap_or("New note")
    }
}

/// The notes, in Notes' order.
pub struct NotesApp {
    pub notes: Vec<Note>,
    loaded: bool,
}

// The notes file and the notes' order are the kernel's part in Bravo `parts/notes.bravo`,
// which the Notes app uses too.

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask("notes", function, args)
}

fn note_val(n: &Note) -> Val {
    let (y, mo, d, h, mi) = n.changed;
    Val::Record(String::from("Note"), alloc::vec![Val::Text(n.text.clone()), Val::Whole(n.color as i64), Val::Whole(y as i64), Val::Whole(mo as i64), Val::Whole(d as i64), Val::Whole(h as i64), Val::Whole(mi as i64), Val::Truth(n.pinned)])
}

fn notes_val(notes: &[Note]) -> Val {
    Val::List(notes.iter().map(note_val).collect())
}

/// The notes file: each note starts with a line "~~~ note <colour> <yyyy-mm-dd hh:mm>", then its
/// lines (a line of the note that starts with "~~~" gets a backslash in front).
/// (None: it couldn't be read, so it mustn't be written over.)
pub fn parse(text: &str) -> Option<Vec<Note>> {
    let v = ask("read_notes", alloc::vec![Val::Text(String::from(text))])?;
    Some(v.items()
        .iter()
        .map(|n| {
            let w = |k: usize| n.field(k).whole();
            Note { text: n.field(0).text(), color: w(1).clamp(0, 5) as u8, changed: (w(2) as u16, w(3) as u8, w(4) as u8, w(5) as u8, w(6) as u8), pinned: n.field(7).truth() }
        })
        .collect())
}

/// The notes file's text (None: it couldn't be made, so it mustn't be saved).
pub fn to_text(notes: &[Note]) -> Option<String> {
    let t = ask("notes_text", alloc::vec![notes_val(notes)]);
    if t.is_none() {
        kprintln!("notes: the notes file couldn't be made, so it isn't saved");
    }
    t.map(|v| v.text())
}

impl NotesApp {
    pub fn new() -> NotesApp {
        NotesApp { notes: Vec::new(), loaded: false }
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// The notes file read (nothing, or one that couldn't be read: no notes).
    pub fn load(&mut self, text: Option<&str>) {
        self.notes = match text.map(parse) {
            Some(Some(notes)) => notes,
            Some(None) => {
                kprintln!("notes: the notes file couldn't be read");
                Vec::new()
            }
            None => Vec::new(),
        };
        self.sort();
        self.loaded = true;
    }

    /// Pinned notes first, then the most recently changed: the order Notes lists them in,
    /// so a note the search finds is opened by its place.
    fn sort(&mut self) {
        let Some(order) = ask("in_order", alloc::vec![notes_val(&self.notes)]) else { return };
        let order = order.wholes();
        if order.len() == self.notes.len() && order.iter().all(|&k| k >= 0 && (k as usize) < self.notes.len()) {
            let mut old: Vec<Option<Note>> = core::mem::take(&mut self.notes).into_iter().map(Some).collect();
            self.notes = order.iter().filter_map(|&k| old[k as usize].take()).collect();
            // (Should a note have been left out, it isn't lost.)
            self.notes.extend(old.into_iter().flatten());
        }
    }
}
