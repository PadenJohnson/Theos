//! A small menu where the right mouse button was pressed (on a photo in Photos, a video in
//! Videos): a few lines, the one that deletes in red. Light or dark to suit the app.

use alloc::vec::Vec;

use crate::gfx::{rgb, Canvas, Rect, Size};

const ROW: i32 = 38;
const W: i32 = 230;

pub struct PopMenu {
    /// Where it was opened.
    at: (i32, i32),
    /// What it's about (a photo's or video's place in the app's list).
    pub target: usize,
    /// Each line: its words and whether it deletes (shown in red).
    items: Vec<(&'static str, bool)>,
    dark: bool,
}

impl PopMenu {
    pub fn new(x: i32, y: i32, target: usize, items: Vec<(&'static str, bool)>, dark: bool) -> PopMenu {
        PopMenu { at: (x, y), target, items, dark }
    }

    /// Kept inside the app's window.
    pub fn rect(&self, r: Rect) -> Rect {
        let h = self.items.len() as i32 * ROW + 12;
        let x = self.at.0.min(r.x + r.w - W - 4).max(r.x + 4);
        let y = if self.at.1 + h > r.y + r.h - 4 { (self.at.1 - h).max(r.y + 4) } else { self.at.1 };
        Rect::new(x, y, W, h)
    }

    /// Which line is at (x, y): its words.
    pub fn item_at(&self, x: i32, y: i32, r: Rect) -> Option<&'static str> {
        let m = self.rect(r);
        if !m.contains(x, y) || y < m.y + 6 {
            return None;
        }
        self.items.get(((y - m.y - 6) / ROW) as usize).map(|i| i.0)
    }

    pub fn draw(&self, c: &mut Canvas, r: Rect) {
        let m = self.rect(r);
        let (bg, ink) = if self.dark { (rgb(44, 47, 54), rgb(236, 238, 242)) } else { (rgb(255, 255, 255), rgb(40, 44, 52)) };
        c.elevation(m.x, m.y, m.w, m.h, 10, 3);
        c.round_rect(m.x, m.y, m.w, m.h, 10, bg);
        for (k, (words, danger)) in self.items.iter().enumerate() {
            let y = m.y + 6 + k as i32 * ROW;
            if *danger && k > 0 {
                c.fill_rect(m.x + 12, y, m.w - 24, 1, if self.dark { rgb(70, 74, 82) } else { rgb(228, 231, 236) });
            }
            c.text(m.x + 18, y + 9, words, Size::Small, *danger, if *danger { rgb(214, 48, 49) } else { ink });
        }
    }
}
