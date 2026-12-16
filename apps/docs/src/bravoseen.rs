//! What's to be seen of a Bravo program stopped at a line (`src/bravo/step.rs`): how it got
//! there, and what its names hold. Bravo's editor shows it beside what the program has
//! shown so far, while the program waits to be told how to go on.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::bravorun::{place, Halt};
use crate::docshell::{DIM, INK};
use crate::gfx::{rgb, text_width, Canvas, Rect, Size};

const ROW: i32 = 20;
/// The most rows one name's value is written on (what's left over is left out, with dots).
const VALUE_ROWS: usize = 4;
const TEXT: u32 = rgb(168, 62, 22);
const NUMBER: u32 = rgb(124, 58, 160);
const CHOSEN: u32 = rgb(220, 231, 247);
const PAPER: u32 = rgb(255, 255, 255);
const EDGE: u32 = rgb(214, 219, 228);

enum Row {
    Heading(String),
    /// One of the functions it's in (which, counted from the innermost), as it's said.
    Call(usize, String),
    /// A name (nothing, on a value's second row and after) and a row of what it holds.
    Name(String, String, u32),
    Note(String),
    Gap,
}

pub struct Seen {
    /// Which of the functions the program is in is looked at (0: the one it's stopped in).
    pub call: usize,
    /// Rows scrolled by.
    top: usize,
}

/// A value's letters broken into rows no wider than `wide`.
fn broken(words: &str, wide: i32) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = String::new();
    for ch in words.chars() {
        row.push(ch);
        if text_width(&row, Size::Small, false) > wide && row.chars().count() > 1 {
            row.pop();
            rows.push(core::mem::take(&mut row));
            row.push(ch);
        }
    }
    if !row.is_empty() || rows.is_empty() {
        rows.push(row);
    }
    if rows.len() > VALUE_ROWS {
        rows.truncate(VALUE_ROWS);
        if let Some(last) = rows.last_mut() {
            for _ in 0..3 {
                last.pop();
            }
            last.push_str("...");
        }
    }
    rows
}

impl Seen {
    pub fn new() -> Seen {
        Seen { call: 0, top: 0 }
    }

    /// The program has stopped somewhere new: the function it's in is the one looked at.
    pub fn reset(&mut self) {
        (self.call, self.top) = (0, 0);
    }

    /// Everything there is to show, a row each, and how wide the names' column is.
    fn rows(&self, halt: &Halt, wide: i32) -> (Vec<Row>, i32) {
        let mut rows = Vec::new();
        if halt.task != 1 {
            rows.push(Row::Note(String::from("(One of the things going on at once.)")));
        }
        if halt.calls.len() > 1 || halt.more > 0 {
            rows.push(Row::Heading(String::from("How it got here")));
            for (k, call) in halt.calls.iter().enumerate() {
                rows.push(Row::Call(k, format!("{}, {}", call.name, place(&call.file, call.line))));
            }
            if halt.more > 0 {
                rows.push(Row::Note(format!("... and {} more before those", halt.more)));
            }
            rows.push(Row::Gap);
        }
        let Some(call) = halt.calls.get(self.call).or(halt.calls.first()) else { return (rows, 0) };
        rows.push(Row::Heading(format!("The names in {}", call.name)));
        let names = call.values.iter().map(|v| text_width(&v.0, Size::Small, true)).max().unwrap_or(0).min(wide * 45 / 100) + 14;
        if call.values.is_empty() {
            rows.push(Row::Note(String::from("(none yet)")));
        }
        for (name, holds) in &call.values {
            let colour = match holds.chars().next() {
                Some('"') => TEXT,
                Some(c) if c.is_ascii_digit() || c == '-' => NUMBER,
                _ => INK,
            };
            for (k, part) in broken(holds, (wide - names - 20).max(40)).into_iter().enumerate() {
                rows.push(Row::Name(if k == 0 { name.clone() } else { String::new() }, part, colour));
            }
        }
        (rows, names)
    }

    fn visible(r: Rect) -> usize {
        ((r.h - 12) / ROW).max(1) as usize
    }

    pub fn draw(&self, c: &mut Canvas, r: Rect, halt: &Halt) {
        c.set_clip(r);
        c.fill_rect(r.x, r.y, r.w, r.h, PAPER);
        c.fill_rect(r.x, r.y, 1, r.h, EDGE);
        let (rows, names) = self.rows(halt, r.w);
        let top = self.top.min(rows.len().saturating_sub(Self::visible(r)));
        for (k, row) in rows.iter().enumerate().skip(top).take(Self::visible(r) + 1) {
            let (x, y) = (r.x + 12, r.y + 6 + (k - top) as i32 * ROW);
            match row {
                Row::Heading(words) => {
                    c.text(x, y, words, Size::Small, true, DIM);
                }
                Row::Call(which, words) => {
                    if *which == self.call {
                        c.round_rect(r.x + 6, y - 1, r.w - 12, ROW, 5, CHOSEN);
                    }
                    c.text(x + 8, y, words, Size::Small, *which == 0, INK);
                }
                Row::Name(name, holds, colour) => {
                    c.text(x + 8, y, name, Size::Small, true, INK);
                    c.text(x + 8 + names, y, holds, Size::Small, false, *colour);
                }
                Row::Note(words) => {
                    c.text(x + 8, y, words, Size::Small, false, DIM);
                }
                Row::Gap => {}
            }
        }
    }

    /// A press: on one of the functions it's in, that's the one looked at now (which it
    /// is, for whoever wants to go to its line).
    pub fn on_press(&mut self, x: i32, y: i32, r: Rect, halt: &Halt) -> Option<usize> {
        if !r.contains(x, y) {
            return None;
        }
        let (rows, _) = self.rows(halt, r.w);
        let top = self.top.min(rows.len().saturating_sub(Self::visible(r)));
        match rows.get(top + ((y - r.y - 6).max(0) / ROW) as usize) {
            Some(Row::Call(which, _)) => {
                self.call = *which;
                Some(*which)
            }
            _ => None,
        }
    }

    pub fn on_wheel(&mut self, delta: i8, r: Rect, halt: &Halt) {
        let (rows, _) = self.rows(halt, r.w);
        let most = rows.len().saturating_sub(Self::visible(r));
        let top = self.top.min(most) as i32 + delta as i32 * 3;
        self.top = top.clamp(0, most as i32) as usize;
    }
}
