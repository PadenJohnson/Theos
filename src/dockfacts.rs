//! What the taskbar is drawn from, and what it's drawn with: the records of the kernel's
//! part `parts/dockui.bravo`, as Rust. `Facts` is what's to be shown (gathered by
//! `desktop.rs`), `Thing` one thing in the taskbar and where it is, `Laid` where everything
//! is, `Stroke` one thing drawn.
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

/// What the taskbar is drawn from. The screen it's on. What's on its left, in order, by
/// kind (1 the Applications button, 2 an app, 3 bring every window back, 4 the padlock, 5
/// the on-screen keyboard), and of each whether it's an app that's open, the one in front,
/// and one that's recording. The clock's words and the date's ("": no date). Whether
/// there's a battery, and whether dictation is offered. Whether this taskbar is the one in
/// use (the menus belong to it), and whether the Applications menu, the sound's panel and
/// the power menu are open, and the on-screen keyboard. What dictation is doing (2:
/// listening, 4: something's being said, 8: what was said is being typed, 16: getting
/// ready). Which thing the pointer's on (its place among everything laid out, from 1; 0:
/// none) and its name ("": none). And the three shades of the highlight colour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub screen: Rect,
    pub kinds: Vec<i64>,
    pub open: Vec<bool>,
    pub front: Vec<bool>,
    pub recording: Vec<bool>,
    pub clock: String,
    pub date: String,
    pub battery: bool,
    pub dictation: bool,
    pub in_use: bool,
    pub menu_open: bool,
    pub sound_open: bool,
    pub power_open: bool,
    pub keyboard_open: bool,
    pub heard: i64,
    pub over: i64,
    pub label: String,
    pub accent: i64,
    pub accent_deep: i64,
    pub accent_pale: i64,
}

impl Facts {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Facts"), vec![self.screen.val(), Val::List(self.kinds.iter().map(|n| Val::Whole(*n)).collect()), Val::List(self.open.iter().map(|n| Val::Truth(*n)).collect()), Val::List(self.front.iter().map(|n| Val::Truth(*n)).collect()), Val::List(self.recording.iter().map(|n| Val::Truth(*n)).collect()), Val::Text(self.clock.clone()), Val::Text(self.date.clone()), Val::Truth(self.battery), Val::Truth(self.dictation), Val::Truth(self.in_use), Val::Truth(self.menu_open), Val::Truth(self.sound_open), Val::Truth(self.power_open), Val::Truth(self.keyboard_open), Val::Whole(self.heard), Val::Whole(self.over), Val::Text(self.label.clone()), Val::Whole(self.accent), Val::Whole(self.accent_deep), Val::Whole(self.accent_pale)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Facts {
        Facts { screen: Rect::of(v.field(0)), kinds: v.field(1).wholes(), open: v.field(2).items().iter().map(Val::truth).collect(), front: v.field(3).items().iter().map(Val::truth).collect(), recording: v.field(4).items().iter().map(Val::truth).collect(), clock: v.field(5).text(), date: v.field(6).text(), battery: v.field(7).truth(), dictation: v.field(8).truth(), in_use: v.field(9).truth(), menu_open: v.field(10).truth(), sound_open: v.field(11).truth(), power_open: v.field(12).truth(), keyboard_open: v.field(13).truth(), heard: v.field(14).whole(), over: v.field(15).whole(), label: v.field(16).text(), accent: v.field(17).whole(), accent_deep: v.field(18).whole(), accent_pale: v.field(19).whole() }
    }
}

/// One thing in the taskbar: its kind (those above, and 6 the battery, 7 the speaker, 8
/// the microphone, 9 the power button), which of the things on the left it is (from 1; 0
/// for the ones on the right), and where it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    pub kind: i64,
    pub which: i64,
    pub x: i64,
    pub y: i64,
    pub wide: i64,
    pub tall: i64,
}

impl Thing {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Thing"), vec![Val::Whole(self.kind), Val::Whole(self.which), Val::Whole(self.x), Val::Whole(self.y), Val::Whole(self.wide), Val::Whole(self.tall)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Thing {
        Thing { kind: v.field(0).whole(), which: v.field(1).whole(), x: v.field(2).whole(), y: v.field(3).whole(), wide: v.field(4).whole(), tall: v.field(5).whole() }
    }
}

/// Where everything is: the bar, the things in it (those on the left first, the power
/// button last), and the clock's room.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub bar: Rect,
    pub things: Vec<Thing>,
    pub clock: Rect,
}

impl Laid {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Laid"), vec![self.bar.val(), Val::List(self.things.iter().map(Thing::val).collect()), self.clock.val()])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Laid {
        Laid { bar: Rect::of(v.field(0)), things: v.field(1).items().iter().map(Thing::of).collect(), clock: Rect::of(v.field(2)) }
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
