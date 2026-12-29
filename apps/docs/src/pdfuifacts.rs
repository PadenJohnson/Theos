//! What the PDF window's frame is drawn from, and what it's drawn with: the records of the
//! docs program's part `apps/docs/src/pdfui.bravo`, as Rust. `Shown` is what the window says
//! of itself (gathered by `pdfui.rs`), `Button` where one of its buttons is, `Stroke` one
//! thing drawn, `Outcome` what a press comes to.
//!
//! Made by `tools/partrecords.py` from the part's own records: change them there, and make
//! this again. Shared with `tools/bravotest`, which holds the part to the Rust it replaced.

// (Both ways are made for every record; a tool or the kernel uses the ones it needs.)
#![allow(dead_code)]

use alloc::string::String;
use alloc::vec;

use crate::parts::Val;

/// Somewhere in the window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub wide: i64,
    pub tall: i64,
}

impl Rect {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Rect"), vec![Val::Whole(self.x), Val::Whole(self.y), Val::Whole(self.wide), Val::Whole(self.tall)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Rect {
        Rect { x: v.field(0).whole(), y: v.field(1).whole(), wide: v.field(2).whole(), tall: v.field(3).whole() }
    }
}

/// What the window says of itself, for a drawing or a press: the tool in hand (1 Select, 2
/// Text, 3 Draw, 4 Highlight, 5 Sign), the ink (1 to 5), whether the pages are fitted to the
/// window's width, whether anything's changed since it was saved, how big the pages are shown
/// (in hundredths), the page it's at and how many there are, something to say at the bottom
/// ("": nothing), whether the box a signature is written in is open, whether a signature
/// is kept already, and whether there's a line written in the box.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub tool: i64,
    pub ink: i64,
    pub fitted: bool,
    pub changed: bool,
    pub percent: i64,
    pub page: i64,
    pub pages: i64,
    pub note: String,
    pub signing: bool,
    pub signed: bool,
    pub written: bool,
}

impl Shown {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Shown"), vec![Val::Whole(self.tool), Val::Whole(self.ink), Val::Truth(self.fitted), Val::Truth(self.changed), Val::Whole(self.percent), Val::Whole(self.page), Val::Whole(self.pages), Val::Text(self.note.clone()), Val::Truth(self.signing), Val::Truth(self.signed), Val::Truth(self.written)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Shown {
        Shown { tool: v.field(0).whole(), ink: v.field(1).whole(), fitted: v.field(2).truth(), changed: v.field(3).truth(), percent: v.field(4).whole(), page: v.field(5).whole(), pages: v.field(6).whole(), note: v.field(7).text(), signing: v.field(8).truth(), signed: v.field(9).truth(), written: v.field(10).truth() }
    }
}

/// A button: which (numbered along the upper row from 1, then the lower from 9), where it
/// is, and its words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    pub which: i64,
    pub x: i64,
    pub y: i64,
    pub wide: i64,
    pub tall: i64,
    pub label: String,
}

impl Button {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Button"), vec![Val::Whole(self.which), Val::Whole(self.x), Val::Whole(self.y), Val::Whole(self.wide), Val::Whole(self.tall), Val::Text(self.label.clone())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Button {
        Button { which: v.field(0).whole(), x: v.field(1).whole(), y: v.field(2).whole(), wide: v.field(3).whole(), tall: v.field(4).whole(), label: v.field(5).text() }
    }
}

/// One thing drawn: which kind, the numbers it takes (in the order the canvas takes them),
/// its colour, and for words what they say, whether they're the bigger letters and whether
/// thick. The same record, and the same numbers for the kinds, as the Settings and the Files
/// windows' parts: one piece of Rust draws any of them (`src/strokes.rs`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stroke {
    pub kind: i64,
    pub a: i64,
    pub b: i64,
    pub c: i64,
    pub d: i64,
    pub e: i64,
    pub f: i64,
    pub shade: i64,
    pub words: String,
    pub big: bool,
    pub strong: bool,
}

impl Stroke {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Stroke"), vec![Val::Whole(self.kind), Val::Whole(self.a), Val::Whole(self.b), Val::Whole(self.c), Val::Whole(self.d), Val::Whole(self.e), Val::Whole(self.f), Val::Whole(self.shade), Val::Text(self.words.clone()), Val::Truth(self.big), Val::Truth(self.strong)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Stroke {
        Stroke { kind: v.field(0).whole(), a: v.field(1).whole(), b: v.field(2).whole(), c: v.field(3).whole(), d: v.field(4).whole(), e: v.field(5).whole(), f: v.field(6).whole(), shade: v.field(7).whole(), words: v.field(8).text(), big: v.field(9).truth(), strong: v.field(10).truth() }
    }
}

/// What a press comes to: what the window says of itself afterwards (the tool, the ink,
/// whether the pages are fitted, the signature's box open or shut), which button it was on
/// (0: none), and what's left for the window to do, which only it can: a number that goes
/// with it, and words to tell the person.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub shown: Shown,
    pub button: i64,
    pub ask: i64,
    pub value: i64,
    pub says: String,
}

impl Outcome {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Outcome"), vec![self.shown.val(), Val::Whole(self.button), Val::Whole(self.ask), Val::Whole(self.value), Val::Text(self.says.clone())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Outcome {
        Outcome { shown: Shown::of(v.field(0)), button: v.field(1).whole(), ask: v.field(2).whole(), value: v.field(3).whole(), says: v.field(4).text() }
    }
}
