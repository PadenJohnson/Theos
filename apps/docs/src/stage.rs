//! A Bravo program that's running, as it looks in a place on the screen: the words it
//! shows, the picture it draws, a line to type on when it asks something, and, if it's an
//! app, its window: labels, buttons, lines to type on and boxes to tick, laid out in
//! columns and rows as the app describes them (`src/bravo/ui.rs`).
//!
//! Bravo's editor has one under the program's text (and lists what the checker found in
//! it); a program opened from the Applications menu has one for its whole window. The keys
//! and the pointer reach a running program through here: a program that draws is told which
//! keys are down and where the pointer is, and one that has asked something gets what's
//! typed, a line at a time.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::bravo::code::Code;
use crate::bravo::run::Stopped;
use crate::bravo::ui::{Event, Held, Widget};
use crate::bravo::step::Go;
use crate::bravorun::{Halt, Runner};
use crate::docshell::{DIM, INK};
use crate::gfx::{mono_width, rgb, text_width, Canvas, Rect, Size};
use crate::keys::Key;

pub const BAD: u32 = rgb(196, 48, 40);
pub const GOOD: u32 = rgb(30, 130, 76);

/// The most lines kept to look back at, and the most letters of an answer.
const KEPT: usize = 5000;
const ANSWER_MOST: usize = 500;
/// The most letters in a box of several lines.
const PAGE_MOST: usize = 20_000;
/// A row of words: its height, and its letters' size.
const ROW: i32 = 20;
const LETTERS: u8 = 16;

/// A picture's dots made to fit a place: whole times bigger where there's the room (so
/// small pictures stay crisp), smaller where there isn't (each dot shown the average of
/// those it stands for).
fn fitted(px: &[u32], w: usize, h: usize, wide: usize, tall: usize) -> (Vec<u32>, usize, usize) {
    if w == 0 || h == 0 || wide == 0 || tall == 0 {
        return (Vec::new(), 0, 0);
    }
    let times = (wide / w).min(tall / h).min(4);
    if times >= 1 {
        let (sw, sh) = (w * times, h * times);
        let mut out = Vec::with_capacity(sw * sh);
        for y in 0..sh {
            let row = &px[(y / times) * w..][..w];
            for x in 0..sw {
                out.push(row[x / times]);
            }
        }
        return (out, sw, sh);
    }
    // Smaller: as much smaller as the tighter of the two ways needs.
    let (sw, sh) = if w * tall > h * wide { (wide, (h * wide / w).max(1)) } else { ((w * tall / h).max(1), tall) };
    let mut out = Vec::with_capacity(sw * sh);
    for y in 0..sh {
        let (y0, y1) = (y * h / sh, ((y + 1) * h / sh).max(y * h / sh + 1).min(h));
        for x in 0..sw {
            let (x0, x1) = (x * w / sw, ((x + 1) * w / sw).max(x * w / sw + 1).min(w));
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for row in y0..y1 {
                for p in &px[row * w + x0..row * w + x1] {
                    r += (p >> 16) & 255;
                    g += (p >> 8) & 255;
                    b += p & 255;
                    n += 1;
                }
            }
            out.push((r / n) << 16 | (g / n) << 8 | (b / n));
        }
    }
    (out, sw, sh)
}

// ---- an app's window -------------------------------------------------------------------------

/// Room between two things in a window, round its inside, and how tall its things are.
const GAP: i32 = 10;
const EDGE: i32 = 16;
const LINE: i32 = 22;
const BUTTON: i32 = 34;
const BOX: i32 = 20;
/// A row of a list to pick from, how many rows it shows at the most, and how tall the bar
/// of a window's menus is (and a row of a menu let down from it).
const PICK_ROW: i32 = 26;
const PICK_MOST: usize = 8;
const MENU: i32 = 30;
/// A line to type on: how wide at the least, as a rule, and at the most.
const FIELD: (i32, i32, i32) = (90, 220, 460);
/// A slider's line: how long at the least, as a rule, and at the most; and its knob.
const SLIDER: (i32, i32, i32) = (80, 180, 360);
const KNOB: i32 = 9;

/// How wide the words beside a field or a slider are, with the room after them.
fn beside(words: &str) -> i32 {
    if words.is_empty() { 0 } else { text_width(words, Size::Small, false) + 10 }
}

/// Where a slider's line runs from and to, in its place.
fn slider_line(place: Rect, words: &str) -> (i32, i32) {
    let from = place.x + beside(words) + KNOB;
    (from, (place.x + place.w - KNOB).max(from + 20))
}

/// A box of several lines: where the box is in its place (under the words, if it has
/// any), and the room inside it for letters.
fn page_box(place: Rect, words: &str) -> (Rect, Rect) {
    let top = if words.is_empty() { 0 } else { LINE + 2 };
    let b = Rect::new(place.x, place.y + top, place.w.max(60), (place.h - top).max(LINE));
    (b, Rect::new(b.x + 8, b.y + 5, b.w - 16, b.h - 10))
}

/// A box's letters as the lines they're shown in, each from its first letter to one past
/// its last: broken where a line is full (at a space, if the line has one) and at every
/// new line. `wide_of`: how wide a letter is.
fn wrapped(text: &[char], wide: i32, wide_of: &mut dyn FnMut(char) -> i32) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let (mut start, mut at, mut w) = (0usize, 0usize, 0i32);
    let mut space: Option<usize> = None;
    while at < text.len() {
        let c = text[at];
        if c == '\n' {
            lines.push((start, at));
            (start, at, w, space) = (at + 1, at + 1, 0, None);
            continue;
        }
        let cw = wide_of(c);
        if w + cw > wide && at > start {
            let to = match space {
                Some(k) if k + 1 > start && k + 1 <= at => k + 1,
                _ => at,
            };
            lines.push((start, to));
            start = to;
            w = text[start..at].iter().map(|c| wide_of(*c)).sum();
            space = None;
            continue;
        }
        if c == ' ' {
            space = Some(at);
        }
        w += cw;
        at += 1;
    }
    lines.push((start, text.len()));
    lines
}

/// Which of those lines a place among the letters is on (a place where one line ends and
/// the next begins counts as the next's beginning).
fn line_of(lines: &[(usize, usize)], at: usize) -> usize {
    lines.iter().rposition(|l| l.0 <= at).unwrap_or(0)
}

/// How wide a thing would like to be, and how wide it can be made at a pinch.
fn wide(w: &Widget) -> (i32, i32) {
    match w {
        Widget::Label(words) => (text_width(words, Size::Small, false), 40),
        Widget::Button(words, _) => {
            let w = text_width(words, Size::Small, true) + 28;
            (w, w)
        }
        Widget::Field(words, _, _, 1) => (beside(words) + FIELD.1, beside(words) + FIELD.0),
        // (A box of several lines is as wide as there's room for.)
        Widget::Field(words, ..) => (FIELD.2.max(text_width(words, Size::Small, false)), FIELD.0),
        Widget::Slider(words, ..) => (beside(words) + SLIDER.1, beside(words) + SLIDER.0),
        Widget::Tick(words, _, _) => {
            let w = BOX + 8 + text_width(words, Size::Small, false);
            (w, w)
        }
        Widget::Space => (GAP, GAP),
        Widget::Row(inside) => {
            let gaps = GAP * (inside.iter().filter(|w| placed(w)).count() as i32 - 1).max(0);
            inside.iter().filter(|w| placed(w)).map(wide).fold((gaps, gaps), |a, b| (a.0 + b.0, a.1 + b.1))
        }
        Widget::Column(inside) => inside.iter().filter(|w| placed(w)).map(wide).fold((0, 0), |a, b| (a.0.max(b.0), a.1.max(b.1))),
        Widget::Pick(words, _, _) => {
            let widest = words.iter().map(|w| text_width(w, Size::Small, false)).max().unwrap_or(0);
            ((widest + 28).clamp(120, 420), 100)
        }
        Widget::Canvas(w, _, _, _) => (*w as i32, (*w as i32).min(60)),
        Widget::Every(..) | Widget::Keys(..) | Widget::Opened(..) | Widget::Closing(..) | Widget::Dialog(..) | Widget::Menu(..) | Widget::Window(..) => (0, 0),
    }
}

/// Does a thing take room where it's written? (A clock has nothing to see; a menu is on
/// the window's bar; a dialog is over the window.)
fn placed(w: &Widget) -> bool {
    !matches!(w, Widget::Every(..) | Widget::Keys(..) | Widget::Opened(..) | Widget::Closing(..) | Widget::Dialog(..) | Widget::Menu(..) | Widget::Window(..))
}

/// A window's menus, wherever in it they're written, in that order.
fn menus<'a>(things: &'a [Widget], out: &mut Vec<(&'a str, &'a [Widget])>) {
    for t in things {
        match t {
            Widget::Column(inside) | Widget::Row(inside) => menus(inside, out),
            Widget::Menu(name, items) => out.push((name.as_str(), &items[..])),
            _ => {}
        }
    }
}

/// A window's dialog, if its description came to one: its title and what's in it.
fn dialog(things: &[Widget]) -> Option<(&str, &[Widget])> {
    things.iter().find_map(|t| match t {
        Widget::Dialog(title, inside) => Some((title.as_str(), &inside[..])),
        Widget::Column(inside) | Widget::Row(inside) => dialog(inside),
        _ => None,
    })
}

/// What of a window can be used now: what's in its dialog if it has one up, or all of it.
fn usable_now(things: &[Widget]) -> &[Widget] {
    dialog(things).map_or(things, |d| d.1)
}

/// A thing put in its place: where its top left corner is and how wide it may be. What
/// can be seen or used goes into `out` with its place; how tall it came out is given back.
fn lay<'a>(w: &'a Widget, x: i32, y: i32, room: i32, out: &mut Vec<(Rect, &'a Widget)>) -> i32 {
    match w {
        Widget::Column(inside) => {
            let mut at = y;
            for (k, thing) in inside.iter().filter(|w| placed(w)).enumerate() {
                if k > 0 {
                    at += GAP;
                }
                at += lay(thing, x, at, room, out);
            }
            at - y
        }
        Widget::Row(inside) => {
            // Each as wide as it likes if there's the room; what's over goes to the lines
            // to type on, and what's short comes off them and the labels.
            let inside: Vec<&Widget> = inside.iter().filter(|w| placed(w)).collect();
            let likes: Vec<(i32, i32)> = inside.iter().map(|w| wide(w)).collect();
            let gaps = GAP * (inside.len() as i32 - 1).max(0);
            let mut widths: Vec<i32> = likes.iter().map(|l| l.0).collect();
            let over = room - gaps - widths.iter().sum::<i32>();
            let fields: Vec<usize> = inside.iter().enumerate().filter(|(_, t)| matches!(t, Widget::Field(..) | Widget::Slider(..))).map(|(k, _)| k).collect();
            if over > 0 && !fields.is_empty() {
                for &k in &fields {
                    let most = if matches!(inside[k], Widget::Slider(..)) { likes[k].0 - SLIDER.1 + SLIDER.2 } else { likes[k].0 - FIELD.1 + FIELD.2 };
                    widths[k] = (widths[k] + over / fields.len() as i32).min(most.max(widths[k]));
                }
            } else if over < 0 {
                let mut short = -over;
                for k in (0..widths.len()).rev() {
                    let give = (widths[k] - likes[k].1).clamp(0, short);
                    widths[k] -= give;
                    short -= give;
                }
            }
            // Laid out once to learn how tall each is, then again on one middle line.
            let mut tall = Vec::new();
            let mut at = x;
            for (thing, w) in inside.iter().zip(&widths) {
                let mut unused = Vec::new();
                tall.push(lay(*thing, at, y, *w, &mut unused));
                at += w + GAP;
            }
            let most = tall.iter().copied().max().unwrap_or(0);
            let mut at = x;
            for ((thing, w), h) in inside.iter().zip(&widths).zip(&tall) {
                lay(*thing, at, y + (most - h) / 2, *w, out);
                at += w + GAP;
            }
            most
        }
        Widget::Label(words) => {
            let lines = theos_app::text::wrap_lines(words, room.max(40), 40).len().max(1) as i32;
            out.push((Rect::new(x, y, room, lines * LINE), w));
            lines * LINE
        }
        Widget::Button(words, _) => {
            let wide = (text_width(words, Size::Small, true) + 28).min(room.max(40));
            out.push((Rect::new(x, y, wide, BUTTON), w));
            BUTTON
        }
        Widget::Field(words, _, _, 1) => {
            out.push((Rect::new(x, y, room.min(beside(words) + FIELD.2), BUTTON), w));
            BUTTON
        }
        Widget::Field(words, _, _, lines) => {
            // (Its words over it; then the box, as wide as there's room.)
            let tall = if words.is_empty() { 0 } else { LINE + 2 } + *lines as i32 * LINE + 10;
            out.push((Rect::new(x, y, room.max(60), tall), w));
            tall
        }
        Widget::Slider(words, ..) => {
            out.push((Rect::new(x, y, room.min(beside(words) + SLIDER.2), BUTTON), w));
            BUTTON
        }
        Widget::Tick(..) => {
            out.push((Rect::new(x, y, room, BOX + 8), w));
            BOX + 8
        }
        Widget::Space => GAP,
        Widget::Pick(words, _, _) => {
            let tall = words.len().clamp(1, PICK_MOST) as i32 * PICK_ROW + 2;
            out.push((Rect::new(x, y, room.min(wide(w).0), tall), w));
            tall
        }
        Widget::Canvas(cw, ch, _, _) => {
            // (As big as it asks, or as wide as there's room, keeping its shape.)
            let wide = (*cw as i32).min(room.max(16));
            let tall = (*ch as i64 * wide as i64 / (*cw).max(1) as i64).max(1) as i32;
            out.push((Rect::new(x, y, wide, tall), w));
            tall
        }
        Widget::Every(..) | Widget::Keys(..) | Widget::Opened(..) | Widget::Closing(..) | Widget::Dialog(..) | Widget::Menu(..) | Widget::Window(..) => 0,
    }
}

/// Is this a canvas that fills its window?
fn filling(w: &Widget) -> bool {
    matches!(w, Widget::Canvas(_, _, _, held) if held.fills)
}

/// The number to answer with for a key pressed, if what can be used now says what keys do.
fn keys_heard(things: &[Widget]) -> Option<u32> {
    things.iter().find_map(|t| match t {
        Widget::Keys(id) => Some(*id),
        Widget::Column(inside) | Widget::Row(inside) => keys_heard(inside),
        _ => None,
    })
}

/// The number to answer with when Theos opens the app at one of its things, if its
/// window says what that does.
fn opened_heard(things: &[Widget]) -> Option<u32> {
    things.iter().find_map(|t| match t {
        Widget::Opened(id) => Some(*id),
        Widget::Column(inside) | Widget::Row(inside) => opened_heard(inside),
        _ => None,
    })
}

/// The number to answer with when the app's window is closed, if it says what that does.
fn closing_heard(things: &[Widget]) -> Option<u32> {
    things.iter().find_map(|t| match t {
        Widget::Closing(id) => Some(*id),
        Widget::Column(inside) | Widget::Row(inside) => closing_heard(inside),
        _ => None,
    })
}

/// What's inside both of two places.
/// A canvas's picture put in its place in the window. Where it was drawn for the window's
/// own pixels it goes there as it is. Where it wasn't (the size of everything on the screen
/// was changed a moment ago and the app hasn't drawn again yet), it's made to fit meanwhile.
fn put_paper(c: &mut Canvas, p: &crate::paper::Paper, x: i32, y: i32) {
    let (wide, tall) = p.size();
    if p.scale() == c.scale {
        c.put_pixels_sharp(&p.canvas.px, p.canvas.w, p.canvas.h, x, y);
    } else if p.scale() == 2 {
        c.put_pixels(&p.canvas.px, wide, tall, x, y);
    } else {
        let small = crate::paper::resized(&p.canvas.px, p.canvas.w, p.canvas.h, wide, tall);
        c.put_pixels(&small, wide, tall, x, y);
    }
}

fn both(a: Rect, b: Rect) -> Rect {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = ((a.x + a.w).min(b.x + b.w), (a.y + a.h).min(b.y + b.h));
    Rect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
}

/// Where a field's box is in its place (after the words beside it).
fn field_box(place: Rect, words: &str) -> Rect {
    let label = beside(words);
    Rect::new(place.x + label, place.y, (place.w - label).max(40), place.h)
}

/// What's in the window of an app's that's being seen to: its first window's things (`which`
/// 0), or those of another of its windows (nothing, if the app isn't showing that one now).
fn inside_of(w: &crate::bravorun::Window, which: u32) -> &[Widget] {
    if which == 0 {
        return &w.inside;
    }
    w.inside.iter().find_map(|t| match t {
        Widget::Window(_, _, inside, _, n) if *n == which => Some(&inside[..]),
        _ => None,
    }).unwrap_or(&[])
}

/// What's kept about one of an app's other windows while it isn't the one being seen to:
/// the same things the stage keeps about the first (which line is being typed on, how far
/// it's scrolled, which menu is down, a knob or a canvas the pointer holds).
#[derive(Default)]
struct Pane {
    field: Option<u32>,
    field_text: Vec<char>,
    field_cur: usize,
    field_lines: u32,
    page_top: core::cell::Cell<usize>,
    page_wide: core::cell::Cell<i32>,
    scrolled: i32,
    menu_open: Option<usize>,
    pointer_at: (i32, i32),
    pick_first: Vec<(u32, usize)>,
    picks: core::cell::RefCell<Vec<(Rect, u32, usize)>>,
    seen_window: bool,
    sliding: Option<Sliding>,
    holding: Option<Holding>,
}

/// A slider being slid: its number, where its line runs, what it goes from and to, whether
/// it stops at whole numbers only, and what was last told the app.
#[derive(Clone, Copy)]
struct Sliding {
    id: u32,
    line: (i32, i32),
    range: (f64, f64),
    whole: bool,
    told: f64,
}

impl Sliding {
    /// What the knob stands for with the pointer at `x`.
    fn at(&self, x: i32) -> f64 {
        let part = ((x - self.line.0) as f64 / (self.line.1 - self.line.0).max(1) as f64).clamp(0.0, 1.0);
        let v = self.range.0 + (self.range.1 - self.range.0) * part;
        if self.whole { real::round(v) } else { v }
    }
}

/// A canvas the pointer went down on, which wants to hear of it since: what it wants to
/// know, where it's shown, and how big it is in its own dots.
#[derive(Clone, Copy)]
struct Holding {
    held: Held,
    shown: Rect,
    dots: (u32, u32),
}

impl Holding {
    /// The pointer's place in the canvas's own dots (kept on the canvas).
    fn at(&self, x: i32, y: i32) -> (f64, f64) {
        let part = |v: i32, from: i32, len: i32, dots: u32| (((v - from) as f64 + 0.5) * dots as f64 / len.max(1) as f64).clamp(0.0, dots as f64);
        (part(x, self.shown.x, self.shown.w, self.dots.0), part(y, self.shown.y, self.shown.h, self.dots.1))
    }
}

/// One row of the words as they're drawn.
struct Row {
    chars: Vec<char>,
    colour: u32,
    /// The program's line it's about.
    about: Option<u32>,
    /// How many of its first letters are the question being answered, and where the next
    /// letter typed will go.
    question: usize,
    caret: Option<usize>,
}

/// What a turn brought.
pub struct Turn {
    pub redraw: bool,
    /// It has just ended: at its end, or stopped (where, and why).
    pub ended: Option<Result<(), Stopped>>,
    /// A program that's stepped through has just stopped at a line.
    pub halted: bool,
}

pub struct Stage {
    /// The program last run: going still (`live`), or kept for the picture it drew.
    run: Option<Runner>,
    live: bool,
    /// Each line, its colour, and the program's line it's about (a click goes there).
    lines: Vec<(String, u32, Option<u32>)>,
    /// Rows scrolled back from the newest.
    back: usize,
    /// The keys a running program that draws has been told are down: each key's own
    /// number, and the name the program knows it by.
    held: Vec<((bool, u8), String)>,
    /// (The last key's number began with the mark of the keys added to keyboards later:
    /// the arrows among them.)
    extended: bool,
    /// The question being answered (its last line: the others are among the lines), what's
    /// been typed in answer, and where in it the next letter goes.
    asking: Option<String>,
    typed: Vec<char>,
    cur: usize,
    /// An answer has been handed over, and the program hasn't had its turn since (the keys
    /// are still its own until it has).
    sent: bool,
    /// An app's window: the line being typed on (its number), what's on it and where the
    /// next letter goes; and how far down the window is scrolled.
    field: Option<u32>,
    field_text: Vec<char>,
    field_cur: usize,
    scrolled: i32,
    /// Which of the window's menus is let down; where the pointer last was; and, for each
    /// list to pick from that has more words than it shows, the first one shown.
    menu_open: Option<usize>,
    pointer_at: (i32, i32),
    pick_first: Vec<(u32, usize)>,
    /// Where each such list was last drawn, with its number and how many words it has
    /// (for the wheel).
    picks: core::cell::RefCell<Vec<(Rect, u32, usize)>>,
    /// The window has been shown before (the first time, its first line to type on is
    /// made ready for typing).
    seen_window: bool,
    /// How the program ended, if it ended in a turn nobody was told about (`settle`).
    late_end: Option<Result<(), Stopped>>,
    /// The thing being typed on is a box of several lines: how many it shows (0: a line).
    /// The first of its lines shown, and how wide its inside was when last drawn.
    field_lines: u32,
    page_top: core::cell::Cell<usize>,
    page_wide: core::cell::Cell<i32>,
    /// How wide each letter met so far is (a box's lines are broken by them).
    letter_wide: core::cell::RefCell<alloc::collections::BTreeMap<char, i32>>,
    /// A slider's knob being slid, and a canvas the pointer went down on.
    sliding: Option<Sliding>,
    holding: Option<Holding>,
    /// What's been done to the window that the app hasn't been told yet (it takes one
    /// thing at a time): told in this order, as it comes back to its window.
    todo: alloc::collections::VecDeque<Event>,
    /// Theos asked for the app to be opened at one of its things (its place in the app's
    /// list): told the app once its window says what that does (`opened place does`).
    opened: Option<i64>,
    /// Which of the app's windows the things above are about just now (0: its first; the
    /// others' are put by in `others` meanwhile, and the first's while another is seen to).
    which: u32,
    others: Vec<Pane>,
    /// The app's other windows as Theos shows them, each a window of the desktop's; and
    /// those the person has closed that the app hasn't stopped showing yet (not asked for
    /// again meanwhile).
    leaves: Vec<Leaf>,
    shut: Vec<u32>,
    /// How many times a program that's stepped through had stopped at a line when that
    /// was last looked at.
    halts: u32,
    /// The room a canvas that fills the app's window had when the window was last drawn
    /// (nothing across: there's no such canvas, or it hasn't been drawn yet).
    room: core::cell::Cell<(u32, u32)>,
    /// The app has a window of the desktop's to itself (opened from the menu, not run
    /// under a program's text): the whole of the place is its window, however big the
    /// person makes it, and Esc is a key like any other, which the app hears of if it says
    /// what keys do.
    pub own_window: bool,
    /// How many halves of a pixel a dot was when the app last drew its canvases
    /// (`theos_app::scale`).
    scale: u32,
}

/// One of an app's other windows as Theos shows it: which of them, the title and size last
/// asked for, its picture (made once Theos says how big its inside is), and whether that
/// wants drawing again.
struct Leaf {
    which: u32,
    title: String,
    size: (u32, u32),
    picture: Option<Canvas>,
    /// How wide and tall its inside is as things are laid out (the picture has more pixels
    /// than that at a larger size of things: `Canvas::with_scale`).
    inside: (i32, i32),
    stale: bool,
}

impl Stage {
    pub fn new() -> Stage {
        Stage { run: None, live: false, lines: Vec::new(), back: 0, held: Vec::new(), extended: false, asking: None, typed: Vec::new(), cur: 0, sent: false, field: None, field_text: Vec::new(), field_cur: 0, scrolled: 0, menu_open: None, pointer_at: (0, 0), pick_first: Vec::new(), picks: core::cell::RefCell::new(Vec::new()), seen_window: false, late_end: None, field_lines: 0, page_top: core::cell::Cell::new(0), page_wide: core::cell::Cell::new(200), letter_wide: Default::default(), sliding: None, holding: None, todo: Default::default(), opened: None, which: 0, others: Vec::new(), leaves: Vec::new(), shut: Vec::new(), halts: 0, room: core::cell::Cell::new((0, 0)), own_window: false, scale: theos_app::scale() }
    }

    /// What's kept about the window being seen to, changed places with what's put by for
    /// the app's `k`-th other window.
    fn exchange(&mut self, k: usize) {
        use core::mem::swap;
        while self.others.len() <= k {
            let pane = Pane::default();
            pane.page_wide.set(200);
            self.others.push(pane);
        }
        let p = &mut self.others[k];
        swap(&mut self.field, &mut p.field);
        swap(&mut self.field_text, &mut p.field_text);
        swap(&mut self.field_cur, &mut p.field_cur);
        swap(&mut self.field_lines, &mut p.field_lines);
        swap(&mut self.page_top, &mut p.page_top);
        swap(&mut self.page_wide, &mut p.page_wide);
        swap(&mut self.scrolled, &mut p.scrolled);
        swap(&mut self.menu_open, &mut p.menu_open);
        swap(&mut self.pointer_at, &mut p.pointer_at);
        swap(&mut self.pick_first, &mut p.pick_first);
        swap(&mut self.picks, &mut p.picks);
        swap(&mut self.seen_window, &mut p.seen_window);
        swap(&mut self.sliding, &mut p.sliding);
        swap(&mut self.holding, &mut p.holding);
    }

    /// Something done with one of the app's windows as the one being seen to (0: the first).
    fn with<R>(&mut self, which: u32, f: impl FnOnce(&mut Stage) -> R) -> R {
        if which == 0 || which > 7 {
            return f(self);
        }
        self.exchange(which as usize - 1);
        self.which = which;
        let r = f(self);
        self.which = 0;
        self.exchange(which as usize - 1);
        r
    }

    // ---- an app's other windows: each a window of its own on the desktop ---------------------

    /// The app's other windows, as it last described them: which, its title, and how big
    /// it asks to be.
    pub fn others(&self) -> Vec<(u32, String, (u32, u32))> {
        self.run
            .as_ref()
            .and_then(|run| {
                run.with_window(|w| {
                    w.inside.iter().filter_map(|t| match t {
                        Widget::Window(title, size, _, _, which) => Some((*which, String::from(title.as_str()), *size)),
                        _ => None,
                    }).collect()
                })
            })
            .unwrap_or_default()
    }

    /// The app's other windows as it describes them now, asked of Theos: a new one opened,
    /// one it no longer shows closed, a changed title or size passed on. (One the person
    /// has just closed isn't asked for again while the app still shows it: it's about to
    /// hear, and stop.)
    fn see_to_leaves(&mut self) {
        let now = if self.live { self.others() } else { Vec::new() };
        self.shut.retain(|which| now.iter().any(|n| n.0 == *which));
        let gone: Vec<u32> = self.leaves.iter().filter(|o| !now.iter().any(|n| n.0 == o.which)).map(|o| o.which).collect();
        for which in gone {
            theos_app::leaf::close(which as u8);
            self.leaves.retain(|o| o.which != which);
            if let Some(pane) = self.others.get_mut(which as usize - 1) {
                *pane = Pane::default();
                pane.page_wide.set(200);
            }
        }
        for (which, title, size) in now {
            if self.shut.contains(&which) || !(1..=7).contains(&which) {
                continue;
            }
            match self.leaves.iter_mut().find(|o| o.which == which) {
                Some(o) => {
                    if o.size != size {
                        theos_app::leaf::open(which as u8, &title, size.0, size.1);
                    } else if o.title != title {
                        theos_app::leaf::title(which as u8, &title);
                    }
                    (o.title, o.size, o.stale) = (title, size, true);
                }
                None => {
                    if theos_app::leaf::open(which as u8, &title, size.0, size.1) {
                        self.leaves.push(Leaf { which, title, size, picture: None, inside: (0, 0), stale: true });
                    }
                }
            }
        }
    }

    /// Those of them that want it drawn again, and handed to Theos.
    fn draw_leaves(&mut self) {
        for k in 0..self.leaves.len() {
            if !self.leaves[k].stale {
                continue;
            }
            let Some(mut c) = self.leaves[k].picture.take() else { continue };
            let which = self.leaves[k].which;
            let (wide, tall) = self.leaves[k].inside;
            let r = Rect::new(0, 0, wide, tall);
            c.reset_clip();
            c.fill_rect(0, 0, r.w, r.h, rgb(255, 255, 255));
            self.with(which, |me| me.draw_window(&mut c, r));
            theos_app::leaf::present(which as u8, &c);
            self.leaves[k].picture = Some(c);
            self.leaves[k].stale = false;
        }
    }

    /// Something happened in one of them (`theos_app::App::leaf`: which window, and the
    /// event's kind and numbers; for a key, what it types). True: the first window wants
    /// drawing again.
    pub fn leaf(&mut self, window: u8, kind: u32, a: i32, b: i32, c: i32, key: Option<Key>) -> bool {
        use theos_app::abi::event;
        let which = window as u32;
        // (Closed for a window that never opened: Theos had none free. It's asked for
        // again only when the app next changes what it shows.)
        let Some(k) = self.leaves.iter().position(|o| o.which == which) else { return false };
        let place = match self.leaves[k].picture {
            Some(_) => Rect::new(0, 0, self.leaves[k].inside.0, self.leaves[k].inside.1),
            None => Rect::new(0, 0, 0, 0),
        };
        match kind {
            // (Its inside is `a` by `b`; at a larger size of things `c` says how many halves
            // of a pixel each of those is, and the picture is made that much bigger.)
            event::SIZE => {
                let (wide, tall, scale) = (a.clamp(1, 8192) as usize, b.clamp(1, 8192) as usize, c.clamp(2, 8) as usize);
                self.leaves[k].inside = (wide as i32, tall as i32);
                self.leaves[k].picture = Some(if scale == 2 { Canvas::new(wide, tall) } else { Canvas::with_scale((wide * scale + 1) / 2, (tall * scale + 1) / 2, scale as u32) });
            }
            event::PRESS if c == 1 => self.with(which, |me| me.press_window(a, b, place)),
            event::MOVE if c != 0 => self.with(which, |me| {
                me.on_drag(a, b, place);
            }),
            event::MOVE => self.with(which, |me| me.pointer_at = (a, b)),
            event::RELEASE => self.with(which, |me| me.on_release()),
            event::WHEEL => self.with(which, |me| me.wheel_window((-a).clamp(-127, 127) as i8)),
            event::KEY => {
                if a as u8 & 0x80 == 0 {
                    self.with(which, |me| {
                        if me.field.is_some() || matches!(key, Some(Key::Tab | Key::Enter)) {
                            me.type_in_window(key);
                        }
                    });
                }
            }
            event::CLOSE => {
                // (The person closed it: it's gone, and the app is told.)
                self.leaves.remove(k);
                self.shut.push(which);
                self.other_closed(which);
                theos_app::frame_in(1);
                return true;
            }
            _ => return false,
        }
        self.leaves[k].stale = true;
        self.draw_leaves();
        theos_app::frame_in(1);
        true
    }

    /// The person closed one of them: the app is told (the truth it's shown by is false).
    fn other_closed(&mut self, which: u32) {
        let id = self.run.as_ref().and_then(|run| {
            run.with_window(|w| {
                w.inside.iter().find_map(|t| match t {
                    Widget::Window(_, _, _, id, n) if *n == which => Some(*id),
                    _ => None,
                })
            })
            .flatten()
        });
        if let Some(id) = id {
            self.send(Event::Shut(id));
        }
        if let Some(pane) = self.others.get_mut(which as usize - 1) {
            *pane = Pane::default();
            pane.page_wide.set(200);
        }
    }

    /// How wide a letter is (remembered).
    fn wide_of(&self, c: char) -> i32 {
        let mut known = self.letter_wide.borrow_mut();
        if let Some(w) = known.get(&c) {
            return *w;
        }
        let mut one = [0u8; 4];
        let w = text_width(c.encode_utf8(&mut one), Size::Small, false);
        if known.len() < 4000 {
            known.insert(c, w);
        }
        w
    }

    /// The lines a box of several lines shows `text` in, `wide` dots across.
    fn page_lines(&self, text: &[char], wide: i32) -> Vec<(usize, usize)> {
        wrapped(text, wide.max(20), &mut |c| self.wide_of(c))
    }

    /// Something done to the window, for the app: told now if it's waiting at its window
    /// with nothing before this, else in its turn (`tick`). A knob slid or the pointer
    /// moved again before the app heard of the last time takes that one's place.
    fn send(&mut self, event: Event) {
        let again = match (self.todo.back(), &event) {
            (Some(Event::Slid(a, _)), Event::Slid(b, _)) | (Some(Event::PressedAt(a, ..)), Event::PressedAt(b, ..)) => a == b,
            _ => false,
        };
        if again {
            self.todo.pop_back();
        }
        // (The wheel turned again before the app heard of it: the steps added up.)
        let event = match (self.todo.back(), event) {
            (Some(&Event::Scrolled(a, _, _, before)), Event::Scrolled(b, x, y, steps)) if a == b => {
                self.todo.pop_back();
                Event::Scrolled(b, x, y, (before + steps).clamp(-1000, 1000))
            }
            (_, event) => event,
        };
        self.todo.push_back(event);
        if self.todo.len() > 64 {
            self.todo.pop_front();
        }
        self.pass();
        theos_app::frame_in(1);
    }

    /// The next thing done to the window handed to the app, if it's waiting for one.
    fn pass(&mut self) {
        // (Opened at one of its things: told once the window says what that does.)
        if let (true, Some(place)) = (self.live, self.opened) {
            if let Some(id) = self.run.as_ref().and_then(|run| run.with_window(|w| opened_heard(&w.inside))).flatten() {
                self.opened = None;
                self.todo.push_back(Event::Opened(id, place));
            }
        }
        if let (true, Some(run)) = (self.live, &mut self.run) {
            if run.at_window() {
                if let Some(event) = self.todo.pop_front() {
                    run.did(event);
                }
            }
        }
    }

    /// The program is going (running, or its last notes still playing).
    pub fn live(&self) -> bool {
        self.live
    }

    pub fn has_picture(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.paper().is_some())
    }

    /// The program is waiting for something to be typed.
    pub fn asking(&self) -> bool {
        self.live && self.asking.is_some()
    }

    /// The program is an app, and its window is here.
    pub fn has_window(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.with_window(|_| ()).is_some())
    }

    /// The size the app's window asks for.
    pub fn window_size(&self) -> Option<(u32, u32)> {
        self.run.as_ref().and_then(|r| r.with_window(|w| w.size))
    }

    /// The window's title, as the app has it now.
    pub fn window_title(&self) -> Option<String> {
        self.run.as_ref().and_then(|r| r.with_window(|w| w.title.clone()))
    }

    /// The keys are the program's now (it draws, it has asked something, or it's an app):
    /// not while it's stopped at a line.
    pub fn wants_keys(&self) -> bool {
        self.live && !self.halted() && (self.asking.is_some() || self.sent || self.has_picture() || self.has_window())
    }

    // ---- a program that's stepped through ----------------------------------------------------

    /// The program just started (made to be stepped through) is to be: stopped at its
    /// first line (`Go::Into`), or at the first of the marked lines it comes to
    /// (`Go::On`; `marks`: lines of the program's own file).
    pub fn step(&mut self, first: Go, marks: &[u32]) {
        if let Some(run) = &mut self.run {
            run.step(first, marks);
        }
    }

    /// It's stopped at a line, waiting to be told how to go on.
    pub fn halted(&self) -> bool {
        self.live && self.run.as_ref().is_some_and(|r| r.halted())
    }

    /// Where it's stopped, and what's to be seen there.
    pub fn with_halt<R>(&self, look: impl FnOnce(&Halt) -> R) -> Option<R> {
        self.run.as_ref().filter(|_| self.live).and_then(|r| r.with_halt(look))
    }

    /// How it goes on. (Said while it's going: `Go::Into` stops it at the next line it
    /// comes to.)
    pub fn go(&mut self, how: Go) {
        if let (true, Some(run)) = (self.live, &mut self.run) {
            if run.halted() {
                run.go(how);
            } else {
                run.stop_soon(how);
            }
            theos_app::frame_in(1);
        }
    }

    /// The lines it's to stop at are these from now on.
    pub fn set_marks(&mut self, marks: &[u32]) {
        if let Some(run) = &mut self.run {
            run.set_marks(marks);
        }
    }

    /// A line of words (not the program's own: what's wrong with it, say).
    pub fn line(&mut self, text: String, colour: u32, about: Option<u32>) {
        self.lines.push((text, colour, about));
        if self.lines.len() > KEPT {
            let over = self.lines.len() - KEPT;
            self.lines.drain(..over);
        }
    }

    /// The program last run, stopped if it's going, and put away with its words and its
    /// picture.
    pub fn forget(&mut self) {
        if let Some(mut old) = self.run.take() {
            if self.live {
                old.finish();
            }
        }
        self.live = false;
        self.held.clear();
        self.lines.clear();
        self.back = 0;
        self.asking = None;
        self.sent = false;
        self.typed.clear();
        self.cur = 0;
        self.field = None;
        self.field_lines = 0;
        self.page_top.set(0);
        self.sliding = None;
        self.holding = None;
        self.todo.clear();
        self.others.clear();
        self.which = 0;
        self.shut.clear();
        for leaf in self.leaves.drain(..) {
            theos_app::leaf::close(leaf.which as u8);
        }
        self.field_text.clear();
        self.field_cur = 0;
        self.scrolled = 0;
        self.seen_window = false;
        self.halts = 0;
        self.room.set((0, 0));
    }

    /// A checked program started (`name`: what it's called, which names the folder it
    /// keeps things in).
    pub fn start(&mut self, code: Code, name: &str) {
        self.start_keeping(code, name, &[]);
    }

    /// The same for one of Theos's own apps, which keeps these files where Theos keeps its
    /// own (`Runner::keep_with_theos`).
    pub fn start_keeping(&mut self, code: Code, name: &str, theirs: &'static [&'static str]) {
        self.start_used(code, name, theirs, None);
    }

    /// The same, and the app is being used rather than tried out (`as_it_was`): what it
    /// remembers is kept as the person uses it, and it starts as it was (`Runner::
    /// keep_as_it_was`; the file of the person's own it's kept in, for one of Theos's own
    /// apps, else the program's own folder).
    pub fn start_used(&mut self, code: Code, name: &str, theirs: &'static [&'static str], as_it_was: Option<Option<String>>) {
        self.forget();
        let mut run = Runner::new(code, name);
        run.allow_windows();
        if !theirs.is_empty() {
            run.keep_with_theos(theirs);
        }
        if let Some(own) = as_it_was {
            run.keep_as_it_was(own);
        }
        self.run = Some(run);
        self.live = true;
        theos_app::frame_in(1);
    }

    /// Theos says the files it keeps for the program may have changed.
    pub fn files_changed(&mut self) {
        if let Some(run) = &mut self.run {
            run.files_changed();
        }
    }

    /// Ask the program to stop (it does within a turn or two). An app waiting at its
    /// window is told the window was closed, which is how an app ends.
    pub fn stop(&mut self) {
        if let Some(run) = &mut self.run {
            if run.at_window() {
                run.did(Event::Closed);
            } else {
                run.stop();
            }
        }
        if self.live {
            theos_app::frame_in(1);
        }
    }

    /// A little more of the program (every frame while it's going).
    pub fn tick(&mut self) -> Turn {
        if let Some(ended) = self.late_end.take() {
            return Turn { redraw: true, ended: Some(ended), halted: false };
        }
        // A canvas that fills the window has more room, or less, than the app last drew
        // it for: the app is told, and draws it again.
        let (wide, tall) = self.room.get();
        if wide > 0 && self.live && self.run.as_mut().is_some_and(|run| run.set_room(wide, tall)) {
            self.send(Event::Sized);
        }
        // The same when the size of everything on the screen has changed (Settings > Size):
        // its canvases' pictures were made for the pixels a dot was before.
        let scale = theos_app::scale();
        if core::mem::replace(&mut self.scale, scale) != scale && self.live && self.has_window() {
            self.send(Event::Sized);
        }
        self.pass();
        if !self.todo.is_empty() {
            theos_app::frame_in(1);
        }
        let turn = self.turn();
        // (The app's other windows follow what it shows now, each drawn when that changes.)
        if turn.redraw || turn.ended.is_some() || (!self.leaves.is_empty() && !self.live) {
            self.see_to_leaves();
        }
        self.draw_leaves();
        turn
    }

    /// Before something is done to an app's window: the app is given the turns it needs to
    /// take in what was done last and describe its window again, so that what's done now
    /// is done to the window as it is (a key pressed a moment after another mustn't be
    /// lost, nor a press land on the button that was there before). False: the app is busy
    /// (or over), and what was done is let go.
    fn settle(&mut self) -> bool {
        for _ in 0..12 {
            match &self.run {
                Some(run) if self.live => {
                    // (Whatever it hasn't been told yet comes first.)
                    if run.at_window() && self.todo.is_empty() {
                        return true;
                    }
                }
                _ => return false,
            }
            self.pass();
            let turn = self.turn();
            if turn.ended.is_some() {
                self.late_end = turn.ended;
                theos_app::frame_in(1);
                return false;
            }
        }
        false
    }

    /// The line being typed on in the window being seen to, kept in step with what the app
    /// says is on it now.
    fn sync_field(&mut self) {
        let which = self.which;
        let Some(run) = &self.run else { return };
        let fields = run.with_window(|w| {
            fn fields(things: &[Widget], out: &mut Vec<(u32, String, u32)>) {
                for t in things {
                    match t {
                        Widget::Column(inside) | Widget::Row(inside) | Widget::Dialog(_, inside) => fields(inside, out),
                        Widget::Field(_, now, id, lines) => out.push((*id, String::from(now.as_str()), *lines)),
                        _ => {}
                    }
                }
            }
            let mut out = Vec::new();
            fields(inside_of(w, which), &mut out);
            out
        });
        if let Some(fields) = fields {
            if !self.seen_window {
                self.seen_window = true;
                self.field = fields.first().map(|f| f.0);
                self.field_cur = usize::MAX;
            }
            match self.field.and_then(|id| fields.iter().find(|f| f.0 == id)) {
                Some((_, now, lines)) => {
                    if self.field_text.iter().collect::<String>() != *now {
                        self.field_text = now.chars().collect();
                        self.field_cur = self.field_text.len();
                    }
                    self.field_cur = self.field_cur.min(self.field_text.len());
                    self.field_lines = if *lines > 1 { *lines } else { 0 };
                }
                None => self.field = None,
            }
        }
    }

    fn turn(&mut self) -> Turn {
        let (true, Some(run)) = (self.live, &mut self.run) else { return Turn { redraw: false, ended: None, halted: false } };
        let going = run.turn(10);
        self.sent = false;
        let (lost, lines) = run.take();
        let ended = if going { None } else { Some(run.ended().unwrap_or(Ok(()))) };
        let drew = run.take_fresh();
        let has_picture = run.paper().is_some();
        let question = run.asking();
        let next = run.next_in();
        // (Stopped at a line since it was last looked at?)
        let halted = core::mem::replace(&mut self.halts, run.halts()) != run.halts();
        // An app's windows, described afresh: what's on the line being typed on in each is
        // the app's to say (a button may have emptied it); the first time, a window's first
        // line to type on is made ready.
        if drew {
            for which in 0..=self.others.len() as u32 {
                self.with(which, |me| me.sync_field());
            }
        }
        let mut said = lost > 0 || !lines.is_empty() || ended.is_some();
        if lost > 0 {
            self.line(format!("... ({} lines went by)", lost), DIM, None);
        }
        for l in lines {
            self.line(l, INK, None);
        }
        // A question: all of it but its last line goes among the lines, and the last is
        // what the answer is typed after.
        match (question, self.asking.is_some()) {
            (Some(q), false) => {
                let mut parts: Vec<&str> = q.split('\n').collect();
                let last = parts.pop().unwrap_or("");
                for p in parts {
                    self.line(String::from(p), INK, None);
                }
                self.asking = Some(if last.is_empty() || last.ends_with(' ') { String::from(last) } else { format!("{} ", last) });
                self.typed.clear();
                self.cur = 0;
                self.held.clear();
                said = true;
            }
            (None, true) => {
                self.asking = None;
                said = true;
            }
            _ => {}
        }
        match &ended {
            Some(Ok(())) if !has_picture || !self.lines.is_empty() => self.line(String::from("(it ran to its end)"), DIM, None),
            Some(Ok(())) => {}
            Some(Err(s)) if s.message == "stopped" => self.line(String::from("Stopped."), BAD, None),
            // (A click goes to the line, if it's in the program itself and not a file it uses.)
            Some(Err(s)) if s.line > 0 => self.line(format!("Stopped at {}: {}", crate::bravorun::place(&s.file, s.line), s.message), BAD, s.file.is_none().then_some(s.line)),
            Some(Err(s)) => self.line(format!("Stopped: {}", s.message), BAD, None),
            None => {}
        }
        if said {
            self.back = 0;
        }
        if going {
            if next > 0 {
                theos_app::frame_in(next);
            }
        } else {
            // (The program is kept, for the picture it drew.)
            self.live = false;
            self.held.clear();
            self.asking = None;
        }
        Turn { redraw: said || drew || !going || halted, ended, halted }
    }

    // ---- where things are ------------------------------------------------------------------

    /// Where the words go, and (if the program draws, or is an app) where the picture or
    /// the window can.
    fn parts(&self, r: Rect) -> (Rect, Option<Rect>) {
        if !self.has_picture() && !self.has_window() {
            return (r, None);
        }
        // (No words yet: the picture has the place to itself.)
        if self.lines.is_empty() && self.asking.is_none() {
            return (Rect::new(r.x, r.y, 0, 0), Some(r));
        }
        let words = (r.w * 32 / 100).clamp(220, 420).min(r.w / 2);
        (Rect::new(r.x + r.w - words, r.y, words, r.h), Some(Rect::new(r.x, r.y, r.w - words - 12, r.h)))
    }

    /// Where the picture is shown in its place (centred, fitted), and its own size.
    fn shown(&self, place: Rect) -> Option<(Rect, usize, usize)> {
        let (w, h) = self.run.as_ref()?.paper()?;
        let (wide, tall) = (place.w.max(1) as usize, place.h.max(1) as usize);
        let times = (wide / w).min(tall / h).min(4);
        let (sw, sh) = if times >= 1 {
            (w * times, h * times)
        } else if w * tall > h * wide {
            (wide, (h * wide / w).max(1))
        } else {
            ((w * tall / h).max(1), tall)
        };
        Some((Rect::new(place.x + (place.w - sw as i32) / 2, place.y + (place.h - sh as i32) / 2, sw as i32, sh as i32), w, h))
    }

    /// The rows of words that fit, the oldest first: the newest at the bottom, long lines
    /// carrying on underneath themselves, and last the line being typed, if there is one.
    fn rows(&self, words: Rect) -> Vec<Row> {
        let most = (words.h / ROW).max(1) as usize;
        let cols = (words.w / mono_width(LETTERS)).max(10) as usize;
        let mut shown: Vec<Row> = Vec::new();
        let mut skip = self.back;
        if let Some(q) = self.asking.as_ref().filter(|_| self.live) {
            let question = q.chars().count();
            let all: Vec<char> = q.chars().chain(self.typed.iter().copied()).collect();
            let caret = question + self.cur;
            for k in (0..(all.len() + 1).div_ceil(cols).max(1)).rev() {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                if shown.len() >= most {
                    break;
                }
                let from = k * cols;
                shown.push(Row {
                    chars: all.iter().skip(from).take(cols).copied().collect(),
                    colour: INK,
                    about: None,
                    question: question.saturating_sub(from).min(cols),
                    caret: (caret >= from && caret < from + cols).then(|| caret - from),
                });
            }
        }
        'lines: for (text, colour, about) in self.lines.iter().rev() {
            let chars: Vec<char> = text.chars().collect();
            for k in (0..chars.len().div_ceil(cols).max(1)).rev() {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                if shown.len() >= most {
                    break 'lines;
                }
                shown.push(Row { chars: chars.iter().skip(k * cols).take(cols).copied().collect(), colour: *colour, about: *about, question: 0, caret: None });
            }
        }
        shown.reverse();
        shown
    }

    // ---- the picture of it -------------------------------------------------------------------

    /// Where an app's window is in its place: the size it asks for, or as much of that
    /// as there's room for.
    fn window_place(&self, place: Rect) -> Option<Rect> {
        // (One of the app's other windows has a window of the desktop's to itself.)
        if self.which != 0 {
            return self.run.as_ref()?.with_window(|_| place);
        }
        let (w, h) = self.run.as_ref()?.with_window(|w| w.size)?;
        if self.own_window {
            return Some(place);
        }
        // (As big as it asks, or as its place if that's about the same or smaller: a
        // window made the size the app asked for is all the app's.)
        let fit = |want: i32, room: i32| if want + 24 >= room { room } else { want.max(80) };
        let (w, h) = (fit(w as i32, place.w), fit(h as i32, place.h));
        Some(Rect::new(place.x + (place.w - w) / 2, place.y + (place.h - h) / 2, w, h))
    }

    /// The things in an app's window, each with its place (scrolled as the window is).
    fn laid<'a>(&self, inside: &'a [Widget], at: Rect) -> Vec<(Rect, &'a Widget)> {
        let mut out = Vec::new();
        let mut bar = Vec::new();
        menus(inside, &mut bar);
        // A canvas that fills the window. Alone, it has the whole of the window's inside,
        // edge to edge. With other things, it's as wide as they may be and as tall as
        // they leave room for (and nothing scrolls: the canvas is what gives).
        let top = if bar.is_empty() { 0 } else { MENU };
        let things: Vec<&'a Widget> = inside.iter().filter(|w| placed(w)).collect();
        if let (Some(k), 0) = (things.iter().position(|w| filling(w)), self.which) {
            if things.len() == 1 {
                out.push((Rect::new(at.x, at.y + top, at.w.max(16), (at.h - top).max(16)), things[0]));
                return out;
            }
            let room = (at.w - 2 * EDGE).max(16);
            let mut scratch = Vec::new();
            let others: i32 = things.iter().enumerate().filter(|(j, _)| *j != k).map(|(_, w)| lay(w, 0, 0, room, &mut scratch)).sum::<i32>() + GAP * (things.len() as i32 - 1);
            let tall = (at.h - top - 2 * EDGE - others).max(40);
            let mut y = at.y + EDGE + top;
            for (j, thing) in things.iter().enumerate() {
                if j > 0 {
                    y += GAP;
                }
                if j == k {
                    out.push((Rect::new(at.x + EDGE, y, room, tall), *thing));
                    y += tall;
                } else {
                    y += lay(thing, at.x + EDGE, y, room, &mut out);
                }
            }
            return out;
        }
        let mut y = at.y + EDGE - self.scrolled + if bar.is_empty() { 0 } else { MENU };
        for (k, thing) in inside.iter().filter(|w| placed(w)).enumerate() {
            if k > 0 {
                y += GAP;
            }
            y += lay(thing, at.x + EDGE, y, at.w - 2 * EDGE, &mut out);
        }
        out
    }

    /// The names on the window's bar of menus, each with its place and its items.
    fn bar<'a>(&self, inside: &'a [Widget], at: Rect) -> Vec<(Rect, &'a str, &'a [Widget])> {
        let mut all = Vec::new();
        menus(inside, &mut all);
        let mut x = at.x + 6;
        all.into_iter()
            .map(|(name, items)| {
                let wide = text_width(name, Size::Small, false) + 20;
                let place = Rect::new(x, at.y, wide, MENU);
                x += wide;
                (place, name, items)
            })
            .collect()
    }

    /// The menu that's let down: its place, and each of its items with its own.
    fn let_down<'a>(&self, inside: &'a [Widget], at: Rect) -> Option<(Rect, Vec<(Rect, &'a str, u32)>)> {
        let bar = self.bar(inside, at);
        let (place, _, items) = *bar.get(self.menu_open?)?;
        let words: Vec<(&str, u32)> = items.iter().filter_map(|i| if let Widget::Button(w, id) = i { Some((w.as_str(), *id)) } else { None }).collect();
        let wide = words.iter().map(|w| text_width(w.0, Size::Small, false)).max().unwrap_or(0) + 32;
        let panel = Rect::new(place.x.min(at.x + at.w - wide - 4).max(at.x + 2), at.y + MENU, wide.max(120), words.len() as i32 * MENU + 8);
        let rows = words.iter().enumerate().map(|(k, (w, id))| (Rect::new(panel.x + 4, panel.y + 4 + k as i32 * MENU, panel.w - 8, MENU), *w, *id)).collect();
        Some((panel, rows))
    }

    /// A dialog's place over the window, and what's in it with each thing's place.
    fn laid_dialog<'a>(&self, inside: &'a [Widget], at: Rect) -> Option<(Rect, &'a str, Vec<(Rect, &'a Widget)>)> {
        let (title, things) = dialog(inside)?;
        let likes = things.iter().filter(|w| placed(w)).map(wide).map(|w| w.0).max().unwrap_or(0);
        let room = likes.max(text_width(title, Size::Small, true)).clamp(200, (at.w - 2 * EDGE - 24).max(200));
        // (Laid out once to learn how tall it is, then where it goes.)
        let lay_at = |x: i32, y: i32| {
            let mut out = Vec::new();
            let mut at_y = y;
            for (k, thing) in things.iter().filter(|w| placed(w)).enumerate() {
                if k > 0 {
                    at_y += GAP;
                }
                at_y += lay(thing, x, at_y, room, &mut out);
            }
            (out, at_y - y)
        };
        let tall = lay_at(0, 0).1;
        let panel = Rect::new(at.x + (at.w - room - 2 * EDGE) / 2, at.y + ((at.h - tall - 44 - EDGE) / 2).max(MENU + 4), room + 2 * EDGE, tall + 44 + EDGE);
        let (things, _) = lay_at(panel.x + EDGE, panel.y + 44);
        Some((panel, title, things))
    }

    /// The first word a list to pick from shows (its words scrolled by the wheel).
    fn first_shown(&self, id: u32, words: usize) -> usize {
        let first = self.pick_first.iter().find(|p| p.0 == id).map_or(0, |p| p.1);
        first.min(words.saturating_sub(PICK_MOST))
    }

    /// One of a window's things drawn in its place.
    fn draw_thing(&self, c: &mut Canvas, r: Rect, thing: &Widget, pictures: &[crate::paper::Paper]) {
        match thing {
            Widget::Label(words) => {
                for (k, line) in theos_app::text::wrap_lines(words, r.w.max(40), 40).iter().enumerate() {
                    c.text(r.x, r.y + k as i32 * LINE + 1, line, Size::Small, false, INK);
                }
            }
            Widget::Button(words, _) => {
                c.round_rect(r.x, r.y, r.w, r.h, 8, if self.live { rgb(226, 231, 240) } else { rgb(238, 240, 244) });
                let words = crate::photos::ellipsize(words, r.w - 16, Size::Small, true);
                c.text_centered(r.x + r.w / 2, r.y + (r.h - 20) / 2, &words, Size::Small, true, if self.live { INK } else { DIM });
            }
            Widget::Field(words, now, id, lines) if *lines > 1 => {
                // A box of several lines: its words over it, its letters in lines broken
                // to fit, and where the next letter goes kept in sight.
                c.text(r.x, r.y + 1, words, Size::Small, false, INK);
                let (b, inner) = page_box(r, words);
                let on = self.live && self.field == Some(*id);
                c.round_rect(b.x, b.y, b.w, b.h, 7, if on { crate::gfx::accent() } else { rgb(186, 193, 205) });
                c.round_rect(b.x + 1, b.y + 1, b.w - 2, b.h - 2, 6, rgb(255, 255, 255));
                let text: Vec<char> = if on { self.field_text.clone() } else { now.chars().collect() };
                let rows = self.page_lines(&text, inner.w);
                let shows = (*lines as usize).max(1);
                let mut top = if on { self.page_top.get() } else { 0 };
                if on {
                    self.page_wide.set(inner.w);
                    let at = line_of(&rows, self.field_cur.min(text.len()));
                    top = top.min(at).max((at + 1).saturating_sub(shows)).min(rows.len().saturating_sub(shows));
                    self.page_top.set(top);
                }
                let outer = c.clip_rect();
                c.set_clip(both(inner, outer));
                for (k, (from, to)) in rows.iter().enumerate().skip(top).take(shows) {
                    let y = inner.y + (k - top) as i32 * LINE;
                    let line: String = text[*from..*to].iter().collect();
                    c.text(inner.x, y + 1, &line, Size::Small, false, INK);
                    if on && line_of(&rows, self.field_cur.min(text.len())) == k {
                        let before: String = text[*from..self.field_cur.min(text.len()).clamp(*from, *to)].iter().collect();
                        c.fill_rect(inner.x + text_width(&before, Size::Small, false), y + 2, 2, LINE - 4, crate::gfx::accent());
                    }
                }
                c.set_clip(outer);
                // (More lines than it shows: a mark at its side for where in them it is.)
                if rows.len() > shows {
                    let all = b.h - 8;
                    let bar = (all * shows as i32 / rows.len() as i32).max(12);
                    let at = (all - bar) * top as i32 / (rows.len() - shows).max(1) as i32;
                    c.round_rect(b.x + b.w - 6, b.y + 4 + at, 3, bar, 1, rgb(150, 158, 172));
                }
            }
            Widget::Slider(words, least, most, now, _, id) => {
                c.text(r.x, r.y + (r.h - 20) / 2, words, Size::Small, false, INK);
                let (from, to) = slider_line(r, words);
                let mid = r.y + r.h / 2;
                // (Where it's being slid to shows at once, before the app has answered.)
                let shown = self.sliding.filter(|s| s.id == *id).map_or(*now, |s| s.told);
                let part = if most != least { ((shown - least) / (most - least)).clamp(0.0, 1.0) } else { 0.0 };
                let knob = from + ((to - from) as f64 * part) as i32;
                c.round_rect(from, mid - 2, to - from, 4, 2, rgb(206, 212, 222));
                c.round_rect(from, mid - 2, (knob - from).max(0), 4, 2, if self.live { crate::gfx::accent() } else { rgb(170, 176, 188) });
                c.circle(knob, mid, KNOB, if self.live { crate::gfx::accent() } else { rgb(170, 176, 188) });
                c.circle(knob, mid, KNOB - 3, rgb(255, 255, 255));
            }
            Widget::Field(words, now, id, _) => {
                c.text(r.x, r.y + (r.h - 20) / 2, words, Size::Small, false, INK);
                let b = field_box(r, words);
                let on = self.live && self.field == Some(*id);
                c.round_rect(b.x, b.y, b.w, b.h, 7, if on { crate::gfx::accent() } else { rgb(186, 193, 205) });
                c.round_rect(b.x + 1, b.y + 1, b.w - 2, b.h - 2, 6, rgb(255, 255, 255));
                // (What's typed and not yet the app's is shown as typed.)
                let text: String = if on { self.field_text.iter().collect() } else { String::from(now.as_str()) };
                let inner = Rect::new(b.x + 8, b.y + 2, b.w - 16, b.h - 4);
                let caret = if on { text_width(&self.field_text.iter().take(self.field_cur).collect::<String>(), Size::Small, false) } else { 0 };
                // (Long words slide left so the place being typed at stays in sight.)
                let slide = (caret - inner.w + 4).max(0);
                let outer = c.clip_rect();
                c.set_clip(both(inner, outer));
                c.text(inner.x - slide, b.y + (b.h - 20) / 2, &text, Size::Small, false, INK);
                if on {
                    c.fill_rect(inner.x - slide + caret, b.y + 7, 2, b.h - 14, crate::gfx::accent());
                }
                c.set_clip(outer);
            }
            Widget::Tick(words, ticked, _) => {
                let y = r.y + (r.h - BOX) / 2;
                c.round_rect(r.x, y, BOX, BOX, 5, if *ticked { crate::gfx::accent() } else { rgb(150, 158, 172) });
                if *ticked {
                    c.line_thick(r.x + 5, y + 10, r.x + 9, y + 14, 3, rgb(255, 255, 255));
                    c.line_thick(r.x + 9, y + 14, r.x + 15, y + 6, 3, rgb(255, 255, 255));
                } else {
                    c.round_rect(r.x + 2, y + 2, BOX - 4, BOX - 4, 3, rgb(255, 255, 255));
                }
                c.text(r.x + BOX + 8, r.y + (r.h - 20) / 2, words, Size::Small, false, INK);
            }
            Widget::Pick(words, chosen, id) => {
                c.round_rect(r.x, r.y, r.w, r.h, 7, rgb(186, 193, 205));
                c.round_rect(r.x + 1, r.y + 1, r.w - 2, r.h - 2, 6, rgb(255, 255, 255));
                let first = self.first_shown(*id, words.len());
                for (k, word) in words.iter().enumerate().skip(first).take(PICK_MOST) {
                    let row = Rect::new(r.x + 2, r.y + 1 + (k - first) as i32 * PICK_ROW, r.w - 4, PICK_ROW);
                    let picked = k as i64 + 1 == *chosen;
                    if picked {
                        c.round_rect(row.x, row.y + 1, row.w, row.h - 2, 5, crate::gfx::accent());
                    }
                    let word = crate::photos::ellipsize(word, row.w - 16, Size::Small, false);
                    c.text(row.x + 8, row.y + (PICK_ROW - 20) / 2, &word, Size::Small, false, if picked { rgb(255, 255, 255) } else { INK });
                }
                // (More than it shows: a mark at its side for where in them it is.)
                if words.len() > PICK_MOST {
                    let all = r.h - 8;
                    let bar = (all * PICK_MOST as i32 / words.len() as i32).max(12);
                    let at = (all - bar) * first as i32 / (words.len() - PICK_MOST).max(1) as i32;
                    c.round_rect(r.x + r.w - 6, r.y + 4 + at, 3, bar, 1, rgb(150, 158, 172));
                    self.picks.borrow_mut().push((r, *id, words.len()));
                }
            }
            // A canvas that fills the window: its picture as it was drawn, dot for dot
            // (when the room has just changed, the app draws it again in a moment). And
            // how much room it has is noted, for the app to be told.
            Widget::Canvas(_, _, picture, held) if held.fills => {
                if self.room.get() != (r.w.max(1) as u32, r.h.max(1) as u32) {
                    self.room.set((r.w.max(1) as u32, r.h.max(1) as u32));
                    theos_app::frame_in(1);
                }
                c.fill_rect(r.x, r.y, r.w, r.h, rgb(255, 255, 255));
                if let Some(p) = pictures.get(*picture as usize) {
                    let before = c.clip_rect();
                    c.set_clip(both(r, before));
                    put_paper(c, p, r.x, r.y);
                    c.set_clip(before);
                }
            }
            Widget::Canvas(_, _, picture, _) => {
                c.fill_rect(r.x - 1, r.y - 1, r.w + 2, r.h + 2, rgb(196, 202, 212));
                match pictures.get(*picture as usize) {
                    Some(p) if p.size() == (r.w.max(0) as usize, r.h.max(0) as usize) => put_paper(c, p, r.x, r.y),
                    Some(p) => {
                        // (Not the room it asked for: fitted, at the window's own pixels.)
                        let d = c.device_rect(r);
                        let (px, w, h) = fitted(&p.canvas.px, p.canvas.w, p.canvas.h, d.w.max(1) as usize, d.h.max(1) as usize);
                        c.put_pixels_sharp(&px, w, h, r.x, r.y);
                    }
                    None => c.fill_rect(r.x, r.y, r.w, r.h, rgb(255, 255, 255)),
                }
            }
            _ => {}
        }
    }

    /// An app's window, drawn.
    fn draw_window(&self, c: &mut Canvas, place: Rect) {
        let (Some(at), Some(run)) = (self.window_place(place), &self.run) else { return };
        if at != place {
            c.fill_rect(at.x - 1, at.y - 1, at.w + 2, at.h + 2, rgb(196, 202, 212));
        }
        c.fill_rect(at.x, at.y, at.w, at.h, rgb(255, 255, 255));
        let before = c.clip_rect();
        c.set_clip(both(at, before));
        self.picks.borrow_mut().clear();
        run.with_window(|w| {
            for (r, thing) in self.laid(inside_of(w, self.which), at) {
                if r.y > at.y + at.h || r.y + r.h < at.y {
                    continue;
                }
                self.draw_thing(c, r, thing, &w.pictures);
            }
            // The bar of menus over the top, with the one that's let down.
            let bar = self.bar(inside_of(w, self.which), at);
            if !bar.is_empty() {
                c.fill_rect(at.x, at.y, at.w, MENU, rgb(244, 246, 250));
                c.fill_rect(at.x, at.y + MENU - 1, at.w, 1, rgb(214, 219, 228));
                for (k, (place, name, _)) in bar.iter().enumerate() {
                    if self.menu_open == Some(k) {
                        c.round_rect(place.x + 2, place.y + 3, place.w - 4, place.h - 7, 6, rgb(222, 228, 238));
                    }
                    c.text(place.x + 10, place.y + (MENU - 20) / 2, name, Size::Small, false, if self.live { INK } else { DIM });
                }
            }
            // A dialog over it all: what's under it greyed, and only it to be used.
            if let Some((panel, title, things)) = self.laid_dialog(inside_of(w, self.which), at) {
                c.fill_rect_alpha(at.x, at.y, at.w, at.h, rgb(40, 46, 58), 90);
                c.elevation(panel.x, panel.y, panel.w, panel.h, 12, 3);
                c.round_rect(panel.x, panel.y, panel.w, panel.h, 12, rgb(255, 255, 255));
                c.text(panel.x + EDGE, panel.y + 12, title, Size::Small, true, INK);
                for (r, thing) in things {
                    self.draw_thing(c, r, thing, &w.pictures);
                }
            }
            if let Some((panel, rows)) = self.let_down(inside_of(w, self.which), at) {
                c.elevation(panel.x, panel.y, panel.w, panel.h, 8, 2);
                c.round_rect(panel.x, panel.y, panel.w, panel.h, 8, rgb(255, 255, 255));
                for (row, words, _) in rows {
                    if row.contains(self.pointer_at.0, self.pointer_at.1) {
                        c.round_rect(row.x, row.y + 2, row.w, row.h - 4, 6, rgb(226, 231, 240));
                    }
                    c.text(row.x + 10, row.y + (MENU - 20) / 2, words, Size::Small, false, INK);
                }
            }
        });
        c.set_clip(before);
    }

    pub fn draw(&self, c: &mut Canvas, r: Rect) {
        let (words, picture) = self.parts(r);
        if let (Some(place), true) = (picture, self.has_window()) {
            self.draw_window(c, place);
        }
        // The picture, fitted to its place, with a thin line round it.
        if let (Some(place), Some(run), false) = (picture, &self.run, self.has_window()) {
            if let Some((at, wide, _)) = self.shown(place) {
                // (In the window's own pixels: the picture has them at a larger size of
                // things, and is put there as it is, or a whole number of times bigger.)
                let (d, scale) = (c.device_rect(at), c.scale);
                let room = (d.w.max(1) as usize, d.h.max(1) as usize);
                let fit = run.with_paper(|px, w, h, drawn_at| {
                    let times = at.w.max(0) as usize / wide.max(1);
                    if drawn_at != scale {
                        // (Drawn before the size of things was changed, and not since.)
                        (crate::paper::resized(px, w, h, room.0, room.1), room.0, room.1)
                    } else if times >= 1 {
                        fitted(px, w, h, w * times, h * times)
                    } else {
                        fitted(px, w, h, room.0, room.1)
                    }
                });
                if let Some((px, sw, sh)) = fit {
                    c.fill_rect(at.x - 1, at.y - 1, at.w + 2, at.h + 2, rgb(196, 202, 212));
                    c.put_pixels_sharp(&px, sw, sh, at.x, at.y);
                }
            }
        }
        if words.w <= 0 {
            return;
        }
        let cw = mono_width(LETTERS);
        let mut y = words.y;
        for row in self.rows(words) {
            for (i, ch) in row.chars.iter().enumerate() {
                if *ch != ' ' {
                    c.mono_char(words.x + i as i32 * cw, y, *ch, LETTERS, if i < row.question { GOOD } else { row.colour });
                }
            }
            if let Some(at) = row.caret {
                c.fill_rect(words.x + at as i32 * cw, y + LETTERS as i32 + 1, cw, 2, INK);
            }
            y += ROW;
        }
    }

    // ---- the pointer -------------------------------------------------------------------------

    /// The pointer at (x, y), told to a program that draws (in its paper's own dots). True
    /// if the pointer is on the picture.
    fn point(&mut self, x: i32, y: i32, r: Rect, down: Option<bool>) -> bool {
        let (_, Some(place)) = self.parts(r) else { return false };
        let Some((at, w, h)) = self.shown(place) else { return false };
        let inside = at.contains(x, y);
        if let Some(run) = &mut self.run {
            let px = ((x - at.x) as f64 + 0.5) * w as f64 / at.w.max(1) as f64;
            let py = ((y - at.y) as f64 + 0.5) * h as f64 / at.h.max(1) as f64;
            run.pointer(px, py, down.unwrap_or(false) && inside);
        }
        inside
    }

    /// A press on an app's window: a button pressed, a box ticked or unticked, a line
    /// chosen to type on.
    fn press_window(&mut self, x: i32, y: i32, place: Rect) {
        if !self.settle() {
            return;
        }
        let Some(at) = self.window_place(place) else { return };
        if !self.live || !at.contains(x, y) {
            return;
        }
        self.pointer_at = (x, y);
        enum Hit {
            Did(Event),
            Field(u32, String, i32),
            /// A box of several lines: its number, what's on it, how many lines it shows,
            /// and the room inside it.
            Page(u32, String, u32, Rect),
            Slide(Sliding),
            /// A canvas that wants to hear of the pointer after the press.
            Hold(Option<Event>, Holding),
            /// A menu's name on the bar (which), or nothing of a menu's while one is down.
            Menu(Option<usize>),
            Nothing,
        }
        let hit = self.run.as_ref().and_then(|run| {
            run.with_window(|w| {
                // A menu that's let down takes the press: one of its items, or it's put up.
                if let Some((_, rows)) = self.let_down(inside_of(w, self.which), at) {
                    if let Some((_, _, id)) = rows.iter().find(|row| row.0.contains(x, y)) {
                        return Hit::Did(Event::Pressed(*id));
                    }
                }
                let with_dialog = self.laid_dialog(inside_of(w, self.which), at);
                if with_dialog.is_none() {
                    if let Some(k) = self.bar(inside_of(w, self.which), at).iter().position(|m| m.0.contains(x, y)) {
                        return Hit::Menu(if self.menu_open == Some(k) { None } else { Some(k) });
                    }
                }
                if self.menu_open.is_some() {
                    return Hit::Menu(None);
                }
                // What can be used now: what's in the dialog, if there's one up.
                let things = match with_dialog {
                    Some((_, _, things)) => things,
                    None => self.laid(inside_of(w, self.which), at),
                };
                for (r, thing) in things {
                    if !r.contains(x, y) {
                        continue;
                    }
                    return match thing {
                        Widget::Button(_, id) => Hit::Did(Event::Pressed(*id)),
                        Widget::Tick(_, on, id) => Hit::Did(Event::Ticked(*id, !*on)),
                        Widget::Field(words, now, id, 1) => Hit::Field(*id, String::from(now.as_str()), field_box(r, words).x + 8),
                        Widget::Field(words, now, id, lines) => Hit::Page(*id, String::from(now.as_str()), *lines, page_box(r, words).1),
                        Widget::Slider(words, least, most, now, whole, id) => {
                            let mut slide = Sliding { id: *id, line: slider_line(r, words), range: (*least, *most), whole: *whole, told: *now };
                            slide.told = slide.at(x);
                            Hit::Slide(slide)
                        }
                        Widget::Pick(words, _, id) => {
                            let row = ((y - r.y - 1) / PICK_ROW).max(0) as usize + self.first_shown(*id, words.len());
                            if row < words.len() { Hit::Did(Event::Picked(*id, row as i64 + 1)) } else { Hit::Nothing }
                        }
                        // (Where on it, in its own dots, however big it's shown.)
                        Widget::Canvas(cw, ch, _, held) => {
                            // (One that fills its window is shown dot for dot.)
                            let shown = if held.fills { Rect::new(r.x, r.y, *cw as i32, *ch as i32) } else { r };
                            let hold = Holding { held: *held, shown, dots: (*cw, *ch) };
                            let (px, py) = hold.at(x, y);
                            let press = held.pressed.map(|id| Event::PressedAt(id, px, py));
                            match (press, held.dragged.is_some() || held.released.is_some()) {
                                (press, true) => Hit::Hold(press, hold),
                                (Some(press), false) => Hit::Did(press),
                                (None, false) => Hit::Nothing,
                            }
                        }
                        _ => Hit::Nothing,
                    };
                }
                Hit::Nothing
            })
        });
        if let Some(Hit::Menu(which)) = hit {
            self.menu_open = which;
            return;
        }
        self.menu_open = None;
        match hit {
            Some(Hit::Did(event)) => self.send(event),
            Some(Hit::Slide(slide)) => {
                self.sliding = Some(slide);
                self.send(Event::Slid(slide.id, slide.told));
            }
            Some(Hit::Hold(press, hold)) => {
                self.holding = Some(hold);
                if let Some(press) = press {
                    self.send(press);
                }
            }
            Some(Hit::Page(id, now, lines, inner)) => {
                if self.field != Some(id) {
                    self.field = Some(id);
                    self.field_text = now.chars().collect();
                    self.page_top.set(0);
                }
                self.field_lines = lines;
                self.page_wide.set(inner.w);
                // (The line pressed on, and the letter nearest the press in it.)
                let rows = self.page_lines(&self.field_text, inner.w);
                let row = (self.page_top.get() + ((y - inner.y).max(0) / LINE) as usize).min(rows.len().saturating_sub(1));
                let (from, to) = rows[row];
                let mut cur = to;
                for k in from..=to {
                    let before: String = self.field_text[from..k].iter().collect();
                    if inner.x + text_width(&before, Size::Small, false) + 4 >= x {
                        cur = k;
                        break;
                    }
                }
                self.field_cur = cur;
            }
            Some(Hit::Field(id, now, left)) => {
                if self.field != Some(id) {
                    self.field = Some(id);
                    self.field_text = now.chars().collect();
                }
                self.field_lines = 0;
                // (The letter nearest the press.)
                let mut cur = self.field_text.len();
                for k in 0..=self.field_text.len() {
                    let before: String = self.field_text.iter().take(k).collect();
                    if left + text_width(&before, Size::Small, false) + 4 >= x {
                        cur = k;
                        break;
                    }
                }
                self.field_cur = cur;
            }
            _ => {}
        }
    }

    /// A key towards an app's window: typed on the line chosen (the app is told at every
    /// letter), Tab to the next line, Enter the first button after the line.
    fn type_in_window(&mut self, key: Option<Key>) -> bool {
        let Some(key) = key else { return false };
        if !self.settle() {
            return false;
        }
        // The lines to type on and the buttons, in the order they're in the window.
        let order: Vec<(bool, u32)> = self
            .run
            .as_ref()
            .and_then(|run| {
                run.with_window(|w| {
                    fn usable(things: &[Widget], out: &mut Vec<(bool, u32)>) {
                        for t in things {
                            match t {
                                Widget::Column(inside) | Widget::Row(inside) => usable(inside, out),
                                Widget::Field(_, _, id, _) => out.push((true, *id)),
                                Widget::Button(_, id) => out.push((false, *id)),
                                _ => {}
                            }
                        }
                    }
                    let mut out = Vec::new();
                    usable(usable_now(inside_of(w, self.which)), &mut out);
                    out
                })
            })
            .unwrap_or_default();
        let fields: Vec<u32> = order.iter().filter(|o| o.0).map(|o| o.1).collect();
        if key == Key::Tab {
            let at = self.field.and_then(|id| fields.iter().position(|f| *f == id));
            self.field = match at {
                Some(k) => fields.get((k + 1) % fields.len().max(1)).copied(),
                None => fields.first().copied(),
            };
            // (What's on it is read from the window at the next turn.)
            self.field_text.clear();
            self.field_cur = usize::MAX;
            let now = self.field.and_then(|id| self.run.as_ref().and_then(|run| run.with_window(|w| {
                fn find(things: &[Widget], id: u32) -> Option<(String, u32)> {
                    things.iter().find_map(|t| match t {
                        Widget::Column(inside) | Widget::Row(inside) | Widget::Dialog(_, inside) => find(inside, id),
                        Widget::Field(_, now, n, lines) if *n == id => Some((String::from(now.as_str()), *lines)),
                        _ => None,
                    })
                }
                find(inside_of(w, self.which), id)
            }).flatten()));
            self.field_lines = 0;
            if let Some((now, lines)) = now {
                self.field_text = now.chars().collect();
                self.field_lines = if lines > 1 { lines } else { 0 };
            }
            self.page_top.set(0);
            self.field_cur = self.field_text.len();
            return true;
        }
        let Some(id) = self.field else { return false };
        let before = self.field_text.len();
        let was: String = self.field_text.iter().collect();
        self.field_cur = self.field_cur.min(before);
        // In a box of several lines Enter starts a new line, the arrows go up and down,
        // and Home and End go to the ends of the line.
        let page = self.field_lines > 1;
        let most = if page { PAGE_MOST } else { ANSWER_MOST };
        if page {
            let rows = self.page_lines(&self.field_text, self.page_wide.get());
            let row = line_of(&rows, self.field_cur);
            let across = |me: &Stage, row: usize, at: usize| -> i32 { text_width(&me.field_text[rows[row].0..at.clamp(rows[row].0, rows[row].1)].iter().collect::<String>(), Size::Small, false) };
            let moved = match key {
                Key::Enter if before < most => {
                    self.field_text.insert(self.field_cur, '\n');
                    self.field_cur += 1;
                    true
                }
                Key::Up | Key::Down => {
                    let to = if key == Key::Up { row.checked_sub(1) } else { (row + 1 < rows.len()).then_some(row + 1) };
                    if let Some(to) = to {
                        // (The letter in that line nearest to straight above or below.)
                        let x = across(self, row, self.field_cur);
                        let (from, end) = rows[to];
                        self.field_cur = (from..=end).min_by_key(|k| (across(self, to, *k) - x).abs()).unwrap_or(from);
                    }
                    true
                }
                Key::Home => {
                    self.field_cur = rows[row].0;
                    true
                }
                Key::End => {
                    self.field_cur = rows[row].1;
                    true
                }
                Key::Ctrl('v') => {
                    for c in crate::keys::paste().chars().filter(|c| *c != '\r') {
                        if self.field_text.len() >= most {
                            break;
                        }
                        self.field_text.insert(self.field_cur, if c == '\t' { ' ' } else { c });
                        self.field_cur += 1;
                    }
                    true
                }
                _ => false,
            };
            if moved {
                let now: String = self.field_text.iter().collect();
                if now != was {
                    self.send(Event::Typed(id, now));
                }
                return true;
            }
        }
        match key {
            Key::Char(c) => {
                if before < most {
                    self.field_text.insert(self.field_cur, c);
                    self.field_cur += 1;
                }
            }
            Key::Backspace => {
                if self.field_cur > 0 {
                    self.field_cur -= 1;
                    self.field_text.remove(self.field_cur);
                }
            }
            Key::Delete => {
                if self.field_cur < before {
                    self.field_text.remove(self.field_cur);
                }
            }
            Key::Left => self.field_cur = self.field_cur.saturating_sub(1),
            Key::Right => self.field_cur = (self.field_cur + 1).min(before),
            Key::Home => self.field_cur = 0,
            Key::End => self.field_cur = before,
            Key::Ctrl('v') => {
                for c in crate::keys::paste().chars().take_while(|c| *c != '\n' && *c != '\r') {
                    if self.field_text.len() >= ANSWER_MOST {
                        break;
                    }
                    self.field_text.insert(self.field_cur, if c == '\t' { ' ' } else { c });
                    self.field_cur += 1;
                }
            }
            Key::Enter => {
                // The first button after this line, if there's one.
                let after = order.iter().skip_while(|o| *o != &(true, id)).find(|o| !o.0).map(|o| o.1);
                if let Some(button) = after {
                    self.send(Event::Pressed(button));
                }
                return true;
            }
            _ => return false,
        }
        let now: String = self.field_text.iter().collect();
        if now != was {
            self.send(Event::Typed(id, now));
        }
        true
    }

    /// A press at (x, y). The program's line the words under it are about, if they are.
    pub fn on_press(&mut self, x: i32, y: i32, r: Rect) -> Option<u32> {
        if self.has_window() {
            if let (_, Some(place)) = self.parts(r) {
                if place.contains(x, y) {
                    self.press_window(x, y, place);
                    return None;
                }
            }
        }
        if self.point(x, y, r, Some(true)) {
            return None;
        }
        let (words, _) = self.parts(r);
        if !words.contains(x, y) {
            return None;
        }
        let row = (y - words.y).div_euclid(ROW);
        self.rows(words).get(row.max(0) as usize).and_then(|row| row.about)
    }

    /// The pointer moved with its button down. True: it's the program's (on its picture).
    pub fn on_drag(&mut self, x: i32, y: i32, r: Rect) -> bool {
        self.pointer_at = (x, y);
        // A slider's knob follows the pointer; a canvas that asked is told where it is.
        if let Some(mut slide) = self.sliding {
            let to = slide.at(x);
            if to != slide.told {
                slide.told = to;
                self.sliding = Some(slide);
                self.send(Event::Slid(slide.id, to));
            }
            return true;
        }
        if let Some(hold) = self.holding {
            if let Some(id) = hold.held.dragged {
                let (px, py) = hold.at(x, y);
                self.send(Event::PressedAt(id, px, py));
            }
            return true;
        }
        self.live && self.has_picture() && self.point(x, y, r, Some(true))
    }

    pub fn on_release(&mut self) {
        self.sliding = None;
        if let Some(hold) = self.holding.take() {
            if let Some(id) = hold.held.released {
                let (px, py) = hold.at(self.pointer_at.0, self.pointer_at.1);
                self.send(Event::PressedAt(id, px, py));
            }
        }
        if let Some(run) = &mut self.run {
            run.pointer_up();
        }
    }

    pub fn on_hover(&mut self, x: i32, y: i32, r: Rect) {
        self.pointer_at = (x, y);
        if self.live && self.has_picture() {
            self.point(x, y, r, None);
        }
    }

    /// The wheel over an app's window: a list with more words than it shows, under the
    /// pointer, moves its words; else the window's things move, if there are more than fit.
    fn wheel_window(&mut self, delta: i8) {
        let over = self.picks.borrow().iter().find(|p| p.0.contains(self.pointer_at.0, self.pointer_at.1)).map(|p| (p.1, p.2));
        if let Some((id, words)) = over {
            let most = words.saturating_sub(PICK_MOST);
            let first = self.first_shown(id, words);
            let next = if delta < 0 { (first + 2).min(most) } else { first.saturating_sub(2) };
            self.pick_first.retain(|p| p.0 != id);
            self.pick_first.push((id, next));
            return;
        }
        self.scrolled = (self.scrolled - delta as i32 * 40).clamp(0, 4000);
    }

    /// The wheel turned over an app's window, in `r` (as for a press): told to a canvas
    /// under the pointer that listens for it (`scrolled x, y, steps does`). False: there's
    /// none, and the wheel does what it does otherwise (`on_wheel`).
    pub fn wheel_on_canvas(&mut self, delta: i8, r: Rect) -> bool {
        if !self.live || !self.has_window() || delta == 0 {
            return false;
        }
        let (x, y) = self.pointer_at;
        let Some(place) = self.parts(r).1 else { return false };
        let Some(at) = self.window_place(place) else { return false };
        if !at.contains(x, y) {
            return false;
        }
        let event = self.run.as_ref().and_then(|run| {
            run.with_window(|w| {
                let things = match self.laid_dialog(inside_of(w, self.which), at) {
                    Some((_, _, things)) => things,
                    None => self.laid(inside_of(w, self.which), at),
                };
                things.into_iter().find_map(|(r, thing)| match thing {
                    Widget::Canvas(cw, ch, _, held) if r.contains(x, y) => held.scrolled.map(|id| {
                        let shown = if held.fills { Rect::new(r.x, r.y, *cw as i32, *ch as i32) } else { r };
                        let (px, py) = Holding { held: *held, shown, dots: (*cw, *ch) }.at(x, y);
                        // (A step up the page is more than none from the wheel.)
                        Event::Scrolled(id, px, py, -(delta as i64))
                    }),
                    _ => None,
                })
            })
        });
        match event.flatten() {
            Some(e) => {
                self.send(e);
                true
            }
            None => false,
        }
    }

    /// The app's window is being closed: an app that says what that does is told, and
    /// given the turns to do it (what it keeps, saved) before it's ended; two seconds at
    /// the most.
    pub fn closing(&mut self) {
        if !self.live {
            return;
        }
        let Some(id) = self.run.as_ref().and_then(|run| run.with_window(|w| closing_heard(&w.inside))).flatten() else { return };
        self.todo.clear();
        self.todo.push_back(Event::Closing(id));
        let until = theos_app::cpu::now_us() + 2_000_000;
        loop {
            self.pass();
            let turn = self.turn();
            if turn.ended.is_some() || !self.live {
                return;
            }
            if self.todo.is_empty() && self.run.as_ref().is_some_and(|run| run.at_window()) {
                return;
            }
            if theos_app::cpu::now_us() > until {
                return;
            }
        }
    }

    /// Theos opens the app at one of its things (a note or a person the Applications
    /// menu's search found): its place in the app's list, from 1.
    pub fn open_at(&mut self, place: i64) {
        self.opened = Some(place);
        self.pass();
        theos_app::frame_in(1);
    }

    pub fn on_wheel(&mut self, delta: i8) {
        // (A list with more words than it shows, under the pointer: its words move.)
        let over = self.picks.borrow().iter().any(|p| p.0.contains(self.pointer_at.0, self.pointer_at.1));
        // (An app's window with more in it than fits is what the wheel moves.)
        if self.has_window() && (over || self.lines.is_empty()) {
            self.wheel_window(delta);
            return;
        }
        self.back = if delta < 0 { (self.back + 3).min(self.lines.len().saturating_sub(1)) } else { self.back.saturating_sub(3) };
    }

    // ---- the keys ----------------------------------------------------------------------------

    /// A key while the keys are the program's (`wants_keys`): its number as the keyboard
    /// sent it, and the key it makes (none, for one let go). Esc stops the program; one
    /// that has asked something gets what's typed when Enter ends it; one that draws is
    /// told which keys are down (those it can ask about: the arrows, Space, Enter, Tab,
    /// letters and digits). True: there's something new to draw.
    pub fn on_key(&mut self, sc: u8, key: Option<Key>) -> bool {
        if sc == 0xE0 {
            self.extended = true;
            return false;
        }
        let which = (core::mem::take(&mut self.extended), sc & 0x7F);
        if sc & 0x80 != 0 {
            // Up again.
            if let Some(k) = self.held.iter().position(|h| h.0 == which) {
                let (_, name) = self.held.remove(k);
                if let Some(run) = &mut self.run {
                    run.key(&name, false);
                }
            }
            return false;
        }
        // An app that says what keys do hears of this one, unless something to type on
        // has the keys just now.
        let heard = if self.live && self.field.is_none() && self.asking.is_none() {
            let which = self.which;
            self.run.as_ref().and_then(|run| run.with_window(|w| keys_heard(usable_now(inside_of(w, which))))).flatten()
        } else {
            None
        };
        if let (Some(id), Some(key)) = (heard, &key) {
            let name = match key {
                Key::Esc if !self.own_window => None,
                Key::Esc => Some(String::from("esc")),
                Key::Char(c) => Some(String::from(*c)),
                Key::Ctrl(c) => Some(format!("ctrl+{}", c)),
                Key::Enter => Some(String::from("enter")),
                Key::Backspace => Some(String::from("backspace")),
                Key::Delete => Some(String::from("delete")),
                Key::Tab => Some(String::from("tab")),
                Key::Left => Some(String::from("left")),
                Key::Right => Some(String::from("right")),
                Key::Up => Some(String::from("up")),
                Key::Down => Some(String::from("down")),
                Key::Home => Some(String::from("home")),
                Key::End => Some(String::from("end")),
                _ => None,
            };
            if let Some(name) = name {
                self.send(Event::Key(id, name));
                theos_app::frame_in(1);
                return true;
            }
        }
        if key == Some(Key::Esc) {
            // (An app in a window of its own is closed by closing the window, as any app
            // is: Esc is a key like any other to it.)
            if self.own_window && self.has_window() {
                return false;
            }
            self.stop();
            return true;
        }
        if self.asking.is_some() {
            return self.type_answer(key);
        }
        let in_window = self.has_window();
        if in_window && (self.field.is_some() || matches!(key, Some(Key::Tab | Key::Enter))) {
            return self.type_in_window(key);
        }
        if self.sent || !(in_window || self.has_picture()) {
            return false;
        }
        let name = match key {
            Some(Key::Left) => String::from("left"),
            Some(Key::Right) => String::from("right"),
            Some(Key::Up) => String::from("up"),
            Some(Key::Down) => String::from("down"),
            Some(Key::Enter) => String::from("enter"),
            Some(Key::Tab) => String::from("tab"),
            Some(Key::Char(' ')) => String::from("space"),
            Some(Key::Char(c)) => c.to_lowercase().collect(),
            _ => return false,
        };
        if let Some(run) = &mut self.run {
            run.key(&name, true);
        }
        self.held.retain(|h| h.0 != which);
        self.held.push((which, name));
        false
    }

    /// A key towards the answer being typed.
    fn type_answer(&mut self, key: Option<Key>) -> bool {
        match key {
            Some(Key::Char(c)) => {
                if self.typed.len() < ANSWER_MOST {
                    self.typed.insert(self.cur, c);
                    self.cur += 1;
                }
            }
            Some(Key::Backspace) => {
                if self.cur > 0 {
                    self.cur -= 1;
                    self.typed.remove(self.cur);
                }
            }
            Some(Key::Delete) => {
                if self.cur < self.typed.len() {
                    self.typed.remove(self.cur);
                }
            }
            Some(Key::Left) => self.cur = self.cur.saturating_sub(1),
            Some(Key::Right) => self.cur = (self.cur + 1).min(self.typed.len()),
            Some(Key::Home) => self.cur = 0,
            Some(Key::End) => self.cur = self.typed.len(),
            Some(Key::Ctrl('v')) => {
                let text = crate::keys::paste();
                for c in text.chars().take_while(|c| *c != '\n' && *c != '\r') {
                    if self.typed.len() >= ANSWER_MOST {
                        break;
                    }
                    self.typed.insert(self.cur, if c == '\t' { ' ' } else { c });
                    self.cur += 1;
                }
            }
            Some(Key::Enter) => {
                // The question and its answer stay among the lines; the program carries on.
                let answer: String = self.typed.iter().collect();
                let question = self.asking.take().unwrap_or_default();
                self.line(format!("{}{}", question, answer), INK, None);
                self.typed.clear();
                self.cur = 0;
                if let Some(run) = &mut self.run {
                    run.answer(&answer);
                }
                self.sent = true;
                theos_app::frame_in(1);
            }
            _ => return false,
        }
        self.back = 0;
        true
    }
}
