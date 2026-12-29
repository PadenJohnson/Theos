//! The Settings window: a sidebar of sections (Appearance, Date & time, Display, Sound, Mouse,
//! Spelling, This PC, About), each a page of cards with switches, segmented buttons and
//! drop-down lists. Display has the two-screen arrangement, Sound where sound plays, and This
//! PC the processor, motherboard, memory and sensors, live. The desktop can open it at a
//! given page (its right-click menus do).
//!
//! Nearly all of it is the kernel's part `parts/settingsui.bravo`: what's on a page and
//! where, what a press, a key and the wheel do, and every stroke that's drawn. The part is
//! given what the kernel knows (`facts`, below; `settingsfacts.rs` is the part's records),
//! what the window remembers and the settings, and gives back what to remember, the
//! settings as they are afterwards, the strokes to draw, and what only Theos can do. Here:
//! gathering what the kernel knows, keeping what the window remembers between whiles,
//! carrying out what's asked of Theos (`settingsacts.rs` names those), and the two things
//! drawn that are held here: a background's small picture and a person's face.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::gfx::{mix, rgb, text_width, Canvas, Rect, Size};
use crate::settings::{Settings, ALIGNS_SIDE, ALIGNS_STACKED, BACKGROUNDS, POINTER_SIZES, DOUBLE_CLICK, VOICES, SPEECH_SPEEDS, COLOURS, MAGNIFIER, KIDS_CHOICES, NO_PIN, BREAKS, BEDTIMES, SAVERS, SAVER_WAIT, SCREENS, SIDES, SIZES, SLIDE_TIME, VOLUMES, SLEEP_WAIT, BRIGHTNESS, TONE_STEPS, NIGHT, WARMTH};
use crate::wallpaper::{CUSTOM, FIRST_PHOTO, PHOTOS};
use crate::parts::{Val, Value};
use crate::settingsacts::{asked, Asked, Drop, DROPS};
pub use crate::settingsacts::{Page, PersonAct};
use crate::settingsfacts as told;


const DIM: u32 = rgb(108, 114, 126);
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
    /// Display: one of the two screens in the picture is held, to be put where it stands
    /// (the part's record: what's done with it is the part's, `held_moved`, `held_now`,
    /// `held_stands`, `held_rest`).
    screen_drag: Option<told::Held>,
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
            choosing: self.bg_picker,
        }
    }

    /// The page shows readings that change (the desktop redraws it every second).
    pub fn live(&self) -> bool {
        matches!(self.page, Page::ThisPc | Page::Sound) && !self.bg_picker
    }


    // ---- drawing: the part's strokes, made here ------------------------------------------

    /// The window drawn. What's drawn is the part's to say (`drawn` in
    /// `parts/settingsui.bravo`: a list of strokes, asked again only when something to be
    /// shown has changed), and `strokes.rs` makes each on the screen; the two things only
    /// this window can draw are made here: a small picture of a background, and a person's
    /// face. `screen` = physical screen size (decides which text sizes fit); `saved` says
    /// whether settings are kept across restarts.
    pub fn draw(&self, c: &mut Canvas, r: Rect, s: &Settings, screen: (usize, usize), saved: bool) {
        let (f, shown) = (self.facts(s, screen, saved), self.shown());
        let mut drawn = DRAWN.lock();
        if !drawn.as_ref().is_some_and(|d| d.window == r && d.shown == shown && d.settings == *s && d.held == self.screen_drag && d.facts == f) {
            let held = self.screen_drag.clone().unwrap_or_default();
            let said = ask("drawn", vec![f.val(), shown.val(), s.to_val(), rect(r).val(), Val::Truth(self.screen_drag.is_some()), held.val()]);
            let strokes = said.map_or(Vec::new(), |v| v.items().iter().map(told::Stroke::of).collect());
            *drawn = Some(Drawn { facts: f, shown, settings: *s, window: r, held: self.screen_drag.clone(), strokes });
        }
        let Some(d) = drawn.as_ref() else { return };
        crate::strokes::play(c, &d.strokes, &mut |c, st| match st.kind {
            20 => self.draw_bg_tile(c, Rect::new(st.a as i32, st.b as i32, st.c as i32, st.d as i32), st.e.max(0) as usize, st.f != 0),
            21 => {
                if let Some(person) = crate::people::STATUS.lock().0.iter().find(|p| p.id as i64 == st.e) {
                    crate::people::draw_person(c, st.a as i32, st.b as i32, st.c as i32, person);
                }
            }
            _ => {}
        });
    }

    // ---- input --------------------------------------------------------------------------

    pub fn on_press(&mut self, x: i32, y: i32, r: Rect, s: &Settings, screen: (usize, usize)) -> SettingsAction {
        // What a press does is the part's to say (`pressed` in `parts/settingsui.bravo`): it's
        // given what the window remembers and the settings, and gives both back as they are
        // afterwards, with what only Theos can do named for Theos to do.
        let f = self.facts(s, screen, true);
        let said = ask("pressed", vec![f.val(), self.shown().val(), s.to_val(), rect(r).val(), Val::Whole(x as i64), Val::Whole(y as i64)]);
        let Some(out) = said.map(|v| told::Outcome::of(&v)) else { return SettingsAction::None };
        self.remembers(&out.shown);
        if out.holds {
            self.screen_drag = Some(out.held.clone());
            return SettingsAction::Redraw;
        }
        match asked(&out) {
            Asked::Nothing => {}
            Asked::SetClock => {
                let (y, mo, d, h, mi) = self.t;
                return SettingsAction::SetClock { y, mo, d, h, mi };
            }
            Asked::ResetClock => {
                self.reload_time();
                return SettingsAction::Redraw;
            }
            Asked::Frame => return SettingsAction::Screensaver,
            Asked::Recorder => return SettingsAction::Recorder,
            Asked::KidsPin(then_on) => return SettingsAction::KidsPin { then_on },
            Asked::Person(a) => return SettingsAction::People(a),
            Asked::TrySpeech => return SettingsAction::TrySpeech,
            Asked::Check => return SettingsAction::CheckComputer,
            Asked::RemoveWord(i) => {
                if let Some(w) = crate::spell::user_words().get(i) {
                    crate::spell::remove(w);
                }
                return SettingsAction::Redraw;
            }
            Asked::TestSound(k) => return SettingsAction::TestSound(k),
            Asked::Brightness(p) => {
                crate::backlight::set(p);
                return SettingsAction::Brightness(p);
            }
            Asked::BtSearch => {
                crate::bt::request(crate::bt::Request::Search);
                return SettingsAction::Redraw;
            }
            Asked::BtPair(a) => {
                crate::bt::request(crate::bt::Request::Pair(a));
                return SettingsAction::Redraw;
            }
            Asked::BtForget(a) => {
                crate::bt::request(crate::bt::Request::Forget(a));
                return SettingsAction::Redraw;
            }
            Asked::Resolution(i) => {
                if let Some(&m) = res_modes().get(i) {
                    return SettingsAction::Resolution(Some(m));
                }
            }
        }
        let n = out.settings.as_ref().map_or(*s, Settings::of_val);
        if n != *s {
            SettingsAction::Change(n)
        } else if out.again {
            SettingsAction::Redraw
        } else {
            SettingsAction::None
        }
    }

    /// What the window remembers, as the part gave it back.
    fn remembers(&mut self, sh: &told::Shown) {
        self.page = Page::ALL[(sh.page.max(0) as usize).min(Page::ALL.len() - 1)];
        self.t = (sh.year as u16, sh.month as u8, sh.day as u8, sh.hour as u8, sh.minute as u8);
        self.edited = sh.edited;
        self.month = (sh.calendar_year as u16, sh.calendar_month as u8);
        self.open = usize::try_from(sh.open).ok().and_then(|k| DROPS.get(k)).map(|d| (*d, unrect(&sh.from)));
        self.region = usize::try_from(sh.region).ok();
        self.pick_layout = (sh.layouts >= 0).then_some(sh.layouts != 0);
        self.scroll = sh.scrolled as i32;
        self.all_outputs = sh.all_outputs;
        self.remove_ask = u32::try_from(sh.remove_asked).ok();
        self.bg_picker = sh.choosing;
    }

    /// A screen of Display's picture is held (the pointer's moves and the button's coming up
    /// are this window's until then).
    pub fn dragging(&self) -> bool {
        self.screen_drag.is_some()
    }

    /// The pointer moved with a screen held: it follows. True if the picture changed.
    pub fn on_drag(&mut self, x: i32, y: i32) -> bool {
        let Some(d) = self.screen_drag.as_mut() else { return false };
        if (x as i64, y as i64) == (d.to_x, d.to_y) {
            return false;
        }
        if let Some(moved) = ask("held_moved", vec![d.val(), Val::Whole(x as i64), Val::Whole(y as i64)]) {
            *d = told::Held::of(&moved);
        }
        true
    }

    /// The button came up: a screen that was moved is put on the side of the other it was
    /// left on, lined up the nearest of the three ways; one that wasn't is made the main one.
    pub fn on_release(&mut self, x: i32, y: i32, s: &Settings) -> SettingsAction {
        self.on_drag(x, y);
        let Some(d) = self.screen_drag.take() else { return SettingsAction::None };
        let mut n = *s;
        if d.moved {
            if let Some(stands) = ask("held_stands", vec![d.val(), Val::Whole(s.align as i64)]).map(|v| told::Stands::of(&v)) {
                (n.side, n.align) = (stands.side as usize, stands.align as usize);
            }
        } else {
            n.main_screen = d.which as usize;
        }
        if n != *s {
            SettingsAction::Change(n)
        } else {
            SettingsAction::Redraw
        }
    }

    /// How far the page can scroll (0 when it fits): the part's to say.
    fn max_scroll(&self, r: Rect, s: &Settings, screen: (usize, usize)) -> i32 {
        let (f, shown) = (self.facts(s, screen, true), self.shown());
        // (Asked for with every picture, for the scroll bar: the part is asked once.)
        let mut far = FAR.lock();
        if let Some((_, _, _, _, v)) = far.as_ref().filter(|k| k.3 == r && k.1 == shown && k.2 == *s && k.0 == f) {
            return *v;
        }
        let v = ask("furthest", vec![f.val(), shown.val(), s.to_val(), rect(r).val()]).map_or(0, |v| v.whole() as i32);
        *far = Some((f, shown, *s, r, v));
        v
    }

    /// Scroll a long page (the part's `wheeled`).
    pub fn on_wheel(&mut self, delta: i8, r: Rect, s: &Settings, screen: (usize, usize)) -> bool {
        let old = self.scroll;
        if let Some(v) = ask("wheeled", vec![self.facts(s, screen, true).val(), self.shown().val(), s.to_val(), rect(r).val(), Val::Whole(delta as i64)]) {
            self.scroll = told::Shown::of(&v).scrolled as i32;
        }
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

    /// A key (Esc closes an open list or the background chooser): the part's `keyed`. True
    /// if it changed anything.
    pub fn on_key(&mut self, sc: u8) -> bool {
        let was = self.shown();
        let Some(now) = ask("keyed", vec![was.val(), Val::Whole(sc as i64)]).map(|v| told::Shown::of(&v)) else { return false };
        let changed = now != was;
        self.remembers(&now);
        changed
    }

    /// What the kernel knows that this window's page shows (`facts`), with whether there's
    /// a desktop picture of the person's own.
    fn facts(&self, s: &Settings, screen: (usize, usize), saved: bool) -> told::Facts {
        facts(self.page, s, screen, saved, self.custom_thumb.is_some())
    }
}

// ---- background chooser (drawn over the page) -------------------------------------------

impl SettingsApp {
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

}

/// The window as it was last drawn, with everything it was drawn from.
struct Drawn {
    facts: told::Facts,
    shown: told::Shown,
    settings: Settings,
    window: Rect,
    held: Option<told::Held>,
    strokes: Vec<told::Stroke>,
}

static DRAWN: crate::sync::Mutex<Option<Drawn>> = crate::sync::Mutex::new(None);
/// How far the page scrolls, as last asked, with what it was asked for.
#[allow(clippy::type_complexity)]
static FAR: crate::sync::Mutex<Option<(told::Facts, told::Shown, Settings, Rect, i32)>> = crate::sync::Mutex::new(None);

impl crate::strokes::Stroke for told::Stroke {
    fn kind(&self) -> i64 {
        self.kind
    }
    fn numbers(&self) -> [i32; 6] {
        [self.a as i32, self.b as i32, self.c as i32, self.d as i32, self.e as i32, self.f as i32]
    }
    fn shade(&self) -> u32 {
        self.shade as u32
    }
    fn words(&self) -> &str {
        &self.words
    }
    fn big(&self) -> bool {
        self.big
    }
    fn strong(&self) -> bool {
        self.strong
    }
}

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
fn facts(page: Page, s: &Settings, screen: (usize, usize), saved: bool, own_picture: bool) -> told::Facts {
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
        // What the drawing goes by.
        accent: crate::gfx::accent() as i64,
        battery: crate::aml::latest().is_some_and(|p| p.has_battery()),
        photos: PHOTOS.iter().map(|p| String::from(p.0)).collect(),
        colours: BACKGROUNDS.iter().map(|b| String::from(b.0)).collect(),
        inks: (0..BACKGROUNDS.len()).map(|i| crate::wallpaper::ink(i) as i64).collect(),
        first_photo: FIRST_PHOTO as i64,
        own_picture,
    }
}
