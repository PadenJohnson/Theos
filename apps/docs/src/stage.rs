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
use crate::bravo::ui::{Event, Widget};
use crate::bravorun::Runner;
use crate::docshell::{DIM, INK};
use crate::gfx::{mono_width, rgb, text_width, Canvas, Rect, Size};
use crate::keys::Key;

pub const BAD: u32 = rgb(196, 48, 40);
pub const GOOD: u32 = rgb(30, 130, 76);

/// The most lines kept to look back at, and the most letters of an answer.
const KEPT: usize = 5000;
const ANSWER_MOST: usize = 500;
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
/// A line to type on: how wide at the least, as a rule, and at the most.
const FIELD: (i32, i32, i32) = (90, 220, 460);

/// How wide a thing would like to be, and how wide it can be made at a pinch.
fn wide(w: &Widget) -> (i32, i32) {
    match w {
        Widget::Label(words) => (text_width(words, Size::Small, false), 40),
        Widget::Button(words, _) => {
            let w = text_width(words, Size::Small, true) + 28;
            (w, w)
        }
        Widget::Field(words, _, _) => {
            let label = if words.is_empty() { 0 } else { text_width(words, Size::Small, false) + 10 };
            (label + FIELD.1, label + FIELD.0)
        }
        Widget::Tick(words, _, _) => {
            let w = BOX + 8 + text_width(words, Size::Small, false);
            (w, w)
        }
        Widget::Space => (GAP, GAP),
        Widget::Row(inside) => {
            let gaps = GAP * (inside.len() as i32 - 1).max(0);
            inside.iter().map(wide).fold((gaps, gaps), |a, b| (a.0 + b.0, a.1 + b.1))
        }
        Widget::Column(inside) => inside.iter().map(wide).fold((0, 0), |a, b| (a.0.max(b.0), a.1.max(b.1))),
    }
}

/// A thing put in its place: where its top left corner is and how wide it may be. What
/// can be seen or used goes into `out` with its place; how tall it came out is given back.
fn lay<'a>(w: &'a Widget, x: i32, y: i32, room: i32, out: &mut Vec<(Rect, &'a Widget)>) -> i32 {
    match w {
        Widget::Column(inside) => {
            let mut at = y;
            for (k, thing) in inside.iter().enumerate() {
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
            let likes: Vec<(i32, i32)> = inside.iter().map(wide).collect();
            let gaps = GAP * (inside.len() as i32 - 1).max(0);
            let mut widths: Vec<i32> = likes.iter().map(|l| l.0).collect();
            let over = room - gaps - widths.iter().sum::<i32>();
            let fields: Vec<usize> = inside.iter().enumerate().filter(|(_, t)| matches!(t, Widget::Field(..))).map(|(k, _)| k).collect();
            if over > 0 && !fields.is_empty() {
                for &k in &fields {
                    widths[k] = (widths[k] + over / fields.len() as i32).min(likes[k].0 - FIELD.1 + FIELD.2);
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
                tall.push(lay(thing, at, y, *w, &mut unused));
                at += w + GAP;
            }
            let most = tall.iter().copied().max().unwrap_or(0);
            let mut at = x;
            for ((thing, w), h) in inside.iter().zip(&widths).zip(&tall) {
                lay(thing, at, y + (most - h) / 2, *w, out);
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
        Widget::Field(words, _, _) => {
            let label = if words.is_empty() { 0 } else { text_width(words, Size::Small, false) + 10 };
            out.push((Rect::new(x, y, room.min(label + FIELD.2), BUTTON), w));
            BUTTON
        }
        Widget::Tick(..) => {
            out.push((Rect::new(x, y, room, BOX + 8), w));
            BOX + 8
        }
        Widget::Space => GAP,
    }
}

/// What's inside both of two places.
fn both(a: Rect, b: Rect) -> Rect {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = ((a.x + a.w).min(b.x + b.w), (a.y + a.h).min(b.y + b.h));
    Rect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
}

/// Where a field's box is in its place (after the words beside it).
fn field_box(place: Rect, words: &str) -> Rect {
    let label = if words.is_empty() { 0 } else { text_width(words, Size::Small, false) + 10 };
    Rect::new(place.x + label, place.y, (place.w - label).max(40), place.h)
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
    /// The window has been shown before (the first time, its first line to type on is
    /// made ready for typing).
    seen_window: bool,
    /// How the program ended, if it ended in a turn nobody was told about (`settle`).
    late_end: Option<Result<(), Stopped>>,
}

impl Stage {
    pub fn new() -> Stage {
        Stage { run: None, live: false, lines: Vec::new(), back: 0, held: Vec::new(), extended: false, asking: None, typed: Vec::new(), cur: 0, sent: false, field: None, field_text: Vec::new(), field_cur: 0, scrolled: 0, seen_window: false, late_end: None }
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

    /// The keys are the program's now (it draws, it has asked something, or it's an app).
    pub fn wants_keys(&self) -> bool {
        self.live && (self.asking.is_some() || self.sent || self.has_picture() || self.has_window())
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
        self.field_text.clear();
        self.field_cur = 0;
        self.scrolled = 0;
        self.seen_window = false;
    }

    /// A checked program started (`name`: what it's called, which names the folder it
    /// keeps things in).
    pub fn start(&mut self, code: Code, name: &str) {
        self.forget();
        let mut run = Runner::new(code, name);
        run.allow_windows();
        self.run = Some(run);
        self.live = true;
        theos_app::frame_in(1);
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
            return Turn { redraw: true, ended: Some(ended) };
        }
        self.turn()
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
                    if run.at_window() {
                        return true;
                    }
                }
                _ => return false,
            }
            let turn = self.turn();
            if turn.ended.is_some() {
                self.late_end = turn.ended;
                theos_app::frame_in(1);
                return false;
            }
        }
        false
    }

    fn turn(&mut self) -> Turn {
        let (true, Some(run)) = (self.live, &mut self.run) else { return Turn { redraw: false, ended: None } };
        let going = run.turn(10);
        self.sent = false;
        let (lost, lines) = run.take();
        let ended = if going { None } else { Some(run.ended().unwrap_or(Ok(()))) };
        let drew = run.take_fresh();
        let has_picture = run.paper().is_some();
        let question = run.asking();
        let next = run.next_in();
        // An app's window, described afresh: what's on the line being typed on is the
        // app's to say (a button may have emptied it); the first time, the first line to
        // type on is made ready.
        if drew {
            let fields = run.with_window(|w| {
                fn fields(things: &[Widget], out: &mut Vec<(u32, String)>) {
                    for t in things {
                        match t {
                            Widget::Column(inside) | Widget::Row(inside) => fields(inside, out),
                            Widget::Field(_, now, id) => out.push((*id, String::from(now.as_str()))),
                            _ => {}
                        }
                    }
                }
                let mut out = Vec::new();
                fields(&w.inside, &mut out);
                out
            });
            if let Some(fields) = fields {
                if !self.seen_window {
                    self.seen_window = true;
                    self.field = fields.first().map(|f| f.0);
                    self.field_cur = usize::MAX;
                }
                match self.field.and_then(|id| fields.iter().find(|f| f.0 == id)) {
                    Some((_, now)) => {
                        if self.field_text.iter().collect::<String>() != *now {
                            self.field_text = now.chars().collect();
                            self.field_cur = self.field_text.len();
                        }
                        self.field_cur = self.field_cur.min(self.field_text.len());
                    }
                    None => self.field = None,
                }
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
        Turn { redraw: said || drew || !going, ended }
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
        let (w, h) = self.run.as_ref()?.with_window(|w| w.size)?;
        // (As big as it asks, or as its place if that's about the same or smaller: a
        // window made the size the app asked for is all the app's.)
        let fit = |want: i32, room: i32| if want + 24 >= room { room } else { want.max(80) };
        let (w, h) = (fit(w as i32, place.w), fit(h as i32, place.h));
        Some(Rect::new(place.x + (place.w - w) / 2, place.y + (place.h - h) / 2, w, h))
    }

    /// The things in an app's window, each with its place (scrolled as the window is).
    fn laid<'a>(&self, inside: &'a [Widget], at: Rect) -> Vec<(Rect, &'a Widget)> {
        let mut out = Vec::new();
        let mut y = at.y + EDGE - self.scrolled;
        for (k, thing) in inside.iter().enumerate() {
            if k > 0 {
                y += GAP;
            }
            y += lay(thing, at.x + EDGE, y, at.w - 2 * EDGE, &mut out);
        }
        out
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
        run.with_window(|w| {
            for (r, thing) in self.laid(&w.inside, at) {
                if r.y > at.y + at.h || r.y + r.h < at.y {
                    continue;
                }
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
                    Widget::Field(words, now, id) => {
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
                    _ => {}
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
            if let Some((at, _, _)) = self.shown(place) {
                let fit = run.with_paper(|px, w, h| fitted(px, w, h, place.w.max(1) as usize, place.h.max(1) as usize));
                if let Some((px, sw, sh)) = fit {
                    c.fill_rect(at.x - 1, at.y - 1, at.w + 2, at.h + 2, rgb(196, 202, 212));
                    c.put_pixels(&px, sw, sh, at.x, at.y);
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
        enum Hit {
            Did(Event),
            Field(u32, String, i32),
            Nothing,
        }
        let hit = self.run.as_ref().and_then(|run| {
            run.with_window(|w| {
                for (r, thing) in self.laid(&w.inside, at) {
                    if !r.contains(x, y) {
                        continue;
                    }
                    return match thing {
                        Widget::Button(_, id) => Hit::Did(Event::Pressed(*id)),
                        Widget::Tick(_, on, id) => Hit::Did(Event::Ticked(*id, !*on)),
                        Widget::Field(words, now, id) => Hit::Field(*id, String::from(now.as_str()), field_box(r, words).x + 8),
                        _ => Hit::Nothing,
                    };
                }
                Hit::Nothing
            })
        });
        match hit {
            Some(Hit::Did(event)) => {
                if let Some(run) = &mut self.run {
                    run.did(event);
                }
                theos_app::frame_in(1);
            }
            Some(Hit::Field(id, now, left)) => {
                if self.field != Some(id) {
                    self.field = Some(id);
                    self.field_text = now.chars().collect();
                }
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
                                Widget::Field(_, _, id) => out.push((true, *id)),
                                Widget::Button(_, id) => out.push((false, *id)),
                                _ => {}
                            }
                        }
                    }
                    let mut out = Vec::new();
                    usable(&w.inside, &mut out);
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
                fn find(things: &[Widget], id: u32) -> Option<String> {
                    things.iter().find_map(|t| match t {
                        Widget::Column(inside) | Widget::Row(inside) => find(inside, id),
                        Widget::Field(_, now, n) if *n == id => Some(String::from(now.as_str())),
                        _ => None,
                    })
                }
                find(&w.inside, id)
            }).flatten()));
            if let Some(now) = now {
                self.field_text = now.chars().collect();
            }
            self.field_cur = self.field_text.len();
            return true;
        }
        let Some(id) = self.field else { return false };
        let before = self.field_text.len();
        let was: String = self.field_text.iter().collect();
        self.field_cur = self.field_cur.min(before);
        match key {
            Key::Char(c) => {
                if before < ANSWER_MOST {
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
                if let (Some(button), Some(run)) = (after, &mut self.run) {
                    run.did(Event::Pressed(button));
                    theos_app::frame_in(1);
                }
                return true;
            }
            _ => return false,
        }
        let now: String = self.field_text.iter().collect();
        if now != was {
            if let Some(run) = &mut self.run {
                run.did(Event::Typed(id, now));
            }
            theos_app::frame_in(1);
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
        self.live && self.has_picture() && self.point(x, y, r, Some(true))
    }

    pub fn on_release(&mut self) {
        if let Some(run) = &mut self.run {
            run.pointer_up();
        }
    }

    pub fn on_hover(&mut self, x: i32, y: i32, r: Rect) {
        if self.live && self.has_picture() {
            self.point(x, y, r, None);
        }
    }

    pub fn on_wheel(&mut self, delta: i8) {
        // (An app's window with more in it than fits is what the wheel moves.)
        if self.has_window() && self.lines.is_empty() {
            self.scrolled = (self.scrolled - delta as i32 * 40).clamp(0, 4000);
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
        if key == Some(Key::Esc) {
            self.stop();
            return true;
        }
        if self.asking.is_some() {
            return self.type_answer(key);
        }
        if self.has_window() {
            return self.type_in_window(key);
        }
        if self.sent || !self.has_picture() {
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
