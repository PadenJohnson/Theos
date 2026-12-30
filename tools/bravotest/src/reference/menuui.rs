//! The Applications menu as the desktop's own Rust laid it out and drew it until 30 December
//! 2026 (`src/desktop.rs`: `menu_cols`, `menu_box`, `menu_row`, `menu_has_foot`,
//! `menu_item`, `find_field`, `find_area`, `find_item`, `draw_apps_menu`), kept to hold the
//! part that does it now (`src/parts/menuui.bravo`) to. The canvas only notes what's drawn
//! on it, as the part's strokes; where the desktop drew a tile's icon and a found thing's
//! small icon, the canvas notes that they go there.

use super::dockui::{rgb, Rect, Size};
use crate::dockcheck::wide;
use crate::menufacts::Stroke;

fn text_width(s: &str, size: Size, bold: bool) -> i32 {
    wide(s, size == Size::Medium, bold)
}

/// Cut a name down to `max_px` wide, ending in "..." if shortened (`gfx::ellipsize`).
fn ellipsize(s: &str, max_px: i32, size: Size, bold: bool) -> String {
    if text_width(s, size, bold) <= max_px {
        return String::from(s);
    }
    let mut out = String::new();
    for ch in s.chars() {
        out.push(ch);
        if text_width(&out, size, bold) + text_width("...", size, bold) > max_px {
            out.pop();
            break;
        }
    }
    out + "..."
}

/// A canvas that only notes what's drawn on it.
#[derive(Default)]
pub struct Rec {
    pub strokes: Vec<Stroke>,
}

impl Rec {
    fn note(&mut self, kind: i64, n: [i32; 6], shade: u32, words: &str, big: bool, strong: bool) {
        self.strokes.push(Stroke { kind, a: n[0] as i64, b: n[1] as i64, c: n[2] as i64, d: n[3] as i64, e: n[4] as i64, f: n[5] as i64, shade: shade as i64, words: String::from(words), big, strong });
    }
    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, col: u32) {
        self.note(0, [x, y, w, h, 0, 0], col, "", false, false);
    }
    pub fn round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, col: u32) {
        self.note(1, [x, y, w, h, r, 0], col, "", false, false);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn round_rect_alpha(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, col: u32, alpha: u32) {
        self.note(2, [x, y, w, h, r, alpha as i32], col, "", false, false);
    }
    pub fn circle(&mut self, x: i32, y: i32, r: i32, col: u32) {
        self.note(4, [x, y, r, 0, 0, 0], col, "", false, false);
    }
    pub fn line_thick(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, t: i32, col: u32) {
        self.note(5, [x0, y0, x1, y1, t, 0], col, "", false, false);
    }
    /// (Words, and how wide they came out.)
    pub fn text(&mut self, x: i32, y: i32, s: &str, size: Size, bold: bool, col: u32) -> i32 {
        self.note(7, [x, y, 0, 0, 0, 0], col, s, size == Size::Medium, bold);
        text_width(s, size, bold)
    }
    pub fn text_centered(&mut self, x: i32, y: i32, s: &str, size: Size, bold: bool, col: u32) {
        self.note(8, [x, y, 0, 0, 0, 0], col, s, size == Size::Medium, bold);
    }
    pub fn elevation(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, level: i32) {
        self.note(15, [x, y, w, h, r, level], 0, "", false, false);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn glass(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, tint: u32, alpha: u32) {
        self.note(16, [x, y, w, h, r, alpha as i32], tint, "", false, false);
    }
    /// What the desktop drew itself: a tile's icon (50: where, and which tile from 1) and a
    /// found thing's small icon (51: its row's left and top, the row's height, and which).
    pub fn own(&mut self, kind: i64, n: [i32; 6]) {
        self.note(kind, n, 0, "", false, false);
    }
    /// And what's typed, with the mark after it (52): the desktop drew the words and put the
    /// mark where that left off (`let tw = c.text(...)`, then a box two dots wide at
    /// `x + tw + 2`), which only drawing the words says to the dot.
    pub fn typed(&mut self, x: i32, y: i32, s: &str, ink: u32, mark: u32) {
        self.note(52, [x, y, mark as i32, 0, 0, 0], ink, s, false, true);
    }
}

const INK: u32 = rgb(28, 32, 40);
const INK_DIM: u32 = rgb(96, 104, 116);
const GLASS: u32 = rgb(250, 251, 254);
const MENU_HEAD: i32 = 64;
const MENU_COL: i32 = 124;
const MENU_ROW: i32 = 110;
const MENU_FOOT: i32 = 44;
const FIND_ROW: i32 = 46;

/// Something the menu's search found: its name, what's said under it, the app that opens it.
#[derive(Clone, Debug)]
pub struct Hit {
    pub title: String,
    pub detail: String,
    pub app: String,
}

/// What of the desktop the menu is laid out and drawn from.
#[derive(Clone, Debug)]
pub struct Desktop {
    /// `dock_screen()`, and the top of the taskbar in use (`dock_layout().0.y`).
    pub screen: Rect,
    pub dock_y: i32,
    /// The folder that's open, by its name (None: the menu's first page).
    pub folder: Option<String>,
    pub menu_find: String,
    /// `menu_entries()`: each one's name and what it's for; and `menu_entries_count()`.
    pub entries: Vec<(String, String)>,
    pub count: usize,
    /// `apps_menu`: which is chosen (from 0, the tiles and then the things found).
    pub sel: usize,
    pub find_hits: Vec<Hit>,
    pub accent: u32,
    pub accent_pale: u32,
}

impl Desktop {
    pub fn menu_cols(&self) -> usize {
        let m = self.screen;
        let room = self.dock_y - 14 - m.y - 4;
        let n = self.count;
        let fits = |cols: usize| (cols as i32) * MENU_COL + 48 <= m.w;
        let tall = |cols: usize| MENU_HEAD + n.div_ceil(cols) as i32 * MENU_ROW + 12;
        if !fits(5) {
            4
        } else if tall(5) > room && fits(6) {
            6
        } else if n % 5 == 1 && n % 4 == 0 && tall(4) <= room {
            4
        } else {
            5
        }
    }

    pub fn menu_box(&self) -> Rect {
        let cols = self.menu_cols() as i32;
        let rows = self.count.div_ceil(cols as usize) as i32;
        let m = self.screen;
        let (w, mut h) = (cols * MENU_COL + 40, MENU_HEAD + rows * self.menu_row() + 12);
        // The line saying what the app is for, where there's room for it.
        if h + MENU_FOOT <= self.dock_y - 14 - m.y - 4 {
            h += MENU_FOOT;
        }
        Rect::new(m.x + (m.w - w) / 2, (self.dock_y - 14 - h).max(m.y + 4), w, h)
    }

    pub fn menu_row(&self) -> i32 {
        let m = self.screen;
        let room = self.dock_y - 14 - m.y - 4;
        let rows = self.count.div_ceil(self.menu_cols()).max(1) as i32;
        if MENU_HEAD + rows * MENU_ROW + 12 <= room {
            MENU_ROW
        } else {
            ((room - MENU_HEAD - 12) / rows).clamp(86, MENU_ROW)
        }
    }

    pub fn menu_has_foot(&self) -> bool {
        let rows = self.count.div_ceil(self.menu_cols()) as i32;
        self.menu_box().h > MENU_HEAD + rows * self.menu_row() + 12
    }

    pub fn menu_item(&self, i: usize) -> Rect {
        let b = self.menu_box();
        let cols = self.menu_cols();
        let row = self.menu_row();
        Rect::new(b.x + 20 + (i % cols) as i32 * MENU_COL, b.y + MENU_HEAD - 4 + (i / cols) as i32 * row, MENU_COL - 4, row - 4)
    }

    pub fn find_field(&self) -> Option<Rect> {
        if self.folder.is_some() {
            return None;
        }
        let b = self.menu_box();
        let fw = (b.w - text_width("Applications", Size::Medium, true) - 90).min(300);
        Some(Rect::new(b.x + b.w - 24 - fw, b.y + 16, fw, 36))
    }

    pub fn find_area(&self) -> (i32, i32, i32, usize) {
        let b = self.menu_box();
        let app_rows = self.entries.len().div_ceil(self.menu_cols()) as i32;
        let y0 = b.y + MENU_HEAD + app_rows * self.menu_row() + 30;
        let bottom = b.y + b.h - if self.menu_has_foot() { MENU_FOOT } else { 0 } - 6;
        let fit = ((bottom - y0) / FIND_ROW).max(0) as usize;
        (b.x + 20, y0, b.w - 40, self.find_hits.len().min(fit))
    }

    pub fn find_item(&self, k: usize) -> Rect {
        let (x, y, w, _) = self.find_area();
        Rect::new(x, y + k as i32 * FIND_ROW, w, FIND_ROW - 4)
    }

    pub fn draw_apps_menu(&self, c: &mut Rec) {
        let sel = self.sel;
        let b = self.menu_box();
        c.elevation(b.x, b.y, b.w, b.h, 24, 3);
        c.glass(b.x, b.y, b.w, b.h, 24, GLASS, 152);
        // The heading, and the box to type in to find an app.
        let title = self.folder.as_deref().unwrap_or("Applications");
        c.text(b.x + 26, b.y + 22, title, Size::Medium, true, INK);
        if let Some(f) = self.find_field() {
            c.round_rect_alpha(f.x, f.y, f.w, f.h, 18, rgb(255, 255, 255), 190);
            // A magnifying glass.
            let (gx, gy) = (f.x + 20, f.y + 16);
            c.circle(gx, gy, 7, INK_DIM);
            c.circle(gx, gy, 5, rgb(250, 251, 253));
            c.line_thick(gx + 4, gy + 4, gx + 9, gy + 9, 3, INK_DIM);
            if self.menu_find.is_empty() {
                c.fill_rect(f.x + 38, f.y + 9, 2, 18, self.accent);
                c.text(f.x + 46, f.y + 9, "Type to find anything", Size::Small, false, INK_DIM);
            } else {
                c.typed(f.x + 38, f.y + 9, &self.menu_find, INK, self.accent);
            }
        }
        let entries = &self.entries;
        if entries.is_empty() && self.find_hits.is_empty() {
            let msg = format!("Nothing found for \"{}\"", self.menu_find.trim());
            c.text_centered(b.x + b.w / 2, b.y + MENU_HEAD + 40, &msg, Size::Medium, false, INK_DIM);
            c.text_centered(b.x + b.w / 2, b.y + MENU_HEAD + 76, "Backspace takes letters away; Esc shows all the apps", Size::Small, false, INK_DIM);
        }
        for (i, e) in entries.iter().enumerate() {
            let r = self.menu_item(i);
            if i == sel {
                c.round_rect_alpha(r.x, r.y, r.w, r.h, 16, self.accent_pale, 200);
            }
            let compact = r.h < MENU_ROW - 4;
            let top = if compact { 3 } else { 8 };
            c.own(50, [r.x + (r.w - 64) / 2, r.y + top, 0, 0, i as i32 + 1, 0]);
            // The whole name: on two lines if it's long (one on a short screen).
            let bold = i == sel;
            let full = e.0.as_str();
            let (first, second) = match full.rfind(' ').filter(|_| !compact && text_width(full, Size::Small, bold) > r.w - 6) {
                Some(k) => (&full[..k], Some(&full[k + 1..])),
                None => (full, None),
            };
            let first = ellipsize(first, r.w - 6, Size::Small, bold);
            c.text_centered(r.x + r.w / 2, r.y + top + 68, &first, Size::Small, bold, INK);
            if let Some(s) = second {
                let s = ellipsize(s, r.w - 6, Size::Small, bold);
                c.text_centered(r.x + r.w / 2, r.y + 92, &s, Size::Small, bold, INK);
            }
        }
        // Your things that match what's typed: files, people, notes.
        let (_, fy, _, shown) = self.find_area();
        if shown > 0 {
            c.text(b.x + 28, fy - 24, "Your things", Size::Small, true, INK_DIM);
        }
        for (k, h) in self.find_hits.iter().take(shown).enumerate() {
            let r = self.find_item(k);
            let on = sel == entries.len() + k;
            if on {
                c.round_rect(r.x, r.y, r.w, r.h, 12, self.accent_pale);
            }
            c.own(51, [r.x + 12, r.y, 0, r.h, k as i32 + 1, 0]);
            let title = ellipsize(&h.title, r.w - 70, Size::Small, true);
            c.text(r.x + 48, r.y + 3, &title, Size::Small, true, INK);
            let detail = ellipsize(&h.detail, r.w - 70, Size::Small, false);
            c.text(r.x + 48, r.y + 22, &detail, Size::Small, false, INK_DIM);
        }
        // What the chosen app is for.
        if self.menu_has_foot() {
            if let Some(h) = sel.checked_sub(entries.len()).and_then(|k| self.find_hits.get(k)).filter(|_| sel < entries.len() + shown) {
                let y = b.y + b.h - MENU_FOOT;
                c.fill_rect(b.x + 24, y, b.w - 48, 1, rgb(222, 226, 234));
                let about = format!("Enter or a click opens it in {}", h.app);
                c.text_centered(b.x + b.w / 2, y + 12, &about, Size::Small, false, INK_DIM);
            }
            if let Some(e) = entries.get(sel) {
                let y = b.y + b.h - MENU_FOOT;
                c.fill_rect(b.x + 24, y, b.w - 48, 1, rgb(222, 226, 234));
                let name = e.0.as_str();
                let nw = text_width(name, Size::Small, true);
                let about = ellipsize(&e.1, b.w - 64 - nw - 16, Size::Small, false);
                let total = nw + 12 + text_width(&about, Size::Small, false);
                let x = b.x + (b.w - total) / 2;
                c.text(x, y + 12, name, Size::Small, true, INK);
                c.text(x + nw + 12, y + 12, &about, Size::Small, false, INK_DIM);
            }
        }
    }
}
