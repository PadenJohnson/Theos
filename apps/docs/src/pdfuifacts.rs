//! What the PDF window's frame is drawn from, and what it's drawn with: the records of the
//! docs program's part `apps/docs/src/pdfui.bravo`, as Rust. `Shown` is what the window says
//! of itself (gathered by `pdfui.rs`), `Button` where one of its buttons is, `Stroke` one
//! thing drawn, `Outcome` what a press comes to; `Sheet` a page's size, `View` where the
//! window is among its pages, `Laid` where everything lies for a view, `Step` what a key
//! comes to; `Added` something added to a page, `Corners` the box round it, `Begun` what a
//! press on a page begins, `Typed` what a key types.
//!
//! Made by `tools/partrecords.py` from the part's own records: change them there, and make
//! this again. Shared with `tools/bravotest`, which holds the part to the Rust it replaced.

// (Both ways are made for every record; a tool or the kernel uses the ones it needs.)
#![allow(dead_code)]

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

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

/// A page's sheet as it's shown: how wide and how tall, in points, after any turning.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub wide: f64,
    pub tall: f64,
}

impl Sheet {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Sheet"), vec![Val::Number(self.wide), Val::Number(self.tall)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Sheet {
        Sheet { wide: v.field(0).number(), tall: v.field(1).number() }
    }
}

/// Where the window is among its pages: whether they're fitted to its width, how big they
/// are when they aren't (dots to a point), how far down the pages it is and how far down
/// the strip of small ones (in dots), and the page it's at (from 1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub fitted: bool,
    pub size: f64,
    pub down: i64,
    pub strip_down: i64,
    pub page: i64,
}

impl View {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("View"), vec![Val::Truth(self.fitted), Val::Number(self.size), Val::Whole(self.down), Val::Whole(self.strip_down), Val::Whole(self.page)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> View {
        View { fitted: v.field(0).truth(), size: v.field(1).number(), down: v.field(2).whole(), strip_down: v.field(3).whole(), page: v.field(4).whole() }
    }
}

/// Where everything lies for a view: how big the pages are (dots to a point), how tall all
/// of them are one under another, where each page is in the window, and each small page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub size: f64,
    pub tall: i64,
    pub pages: Vec<Rect>,
    pub small: Vec<Rect>,
}

impl Laid {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Laid"), vec![Val::Number(self.size), Val::Whole(self.tall), Val::List(self.pages.iter().map(Rect::val).collect()), Val::List(self.small.iter().map(Rect::val).collect())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Laid {
        Laid { size: v.field(0).number(), tall: v.field(1).whole(), pages: v.field(2).items().iter().map(Rect::of).collect(), small: v.field(3).items().iter().map(Rect::of).collect() }
    }
}

/// What a key comes to: whether it's one the window takes, where the window is among its
/// pages afterwards, and the rest as a press's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub heard: bool,
    pub view: View,
    pub outcome: Outcome,
}

impl Step {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Step"), vec![Val::Truth(self.heard), self.view.val(), self.outcome.val()])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Step {
        Step { heard: v.field(0).truth(), view: View::of(v.field(1)), outcome: Outcome::of(v.field(2)) }
    }
}

/// Something added to a page, in the page's points: its kind, and what that kind has.
/// Words: where they begin (`a`, `b`), their letters' size, what they say. A line drawn:
/// how thick (`size`), and its points, each x then y. A highlight: two corners (`a`, `b`
/// and `c`, `d`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Added {
    pub kind: i64,
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub size: f64,
    pub words: String,
    pub points: Vec<f64>,
}

impl Added {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Added"), vec![Val::Whole(self.kind), Val::Number(self.a), Val::Number(self.b), Val::Number(self.c), Val::Number(self.d), Val::Number(self.size), Val::Text(self.words.clone()), Val::List(self.points.iter().map(|n| Val::Number(*n)).collect())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Added {
        Added { kind: v.field(0).whole(), a: v.field(1).number(), b: v.field(2).number(), c: v.field(3).number(), d: v.field(4).number(), size: v.field(5).number(), words: v.field(6).text(), points: v.field(7).items().iter().map(Val::number).collect() }
    }
}

/// Two corners of a box on a page, in the page's points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Corners {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
}

impl Corners {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Corners"), vec![Val::Number(self.a), Val::Number(self.b), Val::Number(self.c), Val::Number(self.d)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Corners {
        Corners { a: v.field(0).number(), b: v.field(1).number(), c: v.field(2).number(), d: v.field(3).number() }
    }
}

/// What a press on a page begins: which of the things below, the thing it's about (among
/// those added to the page, from 1), and for new words and a signature where they go, how
/// big the letters are or how thick the line, and their colour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Begun {
    pub does: i64,
    pub which: i64,
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub colour: i64,
}

impl Begun {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Begun"), vec![Val::Whole(self.does), Val::Whole(self.which), Val::Number(self.x), Val::Number(self.y), Val::Number(self.size), Val::Whole(self.colour)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Begun {
        Begun { does: v.field(0).whole(), which: v.field(1).whole(), x: v.field(2).number(), y: v.field(3).number(), size: v.field(4).number(), colour: v.field(5).whole() }
    }
}

/// What a key typed into words comes to: whether the words take it, whether the typing's
/// over, and the words afterwards.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typed {
    pub heard: bool,
    pub done: bool,
    pub words: String,
}

impl Typed {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Typed"), vec![Val::Truth(self.heard), Val::Truth(self.done), Val::Text(self.words.clone())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Typed {
        Typed { heard: v.field(0).truth(), done: v.field(1).truth(), words: v.field(2).text() }
    }
}
