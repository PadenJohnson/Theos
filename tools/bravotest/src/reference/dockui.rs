//! The taskbar as the desktop's own Rust laid it out and drew it until 29 December 2026
//! (`src/desktop.rs`: `dock_layout_on`, `dock_clock_w`, `dock_battery_w`, `draw_dock`), kept
//! to hold the part that does it now (`src/parts/dockui.bravo`) to. The canvas only notes
//! what's drawn on it, as the part's strokes; where the desktop drew an app's icon, the
//! battery, the speaker and the microphone, the canvas notes that they go there.

use crate::dockcheck::wide;
use crate::dockfacts::Stroke;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Small,
    Medium,
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

/// How wide words are: made up, the same for the part (`crate::dockcheck`).
fn text_width(s: &str, size: Size, bold: bool) -> i32 {
    wide(s, size == Size::Medium, bold)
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
    pub fn fill_rect_alpha(&mut self, x: i32, y: i32, w: i32, h: i32, col: u32, alpha: u32) {
        self.note(3, [x, y, w, h, alpha as i32, 0], col, "", false, false);
    }
    pub fn circle(&mut self, x: i32, y: i32, r: i32, col: u32) {
        self.note(4, [x, y, r, 0, 0, 0], col, "", false, false);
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
    /// What the desktop drew itself: an app's icon (40: where, and which thing on the left),
    /// the battery (41: its box), the speaker and the microphone (42, 43: their middles,
    /// and the ink).
    pub fn own(&mut self, kind: i64, n: [i32; 6], shade: u32) {
        self.note(kind, n, shade, "", false, false);
    }
}

const BAR_H: i32 = 66;
const DOCK_H: i32 = 56;
const DOCK_ICON: i32 = 42;
const DOCK_GAP: i32 = 8;
const INK: u32 = rgb(28, 32, 40);
const INK_DIM: u32 = rgb(96, 104, 116);
const GLASS: u32 = rgb(250, 251, 254);
const DARK_GLASS: u32 = rgb(26, 30, 40);

/// What's in the dock. (An app is the place it has among the things on the left, from 0:
/// the desktop had the app itself there, and asked it whether it's open, in front,
/// recording.)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockItem {
    Apps,
    Entry(usize),
    Gather,
    Lock,
    Keyboard,
    Battery,
    Sound,
    Listen,
    Power,
}

/// What of the desktop the taskbar is laid out and drawn from.
#[derive(Clone, Debug)]
pub struct Desktop {
    /// `dock_items()`: what's on the left, in order.
    pub items: Vec<DockItem>,
    /// Of each of those, where it's an app: open, the one in front, recording.
    pub open: Vec<bool>,
    pub focused: Vec<bool>,
    pub recording: Vec<bool>,
    /// `clock_strings()`.
    pub clock: String,
    pub date: String,
    /// There's a battery (`power.is_some()`); dictation is offered (`listen::offered()`).
    pub power: bool,
    pub listen: bool,
    /// The Applications menu, the sound's panel and the power menu are open; the on-screen
    /// keyboard; what dictation is doing (`listen::state()`).
    pub apps_menu: bool,
    pub sound_panel: bool,
    pub power_menu: bool,
    pub osk_open: bool,
    pub listen_state: u32,
    /// What the pointer's on, if it's on this screen, and its name (`dock_label`).
    pub hover: Option<DockItem>,
    pub label: Option<String>,
    /// `gfx::accent()`, `accent_deep()`, `accent_pale()`.
    pub accent: u32,
    pub accent_deep: u32,
    pub accent_pale: u32,
}

impl Desktop {
    const DOCK_DIVIDER: i32 = 14;

    fn dock_clock_w(&self) -> i32 {
        text_width(&self.clock, Size::Medium, true).max(text_width(&self.date, Size::Small, false)) + 8
    }

    fn dock_battery_w(&self) -> i32 {
        if self.power { text_width("100%", Size::Small, false).max(34) + 8 } else { 0 }
    }

    /// The taskbar on screen `m` and where everything in it is. The power button is last.
    pub fn dock_layout_on(&self, m: Rect) -> (Rect, Vec<(DockItem, Rect)>) {
        let items = &self.items;
        let n = items.len() as i32;
        let clock_w = self.dock_clock_w();
        let battery_w = self.dock_battery_w();
        let divider = if n > 1 { Self::DOCK_DIVIDER } else { 0 };
        let listen = self.listen;
        let fixed = 12 + 17 + clock_w + 10 + 40 + 10 + divider + if battery_w > 0 { battery_w + 6 } else { 0 } + 40 + 6 + if listen { 40 + 6 } else { 0 };
        let step = (DOCK_ICON + DOCK_GAP).min((m.w - 24 - fixed) / n.max(1)).max(24);
        let width = 12 + n * step - DOCK_GAP + fixed;
        let dock = Rect::new(m.x + (m.w - width) / 2, m.y + m.h - DOCK_H - (BAR_H - DOCK_H) / 2, width, DOCK_H);
        let iy = dock.y + (DOCK_H - DOCK_ICON) / 2 - 1;
        let mut v: Vec<(DockItem, Rect)> = items
            .iter()
            .enumerate()
            .map(|(i, &it)| (it, Rect::new(dock.x + 12 + i as i32 * step + if i > 0 { divider } else { 0 }, iy, DOCK_ICON, DOCK_ICON)))
            .collect();
        let px = dock.x + dock.w - 10 - 40;
        // (Right to left: the power button, the clock, the battery, the speaker, and the
        // microphone where dictation is offered.)
        let mut left = px - 10 - clock_w;
        if battery_w > 0 {
            left -= 6 + battery_w;
            v.push((DockItem::Battery, Rect::new(left, dock.y + 4, battery_w, DOCK_H - 8)));
        }
        left -= 6 + 40;
        v.push((DockItem::Sound, Rect::new(left, dock.y + (DOCK_H - 40) / 2, 40, 40)));
        if listen {
            left -= 6 + 40;
            v.push((DockItem::Listen, Rect::new(left, dock.y + (DOCK_H - 40) / 2, 40, 40)));
        }
        v.push((DockItem::Power, Rect::new(px, dock.y + (DOCK_H - 40) / 2, 40, 40)));
        (dock, v)
    }

    /// The clock's room, as a press on the clock looked for it.
    pub fn clock_room(&self, m: Rect) -> Rect {
        let (dock, items) = self.dock_layout_on(m);
        let px = items.last().map(|i| i.1.x).unwrap_or(dock.x + dock.w);
        Rect::new(px - 10 - self.dock_clock_w(), dock.y, self.dock_clock_w(), dock.h)
    }

    /// `in_use`: this screen's taskbar is the one in use (`s == self.dock_screen()`).
    pub fn draw_dock(&self, c: &mut Rec, s: Rect, in_use: bool) {
        let (dock, items) = self.dock_layout_on(s);
        c.elevation(dock.x, dock.y, dock.w, dock.h, 20, 2);
        c.glass(dock.x, dock.y, dock.w, dock.h, 20, GLASS, 118);
        let hover = self.hover;
        if items.len() > 1 && !matches!(items[1].0, DockItem::Battery | DockItem::Sound | DockItem::Listen | DockItem::Power) {
            // A divider between the Applications button and the open apps.
            let x = items[0].1.x + items[0].1.w + (DOCK_GAP + Self::DOCK_DIVIDER) / 2;
            c.fill_rect_alpha(x, dock.y + 14, 1, dock.h - 28, 0, 40);
        }
        for &(item, r) in &items {
            if hover == Some(item) && matches!(item, DockItem::Entry(_) | DockItem::Battery | DockItem::Gather | DockItem::Lock | DockItem::Sound | DockItem::Listen) && !(item == DockItem::Sound && self.sound_panel) {
                c.round_rect_alpha(r.x - 4, r.y - 4, r.w + 8, r.h + 8, 14, rgb(255, 255, 255), 170);
            }
            match item {
                DockItem::Apps => {
                    let open = self.apps_menu && in_use;
                    c.round_rect(r.x, r.y, r.w, r.h, 12, if open { self.accent_deep } else { self.accent });
                    for row in 0..3 {
                        for k in 0..3 {
                            c.round_rect(r.x + 10 + k * 8, r.y + 10 + row * 8, 6, 6, 2, rgb(255, 255, 255));
                        }
                    }
                }
                DockItem::Entry(e) => {
                    c.own(40, [r.x, r.y, r.w, r.h, e as i32 + 1, 0], 0);
                    if self.recording[e] {
                        // Recording: a red dot on the studio's icon.
                        c.circle(r.x + r.w - 6, r.y + 6, 7, rgb(255, 255, 255));
                        c.circle(r.x + r.w - 6, r.y + 6, 5, rgb(224, 58, 58));
                    }
                    if self.open[e] {
                        let focused = self.focused[e];
                        let w = if focused { 16 } else { 6 };
                        c.round_rect(r.x + r.w / 2 - w / 2, dock.y + dock.h - 6, w, 4, 2, if focused { self.accent } else { INK_DIM });
                    }
                }
                DockItem::Battery => c.own(41, [r.x, r.y, r.w, r.h, 0, 0], 0),
                DockItem::Sound => {
                    if self.sound_panel && in_use {
                        c.round_rect(r.x, r.y, r.w, r.h, 12, rgb(214, 220, 230));
                    }
                    c.own(42, [r.x + r.w / 2 - 2, r.y + r.h / 2, 0, 0, 0, 0], INK);
                }
                DockItem::Listen => {
                    let st = self.listen_state;
                    let on = st & 2 != 0;
                    if on {
                        c.round_rect(r.x, r.y, r.w, r.h, 12, self.accent_pale);
                    }
                    c.own(43, [r.x + r.w / 2, r.y + r.h / 2, 0, 0, 0, 0], if on { self.accent_deep } else { INK });
                    if st & 4 != 0 {
                        c.circle(r.x + r.w - 8, r.y + 8, 4, rgb(224, 58, 58));
                    } else if st & (8 | 16) != 0 {
                        c.circle(r.x + r.w - 8, r.y + 8, 4, self.accent);
                    }
                }
                DockItem::Keyboard => {
                    // A keyboard: its outline and three rows of keys.
                    let bg = if self.osk_open { self.accent_pale } else { rgb(234, 237, 242) };
                    c.round_rect(r.x + 2, r.y + 8, r.w - 4, r.h - 16, 10, bg);
                    c.round_rect(r.x + 7, r.y + 12, r.w - 14, r.h - 24, 4, INK_DIM);
                    for row in 0..2 {
                        for k in 0..5 {
                            c.fill_rect(r.x + 10 + k * 5, r.y + 15 + row * 5, 3, 3, rgb(255, 255, 255));
                        }
                    }
                    c.fill_rect(r.x + 14, r.y + 25, 14, 3, rgb(255, 255, 255));
                }
                DockItem::Gather => {
                    // Two windows, one in front of the other.
                    c.round_rect(r.x + 4, r.y + 8, r.w - 8, r.h - 16, 10, rgb(234, 237, 242));
                    let (bx, by) = (r.x + 11, r.y + 13);
                    c.round_rect(bx, by, 18, 14, 3, INK_DIM);
                    c.round_rect(bx + 1, by + 4, 16, 9, 2, rgb(234, 237, 242));
                    c.round_rect(bx + 8, by + 8, 18, 14, 3, INK);
                    c.round_rect(bx + 9, by + 12, 16, 9, 2, rgb(255, 255, 255));
                }
                DockItem::Lock => {
                    // A padlock.
                    c.round_rect(r.x + 4, r.y + 8, r.w - 8, r.h - 16, 10, rgb(255, 238, 214));
                    let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2);
                    c.circle(cx, cy - 5, 8, rgb(200, 120, 30));
                    c.circle(cx, cy - 5, 5, rgb(255, 238, 214));
                    c.fill_rect(cx - 8, cy - 5, 16, 5, rgb(255, 238, 214));
                    c.round_rect(cx - 10, cy - 2, 20, 15, 3, rgb(200, 120, 30));
                    c.circle(cx, cy + 4, 2, rgb(255, 238, 214));
                }
                DockItem::Power => {
                    let bg = if self.power_menu && in_use { rgb(214, 220, 230) } else { rgb(234, 237, 242) };
                    c.round_rect(r.x, r.y, r.w, r.h, 12, bg);
                    let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2 + 1);
                    c.circle(cx, cy, 9, INK);
                    c.circle(cx, cy, 7, bg);
                    c.fill_rect(cx - 3, cy - 11, 6, 7, bg);
                    c.round_rect(cx - 1, cy - 12, 3, 10, 1, INK);
                }
            }
        }
        // The name of what the pointer is on, in a small label above it (not while the
        // Applications menu is open there: it would only peep out from under it).
        if let Some((_, r)) = hover.filter(|_| !self.apps_menu).and_then(|h| items.iter().find(|(i, _)| *i == h)) {
            if let Some(label) = &self.label {
                let tw = text_width(label, Size::Small, true) + 24;
                let x = (r.x + r.w / 2 - tw / 2).clamp(s.x + 4, s.x + s.w - tw - 4);
                let y = dock.y - 40;
                c.elevation(x, y, tw, 30, 10, 1);
                c.glass(x, y, tw, 30, 10, DARK_GLASS, 190);
                c.text_centered(x + tw / 2, y + 7, label, Size::Small, true, rgb(255, 255, 255));
            }
        }
        // Separator, then the battery and the clock.
        let clock_w = self.dock_clock_w();
        let px = items.last().unwrap().1.x;
        let cx = px - 10 - clock_w;
        let sep = items.iter().find(|(it, _)| *it == DockItem::Listen).or(items.iter().find(|(it, _)| *it == DockItem::Sound)).map_or(cx, |(_, r)| r.x);
        c.fill_rect_alpha(sep - 9, dock.y + 12, 1, dock.h - 24, 0, 40);
        let (clock, date) = (&self.clock, &self.date);
        if date.is_empty() {
            c.text_centered(cx + clock_w / 2, dock.y + (dock.h - 20) / 2, clock, Size::Medium, true, INK);
        } else {
            c.text_centered(cx + clock_w / 2, dock.y + 7, clock, Size::Medium, true, INK);
            c.text_centered(cx + clock_w / 2, dock.y + 30, date, Size::Small, false, INK_DIM);
        }
    }
}
