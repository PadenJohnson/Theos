//! The Settings window: a sidebar of sections (Appearance, Date & time, Display, Sound, Mouse,
//! Spelling, This PC, About), each a page of cards with switches, segmented buttons and
//! drop-down lists. Display has the two-screen arrangement, Sound where sound plays, and This
//! PC the processor, motherboard, memory and sensors, live. The desktop can open it at a
//! given page (its right-click menus do).
//!
//! What's on a page, where, and what a press on it asks for is laid out by the kernel's part
//! `parts/settingsui.bravo`, once for each change, from what the kernel knows (`facts`,
//! below; `settingsfacts.rs` is the part's records) and what the window remembers; so
//! drawing and pressing always agree. Here: gathering that, drawing the things the part
//! lists (`settingsacts.rs`), carrying out what a press asks for, and the background chooser.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::gfx::{mix, rgb, text_width, Canvas, Rect, Size};
use crate::settings::{Settings, ALIGNS_SIDE, ALIGNS_STACKED, BACKGROUNDS, POINTER_SIZES, DOUBLE_CLICK, VOICES, SPEECH_SPEEDS, COLOURS, MAGNIFIER, KIDS_CHOICES, NO_PIN, BREAKS, BEDTIMES, SAVERS, SAVER_WAIT, SCREENS, SIDES, SIZES, SLIDE_TIME, VOLUMES, SLEEP_WAIT, BRIGHTNESS, TONE_STEPS, NIGHT, WARMTH};
use crate::wallpaper::{CUSTOM, FIRST_PHOTO, PHOTOS};
use crate::parts::{Val, Value};
use crate::settingsacts::{thing, Act, Drop, It, DROPS};
pub use crate::settingsacts::{Page, PersonAct};
use crate::settingsfacts as told;


const INK: u32 = rgb(32, 36, 44);
const DIM: u32 = rgb(108, 114, 126);
const OFF: u32 = rgb(232, 235, 240);
const LINE: u32 = rgb(226, 229, 234);
const PAGE_BG: u32 = rgb(246, 247, 249);
const SIDE_BG: u32 = rgb(238, 241, 245);
const SIDEBAR: i32 = 220;

pub enum SettingsAction {
    None,
    /// Open the Voice Recorder.
    Recorder,
    Redraw,
    Change(Settings),
    SetClock { y: u16, mo: u8, d: u8, h: u8, mi: u8 },
    /// Restart in this resolution (None = the firmware's choice).
    Resolution(Option<(u32, u32)>),
    /// Open the Photo Frame app (more screensaver settings).
    Screensaver,
    /// Play the test sound through this output.
    TestSound(u32),
    /// The screen's brightness was set (per cent).
    Brightness(u8),
    /// Read a sample sentence in the chosen voice.
    TrySpeech,
    /// Choose the grown-up PIN (and then turn kids mode on, if `then_on`).
    KidsPin { then_on: bool },
    /// The people who use the computer (`people.rs`).
    People(PersonAct),
    /// Check this computer (`checkup.rs`).
    CheckComputer,
}

/// The line under a page's name in the sidebar.
fn blurb(page: Page) -> &'static str {
    match page {
        Page::Appearance => "Background, text, colours",
        Page::DateTime => "Clock, date, time",
        Page::Display => "Screens, resolution",
        Page::Sound => "Speakers, reading aloud",
        Page::Mouse => "Pointer, clicks, keyboard layout",
        Page::Bluetooth => "Keyboards, mice, sound",
        Page::Spelling => "Language, your words",
        Page::Kids => "Kids mode, grown-up PIN",
        Page::People => "Who uses this computer",
        Page::ThisPc if crate::aml::latest().is_some_and(|p| p.has_battery()) => "Battery, CPU, memory",
        Page::ThisPc => "CPU, memory, sensors",
        Page::About => "Version, screen, graphics",
    }
}

pub struct SettingsApp {
    page: Page,
    /// Date and time being edited: year, month, day, hour, minute.
    t: (u16, u8, u8, u8, u8),
    edited: bool,
    /// The month shown in the date picker.
    month: (u16, u8),
    /// An open drop-down list and the box it drops from.
    open: Option<(Drop, Rect)>,
    /// The background chooser is open.
    bg_picker: bool,
    /// The region whose towns Date & time lists (None: the chosen town's).
    region: Option<usize>,
    /// The keyboard layouts are listed to choose from (Mouse & keyboard): for the second
    /// layout?
    pick_layout: Option<bool>,
    /// How far the page is scrolled.
    scroll: i32,
    /// Previews of the built-in photos, and of the user's own desktop picture.
    thumbs: Vec<crate::image::Image>,
    custom_thumb: Option<crate::image::Image>,
    /// Sound: show every output, not only what's connected.
    all_outputs: bool,
    /// People: "Remove" was clicked for this person (the button now asks to be sure).
    remove_ask: Option<u32>,
    /// Display: one of the two screens in the picture is held, to be put where it stands.
    screen_drag: Option<ScreenDrag>,
}

/// A screen of the Display page's picture held by the pointer: which (0: the one the PC
/// started on), where it was pressed and where the pointer is now, whether it has moved
/// further than a click's wobble, and where the two screens were in the picture.
#[derive(Clone, Copy)]
struct ScreenDrag {
    which: usize,
    from: (i32, i32),
    to: (i32, i32),
    moved: bool,
    at: [Rect; 2],
}

impl ScreenDrag {
    /// The two screens' places in the picture with the held one where the pointer has it.
    fn now(&self) -> [Rect; 2] {
        let mut at = self.at;
        let r = &mut at[self.which];
        *r = Rect::new(r.x + self.to.0 - self.from.0, r.y + self.to.1 - self.from.1, r.w, r.h);
        at
    }

    /// Where the second screen is next to the first, and how the two line up, as the picture
    /// has them now: the side it's furthest out on (for its size), and of the three ways of
    /// lining up the nearest (the one in use, where it makes no difference).
    fn placed(&self, s: &Settings) -> (usize, usize) {
        let [a, b] = self.now();
        let (dx, dy) = ((b.x * 2 + b.w) - (a.x * 2 + a.w), (b.y * 2 + b.h) - (a.y * 2 + a.h));
        let beside = (dx.abs() as i64) * (a.h + b.h).max(1) as i64 >= (dy.abs() as i64) * (a.w + b.w).max(1) as i64;
        let nearest = |off: i32, len_a: i32, len_b: i32| {
            let ways = [0, (len_a - len_b) / 2, len_a - len_b];
            let far = |k: usize| (off - ways[k]).abs();
            let best = (0..3).map(far).min().unwrap_or(0);
            if far(s.align.min(2)) == best { s.align.min(2) } else { (0..3).find(|&k| far(k) == best).unwrap_or(1) }
        };
        if beside {
            (if dx < 0 { 0 } else { 1 }, nearest(b.y - a.y, a.h, b.h))
        } else {
            (if dy < 0 { 2 } else { 3 }, nearest(b.x - a.x, a.w, b.w))
        }
    }

    /// Where the held screen would come to rest if let go now, next to the other one as the
    /// picture has that one: the two as `Settings::arrange` puts them for that side and
    /// lining-up, moved so that the other one lies where it's drawn.
    fn rest(&self, s: &Settings) -> Rect {
        let (side, align) = self.placed(s);
        let mut n = *s;
        (n.side, n.align) = (side, align);
        let [a, b] = self.at;
        let (_, parts) = n.arrange((a.w.max(1) as usize, a.h.max(1) as usize), (b.w.max(1) as usize, b.h.max(1) as usize));
        let (other, there) = (self.at[1 - self.which], parts[1 - self.which]);
        let p = parts[self.which];
        Rect::new(other.x + p.0 as i32 - there.0 as i32, other.y + p.1 as i32 - there.1 as i32, p.2 as i32, p.3 as i32)
    }
}

/// The resolutions offered: the PC's modes that are big enough for Theos's desktop.
fn res_modes() -> Vec<(u32, u32)> {
    let info = crate::display::INFO.lock().clone().unwrap_or_default();
    info.modes.into_iter().filter(|&m| crate::display::usable(m)).collect()
}

impl SettingsApp {
    pub fn new() -> SettingsApp {
        let thumbs = PHOTOS.iter().filter_map(|p| crate::image::decode(p.2).ok()).collect();
        let mut s = SettingsApp { page: Page::Appearance, t: (2026, 1, 1, 0, 0), edited: false, month: (2026, 1), open: None, bg_picker: false, pick_layout: None, region: None, scroll: 0, thumbs, custom_thumb: None, all_outputs: false, remove_ask: None, screen_drag: None };
        s.reload_time();
        s
    }

    /// Start editing from the current clock (when the window opens).
    pub fn reload_time(&mut self) {
        let (y, mo, d) = crate::rtc::date();
        let (h, mi, _) = crate::rtc::time();
        self.t = (y, mo, d, h, mi);
        self.month = (y, mo);
        self.edited = false;
        self.bg_picker = false;
        self.open = None;
    }

    /// Show this page (the desktop's right-click menu), with the background chooser open
    /// if asked.
    pub fn show(&mut self, page: Page, bg_picker: bool) {
        self.page = page;
        self.scroll = 0;
        self.open = None;
        self.bg_picker = bg_picker;
    }

    /// The user's own desktop picture changed (None = there isn't one).
    pub fn set_custom_thumb(&mut self, img: Option<crate::image::Image>) {
        self.custom_thumb = img;
    }

    fn content(r: Rect) -> Rect {
        Rect::new(r.x + SIDEBAR, r.y, r.w - SIDEBAR, r.h)
    }


    // ---- layout: by the kernel's part `parts/settingsui.bravo` --------------------------

    /// What the window itself remembers, as the part takes it.
    fn shown(&self) -> told::Shown {
        let (year, month, day, hour, minute) = self.t;
        told::Shown {
            page: Page::ALL.iter().position(|p| *p == self.page).unwrap_or(0) as i64,
            year: year as i64,
            month: month as i64,
            day: day as i64,
            hour: hour as i64,
            minute: minute as i64,
            edited: self.edited,
            calendar_year: self.month.0 as i64,
            calendar_month: self.month.1 as i64,
            open: self.open.map_or(-1, |(d, _)| DROPS.iter().position(|x| *x == d).unwrap_or(0) as i64),
            from: self.open.map_or(told::Rect::default(), |(_, b)| rect(b)),
            region: self.region.map_or(-1, |k| k as i64),
            layouts: self.pick_layout.map_or(-1, |second| second as i64),
            scrolled: self.scroll as i64,
            all_outputs: self.all_outputs,
            remove_asked: self.remove_ask.map_or(-1, |id| id as i64),
        }
    }

    /// Everything in the window (where, and what a press does): the sidebar's pages, then the
    /// page that's shown, laid out by the part from what the kernel knows now.
    fn items(&self, r: Rect, s: &Settings, screen: (usize, usize), saved: bool) -> Vec<(Rect, It)> {
        let (f, shown) = (facts(self.page, s, screen, saved), self.shown());
        // (A picture and the presses on it ask for the same page several times over: once to
        // draw it, again for its scroll bar and for how far it goes. The part is asked once.)
        let mut laid = LAID.lock();
        if let Some(k) = laid.iter().position(|l| l.window == r && l.shown == shown && l.settings == *s && l.facts == f) {
            return laid[k].items.clone();
        }
        let said = ask("items", vec![f.val(), shown.val(), s.to_val(), rect(r).val()]);
        let items: Vec<(Rect, It)> = said.map_or(Vec::new(), |v| v.items().iter().map(|i| thing(&told::Item::of(i))).collect());
        if laid.len() >= 3 {
            laid.remove(0);
        }
        laid.push(Laid { facts: f, shown, settings: *s, window: r, items: items.clone() });
        items
    }

    /// Where the sidebar's item `k` is: roomy (a name and a line under it), or closer
    /// together and names only when the window is short.
    fn side_item(r: Rect, k: usize) -> Rect {
        let n = Page::ALL.len() as i32;
        let pitch = ((r.h - 70 - 56) / n).clamp(30, 58);
        Rect::new(r.x + 12, r.y + 70 + k as i32 * pitch, SIDEBAR - 24, pitch - 6)
    }

    /// The page shows readings that change (the desktop redraws it every second).
    pub fn live(&self) -> bool {
        matches!(self.page, Page::ThisPc | Page::Sound) && !self.bg_picker
    }


    // ---- drop-down lists ----------------------------------------------------------------

    /// A list's choices, how many columns to show them in, and which is chosen.
    fn options(&self, d: Drop, s: &Settings) -> (Vec<String>, usize, Option<usize>) {
        let which = DROPS.iter().position(|x| *x == d).unwrap_or(0) as i64;
        match ask("dropped", vec![facts(self.page, s, (0, 0), true).val(), self.shown().val(), s.to_val(), Val::Whole(which)]) {
            Some(v) => {
                let all = told::Dropped::of(&v);
                (all.words, all.across.max(1) as usize, usize::try_from(all.chosen).ok())
            }
            None => (Vec::new(), 1, None),
        }
    }

    /// Where the open list's choices are, below its box (above it if there's no room).
    fn option_rects(&self, r: Rect, s: &Settings) -> Vec<Rect> {
        let said = ask("dropped_places", vec![facts(self.page, s, (0, 0), true).val(), self.shown().val(), s.to_val(), rect(r).val()]);
        said.map_or(Vec::new(), |v| v.items().iter().map(|b| unrect(&told::Rect::of(b))).collect())
    }

    fn choose(&mut self, d: Drop, i: usize, s: &Settings) -> SettingsAction {
        let (y, mo, dd, h, mi) = self.t;
        let mut n = *s;
        match d {
            Drop::Hour => {
                let h = if s.clock24 { i as u8 } else { i as u8 + if h >= 12 { 12 } else { 0 } };
                self.t = (y, mo, dd, h, mi);
                self.edited = true;
            }
            Drop::Minute => {
                self.t = (y, mo, dd, h, i as u8);
                self.edited = true;
            }
            Drop::Resolution => {
                let info = crate::display::INFO.lock().clone().unwrap_or_default();
                if let Some(&m) = res_modes().get(i) {
                    if m != info.current {
                        return SettingsAction::Resolution(Some(m));
                    }
                }
            }
            Drop::Saver => n.saver = i,
            Drop::SaverWait => n.saver_wait = i,
            Drop::SleepWait => n.sleep_wait = i,
            Drop::SlideTime => n.slide_time = i,
            Drop::Bedtime => n.bedtime = i,
            Drop::Refresh => n.refresh = if i == 0 { 0 } else { crate::display::refresh_choices().get(i - 1).copied().unwrap_or(0) },
            Drop::Region => self.region = Some(i),
            Drop::Town => {
                let region = self.region.or_else(|| crate::places::chosen(s.place).map(|p| p.region as usize)).unwrap_or(0);
                if let Some(p) = crate::places::places().into_iter().filter(|p| p.region as usize == region).nth(i) {
                    n.place = p.number;
                }
            }
        }
        n.mouse = if n.pointer_speed <= 7 { 0 } else if n.pointer_speed <= 11 { 1 } else { 2 };
        if n != *s {
            SettingsAction::Change(n)
        } else {
            SettingsAction::Redraw
        }
    }

    // ---- drawing ------------------------------------------------------------------------

    /// `screen` = physical screen size (decides which text sizes fit); `saved` says
    /// whether settings are kept across restarts.
    pub fn draw(&self, c: &mut Canvas, r: Rect, s: &Settings, screen: (usize, usize), saved: bool) {
        c.fill_rect(r.x, r.y, r.w, r.h, PAGE_BG);
        c.fill_rect(r.x, r.y, SIDEBAR, r.h, SIDE_BG);
        c.fill_rect(r.x + SIDEBAR - 1, r.y, 1, r.h, LINE);
        c.text(r.x + 24, r.y + 20, "Settings", Size::Medium, true, INK);
        let cr = Self::content(r);
        if self.bg_picker {
            self.draw_sidebar_only(c, r, s);
            self.draw_bg_picker(c, cr, s);
            return;
        }
        let items = self.items(r, s, screen, saved);
        // Sidebar items aren't scrolled; the page is, under its title.
        for (b, it) in items.iter().filter(|(_, it)| matches!(it, It::Side { .. })) {
            Self::draw_item(self, c, *b, it, s);
        }
        // (Where there's room under the sidebar.)
        let last = Self::side_item(r, Page::ALL.len() - 1);
        if r.y + r.h - 34 > last.y + last.h + 8 {
            c.text(r.x + 24, r.y + r.h - 34, if saved { "Changes are saved" } else { "Changes last until turned off" }, Size::Small, false, DIM);
        }
        let body = Rect::new(cr.x, cr.y + 64, cr.w, cr.h - 64);
        c.set_clip(body);
        // (A screen of Display's picture that's held and has moved is drawn last, where the
        // pointer has it, over a pale mark of where it would come to rest.)
        let held = self.screen_drag.filter(|d| d.moved);
        let is_held = |it: &It| held.is_some_and(|d| matches!(it, It::Monitor { .. }) && it.act() == Act::MainScreen(d.which));
        for (b, it) in items.iter().filter(|(_, it)| !matches!(it, It::Side { .. }) && !is_held(it)) {
            Self::draw_item(self, c, *b, it, s);
        }
        if let (Some(d), Some((_, it))) = (held, items.iter().find(|(_, it)| is_held(it))) {
            let rest = d.rest(s);
            c.round_rect_alpha(rest.x, rest.y, rest.w, rest.h, 8, crate::gfx::accent(), 70);
            Self::draw_item(self, c, d.now()[d.which], it, s);
        }
        c.reset_clip();
        c.set_clip(r);
        c.fill_rect(cr.x, cr.y, cr.w, 64, PAGE_BG);
        c.text(cr.x + 32, cr.y + 22, self.page.name(), Size::Medium, true, INK);
        // An open list goes over everything.
        if let Some((d, _)) = self.open {
            let rects = self.option_rects(cr, s);
            let (opts, _, sel) = self.options(d, s);
            if let (Some(f), Some(l)) = (rects.first(), rects.last()) {
                let (x0, y0) = (rects.iter().map(|b| b.x).min().unwrap_or(f.x) - 6, f.y - 6);
                let (x1, y1) = (rects.iter().map(|b| b.x + b.w).max().unwrap_or(l.x + l.w) + 6, l.y + l.h + 6);
                c.shadow(x0, y0, x1 - x0, y1 - y0, 10, 14, 70);
                c.round_rect(x0, y0, x1 - x0, y1 - y0, 10, rgb(255, 255, 255));
                c.outline_rect(x0, y0, x1 - x0, y1 - y0, LINE);
            }
            for (i, b) in rects.iter().enumerate() {
                let on = sel == Some(i);
                if on {
                    c.round_rect(b.x + 2, b.y + 2, b.w - 4, b.h - 4, 6, crate::gfx::accent());
                }
                let col = if on { rgb(255, 255, 255) } else { INK };
                if b.w <= 60 {
                    c.text_centered(b.x + b.w / 2, b.y + 8, &opts[i], Size::Small, on, col);
                } else {
                    c.text(b.x + 14, b.y + 8, &opts[i], Size::Small, on, col);
                }
            }
        }
    }

    fn draw_sidebar_only(&self, c: &mut Canvas, r: Rect, s: &Settings) {
        for (k, p) in Page::ALL.iter().enumerate() {
            let b = Self::side_item(r, k);
            self.draw_item(c, b, &It::Side { page: *p, on: *p == self.page }, s);
        }
    }

    fn draw_item(&self, c: &mut Canvas, b: Rect, it: &It, s: &Settings) {
        match it {
            It::Card => {
                c.round_rect(b.x, b.y, b.w, b.h, 12, rgb(255, 255, 255));
                c.outline_rect(b.x + 6, b.y, b.w - 12, 1, LINE);
                c.outline_rect(b.x + 6, b.y + b.h - 1, b.w - 12, 1, LINE);
            }
            It::Text { s: t, size, bold, col } => {
                if t.is_empty() {
                    c.fill_rect(b.x, b.y, b.w, b.h, *col);
                } else {
                    c.text(b.x, b.y, t, *size, *bold, *col);
                }
            }
            It::Button { label, primary, act } => {
                let enabled = *act != Act::None;
                let (bg, fg) = match (primary, enabled) {
                    (true, true) => (crate::gfx::accent(), rgb(255, 255, 255)),
                    (_, false) => (rgb(240, 242, 245), rgb(176, 182, 190)),
                    _ => (OFF, INK),
                };
                c.round_rect(b.x, b.y, b.w, b.h, 8, bg);
                c.text_centered(b.x + b.w / 2, b.y + b.h / 2 - 9, label, Size::Small, true, fg);
            }
            It::Seg { label, on, ok, ends, .. } => {
                let bg = if *on { crate::gfx::accent() } else { OFF };
                let fg = if *on { rgb(255, 255, 255) } else if *ok { INK } else { rgb(180, 186, 194) };
                // Rounded only at the outer ends.
                c.round_rect(b.x, b.y, b.w, b.h, 8, bg);
                if !ends.0 {
                    c.fill_rect(b.x, b.y, 10, b.h, bg);
                }
                if !ends.1 {
                    c.fill_rect(b.x + b.w - 10, b.y, 10, b.h, bg);
                    c.fill_rect(b.x + b.w - 1, b.y + 8, 1, b.h - 16, if *on { bg } else { rgb(210, 214, 220) });
                }
                c.text_centered(b.x + b.w / 2, b.y + b.h / 2 - 9, label, Size::Small, true, fg);
            }
            It::Face { id } => {
                if let Some(person) = crate::people::STATUS.lock().0.iter().find(|p| p.id == *id) {
                    crate::people::draw_person(c, b.x + b.w / 2, b.y + b.h / 2, b.w / 2, person);
                }
            }
            It::Slider { value, max, .. } => {
                // The track with a mark at each step (a bigger one at normal), filled up to
                // the knob.
                let (max, v) = (*max as i32, *value as i32);
                let cy = b.y + b.h / 2;
                let x_of = |k: i32| b.x + 8 + (b.w - 16) * (k - 1) / (max - 1).max(1);
                c.round_rect(b.x, cy - 3, b.w, 6, 3, rgb(214, 218, 224));
                c.round_rect(b.x, cy - 3, x_of(v) - b.x, 6, 3, crate::gfx::accent());
                for k in 1..=max {
                    let h = if k == 10 { 7 } else { 3 };
                    c.fill_rect(x_of(k), cy + 6, 1, h, if k == 10 { INK } else { DIM });
                }
                c.circle(x_of(v), cy, 10, crate::gfx::accent());
                c.circle(x_of(v), cy, 7, rgb(255, 255, 255));
            }
            It::Toggle { on, .. } => {
                c.round_rect(b.x, b.y, b.w, b.h, b.h / 2, if *on { crate::gfx::accent() } else { rgb(204, 208, 214) });
                let k = b.h - 6;
                let kx = if *on { b.x + b.w - 3 - k } else { b.x + 3 };
                c.circle(kx + k / 2, b.y + b.h / 2, k / 2, rgb(255, 255, 255));
            }
            It::Drop { label, act } => {
                let enabled = *act != Act::None;
                let open = matches!((self.open, act), (Some((d, _)), Act::Open(e)) if d == *e);
                c.round_rect(b.x, b.y, b.w, b.h, 8, if open { crate::gfx::accent() } else { rgb(214, 218, 224) });
                c.round_rect(b.x + 1, b.y + 1, b.w - 2, b.h - 2, 7, rgb(255, 255, 255));
                c.text(b.x + 14, b.y + b.h / 2 - 9, label, Size::Small, false, if enabled { INK } else { DIM });
                if enabled {
                    let (ax, ay) = (b.x + b.w - 22, b.y + b.h / 2 - 2);
                    c.triangle([(ax - 5, ay - 2), (ax + 5, ay - 2), (ax, ay + 4)], DIM);
                }
            }
            It::Day { label, sel, today, .. } => {
                if *sel {
                    c.round_rect(b.x, b.y, b.w, b.h, 8, crate::gfx::accent());
                } else if *today {
                    c.round_rect(b.x, b.y, b.w, b.h, 8, rgb(222, 234, 252));
                }
                c.text_centered(b.x + b.w / 2, b.y + b.h / 2 - 9, label, Size::Small, *sel || *today, if *sel { rgb(255, 255, 255) } else { INK });
            }
            It::BgPreview => self.draw_bg_tile(c, b, s.background, false),
            It::Radio { on, .. } => {
                let (cx, cy, r) = (b.x + b.w / 2, b.y + b.h / 2, b.w / 2);
                c.circle(cx, cy, r, if *on { crate::gfx::accent() } else { rgb(190, 196, 204) });
                c.circle(cx, cy, r - 2, rgb(255, 255, 255));
                if *on {
                    c.circle(cx, cy, r - 6, crate::gfx::accent());
                }
            }
            It::Hit { .. } => {}
            It::Monitor { name, res, main, shows, .. } => {
                c.round_rect(b.x, b.y, b.w, b.h, 8, if *main { crate::gfx::accent() } else { rgb(70, 76, 88) });
                let glass = match (shows, main) {
                    (2, _) => rgb(28, 30, 36),
                    (_, true) => rgb(92, 158, 230),
                    _ => rgb(126, 176, 228),
                };
                let inner = Rect::new(b.x + 4, b.y + 4, b.w - 8, b.h - 8);
                c.round_rect(inner.x, inner.y, inner.w, inner.h, 5, glass);
                if *main {
                    // The dock.
                    let dw = (inner.w / 3).max(12);
                    c.round_rect(inner.x + (inner.w - dw) / 2, inner.y + inner.h - 9, dw, 5, 2, rgb(240, 244, 250));
                }
                let white = rgb(255, 255, 255);
                let line2 = match shows {
                    1 => String::from("Same picture"),
                    2 => String::from("Not used"),
                    _ => res.clone(),
                };
                let n = crate::photos::ellipsize(name, inner.w - 8, Size::Small, true);
                let l2 = crate::photos::ellipsize(&line2, inner.w - 8, Size::Small, false);
                let cy = inner.y + inner.h / 2;
                let col = if *shows == 2 { rgb(150, 156, 166) } else { white };
                if inner.h >= 52 {
                    c.text_centered(inner.x + inner.w / 2, cy - 21, &n, Size::Small, true, col);
                    c.text_centered(inner.x + inner.w / 2, cy + 1, &l2, Size::Small, false, col);
                } else {
                    c.text_centered(inner.x + inner.w / 2, cy - 10, &n, Size::Small, true, col);
                }
            }
            It::Side { page, on } => {
                if *on {
                    c.round_rect(b.x, b.y, b.w, b.h, 10, rgb(255, 255, 255));
                    c.round_rect(b.x + 4, b.y + b.h / 4, 4, b.h / 2, 2, crate::gfx::accent());
                }
                if b.h >= 46 {
                    c.text(b.x + 18, b.y + 6, page.name(), Size::Small, true, if *on { crate::gfx::accent() } else { INK });
                    c.text(b.x + 18, b.y + 27, blurb(*page), Size::Small, false, DIM);
                } else {
                    // A short window: the names only.
                    c.text(b.x + 18, b.y + (b.h - 18) / 2, page.name(), Size::Small, true, if *on { crate::gfx::accent() } else { INK });
                }
            }
        }
    }

    // ---- input --------------------------------------------------------------------------

    fn step_month(&mut self, delta: i32) {
        let (y, m) = self.month;
        let k = y as i32 * 12 + m as i32 - 1 + delta;
        self.month = ((k / 12).clamp(2000, 2099) as u16, (k % 12 + 1) as u8);
    }

    pub fn on_press(&mut self, x: i32, y: i32, r: Rect, s: &Settings, screen: (usize, usize)) -> SettingsAction {
        let cr = Self::content(r);
        if self.bg_picker {
            for (k, p) in Page::ALL.iter().enumerate() {
                if Self::side_item(r, k).contains(x, y) {
                    self.show(*p, false);
                    return SettingsAction::Redraw;
                }
            }
            return self.bg_picker_press(x, y, cr, s);
        }
        if let Some((d, _)) = self.open {
            let picked = self.option_rects(cr, s).iter().position(|b| b.contains(x, y));
            self.open = None;
            return match picked {
                Some(i) => self.choose(d, i, s),
                None => SettingsAction::Redraw,
            };
        }
        let items = self.items(r, s, screen, true);
        let body = Rect::new(cr.x, cr.y + 64, cr.w, cr.h - 64);
        let hit = items.iter().rev().find(|(b, it)| b.contains(x, y) && it.act() != Act::None && (matches!(it, It::Side { .. }) || body.contains(x, y)));
        let Some((b, it)) = hit else { return SettingsAction::None };
        let (b, act) = (*b, it.act());
        // One of the two screens in Display's picture, with the desktop across both: held
        // until the button comes up (`on_release`), to be put where it stands on the desk; let
        // go where it was pressed, it's made the main one, as a press has always done.
        if let (It::Monitor { .. }, Act::MainScreen(which), 0) = (it, act, s.screens) {
            let place = |k: usize| items.iter().find(|(_, i)| matches!(i, It::Monitor { .. }) && i.act() == Act::MainScreen(k)).map(|(r, _)| *r);
            if let (Some(first), Some(second), true) = (place(0), place(1), which < 2) {
                self.screen_drag = Some(ScreenDrag { which, from: (x, y), to: (x, y), moved: false, at: [first, second] });
                return SettingsAction::Redraw;
            }
        }
        let (yy, mo, d, h, mi) = self.t;
        let mut n = *s;
        match act {
            Act::None => return SettingsAction::None,
            Act::Page(p) => {
                if p != self.page {
                    self.show(p, false);
                }
                return SettingsAction::Redraw;
            }
            Act::BgPicker => {
                self.bg_picker = true;
                return SettingsAction::Redraw;
            }
            Act::Size(i) => n.size = i,
            Act::Clock24(v) => n.clock24 = v,
            Act::ShowDate => n.show_date = !n.show_date,
            Act::Dst => {
                n.dst_auto = !n.dst_auto;
                // Turned on: take the clock as right now, and work out which time it shows.
                n.dst_on = None;
            }
            Act::Month(k) => {
                self.step_month(k);
                return SettingsAction::Redraw;
            }
            Act::Day(day) => {
                self.t = (self.month.0, self.month.1, day, h, mi);
                self.edited = true;
                return SettingsAction::Redraw;
            }
            Act::Open(dr) => {
                self.open = Some((dr, b));
                return SettingsAction::Redraw;
            }
            Act::Pm(pm) => {
                let h = h % 12 + if pm { 12 } else { 0 };
                self.t = (yy, mo, d, h, mi);
                self.edited = true;
                return SettingsAction::Redraw;
            }
            Act::SetClock => {
                self.edited = false;
                return SettingsAction::SetClock { y: yy, mo, d, h, mi };
            }
            Act::ResetClock => {
                self.reload_time();
                return SettingsAction::Redraw;
            }
            Act::FrameApp => return SettingsAction::Screensaver,
            Act::RecorderApp => return SettingsAction::Recorder,
            Act::PointerSpeed(v) => n.pointer_speed = v.clamp(1, 20),
            Act::PadSpeed(v) => n.pad_speed = v.clamp(1, 20),
            Act::Slide(pad) => {
                // The step under the pointer.
                let v = (1 + (x - b.x).max(0) * 20 / b.w.max(1)).clamp(1, 20) as u8;
                if pad {
                    n.pad_speed = v;
                } else {
                    n.pointer_speed = v;
                }
            }
            Act::PointerAccel => n.pointer_accel = !n.pointer_accel,
            Act::LayoutList(second) => {
                self.pick_layout = if self.pick_layout == Some(second) { None } else { Some(second) };
                return SettingsAction::Redraw;
            }
            Act::LayoutPick(i) => {
                match self.pick_layout.take() {
                    Some(true) => n.keyboard2 = i,
                    _ => n.keyboard = i,
                }
            }
            Act::Scroll(i) => n.scroll = i,
            Act::PointerSize(i) => n.pointer = i,
            Act::PointerDark(v) => n.pointer_dark = v,
            Act::ShakeFind => n.shake_find = !n.shake_find,
            Act::DblSpeed(i) => n.dbl_speed = i,
            Act::Kids if !n.kids && n.kids_pin == NO_PIN => return SettingsAction::KidsPin { then_on: true },
            Act::Kids => n.kids = !n.kids,
            Act::KidsApp(i) => n.kids_apps ^= 1 << i,
            Act::KidsBreak(i) => n.kids_break = i,
            Act::KidsPin => return SettingsAction::KidsPin { then_on: false },
            Act::Person(a) => {
                self.remove_ask = None;
                return SettingsAction::People(a);
            }
            Act::AskRemove(id) => {
                self.remove_ask = Some(id);
                return SettingsAction::Redraw;
            }
            Act::Colours(i) => n.colours = i,
            Act::BoldText => n.bold_text = !n.bold_text,
            Act::Magnifier(i) => n.magnifier = i,
            Act::Night(i) => n.night = i,
            Act::Numbers(i) => n.numbers = i,
            Act::Warmth(i) => n.warmth = i,
            Act::Accent(i) => n.accent = i,
            Act::Voice(i) => n.voice = i,
            Act::SpeechSpeed(i) => n.speech_speed = i,
            Act::ReadNotices => n.read_notices = !n.read_notices,
            Act::NaturalVoice => n.natural_voice = !n.natural_voice,
            Act::OwnBooks => n.own_cookbooks = !n.own_cookbooks,
            Act::TrySpeech => return SettingsAction::TrySpeech,
            Act::CheckComputer => return SettingsAction::CheckComputer,
            Act::OneClick => n.one_click = !n.one_click,
            Act::Steady => n.steady = !n.steady,
            Act::Spell(i) => n.spelling = i,
            Act::Remove(i) => {
                if let Some(w) = crate::spell::user_words().get(i) {
                    crate::spell::remove(w);
                }
                return SettingsAction::Redraw;
            }
            Act::SoundOut(k) => n.sound_out = k,
            Act::AllOutputs => {
                self.all_outputs = !self.all_outputs;
                return SettingsAction::Redraw;
            }
            Act::TestSound(k) => return SettingsAction::TestSound(k),
            Act::Volume(v) => n.volume = v,
            Act::Bass(i) => n.bass = i,
            Act::Treble(i) => n.treble = i,
            Act::Voices => n.voices = !n.voices,
            Act::Even => n.even = !n.even,
            Act::LidSleep(v) => n.lid_sleep = v,
            Act::Shuffle(v) => n.shuffle = v,
            Act::SlideClock(v) => n.slide_clock = v,
            Act::SlideAlbum(v) => n.slide_album = v,
            Act::SlideFill(v) => n.slide_fill = v,
            Act::DeepSleep(v) => {
                n.deep_sleep = v;
                n.deep_chosen = v;
            }
            Act::BtSearch => {
                crate::bt::request(crate::bt::Request::Search);
                return SettingsAction::Redraw;
            }
            Act::BtPair(a) => {
                crate::bt::request(crate::bt::Request::Pair(a));
                return SettingsAction::Redraw;
            }
            Act::BtForget(a) => {
                crate::bt::request(crate::bt::Request::Forget(a));
                return SettingsAction::Redraw;
            }
            Act::Brightness(p) => {
                crate::backlight::set(p);
                return SettingsAction::Brightness(p);
            }
            Act::Screens(i) => n.screens = i,
            Act::MainScreen(i) => n.main_screen = i,
            Act::Where(i) => n.side = i,
            Act::Align(i) => n.align = i,
        }
        n.mouse = if n.pointer_speed <= 7 { 0 } else if n.pointer_speed <= 11 { 1 } else { 2 };
        if n != *s {
            SettingsAction::Change(n)
        } else {
            SettingsAction::Redraw
        }
    }

    /// A screen of Display's picture is held (the pointer's moves and the button's coming up
    /// are this window's until then).
    pub fn dragging(&self) -> bool {
        self.screen_drag.is_some()
    }

    /// The pointer moved with a screen held: it follows. True if the picture changed.
    pub fn on_drag(&mut self, x: i32, y: i32) -> bool {
        let Some(d) = self.screen_drag.as_mut() else { return false };
        if (x, y) == d.to {
            return false;
        }
        d.to = (x, y);
        d.moved |= (x - d.from.0).abs() > 5 || (y - d.from.1).abs() > 5;
        true
    }

    /// The button came up: a screen that was moved is put on the side of the other it was
    /// left on, lined up the nearest of the three ways; one that wasn't is made the main one.
    pub fn on_release(&mut self, x: i32, y: i32, s: &Settings) -> SettingsAction {
        self.on_drag(x, y);
        let Some(d) = self.screen_drag.take() else { return SettingsAction::None };
        let mut n = *s;
        if d.moved {
            (n.side, n.align) = d.placed(s);
        } else {
            n.main_screen = d.which;
        }
        if n != *s {
            SettingsAction::Change(n)
        } else {
            SettingsAction::Redraw
        }
    }

    /// How far the page can scroll (0 when it fits).
    fn max_scroll(&self, r: Rect, s: &Settings, screen: (usize, usize)) -> i32 {
        let unscrolled = SettingsApp { scroll: 0, thumbs: Vec::new(), custom_thumb: None, ..*self };
        let bottom = unscrolled.items(r, s, screen, true).iter().filter(|(_, it)| !matches!(it, It::Side { .. })).map(|(b, _)| b.y + b.h).max().unwrap_or(0);
        (bottom + 20 - (r.y + r.h)).max(0)
    }

    /// Scroll a long page.
    pub fn on_wheel(&mut self, delta: i8, r: Rect, s: &Settings, screen: (usize, usize)) -> bool {
        if self.bg_picker || self.open.is_some() {
            return false;
        }
        let old = self.scroll;
        self.scroll = (old + delta as i32 * 60).clamp(0, self.max_scroll(r, s, screen));
        self.scroll != old
    }

    /// For the desktop's scroll bar: (area, how far, where), when the page doesn't fit.
    pub fn scroll_info(&self, r: Rect, s: &Settings, screen: (usize, usize)) -> Option<(Rect, i32, i32)> {
        if self.bg_picker {
            return None;
        }
        let max = self.max_scroll(r, s, screen);
        let cr = Self::content(r);
        (max > 0).then_some((Rect::new(cr.x, cr.y + 64, cr.w, cr.h - 64), max, self.scroll))
    }

    pub fn set_scroll(&mut self, v: i32) {
        self.scroll = v.max(0);
    }

    /// Esc closes an open list or the background chooser.
    pub fn on_key(&mut self, sc: u8) -> bool {
        if sc == 0x01 && (self.open.is_some() || self.bg_picker) {
            self.open = None;
            self.bg_picker = false;
            return true;
        }
        false
    }
}

// ---- background chooser (drawn over the page) -------------------------------------------

impl SettingsApp {
    fn tile_w(r: Rect) -> i32 {
        ((r.w - 64 - 4 * 16) / 5).min(170)
    }
    fn photo_tile(r: Rect, i: usize) -> Rect {
        let tw = Self::tile_w(r);
        Rect::new(r.x + 32 + i as i32 * (tw + 16), r.y + 112, tw, tw * 5 / 8)
    }
    fn colour_tile(r: Rect, i: usize) -> Rect {
        let tw = Self::tile_w(r);
        Rect::new(r.x + 32 + i as i32 * (tw + 16), Self::photo_tile(r, 0).y + tw * 5 / 8 + 72, tw, 56)
    }
    fn custom_tile(r: Rect) -> Rect {
        let tw = Self::tile_w(r);
        Rect::new(r.x + 32, Self::colour_tile(r, 0).y + 56 + 50, tw, tw * 5 / 8)
    }
    fn bg_done(r: Rect) -> Rect {
        Rect::new(r.x + r.w - 148, r.y + 16, 116, 38)
    }

    /// A small picture of background `bg` in `b`.
    fn draw_bg_tile(&self, c: &mut Canvas, b: Rect, bg: usize, selected: bool) {
        if selected {
            c.round_rect(b.x - 4, b.y - 4, b.w + 8, b.h + 8, 10, crate::gfx::accent());
        }
        if bg < FIRST_PHOTO {
            let (_, top, bottom) = BACKGROUNDS[bg];
            for k in 0..b.h {
                c.fill_rect(b.x, b.y + k, b.w, 1, mix(top, bottom, (k * 255 / b.h.max(1)) as u32));
            }
            return;
        }
        let img = if bg < CUSTOM { self.thumbs.get(bg - FIRST_PHOTO) } else { self.custom_thumb.as_ref() };
        match img {
            Some(img) => {
                let px = crate::frame::cover(img, b.w as usize, b.h as usize);
                c.draw_image(&crate::image::Image { w: b.w as usize, h: b.h as usize, px, opaque: true }, b.x, b.y);
            }
            None => {
                c.fill_rect(b.x, b.y, b.w, b.h, rgb(236, 238, 242));
                c.outline_rect(b.x, b.y, b.w, b.h, rgb(210, 214, 220));
                c.text_centered(b.x + b.w / 2, b.y + b.h / 2 - 9, "None yet", Size::Small, false, DIM);
            }
        }
    }

    fn draw_bg_picker(&self, c: &mut Canvas, r: Rect, s: &Settings) {
        c.text(r.x + 32, r.y + 22, "Choose a background", Size::Medium, true, INK);
        let b = Self::bg_done(r);
        c.round_rect(b.x, b.y, b.w, b.h, 8, crate::gfx::accent());
        c.text_centered(b.x + b.w / 2, b.y + b.h / 2 - 9, "Done", Size::Small, true, rgb(255, 255, 255));
        c.text(r.x + 32, Self::photo_tile(r, 0).y - 32, "Nature photos", Size::Small, true, DIM);
        for (i, p) in PHOTOS.iter().enumerate() {
            let b = Self::photo_tile(r, i);
            self.draw_bg_tile(c, b, FIRST_PHOTO + i, s.background == FIRST_PHOTO + i);
            c.text_centered(b.x + b.w / 2, b.y + b.h + 8, p.0, Size::Small, false, INK);
        }
        c.text(r.x + 32, Self::colour_tile(r, 0).y - 32, "Colours", Size::Small, true, DIM);
        for (i, (name, _, _)) in BACKGROUNDS.iter().enumerate() {
            let b = Self::colour_tile(r, i);
            self.draw_bg_tile(c, b, i, s.background == i);
            c.text_centered(b.x + b.w / 2, b.y + 17, name, Size::Small, true, crate::wallpaper::ink(i));
        }
        let b = Self::custom_tile(r);
        c.text(r.x + 32, b.y - 32, "Your photo", Size::Small, true, DIM);
        self.draw_bg_tile(c, b, CUSTOM, s.background == CUSTOM && self.custom_thumb.is_some());
        let x = b.x + b.w + 24;
        c.text(x, b.y + 10, "To use one of your own photos, open it in Photos", Size::Small, false, INK);
        c.text(x, b.y + 34, "and press \"Desktop picture\" at the top.", Size::Small, false, INK);
        if self.custom_thumb.is_some() && s.background != CUSTOM {
            c.text(x, b.y + 66, "Or click the picture on the left to use it again.", Size::Small, false, DIM);
        }
    }

    fn bg_picker_press(&mut self, x: i32, y: i32, r: Rect, s: &Settings) -> SettingsAction {
        if Self::bg_done(r).contains(x, y) {
            self.bg_picker = false;
            return SettingsAction::Redraw;
        }
        let mut n = *s;
        for i in 0..PHOTOS.len() {
            if Self::photo_tile(r, i).contains(x, y) {
                n.background = FIRST_PHOTO + i;
            }
        }
        for i in 0..BACKGROUNDS.len() {
            if Self::colour_tile(r, i).contains(x, y) {
                n.background = i;
            }
        }
        if self.custom_thumb.is_some() && Self::custom_tile(r).contains(x, y) {
            n.background = CUSTOM;
        }
        if n != *s {
            SettingsAction::Change(n)
        } else {
            SettingsAction::None
        }
    }
}

/// A page as it was laid out, with everything it was laid out from.
struct Laid {
    facts: told::Facts,
    shown: told::Shown,
    settings: Settings,
    window: Rect,
    items: Vec<(Rect, It)>,
}

/// The last few pages laid out (the page as it's scrolled and as it would be unscrolled, which
/// the scroll bar asks for, are two).
static LAID: crate::sync::Mutex<Vec<Laid>> = crate::sync::Mutex::new(Vec::new());

fn rect(r: Rect) -> told::Rect {
    told::Rect { x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64 }
}

fn unrect(r: &told::Rect) -> Rect {
    Rect::new(r.x as i32, r.y as i32, r.wide as i32, r.tall as i32)
}

/// Whoever answers the part's drawing words: only how wide words are, in the window's letters.
struct Measures {
    bold: bool,
}

impl crate::bravo::run::Host for Measures {
    fn show(&mut self, line: &str) {
        kprintln!("settings: {}", line);
    }

    fn kit(&mut self, _kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        match function {
            "bold" => {
                self.bold = args.first().is_some_and(Value::truth);
                Ok(Value::Nothing)
            }
            "written_wide" => Ok(Value::Number(text_width(args.first().map_or("", Value::text), Size::Small, self.bold) as f64)),
            _ => Err(format!("the Settings window's part asked for `{}`", function)),
        }
    }
}

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask_hosted("settingsui", function, args, &mut Measures { bold: false })
}

/// What a jack or a connector says of what's plugged into it, as the part takes it.
fn plugged(p: Option<bool>) -> i64 {
    match p {
        Some(true) => 1,
        Some(false) => 2,
        None => 0,
    }
}

fn firsts<T>(of: &[(&str, T)]) -> Vec<String> {
    of.iter().map(|t| String::from(t.0)).collect()
}

fn texts(of: &[&str]) -> Vec<String> {
    of.iter().map(|t| String::from(*t)).collect()
}

/// What the kernel knows that a page shows, gathered for the part: the shown page's only (the
/// rest is left as nothing: the sun and the moon, the towns and the sensors aren't asked after
/// for a page that doesn't show them, as the Rust that laid the pages out never did).
fn facts(page: Page, s: &Settings, screen: (usize, usize), saved: bool) -> told::Facts {
    let labels = told::Labels {
        sizes: firsts(&SIZES),
        colours: texts(&COLOURS),
        magnifiers: firsts(&MAGNIFIER),
        pointer_sizes: firsts(&POINTER_SIZES),
        double_clicks: firsts(&DOUBLE_CLICK),
        scrolls: firsts(&crate::settings::SCROLL_SPEEDS),
        kids_choices: firsts(&KIDS_CHOICES),
        breaks: firsts(&BREAKS),
        bedtimes: firsts(&BEDTIMES),
        volumes: firsts(&VOLUMES),
        volume_values: VOLUMES.iter().map(|v| v.1 as i64).collect(),
        tones: firsts(&TONE_STEPS),
        voices: texts(&VOICES),
        speech_speeds: firsts(&SPEECH_SPEEDS),
        nights: texts(&NIGHT),
        warmths: firsts(&WARMTH),
        savers: texts(&SAVERS),
        saver_waits: firsts(&SAVER_WAIT),
        sleep_waits: firsts(&SLEEP_WAIT),
        slide_times: firsts(&SLIDE_TIME),
        screens: texts(&SCREENS),
        sides: texts(&SIDES),
        aligns_side: texts(&ALIGNS_SIDE),
        aligns_stacked: texts(&ALIGNS_STACKED),
        brightness: firsts(&BRIGHTNESS),
        brightness_values: BRIGHTNESS.iter().map(|v| v.1 as i64).collect(),
        spellings: texts(&crate::spell::CHOICES),
    };
    let (year, month, day) = crate::rtc::date();
    let threads_used = crate::smp::threads() as i64;

    // Sound.
    let sound = if page != Page::Sound {
        told::Sound::default()
    } else {
        let (natural, natural_name, natural_more) = match crate::speak::natural_status() {
            crate::speak::Natural::Ready(n) => (0, format!("{}", n), String::new()),
            crate::speak::Natural::Loading(n, p) => (1, format!("{}", n), format!("{}", p)),
            crate::speak::Natural::Found(n, place) => (2, format!("{}", n), format!("{}", place)),
            crate::speak::Natural::Failed(n, why) => (3, format!("{}", n), format!("{}", why)),
            crate::speak::Natural::Missing => (4, String::new(), String::new()),
            crate::speak::Natural::Unknown => (5, String::new(), String::new()),
        };
        told::Sound {
            outputs: crate::hda::outputs().iter().map(|o| told::Output { name: o.name.clone(), place: o.place.clone(), number: o.key as i64, monitor: o.monitor, usb: o.usb, plugged: plugged(o.plugged) }).collect(),
            automatic: crate::hda::AUTO as i64,
            every_jack: crate::hda::ALL_JACKS as i64,
            now: match crate::hda::using() {
                Some((name, true)) => Some(format!("{}", name)),
                _ => None,
            },
            microphones: crate::hda::inputs().iter().map(|i| told::Microphone { name: i.name.clone(), place: i.place.clone(), plugged: plugged(i.plugged) }).collect(),
            natural,
            natural_name,
            natural_more,
            cores_used: threads_used,
        }
    };

    // The people, and Bluetooth.
    let (list, me) = if page == Page::People { crate::people::STATUS.lock().clone() } else { (Vec::new(), 0) };
    let people = list.iter().map(|p| told::Person { id: p.id as i64, name: p.name.clone(), pin: p.has_pin() }).collect();
    let bluetooth = match if page == Page::Bluetooth { crate::bt::STATUS.lock().clone() } else { None } {
        None => told::Bluetooth::default(),
        Some(st) => told::Bluetooth {
            there: true,
            adapter: st.adapter.clone(),
            problem: st.problem.clone(),
            ready: st.ready,
            message: st.message.clone(),
            searching: st.searching,
            known: st.known.iter().map(|(addr, name, connected)| told::Known { address: addr.to_vec(), name: name.clone(), connected: *connected, sound: st.audio.iter().any(|a| a.0 == *addr) }).collect(),
            found: st.found.iter().map(|f| told::Found { address: f.addr.to_vec(), name: f.name.clone(), kind: String::from(crate::bt::kind(f.class)), pairing: st.pairing.is_some_and(|p| p.0 == f.addr) }).collect(),
        },
    };

    // This PC.
    let computer = if page != Page::ThisPc {
        told::Computer::default()
    } else {
        let power = crate::aml::latest().filter(|p| p.has_battery());
        let cpu = crate::cpu::info();
        let now = crate::cpu::latest();
        let firmware = crate::aml::processor_now();
        let thermal = crate::aml::thermal_now();
        let board = crate::smbios::get();
        let (heap, used) = crate::memory::heap_use();
        let sensors = crate::hwmon::latest();
        let kinds = crate::cpu::core_kinds();
        let status = crate::checkup::status();
        use crate::checkup::{Status, Verdict};
        let verdicts = [Verdict::Good, Verdict::Note, Verdict::Problem, Verdict::Stopped];
        #[cfg(target_arch = "x86_64")]
        let (memory_hidden, hidden_pages, hidden_why, guards, smap_offered) = {
            let (on, pages) = crate::pti::state();
            let (g, smap, _, nx) = crate::cpu::guard_state();
            let mut on_now = Vec::new();
            if nx {
                on_now.push(String::from("no-execute"));
            }
            if g & crate::cpu::GUARD_SMEP != 0 {
                on_now.push(String::from("SMEP"));
            }
            if g & crate::cpu::GUARD_UMIP != 0 {
                on_now.push(String::from("UMIP"));
            }
            (on, pages as i64, format!("{}", crate::pti::why()), on_now, smap)
        };
        #[cfg(not(target_arch = "x86_64"))]
        let (memory_hidden, hidden_pages, hidden_why, guards, smap_offered) = (false, 0, String::new(), Vec::new(), false);
        told::Computer {
            has_battery: power.is_some(),
            charge: power.as_ref().map_or(String::new(), crate::battery::status_text),
            batteries: power.as_ref().map_or(Vec::new(), |p| {
                p.batteries
                    .iter()
                    .filter(|b| b.present)
                    .map(|b| {
                        let i = b.info.as_ref();
                        told::Battery {
                            described: i.is_some(),
                            percent: b.percent().map_or(-1, |n| n as i64),
                            full: i.and_then(|i| i.full).map_or(-1, |n| n as i64),
                            health: b.health().map_or(-1, |n| n as i64),
                            design: i.and_then(|i| i.design).map_or(-1, |n| n as i64),
                            watt_hours: i.is_some_and(|i| i.mwh),
                            cycles: i.and_then(|i| i.cycles).map_or(-1, |n| n as i64),
                            maker: i.map_or(String::new(), |i| i.maker.clone()),
                            model: i.map_or(String::new(), |i| i.model.clone()),
                            chemistry: i.map_or(String::new(), |i| i.chemistry.clone()),
                        }
                    })
                    .collect()
            }),
            brand: cpu.brand.clone(),
            cores: cpu.cores as i64,
            threads: cpu.threads as i64,
            threads_used,
            fast_cores: kinds.map_or(-1, |k| k.0 as i64),
            small_cores: kinds.map_or(0, |k| k.1 as i64),
            base: cpu.base_mhz.unwrap_or(cpu.tsc_mhz) as i64,
            boost: cpu.boost_mhz.map_or(-1, |b| b as i64),
            now: now.mhz.map_or(-1, |m| m as i64),
            speed_control: crate::cpuspeed::summary().map(|how| format!("{}", how)),
            heat: now.temp.map(crate::cpu::celsius),
            chiplets: now.ccd.iter().map(|&(c, t)| told::Pair { name: format!("{}", c + 1), said: crate::cpu::celsius(t) }).collect(),
            intel: cpu.intel,
            milliwatts: now.mw.map_or(-1, |mw| mw as i64),
            vector_unit: format!("{}", crate::cpu::simd_text()),
            small_numbers: crate::math::half::available(),
            voice_numbers: crate::speech::vits::numbers_found().map_or(Vec::new(), |(half, full, h)| vec![half as i64, full as i64, h as i64]),
            firmware_speeds: firmware.as_ref().and_then(|f| f.speeds).map_or(Vec::new(), |(lo, hi, n, allowed)| vec![lo as i64, hi as i64, n as i64, allowed as i64]),
            firmware_idle: firmware.as_ref().map_or(String::new(), |f| f.idle.clone()),
            zones: thermal.as_ref().map_or(Vec::new(), |t| t.zones.iter().map(|(name, now, crit)| told::Zone { name: name.clone(), now: now.map(crate::thermal::celsius_text), critical: crit.map(crate::thermal::celsius_text) }).collect()),
            fans: thermal.as_ref().map_or(Vec::new(), |t| t.fans.iter().map(|(name, rpm)| told::Counted { name: name.clone(), number: rpm.map_or(-1, |r| r as i64) }).collect()),
            has_board: board.is_some(),
            board_maker: board.as_ref().map_or(String::new(), |b| b.board_maker.clone()),
            board_product: board.as_ref().map_or(String::new(), |b| b.board_product.clone()),
            system_maker: board.as_ref().map_or(String::new(), |b| b.system_maker.clone()),
            system_product: board.as_ref().map_or(String::new(), |b| b.system_product.clone()),
            bios_vendor: board.as_ref().map_or(String::new(), |b| b.bios_vendor.clone()),
            bios_version: board.as_ref().map_or(String::new(), |b| b.bios_version.clone()),
            bios_date: board.as_ref().map_or(String::new(), |b| b.bios_date.clone()),
            socket: board.as_ref().map_or(String::new(), |b| b.socket.clone()),
            modules: board.as_ref().map_or(Vec::new(), |b| b.dimms.iter().map(|d| told::Module { slot: d.slot.clone(), megabytes: d.mib as i64, kind: d.kind.clone(), speed: d.speed as i64, configured: d.configured as i64, maker: d.maker.clone(), model: d.part.clone() }).collect()),
            memory_kept: crate::disk::human(heap as u64),
            memory_used: crate::disk::human(used as u64),
            secure_boot: match crate::secure_boot() {
                Some("1") => 1,
                Some("0") => 2,
                Some("bios") => 3,
                _ => 0,
            },
            a_pc: cfg!(target_arch = "x86_64"),
            memory_hidden,
            hidden_why,
            hidden_pages,
            guards,
            smap_offered,
            felt: crate::feel::in_short().iter().map(|(name, text)| told::Pair { name: format!("{}", name), said: format!("{}", text) }).collect(),
            check: match &status {
                Some(Status::Running(..)) => 1,
                Some(Status::Done(_)) => 2,
                None => 0,
            },
            check_step: match &status {
                Some(Status::Running(k, _, _)) => *k as i64,
                _ => 0,
            },
            check_steps: match &status {
                Some(Status::Running(_, n, _)) => *n as i64,
                _ => 0,
            },
            check_doing: match &status {
                Some(Status::Running(_, _, what)) => format!("{}", what),
                _ => String::new(),
            },
            checked: match &status {
                Some(Status::Done(list)) => list.iter().map(|(title, v, text)| told::Checked { title: format!("{}", title), verdict: verdicts.iter().position(|x| x == v).unwrap_or(0) as i64, said: format!("{}", text) }).collect(),
                _ => Vec::new(),
            },
            verdicts: verdicts.iter().map(|v| String::from(v.word())).collect(),
            has_sensors: sensors.is_some(),
            sensor_chip: sensors.as_ref().map_or(String::new(), |r| r.chip.clone()),
            sensor_heat: sensors.as_ref().map_or(Vec::new(), |r| r.temps.iter().map(|(name, t)| told::Pair { name: name.clone(), said: crate::cpu::celsius(*t) }).collect()),
            sensor_fans: sensors.as_ref().map_or(Vec::new(), |r| r.fans.iter().map(|(name, rpm)| told::Counted { name: name.clone(), number: *rpm as i64 }).collect()),
            sensor_volts: sensors.as_ref().map_or(Vec::new(), |r| r.volts.iter().map(|(name, mv)| told::Counted { name: name.clone(), number: *mv as i64 }).collect()),
        }
    };

    // The screens (About says the resolution too).
    let info = crate::display::INFO.lock().clone().unwrap_or_default();
    let screens = if page != Page::Display {
        told::Screens { now_wide: info.current.0 as i64, now_tall: info.current.1 as i64, ..told::Screens::default() }
    } else {
        let lit = crate::display::second();
        let waiting = crate::display::waiting_monitor();
        let other = lit.clone().or_else(|| waiting.clone());
        // (How the two are arranged, as `screens` drew them: the second 1920 by 1080 until it says.)
        let res1 = if info.framebuffer.0 > 0 { info.framebuffer } else { info.current };
        let res2 = other.as_ref().map(|o| o.1).filter(|r| r.0 > 0 && r.1 > 0).unwrap_or((1920, 1080));
        let ((cw, ch), parts) = s.arrange((res1.0 as usize, res1.1 as usize), (res2.0 as usize, res2.1 as usize));
        let sun = crate::places::chosen(s.place).map(|pl| crate::places::today(&pl, year, month, day));
        let (nvidia, connectors) = match crate::nvidia::REPORT.lock().as_ref() {
            Some(r) => (
                Some(format!("{}", r.summary)),
                r.connectors.iter().map(|c| told::Connector { label: format!("{}", c.label), plugged: plugged(c.plugged), monitor: c.monitor.as_ref().map(|m| format!("{}", m)), mode: c.mode.map_or(Vec::new(), |(w, h, hz)| vec![w as i64, h as i64, hz as i64]) }).collect::<Vec<_>>(),
            ),
            None => (None, Vec::new()),
        };
        let at_once = crate::display::vbe_present();
        told::Screens {
            now_wide: info.current.0 as i64,
            now_tall: info.current.1 as i64,
            best_wide: info.native.map_or(0, |n| n.0 as i64),
            best_tall: info.native.map_or(0, |n| n.1 as i64),
            start_wide: info.boot.0 as i64,
            start_tall: info.boot.1 as i64,
            picture_wide: info.framebuffer.0 as i64,
            picture_tall: info.framebuffer.1 as i64,
            monitor: info.monitor.clone(),
            rate: info.refresh.map_or(-1, |hz| hz as i64),
            modes: res_modes().iter().map(|&m| told::Mode { wide: m.0 as i64, tall: m.1 as i64, restart: crate::display::change_for(m) == crate::display::Change::Restart }).collect(),
            at_once,
            rates: crate::display::refresh_choices().iter().map(|&r| told::Rate { rate: r as i64, words: crate::edid::hz_text(r) }).collect(),
            rate_help: crate::display::refresh_help(s.refresh),
            rate_now: crate::edid::hz_text(s.refresh),
            brightness: if crate::backlight::available() { crate::backlight::get().unwrap_or(100) as i64 } else { -1 },
            chip: crate::gpu::main_name(),
            has_connectors: !connectors.is_empty(),
            nvidia,
            intel: crate::intel::summary(),
            support: String::from(crate::gpu::support()),
            in_the_way: crate::gpu::in_the_way().map(String::from),
            engines: crate::intelgt::summary().map(|does| format!("{}", does)),
            switched_on: crate::display::screens() as i64,
            connectors,
            intel_monitors: crate::intel::monitors_line(),
            second_lit: lit.is_some(),
            second_waiting: waiting.is_some(),
            second: other.as_ref().map_or(String::new(), |o| o.0.clone()),
            second_wide: other.as_ref().map_or(0, |o| o.1 .0 as i64),
            second_tall: other.as_ref().map_or(0, |o| o.1 .1 as i64),
            intel_second: crate::intel::drives_second(),
            nvidia_card: crate::nvidia::present(),
            town_chosen: sun.is_some(),
            sunset: sun.as_ref().and_then(|t| t.sun.set).map(|at| crate::places::clock(s, at)),
            sunrise: sun.as_ref().and_then(|t| t.sun.rise).map(|at| crate::places::clock(s, at)),
            arranged: vec![cw as i64, ch as i64, parts[0].0 as i64, parts[0].1 as i64, parts[0].2 as i64, parts[0].3 as i64, parts[1].0 as i64, parts[1].1 as i64, parts[1].2 as i64, parts[1].3 as i64],
            can_sleep: crate::sleep::available(),
            deep_is_new: crate::intel::can_restore() && !at_once,
            has_lid: crate::aml::lid_open().is_some(),
        }
    };

    let (date, mouse, about) = (page == Page::DateTime, page == Page::Mouse, page == Page::About);
    told::Facts {
        labels,
        screen_wide: screen.0 as i64,
        screen_tall: screen.1 as i64,
        saved,
        background: String::from(crate::wallpaper::name(s.background)),
        size_fits: (0..SIZES.len()).map(|i| s.size_fits(i, screen.0, screen.1)).collect(),
        today_year: year as i64,
        today_month: month as i64,
        today_day: day as i64,
        regions: if date { crate::places::regions() } else { Vec::new() },
        towns: if date { crate::places::places().iter().map(|p| told::Town { name: p.name.clone(), region: p.region as i64, number: p.number as i64 }).collect() } else { Vec::new() },
        sky: if date { crate::places::sky_lines(s, s.place, year, month, day).map(|(sun, moon)| format!("{}; {}", sun, moon)) } else { None },
        holidays: if date {
            let country = crate::places::country(s.place);
            (country != crate::holidays::Country::Other).then(|| String::from(country.name()))
        } else {
            None
        },
        pointer_percent: crate::settings::pointer_percent(s.pointer_speed) as i64,
        pad_percent: crate::settings::pointer_percent(s.pad_speed) as i64,
        layouts: if mouse { crate::keys::layout_names() } else { Vec::new() },
        kids_shown: (0..KIDS_CHOICES.len()).map(crate::settings::shown_kids_choice).collect(),
        kids_pin_chosen: s.kids_pin != NO_PIN,
        version: if about { crate::update::Build::current().label() } else { String::new() },
        started: if about { crate::starts::started().as_ref().and_then(crate::starts::in_short).map(String::from) } else { None },
        chips: if about { crate::gpu::GPUS.lock().iter().map(|g| g.name.clone()).collect() } else { Vec::new() },
        sound,
        people,
        me: me as i64,
        bluetooth,
        computer,
        screens,
        words: if page == Page::Spelling { crate::spell::user_words() } else { Vec::new() },
    }
}
