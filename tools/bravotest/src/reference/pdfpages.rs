//! Where the PDF window's pages and their small pictures are, how far down them the window
//! is after the wheel, a key, a page gone to or the pages made bigger, as the docs program's
//! own Rust worked it out until the evening of 29 December 2026 (`apps/docs/src/pdfui.rs`: `zoom_now`,
//! `page_rect`, `total_h`, `clamp`, `scroll_to`, `thumb_rect`, `on_wheel`, `on_key` below
//! what's typed onto a page, and of `asked` the pages made bigger, smaller and fitted), kept
//! to hold the part that does it now (`apps/docs/src/pdfui.bravo`) to. A page here is only
//! its sheet's size; the pages' part of the window is handed over (the frame's check finds
//! it).
//!
//! Two things here were never the window's. The strip of small pages stood still (in a PDF
//! of more pages than it has room for, the rest couldn't be reached); the part moves it, and
//! the rule is stated here for the part to be held to (`strip_hold`, `strip_follow`,
//! `strip_wheel`: none of them called by the window's own functions below, which are as they
//! were). And with no pages at all, Page Up and the arrows up
//! and left stopped the program (they looked for the first page's place). Here, and in the
//! part, they do nothing then.

use super::pdfui::Rect;

const SIDE_W: i32 = 150;
const GAP: i32 = 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    Delete,
    Tab,
    Esc,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Ctrl(char),
}

/// What a key came to, beyond where the window then is among its pages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Keyed {
    /// Not a key the window takes.
    None,
    Redraw,
    /// The signature's box shut.
    Shut,
    /// What's chosen removed; let go of.
    Removed,
    Dropped,
    Save,
    Print,
    Close,
    /// The button Undo (5), + (7) or - (6).
    Button(i64),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Pages {
    /// Each page's size in points, after turning.
    pub sheets: Vec<(f32, f32)>,
    pub zoom: f32,
    pub fit: bool,
    pub scroll: i32,
    pub side_scroll: i32,
    pub current: usize,
    /// The signature's box is open; something added to a page is chosen.
    pub pad: bool,
    pub selected: bool,
}

impl Pages {
    fn page_pt(&self, i: usize) -> (f32, f32) {
        self.sheets[i]
    }

    pub fn zoom_now(&self, a: Rect) -> f32 {
        if !self.fit || self.sheets.is_empty() {
            return self.zoom;
        }
        let maxw = (0..self.sheets.len()).map(|i| self.page_pt(i).0).fold(1.0f32, f32::max);
        ((a.w - 2 * GAP) as f32 / maxw).clamp(0.2, 2.5)
    }

    /// Screen rectangle of page i.
    pub fn page_rect(&self, a: Rect, i: usize) -> Rect {
        let z = self.zoom_now(a);
        let mut y = a.y + GAP - self.scroll;
        for k in 0..i {
            y += (self.page_pt(k).1 * z) as i32 + GAP;
        }
        let (w, h) = self.page_pt(i);
        let (pw, ph) = ((w * z) as i32, (h * z) as i32);
        Rect::new(a.x + ((a.w - pw) / 2).max(GAP), y, pw, ph)
    }

    pub fn total_h(&self, a: Rect) -> i32 {
        let z = self.zoom_now(a);
        (0..self.sheets.len()).map(|k| (self.page_pt(k).1 * z) as i32 + GAP).sum::<i32>() + GAP
    }

    pub fn clamp(&mut self, a: Rect) {
        self.scroll = self.scroll.clamp(0, (self.total_h(a) - a.h).max(0));
    }

    pub fn scroll_to(&mut self, a: Rect, i: usize) {
        let pr = self.page_rect(a, i);
        self.scroll += pr.y - a.y - GAP;
        self.clamp(a);
    }

    pub fn thumb_rect(&self, r: Rect, a: Rect, i: usize) -> Rect {
        Rect::new(r.x + 14, a.y + 10 + i as i32 * 150 - self.side_scroll, SIDE_W - 28, 136)
    }

    pub fn hit_page(&self, a: Rect, x: i32, y: i32) -> Option<usize> {
        (0..self.sheets.len()).find(|&i| self.page_rect(a, i).contains(x, y))
    }

    pub fn hit_thumb(&self, r: Rect, a: Rect, x: i32, y: i32) -> Option<usize> {
        (0..self.sheets.len()).find(|&i| self.thumb_rect(r, a, i).contains(x, y))
    }

    /// (The part's rule.) The strip no further down than the small pages go.
    pub fn strip_hold(&mut self, a: Rect) {
        self.side_scroll = self.side_scroll.clamp(0, (10 + self.sheets.len() as i32 * 150 - a.h).max(0));
    }

    /// (The part's rule.) The strip where the small page of the page the window's at shows
    /// whole, with ten dots above and below: its top before its bottom.
    pub fn strip_follow(&mut self, a: Rect) {
        if self.current < self.sheets.len() {
            let top = self.current as i32 * 150;
            self.side_scroll = self.side_scroll.max(top + 156 - a.h).min(top);
        }
        self.strip_hold(a);
    }

    /// (The part's rule.) The wheel over the strip.
    pub fn strip_wheel(&mut self, delta: i8, a: Rect) {
        self.side_scroll += delta as i32 * 80;
        self.strip_hold(a);
    }

    /// The pages bigger or smaller (`asked`, 8 and 9).
    pub fn resize(&mut self, a: Rect, bigger: bool) {
        let z = self.zoom_now(a);
        let frac = self.scroll as f32 / self.total_h(a).max(1) as f32;
        self.fit = false;
        self.zoom = (if bigger { z * 1.25 } else { z / 1.25 }).clamp(0.2, 4.0);
        self.scroll = (frac * self.total_h(a) as f32) as i32;
        self.clamp(a);
    }

    /// Fitted to the window's width (`asked`, 10).
    pub fn fit(&mut self, a: Rect) {
        self.fit = true;
        self.clamp(a);
    }

    pub fn on_wheel(&mut self, delta: i8, a: Rect) -> bool {
        let old = self.scroll;
        self.scroll += delta as i32 * 80;
        self.clamp(a);
        // Keep the current page in step with what's on screen.
        if let Some(i) = (0..self.sheets.len()).find(|&i| {
            let pr = self.page_rect(a, i);
            pr.y + pr.h > a.y + a.h / 3
        }) {
            self.current = i;
        }
        old != self.scroll
    }

    /// A key, while no words are being typed onto a page.
    pub fn on_key(&mut self, key: Key, a: Rect) -> Keyed {
        if self.pad {
            if key == Key::Esc {
                self.pad = false;
                return Keyed::Shut;
            }
            return Keyed::None;
        }
        let n = self.sheets.len();
        match key {
            Key::Delete | Key::Backspace => {
                if self.selected {
                    self.selected = false;
                    return Keyed::Removed;
                }
                Keyed::None
            }
            Key::PageDown | Key::Down | Key::Right if n > 0 => {
                self.current = (self.current + 1).min(n - 1);
                self.scroll_to(a, self.current);
                Keyed::Redraw
            }
            // (`if n > 0` is this file's: see its head.)
            Key::PageUp | Key::Up | Key::Left if n > 0 => {
                self.current = self.current.saturating_sub(1);
                self.scroll_to(a, self.current);
                Keyed::Redraw
            }
            Key::Home => {
                self.current = 0;
                self.scroll = 0;
                Keyed::Redraw
            }
            Key::End if n > 0 => {
                self.current = n - 1;
                self.scroll_to(a, n - 1);
                Keyed::Redraw
            }
            Key::Ctrl('s') => Keyed::Save,
            Key::Ctrl('p') => Keyed::Print,
            Key::Ctrl('z') => Keyed::Button(5),
            Key::Ctrl('=') => Keyed::Button(7),
            Key::Ctrl('-') => Keyed::Button(6),
            Key::Esc => {
                if self.selected {
                    self.selected = false;
                    return Keyed::Dropped;
                }
                Keyed::Close
            }
            _ => Keyed::None,
        }
    }
}
