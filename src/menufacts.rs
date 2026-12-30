//! What the Applications menu is drawn from, and what it's drawn with: the records of the
//! kernel's part `parts/menuui.bravo`, as Rust. `Facts` is what's to be shown (gathered by
//! `desktop.rs`), `Laid` where everything is, `Stroke` one thing drawn.
//!
//! Made by `tools/partrecords.py` from the part's own records: change them there, and make
//! this again. Shared with `tools/bravotest`, which holds the part to the Rust it replaced.

// (Both ways are made for every record; a tool or the kernel uses the ones it needs.)
#![allow(dead_code)]

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::parts::Val;

/// Somewhere on the screen.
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

/// What the menu is drawn from. The screen it's on, and where the top of the taskbar is
/// (the menu stands above it). Its heading. Whether there's a box to type in (not in a
/// folder), and what's typed there. The tiles' names and what each is for. How many places
/// the menu has room for (while something's typed, as many as all the apps, so it doesn't
/// change size with each letter). Which is chosen (among the tiles and then the things
/// found, from 1). The things found: each one's name, what's said under it, and the app
/// that opens it. And two shades of the highlight colour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub screen: Rect,
    pub bar_top: i64,
    pub title: String,
    pub finding: bool,
    pub typed: String,
    pub names: Vec<String>,
    pub abouts: Vec<String>,
    pub places: i64,
    pub chosen: i64,
    pub found: Vec<String>,
    pub details: Vec<String>,
    pub openers: Vec<String>,
    pub accent: i64,
    pub accent_pale: i64,
}

impl Facts {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Facts"), vec![self.screen.val(), Val::Whole(self.bar_top), Val::Text(self.title.clone()), Val::Truth(self.finding), Val::Text(self.typed.clone()), Val::List(self.names.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.abouts.iter().map(|n| Val::Text(n.clone())).collect()), Val::Whole(self.places), Val::Whole(self.chosen), Val::List(self.found.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.details.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.openers.iter().map(|n| Val::Text(n.clone())).collect()), Val::Whole(self.accent), Val::Whole(self.accent_pale)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Facts {
        Facts { screen: Rect::of(v.field(0)), bar_top: v.field(1).whole(), title: v.field(2).text(), finding: v.field(3).truth(), typed: v.field(4).text(), names: v.field(5).texts(), abouts: v.field(6).texts(), places: v.field(7).whole(), chosen: v.field(8).whole(), found: v.field(9).texts(), details: v.field(10).texts(), openers: v.field(11).texts(), accent: v.field(12).whole(), accent_pale: v.field(13).whole() }
    }
}

/// Where everything is: the menu's frame, how many tiles across and how tall a row, each
/// tile, the box to type in (no width: none), the things found that there's room for and
/// where the first begins, and whether there's the line at the bottom.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub frame: Rect,
    pub across: i64,
    pub row: i64,
    pub tiles: Vec<Rect>,
    pub field: Rect,
    pub things: Vec<Rect>,
    pub things_top: i64,
    pub foot: bool,
}

impl Laid {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Laid"), vec![self.frame.val(), Val::Whole(self.across), Val::Whole(self.row), Val::List(self.tiles.iter().map(Rect::val).collect()), self.field.val(), Val::List(self.things.iter().map(Rect::val).collect()), Val::Whole(self.things_top), Val::Truth(self.foot)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Laid {
        Laid { frame: Rect::of(v.field(0)), across: v.field(1).whole(), row: v.field(2).whole(), tiles: v.field(3).items().iter().map(Rect::of).collect(), field: Rect::of(v.field(4)), things: v.field(5).items().iter().map(Rect::of).collect(), things_top: v.field(6).whole(), foot: v.field(7).truth() }
    }
}

/// One thing drawn: which kind, the numbers it takes (in the order the canvas takes them),
/// its colour, and for words what they say, whether they're the bigger letters and whether
/// thick. The same record, and the same numbers for the kinds, as the other windows'
/// parts: one piece of Rust draws any of them (`src/strokes.rs`).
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
