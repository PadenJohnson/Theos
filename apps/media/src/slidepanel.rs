//! Photos' Slideshow button opens this: the slideshow's choices, then Start. Which photos
//! (all of them, or only those Photos shows now: an album, the favourites, what was searched
//! for), how long each stays, in what order, whether the time and date and the album's name
//! are written over them, and whole or filling the screen. The choices are Settings' own
//! (Settings > Display, "Photos full screen", shared with the photo screensaver), changed
//! through Theos as they're clicked, so they stay for next time.

use alloc::string::String;
use alloc::vec::Vec;

use crate::gfx::{rgb, text_width, Canvas, Rect, Size};

const INK: u32 = rgb(40, 44, 52);
const DIM: u32 = rgb(110, 116, 126);
const OFF: u32 = rgb(232, 235, 240);
const ROW: i32 = 48;
const W: i32 = 540;
const LABEL: i32 = 160;

/// How long each photo stays, as Settings' SLIDE_TIME, in short words.
const TIMES: [&str; 5] = ["5 s", "10 s", "20 s", "30 s", "1 min"];

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    These(bool),
    Time(usize),
    Shuffle(bool),
    Clock(bool),
    Album(bool),
    Fill(bool),
}

pub enum PanelAction {
    None,
    Redraw,
    Close,
    /// Start: only the photos shown now (else every one).
    Start { these: bool },
}

pub struct SlidePanel {
    /// The Slideshow button it hangs from.
    anchor: Rect,
    /// How many photos Photos shows now, and how many there are in all.
    shown: usize,
    all: usize,
    these: bool,
    time: usize,
    shuffle: bool,
    clock: bool,
    album: bool,
    fill: bool,
}

impl SlidePanel {
    pub fn open(anchor: Rect, shown: usize, all: usize) -> SlidePanel {
        let s = theos_app::settings_text();
        let n = |k: &str, d: usize| theos_app::setting(&s, k).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(d);
        SlidePanel {
            anchor,
            shown,
            all,
            these: shown < all,
            time: n("slide_time", 1).min(TIMES.len() - 1),
            shuffle: n("shuffle", 1) == 1,
            clock: n("slide_clock", 1) == 1,
            album: n("slide_album", 1) == 1,
            fill: n("slide_fill", 0) == 1,
        }
    }

    /// The rows: each label, and its choices (words, chosen, what it does).
    fn rows(&self) -> Vec<(&'static str, Vec<(String, bool, Choice)>)> {
        let two = |a: &str, b: &str, first: bool, f: fn(bool) -> Choice| alloc::vec![(String::from(a), first, f(true)), (String::from(b), !first, f(false))];
        let mut rows = Vec::new();
        if self.shown < self.all {
            rows.push(("Photos", alloc::vec![(alloc::format!("These {}", self.shown), self.these, Choice::These(true)), (alloc::format!("All {}", self.all), !self.these, Choice::These(false))]));
        }
        rows.push(("Each photo for", TIMES.iter().enumerate().map(|(k, t)| (String::from(*t), self.time == k, Choice::Time(k))).collect()));
        rows.push(("Order", two("Mixed up", "In order", self.shuffle, Choice::Shuffle)));
        rows.push(("Time and date", two("Show", "Hide", self.clock, Choice::Clock)));
        rows.push(("Album's name", two("Show", "Hide", self.album, Choice::Album)));
        rows.push(("Each photo", alloc::vec![(String::from("Whole"), !self.fill, Choice::Fill(false)), (String::from("Fill the screen"), self.fill, Choice::Fill(true))]));
        rows
    }

    fn rect(&self, r: Rect) -> Rect {
        let h = 60 + self.rows().len() as i32 * ROW + 76;
        let x = (self.anchor.x + self.anchor.w - W).clamp(r.x + 8, (r.x + r.w - W - 8).max(r.x + 8));
        Rect::new(x, self.anchor.y + self.anchor.h + 8, W.min(r.w - 16), h)
    }

    /// Each choice's place, with what it does.
    fn chips(&self, r: Rect) -> Vec<(Rect, Choice)> {
        let p = self.rect(r);
        let (x0, x1) = (p.x + LABEL, p.x + p.w - 20);
        let mut out = Vec::new();
        for (k, (_, choices)) in self.rows().iter().enumerate() {
            let y = p.y + 60 + k as i32 * ROW;
            let n = choices.len() as i32;
            let w = ((x1 - x0) - 8 * (n - 1)) / n;
            for (j, (_, _, c)) in choices.iter().enumerate() {
                out.push((Rect::new(x0 + j as i32 * (w + 8), y + 6, w, 36), *c));
            }
        }
        out
    }

    fn start_btn(&self, r: Rect) -> Rect {
        let p = self.rect(r);
        Rect::new(p.x + p.w - 20 - 200, p.y + p.h - 64, 200, 44)
    }

    pub fn draw(&self, c: &mut Canvas, r: Rect) {
        let p = self.rect(r);
        c.elevation(p.x, p.y, p.w, p.h, 14, 3);
        c.round_rect(p.x, p.y, p.w, p.h, 14, rgb(255, 255, 255));
        c.text(p.x + 20, p.y + 18, "Slideshow", Size::Medium, true, INK);
        let rows = self.rows();
        let chips = self.chips(r);
        let mut k = 0;
        for (i, (label, choices)) in rows.iter().enumerate() {
            let y = p.y + 60 + i as i32 * ROW;
            c.text(p.x + 20, y + 14, label, Size::Small, true, DIM);
            for (words, on, _) in choices {
                let (b, _) = chips[k];
                k += 1;
                c.round_rect(b.x, b.y, b.w, b.h, 8, if *on { crate::gfx::accent() } else { OFF });
                let words = if text_width(words, Size::Small, true) > b.w - 8 { crate::photos::ellipsize(words, b.w - 8, Size::Small, true) } else { words.clone() };
                c.text_centered(b.x + b.w / 2, b.y + 8, &words, Size::Small, true, if *on { rgb(255, 255, 255) } else { INK });
            }
        }
        let s = self.start_btn(r);
        c.round_rect(s.x, s.y, s.w, s.h, 10, crate::gfx::accent());
        c.text_centered(s.x + s.w / 2, s.y + 11, "Start slideshow", Size::Small, true, rgb(255, 255, 255));
        c.text(p.x + 20, s.y + 13, "A key or the mouse stops it", Size::Small, false, DIM);
    }

    pub fn on_press(&mut self, x: i32, y: i32, r: Rect) -> PanelAction {
        if self.start_btn(r).contains(x, y) {
            return PanelAction::Start { these: self.these && self.shown < self.all };
        }
        if let Some((_, c)) = self.chips(r).into_iter().find(|(b, _)| b.contains(x, y)) {
            self.choose(c);
            return PanelAction::Redraw;
        }
        if self.rect(r).contains(x, y) {
            return PanelAction::None;
        }
        PanelAction::Close
    }

    /// Esc closes it, Enter starts.
    pub fn on_key(&mut self, sc: u8) -> PanelAction {
        match sc {
            0x01 => PanelAction::Close,
            0x1C => PanelAction::Start { these: self.these && self.shown < self.all },
            _ => PanelAction::None,
        }
    }

    /// A choice made, and kept in Settings (the keys Photos may change).
    fn choose(&mut self, c: Choice) {
        let (key, v) = match c {
            Choice::These(v) => {
                self.these = v;
                return;
            }
            Choice::Time(k) => {
                self.time = k;
                ("slide_time", k)
            }
            Choice::Shuffle(v) => {
                self.shuffle = v;
                ("shuffle", v as usize)
            }
            Choice::Clock(v) => {
                self.clock = v;
                ("slide_clock", v as usize)
            }
            Choice::Album(v) => {
                self.album = v;
                ("slide_album", v as usize)
            }
            Choice::Fill(v) => {
                self.fill = v;
                ("slide_fill", v as usize)
            }
        };
        let text = alloc::format!("{}={}", key, v);
        theos_app::sys(theos_app::abi::call::CHANGE_SETTINGS, text.as_ptr() as u64, text.len() as u64, 0);
    }
}
