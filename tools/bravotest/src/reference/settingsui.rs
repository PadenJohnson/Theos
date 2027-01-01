//! The Settings window's pages as Theos's kernel laid them out in Rust (`src/settingsui.rs`,
//! until 25 December 2026), kept here to hold the Bravo part (`src/parts/settingsui.bravo`)
//! against. The layout is as it was, line for line; what it read from the kernel it reads
//! from `kernel` below, which answers as the kernel did out of the facts the part is handed
//! (`settingsfacts::Facts`), so both are told the same.

#![allow(dead_code, unused_variables, clippy::all)]

use std::cell::RefCell;

use self::kernel::gfx::{rgb, text_width, Rect, Size};
use self::kernel::settings::{days_in_month, weekday, BEDTIMES, BREAKS, BRIGHTNESS, COLOURS, DOUBLE_CLICK, KIDS_CHOICES, MAGNIFIER, NIGHT, NO_PIN, POINTER_SIZES, SAVERS, SAVER_WAIT, SCREENS, SIZES, SLEEP_WAIT, SLIDE_TIME, SPEECH_SPEEDS, TONE_STEPS, VOICES, VOLUMES, WARMTH};
use crate::reference::settings::Settings;
use crate::settingsfacts::Facts;

thread_local! {
    /// What the kernel is said to know, for the layout that's being made.
    static FACTS: RefCell<Facts> = RefCell::new(Facts::default());
}

/// The layout from now on is of a kernel that knows this.
pub fn told(f: &Facts) {
    FACTS.with(|t| *t.borrow_mut() = f.clone());
}

fn fact<T>(read: impl FnOnce(&Facts) -> T) -> T {
    FACTS.with(|t| read(&t.borrow()))
}

/// Words that last as the kernel's own do (the test ends soon enough).
fn kept(s: &str) -> &'static str {
    Box::leak(String::from(s).into_boxed_str())
}

/// The kernel, as far as the Settings window asked it things.
pub mod kernel {
    use super::{fact, kept};

    pub fn secure_boot() -> Option<&'static str> {
        match fact(|f| f.computer.secure_boot) {
            1 => Some("1"),
            2 => Some("0"),
            3 => Some("bios"),
            _ => None,
        }
    }
    /// (Parts built on the computer itself: a row Theos has had since 1 January 2027.)
    pub fn own_parts() -> (bool, String) {
        fact(|f| (f.computer.own_parts, f.computer.own_said.clone()))
    }
    /// (The window's Security card said more on a PC: here, where the facts say it's one.)
    pub fn a_pc() -> bool {
        fact(|f| f.computer.a_pc)
    }
    /// Whether text size `i` fits the screen, and how two screens are arranged, as
    /// `Settings` said.
    pub fn size_fits(i: usize) -> bool {
        fact(|f| f.size_fits.get(i).copied().unwrap_or(false))
    }
    pub fn arranged() -> ((usize, usize), [(usize, usize, usize, usize); 2]) {
        fact(|f| {
            let a: Vec<usize> = f.screens.arranged.iter().map(|n| *n as usize).collect();
            ((a[0], a[1]), [(a[2], a[3], a[4], a[5]), (a[6], a[7], a[8], a[9])])
        })
    }

    pub mod gfx {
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
            Large,
        }
        pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
            (r as u32) << 16 | (g as u32) << 8 | b as u32
        }
        /// The highlight colour, as the facts have it.
        pub fn accent() -> u32 {
            super::fact(|f| f.accent as u32)
        }
        /// How wide words are: made up, the same for the part (`crate::settingscheck`).
        pub fn text_width(s: &str, _size: Size, bold: bool) -> i32 {
            crate::settingscheck::wide(s, bold)
        }
    }

    pub mod photos {
        use super::gfx::{text_width, Size};
        pub fn ellipsize(s: &str, max_px: i32, size: Size, bold: bool) -> String {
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
    }

    pub mod docshell {
        use super::gfx::{text_width, Size};
        pub fn wrap_lines(m: &str, w: i32, max: usize) -> Vec<String> {
            let mut lines: Vec<String> = Vec::new();
            let mut cur = String::new();
            for word in m.split(' ') {
                let t = if cur.is_empty() { String::from(word) } else { format!("{} {}", cur, word) };
                if text_width(&t, Size::Small, false) <= w || cur.is_empty() {
                    cur = t;
                } else {
                    lines.push(core::mem::replace(&mut cur, String::from(word)));
                }
            }
            if !cur.is_empty() {
                lines.push(cur);
            }
            if lines.len() > max {
                lines.truncate(max);
                let last = lines.last_mut().unwrap();
                *last = super::photos::ellipsize(&format!("{}...", last), w, Size::Small, false);
            }
            for l in lines.iter_mut() {
                if text_width(l, Size::Small, false) > w {
                    *l = super::photos::ellipsize(l, w, Size::Small, false);
                }
            }
            lines
        }
    }

    /// The lists `src/settings.rs` has, as they were.
    pub mod settings {
        pub const SIZES: [(&str, u32); 3] = [("Normal", 2), ("Large", 3), ("Extra large", 4)];
        pub const POINTER_SPEEDS: [i32; 20] = [20, 25, 30, 35, 40, 50, 60, 70, 85, 100, 115, 130, 150, 180, 210, 240, 270, 300, 340, 400];
        pub const SCROLL_SPEEDS: [(&str, i32); 4] = [("Half", 50), ("Normal", 100), ("Double", 200), ("Triple", 300)];
        pub fn pointer_percent(n: u8) -> i32 {
            POINTER_SPEEDS[(n.clamp(1, 20) - 1) as usize]
        }
        pub const DOUBLE_CLICK: [(&str, u64); 3] = [("Normal", 50), ("Slow", 80), ("Very slow", 120)];
        pub const VOICES: [&str; 2] = ["Lower", "Higher"];
        pub const SPEECH_SPEEDS: [(&str, u32); 3] = [("Slow", 130), ("Normal", 100), ("Fast", 82)];
        pub const KIDS_CHOICES: [(&str, &[u8]); 16] = [
            ("Photos", &[]),
            ("Photo Frame", &[]),
            ("Videos", &[]),
            ("Music", &[]),
            ("Paint", &[]),
            ("Books", &[]),
            ("Discover", &[]),
            ("Games", &[]),
            ("Calculator", &[]),
            ("Calendar", &[]),
            ("Writer", &[]),
            ("Text Editor", &[]),
            ("Show me how", &[]),
            ("Clock", &[]),
            ("Notes", &[]),
            ("Experiments", &[]),
        ];
        pub fn shown_kids_choice(i: usize) -> bool {
            super::super::fact(|f| f.kids_shown.get(i).copied().unwrap_or(false))
        }
        pub const BREAKS: [(&str, u64); 6] = [("Off", 0), ("30 min", 30), ("45 min", 45), ("1 hour", 60), ("1.5 hours", 90), ("2 hours", 120)];
        pub const BEDTIMES: [(&str, u32); 8] = [("Off", 0), ("7:00 PM", 1140), ("7:30 PM", 1170), ("8:00 PM", 1200), ("8:30 PM", 1230), ("9:00 PM", 1260), ("9:30 PM", 1290), ("10:00 PM", 1320)];
        pub const NO_PIN: u32 = 10_000;
        pub const COLOURS: [&str; 3] = ["Normal", "Stronger", "Dark"];
        pub const NIGHT: [&str; 4] = ["Off", "Evenings", "Always", "Sunset to sunrise"];
        pub const WARMTH: [(&str, f32); 3] = [("Warm", 4500.0), ("Warmer", 3400.0), ("Warmest", 2700.0)];
        pub const MAGNIFIER: [(&str, usize); 4] = [("Off", 1), ("2x", 2), ("3x", 3), ("4x", 4)];
        pub const POINTER_SIZES: [(&str, usize); 3] = [("Normal", 1), ("Large", 2), ("Extra large", 3)];
        pub const SAVERS: [&str; 7] = ["Show photos", "Show the clock", "Do nothing", "Swirling ink", "A rainy pond", "Planets", "Mandelbrot set"];
        pub const TONE_STEPS: [(&str, f32); 4] = [("Less", -6.0), ("Normal", 0.0), ("More", 6.0), ("Most", 10.0)];
        pub const VOLUMES: [(&str, u8); 4] = [("Quiet", 25), ("Medium", 50), ("Loud", 75), ("Full", 100)];
        pub const SAVER_WAIT: [(&str, u64); 6] = [("1 minute", 1), ("5 minutes", 5), ("10 minutes", 10), ("15 minutes", 15), ("30 minutes", 30), ("1 hour", 60)];
        pub const SLEEP_WAIT: [(&str, u64); 6] = [("Never", 0), ("10 minutes", 10), ("15 minutes", 15), ("30 minutes", 30), ("1 hour", 60), ("2 hours", 120)];
        pub const BRIGHTNESS: [(&str, u8); 5] = [("20%", 20), ("40%", 40), ("60%", 60), ("80%", 80), ("100%", 100)];
        pub const SLIDE_TIME: [(&str, u64); 5] = [("5 seconds", 5), ("10 seconds", 10), ("20 seconds", 20), ("30 seconds", 30), ("1 minute", 60)];
        pub const SCREENS: [&str; 3] = ["Extend", "Mirror", "Main screen only"];
        pub const SIDES: [&str; 4] = ["Left", "Right", "Above", "Below"];
        pub const ALIGNS_SIDE: [&str; 3] = ["Tops", "Middles", "Bottoms"];
        pub const ALIGNS_STACKED: [&str; 3] = ["Left edges", "Middles", "Right edges"];
        /// Day of the week (0 = Sunday), Sakamoto's method.
        pub fn weekday(y: u16, m: u8, d: u8) -> usize {
            const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
            let mut y = y as i32;
            if m < 3 {
                y -= 1;
            }
            ((y + y / 4 - y / 100 + y / 400 + T[(m as usize - 1) % 12] + d as i32) % 7) as usize
        }
        pub fn days_in_month(y: u16, m: u8) -> u8 {
            match m {
                2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            }
        }
    }

    pub mod spell {
        pub const CHOICES: [&str; 3] = ["English (US)", "English (UK)", "Off"];
        pub fn user_words() -> Vec<String> {
            super::fact(|f| f.words.clone())
        }
    }

    pub mod keys {
        pub fn layout_names() -> Vec<String> {
            super::fact(|f| f.layouts.clone())
        }
    }

    pub mod update {
        pub struct Build;
        impl Build {
            pub fn current() -> Build {
                Build
            }
            pub fn label(&self) -> String {
                super::fact(|f| f.version.clone())
            }
        }
    }

    pub mod starts {
        pub fn started() -> Option<String> {
            super::fact(|f| f.started.clone())
        }
        pub fn in_short(s: &String) -> Option<&str> {
            Some(s.as_str())
        }
    }

    pub mod rtc {
        pub fn date() -> (u16, u8, u8) {
            super::fact(|f| (f.today_year as u16, f.today_month as u8, f.today_day as u8))
        }
    }

    pub mod wallpaper {
        pub fn name(_bg: usize) -> &'static str {
            super::kept(&super::fact(|f| f.background.clone()))
        }
    }

    pub mod smp {
        pub fn threads() -> usize {
            super::fact(|f| f.computer.threads_used as usize)
        }
    }

    pub mod hda {
        pub const AUTO: u32 = 0;
        pub const ALL_JACKS: u32 = 1;
        pub struct OutputInfo {
            pub key: u32,
            pub name: String,
            pub place: String,
            pub plugged: Option<bool>,
            pub monitor: bool,
            pub usb: bool,
        }
        pub struct InputInfo {
            pub name: String,
            pub place: String,
            pub plugged: Option<bool>,
        }
        pub fn plugged(n: i64) -> Option<bool> {
            match n {
                1 => Some(true),
                2 => Some(false),
                _ => None,
            }
        }
        pub fn outputs() -> Vec<OutputInfo> {
            super::fact(|f| f.sound.outputs.iter().map(|o| OutputInfo { key: o.number as u32, name: o.name.clone(), place: o.place.clone(), plugged: plugged(o.plugged), monitor: o.monitor, usb: o.usb }).collect())
        }
        pub fn inputs() -> Vec<InputInfo> {
            super::fact(|f| f.sound.microphones.iter().map(|m| InputInfo { name: m.name.clone(), place: m.place.clone(), plugged: plugged(m.plugged) }).collect())
        }
        pub fn using() -> Option<(String, bool)> {
            super::fact(|f| f.sound.now.clone().map(|name| (name, true)))
        }
    }

    pub mod speak {
        pub enum Natural {
            Ready(String),
            Loading(String, String),
            Found(String, String),
            Failed(String, String),
            Missing,
            Unknown,
        }
        pub fn natural_status() -> Natural {
            super::fact(|f| {
                let (n, more) = (f.sound.natural_name.clone(), f.sound.natural_more.clone());
                match f.sound.natural {
                    0 => Natural::Ready(n),
                    1 => Natural::Loading(n, more),
                    2 => Natural::Found(n, more),
                    3 => Natural::Failed(n, more),
                    4 => Natural::Missing,
                    _ => Natural::Unknown,
                }
            })
        }
    }

    pub mod people {
        #[derive(Clone, Debug, PartialEq)]
        pub struct Person {
            pub id: u32,
            pub name: String,
            pub pin: bool,
        }
        impl Person {
            pub fn has_pin(&self) -> bool {
                self.pin
            }
        }
        pub struct Status;
        pub static STATUS: Status = Status;
        impl Status {
            pub fn lock(&self) -> (Vec<Person>, u32) {
                super::fact(|f| (f.people.iter().map(|p| Person { id: p.id as u32, name: p.name.clone(), pin: p.pin }).collect(), f.me as u32))
            }
        }
    }

    pub mod bt {
        pub type Addr = [u8; 6];
        #[derive(Clone)]
        pub struct Found {
            pub addr: Addr,
            pub name: String,
            pub class: u32,
        }
        #[derive(Clone)]
        pub struct Status {
            pub ready: bool,
            pub problem: Option<String>,
            pub adapter: String,
            pub searching: bool,
            pub found: Vec<Found>,
            pub known: Vec<(Addr, String, bool)>,
            pub pairing: Option<(Addr, Option<u32>)>,
            pub message: Option<String>,
            pub audio: Vec<(Addr, String)>,
        }
        pub struct Locked;
        pub static STATUS: Locked = Locked;
        fn addr(b: &[u8]) -> Addr {
            let mut a = [0u8; 6];
            a.copy_from_slice(&b[..6]);
            a
        }
        impl Locked {
            pub fn lock(&self) -> Option<Status> {
                super::fact(|f| {
                    let b = &f.bluetooth;
                    b.there.then(|| Status {
                        ready: b.ready,
                        problem: b.problem.clone(),
                        adapter: b.adapter.clone(),
                        searching: b.searching,
                        found: b.found.iter().enumerate().map(|(k, d)| Found { addr: addr(&d.address), name: d.name.clone(), class: k as u32 }).collect(),
                        known: b.known.iter().map(|k| (addr(&k.address), k.name.clone(), k.connected)).collect(),
                        pairing: b.found.iter().find(|d| d.pairing).map(|d| (addr(&d.address), None)),
                        message: b.message.clone(),
                        audio: b.known.iter().filter(|k| k.sound).map(|k| (addr(&k.address), k.name.clone())).collect(),
                    })
                })
            }
        }
        /// What kind of thing a found device is (here: the words the facts have for the
        /// device found at that place in the list).
        pub fn kind(class: u32) -> &'static str {
            super::kept(&super::fact(|f| f.bluetooth.found.get(class as usize).map_or(String::new(), |d| d.kind.clone())))
        }
    }

    pub mod battery {
        pub struct Info {
            pub mwh: bool,
            pub design: Option<u32>,
            pub full: Option<u32>,
            pub cycles: Option<u32>,
            pub model: String,
            pub chemistry: String,
            pub maker: String,
        }
        pub struct Battery {
            pub present: bool,
            pub info: Option<Info>,
            pub percent: Option<u32>,
            pub health: Option<u32>,
        }
        impl Battery {
            pub fn percent(&self) -> Option<u32> {
                self.percent
            }
            pub fn health(&self) -> Option<u32> {
                self.health
            }
        }
        pub struct Power {
            pub batteries: Vec<Battery>,
        }
        impl Power {
            pub fn has_battery(&self) -> bool {
                true
            }
        }
        pub fn status_text(_p: &Power) -> String {
            super::fact(|f| f.computer.charge.clone())
        }
    }

    pub mod aml {
        use super::battery::{Battery, Info, Power};
        fn some(n: i64) -> Option<u32> {
            (n >= 0).then_some(n as u32)
        }
        pub fn latest() -> Option<Power> {
            super::fact(|f| {
                f.computer.has_battery.then(|| Power {
                    batteries: f
                        .computer
                        .batteries
                        .iter()
                        .map(|b| Battery {
                            present: true,
                            info: b.described.then(|| Info { mwh: b.watt_hours, design: some(b.design), full: some(b.full), cycles: some(b.cycles), model: b.model.clone(), chemistry: b.chemistry.clone(), maker: b.maker.clone() }),
                            percent: some(b.percent),
                            health: some(b.health),
                        })
                        .collect(),
                })
            })
        }
        pub struct Firmware {
            pub speeds: Option<(u32, u32, u32, u32)>,
            pub idle: String,
        }
        pub fn processor_now() -> Option<Firmware> {
            super::fact(|f| {
                let s = &f.computer.firmware_speeds;
                Some(Firmware { speeds: (s.len() == 4).then(|| (s[0] as u32, s[1] as u32, s[2] as u32, s[3] as u32)), idle: f.computer.firmware_idle.clone() })
            })
        }
        pub struct Thermal {
            pub zones: Vec<(String, Option<&'static str>, Option<&'static str>)>,
            pub fans: Vec<(String, Option<u32>)>,
        }
        pub fn thermal_now() -> Option<Thermal> {
            super::fact(|f| {
                Some(Thermal {
                    zones: f.computer.zones.iter().map(|z| (z.name.clone(), z.now.as_deref().map(super::kept), z.critical.as_deref().map(super::kept))).collect(),
                    fans: f.computer.fans.iter().map(|c| (c.name.clone(), some(c.number))).collect(),
                })
            })
        }
        pub fn lid_open() -> Option<bool> {
            super::fact(|f| f.screens.has_lid.then_some(true))
        }
    }

    pub mod thermal {
        pub fn celsius_text(t: &'static str) -> String {
            String::from(t)
        }
    }

    pub mod cpu {
        pub const GUARD_SMEP: u32 = 1;
        pub const GUARD_UMIP: u32 = 2;
        pub struct Info {
            pub brand: String,
            pub cores: u32,
            pub threads: u32,
            pub base_mhz: Option<u32>,
            pub tsc_mhz: u32,
            pub boost_mhz: Option<u32>,
            pub intel: bool,
        }
        pub struct Now {
            pub mhz: Option<u32>,
            pub temp: Option<&'static str>,
            pub ccd: Vec<(u32, &'static str)>,
            pub mw: Option<u32>,
        }
        fn some(n: i64) -> Option<u32> {
            (n >= 0).then_some(n as u32)
        }
        pub fn info() -> Info {
            super::fact(|f| {
                let c = &f.computer;
                Info { brand: c.brand.clone(), cores: c.cores as u32, threads: c.threads as u32, base_mhz: Some(c.base as u32), tsc_mhz: 0, boost_mhz: some(c.boost), intel: c.intel }
            })
        }
        pub fn latest() -> Now {
            super::fact(|f| {
                let c = &f.computer;
                Now { mhz: some(c.now), temp: c.heat.as_deref().map(super::kept), ccd: c.chiplets.iter().map(|p| (p.name.parse::<u32>().unwrap_or(1) - 1, super::kept(&p.said))).collect(), mw: some(c.milliwatts) }
            })
        }
        pub fn core_kinds() -> Option<(u32, u32)> {
            super::fact(|f| (f.computer.fast_cores >= 0).then_some((f.computer.fast_cores as u32, f.computer.small_cores as u32)))
        }
        pub fn celsius(t: &'static str) -> String {
            String::from(t)
        }
        pub fn simd_text() -> String {
            super::fact(|f| f.computer.vector_unit.clone())
        }
        /// (The guards that are on, as the kernel's flags said them.)
        pub fn guard_state() -> (u32, bool, bool, bool) {
            super::fact(|f| {
                let has = |w: &str| f.computer.guards.iter().any(|g| g == w);
                (if has("SMEP") { GUARD_SMEP } else { 0 } | if has("UMIP") { GUARD_UMIP } else { 0 }, f.computer.smap_offered, false, has("no-execute"))
            })
        }
    }

    pub mod cpuspeed {
        pub fn summary() -> Option<String> {
            super::fact(|f| f.computer.speed_control.clone())
        }
    }

    pub mod math {
        pub mod half {
            pub fn available() -> bool {
                super::super::fact(|f| f.computer.small_numbers)
            }
        }
    }

    pub mod speech {
        pub mod vits {
            pub fn numbers_found() -> Option<(bool, u64, u64)> {
                super::super::fact(|f| {
                    let n = &f.computer.voice_numbers;
                    (n.len() == 3).then(|| (n[0] == 1, n[1] as u64, n[2] as u64))
                })
            }
        }
    }

    pub mod smbios {
        pub struct Dimm {
            pub slot: String,
            pub mib: u64,
            pub kind: String,
            pub speed: u32,
            pub configured: u32,
            pub maker: String,
            pub part: String,
        }
        pub struct Board {
            pub bios_vendor: String,
            pub bios_version: String,
            pub bios_date: String,
            pub system_maker: String,
            pub system_product: String,
            pub board_maker: String,
            pub board_product: String,
            pub socket: String,
            pub dimms: Vec<Dimm>,
        }
        pub fn get() -> Option<Board> {
            super::fact(|f| {
                let c = &f.computer;
                c.has_board.then(|| Board {
                    bios_vendor: c.bios_vendor.clone(),
                    bios_version: c.bios_version.clone(),
                    bios_date: c.bios_date.clone(),
                    system_maker: c.system_maker.clone(),
                    system_product: c.system_product.clone(),
                    board_maker: c.board_maker.clone(),
                    board_product: c.board_product.clone(),
                    socket: c.socket.clone(),
                    dimms: c.modules.iter().map(|m| Dimm { slot: m.slot.clone(), mib: m.megabytes as u64, kind: m.kind.clone(), speed: m.speed as u32, configured: m.configured as u32, maker: m.maker.clone(), part: m.model.clone() }).collect(),
                })
            })
        }
    }

    /// (The memory Theos keeps and what's in use, which the facts have in words already.)
    pub mod memory {
        pub fn heap_use() -> (usize, usize) {
            (0, 1)
        }
    }
    pub mod disk {
        pub fn human(which: u64) -> String {
            super::fact(|f| if which == 0 { f.computer.memory_kept.clone() } else { f.computer.memory_used.clone() })
        }
    }

    pub mod hwmon {
        pub struct Readings {
            pub chip: String,
            pub temps: Vec<(String, &'static str)>,
            pub fans: Vec<(String, u32)>,
            pub volts: Vec<(String, u32)>,
        }
        pub fn latest() -> Option<Readings> {
            super::fact(|f| {
                let c = &f.computer;
                c.has_sensors.then(|| Readings {
                    chip: c.sensor_chip.clone(),
                    temps: c.sensor_heat.iter().map(|p| (p.name.clone(), super::kept(&p.said))).collect(),
                    fans: c.sensor_fans.iter().map(|p| (p.name.clone(), p.number as u32)).collect(),
                    volts: c.sensor_volts.iter().map(|p| (p.name.clone(), p.number as u32)).collect(),
                })
            })
        }
    }

    pub mod pti {
        pub fn state() -> (bool, usize) {
            super::fact(|f| (f.computer.memory_hidden, f.computer.hidden_pages as usize))
        }
        pub fn why() -> String {
            super::fact(|f| f.computer.hidden_why.clone())
        }
    }

    pub mod feel {
        pub fn in_short() -> Vec<(String, String)> {
            super::fact(|f| f.computer.felt.iter().map(|p| (p.name.clone(), p.said.clone())).collect())
        }
    }

    pub mod checkup {
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum Verdict {
            Good,
            Note,
            Problem,
            Stopped,
        }
        impl Verdict {
            pub fn word(self) -> &'static str {
                super::kept(&super::fact(|f| f.computer.verdicts.get(self as usize).cloned().unwrap_or_default()))
            }
        }
        pub enum Status {
            Running(u32, u32, &'static str),
            Done(Vec<(String, Verdict, String)>),
        }
        pub fn status() -> Option<Status> {
            super::fact(|f| {
                let c = &f.computer;
                match c.check {
                    1 => Some(Status::Running(c.check_step as u32, c.check_steps as u32, super::kept(&c.check_doing))),
                    2 => Some(Status::Done(c.checked.iter().map(|l| (l.title.clone(), [Verdict::Good, Verdict::Note, Verdict::Problem, Verdict::Stopped][l.verdict as usize], l.said.clone())).collect())),
                    _ => None,
                }
            })
        }
    }

    pub mod holidays {
        #[derive(PartialEq)]
        pub enum Country {
            Other,
            Named(String),
        }
        impl Country {
            pub fn name(&self) -> &str {
                match self {
                    Country::Named(n) => n,
                    Country::Other => "",
                }
            }
        }
    }

    pub mod places {
        #[derive(Clone)]
        pub struct Place {
            pub name: String,
            pub region: u8,
            pub number: u16,
        }
        pub struct Sun {
            pub set: Option<&'static str>,
            pub rise: Option<&'static str>,
        }
        pub struct Today {
            pub sun: Sun,
        }
        pub fn places() -> Vec<Place> {
            super::fact(|f| f.towns.iter().map(|t| Place { name: t.name.clone(), region: t.region as u8, number: t.number as u16 }).collect())
        }
        pub fn regions() -> Vec<String> {
            super::fact(|f| f.regions.clone())
        }
        pub fn chosen(n: u16) -> Option<Place> {
            places().get((n as usize).checked_sub(1)?).cloned()
        }
        pub fn sky_lines<S>(_s: &S, _place: u16, _y: u16, _m: u8, _d: u8) -> Option<(String, String)> {
            super::fact(|f| f.sky.as_ref().and_then(|s| s.split_once("; ")).map(|(a, b)| (String::from(a), String::from(b))))
        }
        pub fn country(_n: u16) -> super::holidays::Country {
            super::fact(|f| f.holidays.clone().map_or(super::holidays::Country::Other, super::holidays::Country::Named))
        }
        pub fn today(_p: &Place, _y: u16, _m: u8, _d: u8) -> Today {
            super::fact(|f| Today { sun: Sun { set: f.screens.sunset.as_deref().map(super::kept), rise: f.screens.sunrise.as_deref().map(super::kept) } })
        }
        pub fn clock<S>(_s: &S, at: &'static str) -> String {
            String::from(at)
        }
    }

    pub mod display {
        #[derive(Clone, Default)]
        pub struct DisplayInfo {
            pub modes: Vec<(u32, u32)>,
            pub current: (u32, u32),
            pub refresh: Option<u32>,
            pub monitor: Option<String>,
            pub native: Option<(u32, u32)>,
            pub boot: (u32, u32),
            pub framebuffer: (u32, u32),
        }
        #[derive(PartialEq)]
        pub enum Change {
            Now,
            Restart,
        }
        pub struct Locked;
        pub static INFO: Locked = Locked;
        impl Locked {
            pub fn lock(&self) -> Option<DisplayInfo> {
                super::fact(|f| {
                    let d = &f.screens;
                    Some(DisplayInfo {
                        modes: d.modes.iter().map(|m| (m.wide as u32, m.tall as u32)).collect(),
                        current: (d.now_wide as u32, d.now_tall as u32),
                        refresh: (d.rate >= 0).then_some(d.rate as u32),
                        monitor: d.monitor.clone(),
                        native: (d.best_wide > 0).then_some((d.best_wide as u32, d.best_tall as u32)),
                        boot: (d.start_wide as u32, d.start_tall as u32),
                        framebuffer: (d.picture_wide as u32, d.picture_tall as u32),
                    })
                })
            }
        }
        pub fn usable(_m: (u32, u32)) -> bool {
            true
        }
        pub fn change_for(m: (u32, u32)) -> Change {
            if super::fact(|f| f.screens.modes.iter().any(|x| (x.wide as u32, x.tall as u32) == m && x.restart)) {
                Change::Restart
            } else {
                Change::Now
            }
        }
        pub fn vbe_present() -> bool {
            super::fact(|f| f.screens.at_once)
        }
        pub fn refresh_choices() -> Vec<u32> {
            super::fact(|f| f.screens.rates.iter().map(|r| r.rate as u32).collect())
        }
        pub fn refresh_help(_want: u32) -> String {
            super::fact(|f| f.screens.rate_help.clone())
        }
        pub fn screens() -> usize {
            super::fact(|f| f.screens.switched_on as usize)
        }
        fn other() -> (String, (u32, u32)) {
            super::fact(|f| (f.screens.second.clone(), (f.screens.second_wide as u32, f.screens.second_tall as u32)))
        }
        pub fn second() -> Option<(String, (u32, u32))> {
            super::fact(|f| f.screens.second_lit).then(other)
        }
        pub fn waiting_monitor() -> Option<(String, (u32, u32))> {
            super::fact(|f| f.screens.second_waiting).then(other)
        }
    }

    pub mod edid {
        /// A refresh rate in words (made up here; the facts' rates are worded by it too).
        pub fn hz_text(hundredths: u32) -> String {
            format!("{} Hz", (hundredths + 50) / 100)
        }
    }

    pub mod backlight {
        pub fn available() -> bool {
            super::fact(|f| f.screens.brightness >= 0)
        }
        pub fn get() -> Option<u8> {
            super::fact(|f| Some(f.screens.brightness as u8))
        }
    }

    pub mod gpu {
        pub struct Gpu {
            pub name: String,
        }
        pub struct Locked;
        pub static GPUS: Locked = Locked;
        impl Locked {
            pub fn lock(&self) -> Vec<Gpu> {
                super::fact(|f| f.chips.iter().map(|n| Gpu { name: n.clone() }).collect())
            }
        }
        pub fn main_name() -> Option<String> {
            super::fact(|f| f.screens.chip.clone())
        }
        pub fn support() -> &'static str {
            super::kept(&super::fact(|f| f.screens.support.clone()))
        }
        pub fn in_the_way() -> Option<&'static str> {
            super::fact(|f| f.screens.in_the_way.as_deref().map(super::kept))
        }
    }

    pub mod nvidia {
        pub struct Connector {
            pub label: String,
            pub plugged: Option<bool>,
            pub monitor: Option<String>,
            pub mode: Option<(u32, u32, u32)>,
        }
        pub struct Report {
            pub summary: String,
            pub connectors: Vec<Connector>,
        }
        pub struct Locked;
        pub static REPORT: Locked = Locked;
        impl Locked {
            pub fn lock(&self) -> Option<Report> {
                super::fact(|f| {
                    f.screens.nvidia.clone().map(|summary| Report {
                        summary,
                        connectors: f.screens.connectors.iter().map(|c| Connector { label: c.label.clone(), plugged: super::hda::plugged(c.plugged), monitor: c.monitor.clone(), mode: (c.mode.len() == 3).then(|| (c.mode[0] as u32, c.mode[1] as u32, c.mode[2] as u32)) }).collect(),
                    })
                })
            }
        }
        pub fn present() -> bool {
            super::fact(|f| f.screens.nvidia_card)
        }
    }

    pub mod intel {
        pub fn summary() -> Option<String> {
            super::fact(|f| f.screens.intel.clone())
        }
        pub fn monitors_line() -> Option<String> {
            super::fact(|f| f.screens.intel_monitors.clone())
        }
        pub fn drives_second() -> bool {
            super::fact(|f| f.screens.intel_second)
        }
        pub fn can_restore() -> bool {
            super::fact(|f| f.screens.deep_is_new)
        }
    }

    pub mod intelgt {
        pub fn summary() -> Option<String> {
            super::fact(|f| f.screens.engines.clone())
        }
    }

    pub mod sleep {
        pub fn available() -> bool {
            super::fact(|f| f.screens.can_sleep)
        }
    }
}

pub const INK: u32 = rgb(32, 36, 44);
pub const DIM: u32 = rgb(108, 114, 126);
const OFF: u32 = rgb(232, 235, 240);
pub const LINE: u32 = rgb(226, 229, 234);
const PAGE_BG: u32 = rgb(246, 247, 249);
const SIDE_BG: u32 = rgb(238, 241, 245);
const SIDEBAR: i32 = 220;
const ROW: i32 = 60;

/// What Settings > People asks the desktop for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PersonAct {
    /// Someone new.
    Add,
    /// The name and picture of the person using the computer.
    Edit,
    /// Their own PIN: choose one, or none.
    Pin,
    NoPin,
    Remove(u32),
}

/// The sections in the sidebar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Appearance,
    DateTime,
    Display,
    Sound,
    Mouse,
    Bluetooth,
    Spelling,
    Kids,
    People,
    ThisPc,
    About,
}

impl Page {
    pub const ALL: [Page; 11] = [Page::Appearance, Page::DateTime, Page::Display, Page::Sound, Page::Mouse, Page::Bluetooth, Page::Spelling, Page::Kids, Page::People, Page::ThisPc, Page::About];
    pub fn name(self) -> &'static str {
        match self {
            Page::Appearance => "Appearance",
            Page::DateTime => "Date & time",
            Page::Display => "Display",
            Page::Sound => "Sound",
            Page::Mouse => "Mouse & keyboard",
            Page::Bluetooth => "Bluetooth",
            Page::Spelling => "Spelling",
            Page::Kids => "Kids",
            Page::People => "People",
            Page::ThisPc => "This PC",
            Page::About => "About",
        }
    }
    fn blurb(self) -> &'static str {
        match self {
            Page::Appearance => "Background, text, colours",
            Page::DateTime => "Clock, date, time",
            Page::Display => "Screens, resolution",
            Page::Sound => "Speakers, reading aloud",
            Page::Mouse => "Pointer, clicks, keyboard layout",
            Page::Bluetooth => "Keyboards, mice, sound",
            Page::Spelling => "Language, your words",
            Page::Kids => "Kids mode, grown-up PIN",
            Page::People => "Who uses this computer",
            Page::ThisPc if kernel::aml::latest().is_some_and(|p| p.has_battery()) => "Battery, CPU, memory",
            Page::ThisPc => "CPU, memory, sensors",
            Page::About => "Version, screen, graphics",
        }
    }
}


/// Drop-down lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drop {
    Hour,
    Minute,
    Resolution,
    Saver,
    SaverWait,
    SlideTime,
    SleepWait,
    Bedtime,
    Refresh,
    Region,
    Town,
}

/// What a click on an item does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    None,
    /// Show (or put away) the list of keyboard layouts to choose from: the second layout's?
    LayoutList(bool),
    /// A layout chosen from that list (for the second layout, 0 is "None").
    LayoutPick(u8),
    Page(Page),
    BgPicker,
    Size(usize),
    Clock24(bool),
    ShowDate,
    /// Daylight saving time on or off.
    Dst,
    /// Show the previous (-1) or next (1) month in the date picker.
    Month(i32),
    Day(u8),
    Open(Drop),
    Pm(bool),
    SetClock,
    ResetClock,
    FrameApp,
    RecorderApp,
    PointerSize(usize),
    PointerDark(bool),
    ShakeFind,
    DblSpeed(usize),
    Kids,
    KidsApp(usize),
    KidsBreak(usize),
    KidsPin,
    Colours(usize),
    BoldText,
    Magnifier(usize),
    Night(usize),
    /// This PC > Processor, "Smaller numbers": automatic, on, off.
    Numbers(u8),
    Warmth(usize),
    Accent(usize),
    Voice(usize),
    SpeechSpeed(usize),
    ReadNotices,
    NaturalVoice,
    TrySpeech,
    CheckComputer,
    OneClick,
    Steady,
    /// The mouse's or the touchpad's speed set to this (1..=20), or (Slide) where the
    /// slider was clicked.
    PointerSpeed(u8),
    PadSpeed(u8),
    Slide(bool),
    PointerAccel,
    Scroll(usize),
    Spell(usize),
    Remove(usize),
    /// Two screens: how they're used, the main one, where the second is, how they line up.
    Screens(usize),
    MainScreen(usize),
    Where(usize),
    Align(usize),
    /// Sound: where it plays, a test sound, how loud.
    SoundOut(u32),
    TestSound(u32),
    Volume(u8),
    Bass(usize),
    Treble(usize),
    Voices,
    Even,
    /// Show the outputs with nothing connected too (or not).
    AllOutputs,
    Brightness(u8),
    LidSleep(bool),
    /// The slideshow and the photo screensaver: mixed up, the time and date, the album's
    /// name, each photo filling the screen.
    Shuffle(bool),
    SlideClock(bool),
    SlideAlbum(bool),
    SlideFill(bool),
    /// Bluetooth: look for devices, pair with one, forget one.
    BtSearch,
    BtPair([u8; 6]),
    BtForget([u8; 6]),
    DeepSleep(bool),
    /// People: someone new, one's own name and picture or PIN, removing someone (asked
    /// first, then done).
    Person(PersonAct),
    AskRemove(u32),
    OwnBooks,
    OwnParts,
}

/// One thing on a page.
#[derive(Debug)]
pub enum It {
    Card,
    Text { s: String, size: Size, bold: bool, col: u32 },
    Button { label: String, primary: bool, act: Act },
    /// One part of a segmented button; `ends`: (first, last).
    Seg { label: String, on: bool, ok: bool, ends: (bool, bool), act: Act },
    Toggle { on: bool, act: Act },
    Drop { label: String, act: Act },
    Day { label: String, sel: bool, today: bool, act: Act },
    BgPreview,
    Side { page: Page, on: bool },
    /// A screen in the picture of how the two are arranged: its name and resolution, whether
    /// it's the main one, and what it shows (0: the desktop, 1: the same as the main one,
    /// 2: nothing).
    Monitor { name: String, res: String, main: bool, shows: u8, act: Act },
    /// One of a set of choices (a round button).
    Radio { on: bool, act: Act },
    /// A row that can be clicked anywhere (not drawn).
    Hit { act: Act },
    /// A person's picture.
    Face { person: kernel::people::Person },
    /// A slider of steps 1..=max at `value` (its act says which; a click sets the step under
    /// the pointer).
    Slider { value: u8, max: u8, act: Act },
}

impl It {
    pub fn act(&self) -> Act {
        match self {
            It::Button { act, .. } | It::Toggle { act, .. } | It::Drop { act, .. } | It::Day { act, .. } | It::Monitor { act, .. } | It::Radio { act, .. } | It::Hit { act } | It::Slider { act, .. } => *act,
            It::Seg { act, ok: true, .. } => *act,
            It::Side { page, .. } => Act::Page(*page),
            It::BgPreview => Act::BgPicker,
            _ => Act::None,
        }
    }
}


/// Builds a page top to bottom: cards holding rows of a label (and a line of help under
/// it) on the left and controls on the right.
struct Ui {
    items: Vec<(Rect, It)>,
    x: i32,
    w: i32,
    y: i32,
    card: usize,
}

impl Ui {
    fn text(&mut self, x: i32, y: i32, s: &str, size: Size, bold: bool, col: u32) {
        self.items.push((Rect::new(x, y, text_width(s, size, bold), 20), It::Text { s: String::from(s), size, bold, col }));
    }
    fn card(&mut self, title: &str) {
        self.text(self.x + 4, self.y, title, Size::Small, true, DIM);
        self.y += 28;
        self.card = self.items.len();
        self.items.push((Rect::new(self.x, self.y, self.w, 0), It::Card));
        self.y += 6;
    }
    fn end_card(&mut self) {
        let top = self.items[self.card].0.y;
        self.items[self.card].0.h = self.y + 6 - top;
        self.y += 6 + 26;
    }
    /// A row with a label (and help under it); returns where its controls go, from the right.
    fn row(&mut self, label: &str, help: &str, h: i32) -> Rect {
        let (x, y) = (self.x + 20, self.y);
        if !label.is_empty() {
            let ly = if help.is_empty() { y + (h - 20) / 2 } else { y + h / 2 - 21 };
            self.text(x, ly, label, Size::Small, true, INK);
            if !help.is_empty() {
                self.text(x, ly + 22, help, Size::Small, false, DIM);
            }
        }
        // A thin line between rows of a card.
        if self.items.len() > self.card + 1 && self.y > self.items[self.card].0.y + 8 {
            self.items.push((Rect::new(self.x + 20, y, self.w - 40, 1), It::Text { s: String::new(), size: Size::Small, bold: false, col: LINE }));
        }
        self.y += h;
        Rect::new(self.x + 20, y, self.w - 40, h)
    }
    /// A row with a label on the left and a value on the right.
    fn info(&mut self, label: &str, value: &str) {
        let row = self.row(label, "", ROW - 8);
        let room = row.w - text_width(label, Size::Small, true) - 40;
        let v = kernel::photos::ellipsize(value, room.max(80), Size::Small, false);
        self.text(row.x + row.w - text_width(&v, Size::Small, false), row.y + (row.h - 20) / 2, &v, Size::Small, false, INK);
    }
    /// A row whose value is long: label, then the value, then a line of help under it.
    fn stacked(&mut self, label: &str, value: &str, help: &str) {
        let row = self.row("", "", ROW + 30);
        self.text(row.x, row.y + 12, label, Size::Small, true, INK);
        let v = kernel::photos::ellipsize(value, row.w, Size::Small, false);
        self.text(row.x, row.y + 36, &v, Size::Small, false, INK);
        let h = kernel::photos::ellipsize(help, row.w, Size::Small, false);
        self.text(row.x, row.y + 60, &h, Size::Small, false, DIM);
    }

    /// A label with a long value under it: on two lines where one isn't enough (broken
    /// between words; what's left after two is cut short). `help` is under a value that fits
    /// on one.
    fn stacked_long(&mut self, label: &str, value: &str, help: &str) {
        let row = self.row("", "", ROW + 30);
        self.text(row.x, row.y + 12, label, Size::Small, true, INK);
        let mut cut = value.len();
        while text_width(&value[..cut], Size::Small, false) > row.w {
            match value[..cut].rfind(' ') {
                Some(k) => cut = k,
                None => break,
            }
        }
        self.text(row.x, row.y + 36, &value[..cut], Size::Small, false, INK);
        let rest = value[cut..].trim_start();
        let (second, colour) = if rest.is_empty() { (help, DIM) } else { (rest, INK) };
        let second = kernel::photos::ellipsize(second, row.w, Size::Small, false);
        self.text(row.x, row.y + 60, &second, Size::Small, false, colour);
    }

    fn button(&mut self, r: Rect, label: &str, primary: bool, act: Act) {
        self.items.push((r, It::Button { label: String::from(label), primary, act }));
    }
    /// Segmented buttons ending at the right edge of `row`.
    fn seg(&mut self, row: Rect, options: &[(&str, bool, bool, Act)]) {
        let widths: Vec<i32> = options.iter().map(|o| text_width(o.0, Size::Small, true) + 32).collect();
        let total: i32 = widths.iter().sum();
        let mut x = row.x + row.w - total;
        for (k, (o, w)) in options.iter().zip(&widths).enumerate() {
            let ends = (k == 0, k + 1 == options.len());
            self.items.push((Rect::new(x, row.y + (row.h - 36) / 2, *w, 36), It::Seg { label: String::from(o.0), on: o.1, ok: o.2, ends, act: o.3 }));
            x += w;
        }
    }
    fn drop(&mut self, r: Rect, label: &str, act: Act) {
        self.items.push((r, It::Drop { label: String::from(label), act }));
    }
    /// A drop-down at the right edge of `row`.
    fn drop_right(&mut self, row: Rect, w: i32, label: &str, act: Act) {
        self.drop(Rect::new(row.x + row.w - w, row.y + (row.h - 38) / 2, w, 38), label, act);
    }
    /// A slider of steps 1..=20 at the right edge of `row`, with a step down and a step up
    /// either side and the step written before it.
    fn speed_slider(&mut self, row: Rect, value: u8, pad: bool) {
        let step = |v: u8| if pad { Act::PadSpeed(v) } else { Act::PointerSpeed(v) };
        let y = row.y + (row.h - 32) / 2;
        let right = row.x + row.w;
        self.button(Rect::new(right - 32, y, 32, 32), "+", false, if value < 20 { step(value + 1) } else { Act::None });
        let track = Rect::new(right - 32 - 10 - 180, y, 180, 32);
        self.items.push((track, It::Slider { value, max: 20, act: Act::Slide(pad) }));
        self.button(Rect::new(track.x - 10 - 32, y, 32, 32), "-", false, if value > 1 { step(value - 1) } else { Act::None });
        // The step (the help line says the percent; the track's bigger mark is normal).
        let label = format!("{}", value);
        let lw = text_width(&label, Size::Small, true);
        self.text(track.x - 52 - lw, row.y + row.h / 2 - 9, &label, Size::Small, true, INK);
    }
}

pub struct SettingsApp {
    pub page: Page,
    /// Date and time being edited: year, month, day, hour, minute.
    pub t: (u16, u8, u8, u8, u8),
    pub edited: bool,
    /// The month shown in the date picker.
    pub month: (u16, u8),
    /// An open drop-down list and the box it drops from.
    pub open: Option<(Drop, Rect)>,
    /// The background chooser is open.
    pub bg_picker: bool,
    /// The region whose towns Date & time lists (None: the chosen town's).
    pub region: Option<usize>,
    /// The keyboard layouts are listed to choose from (Mouse & keyboard): for the second
    /// layout?
    pub pick_layout: Option<bool>,
    /// How far the page is scrolled.
    pub scroll: i32,
    /// Sound: show every output, not only what's connected.
    pub all_outputs: bool,
    /// People: "Remove" was clicked for this person (the button now asks to be sure).
    pub remove_ask: Option<u32>,
}


/// The resolutions offered: the PC's modes that are big enough for Theos's desktop.
fn res_modes() -> Vec<(u32, u32)> {
    let info = kernel::display::INFO.lock().clone().unwrap_or_default();
    info.modes.into_iter().filter(|&m| kernel::display::usable(m)).collect()
}

fn twelve(h: u8) -> u8 {
    if h % 12 == 0 {
        12
    } else {
        h % 12
    }
}

pub fn clock_label(h: u8, mi: u8, h24: bool) -> String {
    if h24 {
        format!("{:02}:{:02}", h, mi)
    } else {
        format!("{}:{:02} {}", twelve(h), mi, if h < 12 { "AM" } else { "PM" })
    }
}

const LONG_MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

impl SettingsApp {
    pub fn content(r: Rect) -> Rect {
        Rect::new(r.x + SIDEBAR, r.y, r.w - SIDEBAR, r.h)
    }


    // ---- layout -------------------------------------------------------------------------

    pub fn items(&self, r: Rect, s: &Settings, screen: (usize, usize), saved: bool) -> Vec<(Rect, It)> {
        let mut items: Vec<(Rect, It)> = Vec::new();
        // Sidebar.
        for (k, p) in Page::ALL.iter().enumerate() {
            items.push((Self::side_item(r, k), It::Side { page: *p, on: *p == self.page }));
        }
        let cr = Self::content(r);
        let w = (cr.w - 64).clamp(300, 780);
        let mut ui = Ui { items, x: cr.x + 32, w, y: cr.y + 76 - self.scroll, card: 0 };
        match self.page {
            Page::Appearance => self.appearance(&mut ui, s, screen),
            Page::DateTime => self.date_time(&mut ui, s),
            Page::Display => self.display(&mut ui, s),
            Page::Sound => self.sound(&mut ui, s),
            Page::Mouse => {
                ui.card("Pointer");
                let row = ui.row("Size", "A bigger arrow is easier to see and to follow", ROW + 8);
                let opts: Vec<(&str, bool, bool, Act)> = POINTER_SIZES.iter().enumerate().map(|(i, z)| (z.0, s.pointer == i, true, Act::PointerSize(i))).collect();
                ui.seg(row, &opts);
                let row = ui.row("Colour", "Black shows up better on light pictures and pages", ROW + 8);
                ui.seg(row, &[("White", !s.pointer_dark, true, Act::PointerDark(false)), ("Black", s.pointer_dark, true, Act::PointerDark(true))]);
                let row = ui.row("Shake to find it", "Move the mouse quickly from side to side and the pointer grows", ROW + 8);
                ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.shake_find, act: Act::ShakeFind }));
                ui.end_card();
                ui.card("Clicking");
                let row = ui.row("Open with one click", "Photos, songs, files and folders open with a single click", ROW + 8);
                ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.one_click, act: Act::OneClick }));
                let row = ui.row("Double-click speed", "How much time the second click may take", ROW + 8);
                let opts: Vec<(&str, bool, bool, Act)> = DOUBLE_CLICK.iter().enumerate().map(|(i, d)| (d.0, s.dbl_speed == i, true, Act::DblSpeed(i))).collect();
                ui.seg(row, &opts);
                let row = ui.row("Steady clicks", "A small wobble while clicking doesn't move or drag anything", ROW + 8);
                ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.steady, act: Act::Steady }));
                ui.end_card();
                ui.card("Mouse");
                let help = format!("{}% of the mouse's move{}", kernel::settings::pointer_percent(s.pointer_speed), if s.pointer_speed == 10 { " (normal)" } else { "" });
                let row = ui.row("Pointer speed", &help, ROW + 8);
                ui.speed_slider(row, s.pointer_speed, false);
                let row = ui.row("Quicker moves go further", "A slow move for fine work, a quick one across the screen", ROW + 8);
                ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.pointer_accel, act: Act::PointerAccel }));
                let row = ui.row("Scrolling", "How far a notch of the wheel (or two fingers on a touchpad) goes", ROW + 8);
                let opts: Vec<(&str, bool, bool, Act)> = kernel::settings::SCROLL_SPEEDS.iter().enumerate().map(|(i, m)| (m.0, s.scroll == i, true, Act::Scroll(i))).collect();
                ui.seg(row, &opts);
                ui.end_card();
                ui.card("Touchpad");
                let help = format!("{}% of a finger's move on a laptop's touchpad{}", kernel::settings::pointer_percent(s.pad_speed), if s.pad_speed == 10 { " (normal)" } else { "" });
                let row = ui.row("Touchpad speed", &help, ROW + 8);
                ui.speed_slider(row, s.pad_speed, true);
                ui.end_card();
                ui.card("Keyboard");
                let names = kernel::keys::layout_names();
                let name = |k: usize| names.get(k).map_or("", |n| n.as_str());
                let second = if s.keyboard2 == 0 { "None" } else { names.get(s.keyboard2 as usize - 1).map_or("None", |n| n.as_str()) };
                for (label, help, now, which) in [("Layout", "The country the keyboard is from", name(s.keyboard as usize), false), ("Second layout", "Alt+Shift switches between the two", second, true)] {
                    let row = ui.row(label, help, ROW + 8);
                    let w = text_width(now, Size::Small, true) + 36;
                    ui.button(Rect::new(row.x + row.w - w, row.y + (row.h - 36) / 2, w, 36), now, self.pick_layout == Some(which), Act::LayoutList(which));
                }
                ui.row("Accents and AltGr", "Accent key first, then the letter. AltGr: right Alt", ROW + 8);
                ui.end_card();
                // The layouts to choose from, in the page (it scrolls): as many side by side as fit.
                if let Some(which) = self.pick_layout {
                    ui.card(if which { "Choose the second layout" } else { "Choose the layout" });
                    let all: Vec<&str> = if which { core::iter::once("None").chain(names.iter().map(|n| n.as_str())).collect() } else { names.iter().map(|n| n.as_str()).collect() };
                    let chosen = if which { s.keyboard2 as usize } else { s.keyboard as usize };
                    let mut k = 0;
                    while k < all.len() {
                        let row = ui.row("", "", ROW - 12);
                        let cols = (row.w / 180).clamp(1, 4) as usize;
                        let w = (row.w - (cols as i32 - 1) * 8) / cols as i32;
                        for c in 0..cols.min(all.len() - k) {
                            ui.button(Rect::new(row.x + c as i32 * (w + 8), row.y + (row.h - 34) / 2, w, 34), all[k + c], k + c == chosen, Act::LayoutPick((k + c) as u8));
                        }
                        k += cols;
                    }
                    ui.end_card();
                }
                ui.card("Tips");
                ui.row("Right-click the desktop", "for quick ways to the background, display and other settings", ROW + 8);
                ui.row("Right-click a word marked in red", "for spelling suggestions (or press F7)", ROW + 8);
                ui.end_card();
            }
            Page::Spelling => self.spelling(&mut ui, s),
            Page::People => self.people(&mut ui, s),
            Page::Kids => {
                ui.card("Kids mode");
                let row = ui.row("Kids mode", "Only the apps below; nothing can be deleted or changed", ROW + 8);
                ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.kids, act: Act::Kids }));
                let row = ui.row("Grown-up PIN", "Four numbers that turn kids mode off (the padlock in the taskbar)", ROW + 8);
                let label = if s.kids_pin == NO_PIN { "Choose a PIN" } else { "Change the PIN" };
                let w = text_width(label, Size::Small, true) + 36;
                ui.button(Rect::new(row.x + row.w - w, row.y + (row.h - 36) / 2, w, 36), label, false, Act::KidsPin);
                ui.end_card();
                ui.card("Screen time");
                let row = ui.row("A break every", "Five minutes' rest, with a countdown", ROW + 8);
                let opts: Vec<(&str, bool, bool, Act)> = BREAKS.iter().enumerate().map(|(i, &(l, _))| (l, s.kids_break == i, true, Act::KidsBreak(i))).collect();
                ui.seg(row, &opts);
                let row = ui.row("Bedtime", "Then the computer goes to sleep until 6 in the morning", ROW + 8);
                let label = String::from(BEDTIMES[s.bedtime].0);
                ui.drop_right(row, 150, &label, Act::Open(Drop::Bedtime));
                ui.end_card();
                ui.card("Apps kids can use");
                for (i, (name, _)) in KIDS_CHOICES.iter().enumerate().filter(|(i, _)| kernel::settings::shown_kids_choice(*i)) {
                    let row = ui.row(name, "", ROW - 6);
                    ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.kids_apps & (1 << i) != 0, act: Act::KidsApp(i) }));
                }
                ui.end_card();
                ui.card("Always kept from kids");
                ui.row("Settings, Files and its drives, bringing photos in, Backup and Printers", "Deleting, renaming, moving or saving over photos, songs and documents", ROW + 8);
                ui.row("Shutting down and restarting", "The power button's menu only offers Sleep", ROW + 8);
                ui.end_card();
            }
            Page::Bluetooth => self.bluetooth(&mut ui),
            Page::ThisPc => self.this_pc(&mut ui, s),
            Page::About => {
                ui.card("Theos");
                let row = ui.row("Version", "", ROW);
                let v = kernel::update::Build::current().label();
                ui.text(row.x + row.w - text_width(&v, Size::Small, false), row.y + 20, &v, Size::Small, false, INK);
                // (Not the newest version on this drive: said, and why, `starts.rs`.)
                if let Some(words) = kernel::starts::started().as_ref().and_then(kernel::starts::in_short) {
                    let row = ui.row("Started", "", ROW);
                    ui.text(row.x + row.w - text_width(words, Size::Small, false), row.y + 20, words, Size::Small, false, INK);
                }
                let row = ui.row("Screen", "", ROW);
                let info = kernel::display::INFO.lock().clone().unwrap_or_default();
                let sc = format!("{} x {}", info.current.0.max(screen.0 as u32), info.current.1.max(screen.1 as u32));
                ui.text(row.x + row.w - text_width(&sc, Size::Small, false), row.y + 20, &sc, Size::Small, false, INK);
                let row = ui.row("Graphics", "", ROW);
                let g: Vec<String> = kernel::gpu::GPUS.lock().iter().map(|g| g.name.clone()).collect();
                let g = if g.is_empty() { String::from("None found") } else { g.join(", ") };
                let g = kernel::photos::ellipsize(&g, row.w - 120, Size::Small, false);
                ui.text(row.x + row.w - text_width(&g, Size::Small, false), row.y + 20, &g, Size::Small, false, INK);
                let row = ui.row("Settings", "", ROW);
                let note = if saved { "Saved in Theos storage, kept after a restart" } else { "Kept until the computer is turned off (no Theos storage yet)" };
                ui.text(row.x + row.w - text_width(note, Size::Small, false), row.y + 20, note, Size::Small, false, INK);
                ui.end_card();
            }
        }
        // In a narrow window a row's words stop short of its buttons (shortened with "...").
        let mut items = ui.items;
        let controls: Vec<Rect> = items
            .iter()
            .filter(|(_, it)| matches!(it, It::Button { .. } | It::Seg { .. } | It::Drop { .. } | It::Toggle { .. } | It::Radio { .. } | It::Monitor { .. } | It::Slider { .. }))
            .map(|(b, _)| *b)
            .collect();
        for (b, it) in items.iter_mut() {
            let It::Text { s, size, bold, .. } = it else { continue };
            if s.is_empty() {
                continue;
            }
            let limit = controls.iter().filter(|c| c.x > b.x && c.y < b.y + b.h && b.y < c.y + c.h).map(|c| c.x - 12).min();
            if let Some(lim) = limit {
                if b.x + b.w > lim {
                    *s = kernel::photos::ellipsize(s, (lim - b.x).max(24), *size, *bold);
                    b.w = text_width(s, *size, *bold);
                }
            }
        }
        items
    }

    /// Where the sidebar's item `k` is: roomy (a name and a line under it), or closer
    /// together and names only when the window is short.
    pub fn side_item(r: Rect, k: usize) -> Rect {
        let n = Page::ALL.len() as i32;
        let pitch = ((r.h - 70 - 56) / n).clamp(30, 58);
        Rect::new(r.x + 12, r.y + 70 + k as i32 * pitch, SIDEBAR - 24, pitch - 6)
    }

    /// The page shows readings that change (the desktop redraws it every second).
    pub fn live(&self) -> bool {
        matches!(self.page, Page::ThisPc | Page::Sound) && !self.bg_picker
    }

    /// Where sound plays: Automatic, each jack and monitor (with a Test button), or every jack
    /// at once; and how loud.
    fn sound(&self, ui: &mut Ui, s: &Settings) {
        use kernel::hda::{ALL_JACKS, AUTO};
        let outs = kernel::hda::outputs();
        ui.card("Play sound through");
        if outs.is_empty() {
            ui.row("No sound device found", "Theos plays through the computer's jacks and the monitors on an NVIDIA graphics card", ROW + 8);
            ui.end_card();
            return;
        }
        // A row: the whole of it chooses; a Test button and a round button on the right.
        let choice = |ui: &mut Ui, label: &str, help: &str, key: u32| {
            let row = ui.row(label, help, ROW + 8);
            ui.items.push((row, It::Hit { act: Act::SoundOut(key) }));
            ui.button(Rect::new(row.x + row.w - 44 - 100, row.y + (row.h - 36) / 2, 90, 36), "Test", false, Act::TestSound(key));
            ui.items.push((Rect::new(row.x + row.w - 30, row.y + (row.h - 26) / 2, 26, 26), It::Radio { on: s.sound_out == key, act: Act::SoundOut(key) }));
        };
        let auto_help = match kernel::hda::using() {
            Some((name, true)) => format!("Now: {}", name),
            _ => String::from("Headphones or speakers you plug in, else a monitor's speakers"),
        };
        choice(ui, "Automatic", &auto_help, AUTO);
        // What's connected: jacks with something plugged in, monitors and USB sound devices
        // (and the one chosen, connected or not). The rest on request.
        let connected = |o: &kernel::hda::OutputInfo| o.monitor || o.usb || o.plugged == Some(true);
        let jacks = outs.iter().filter(|o| !o.monitor && !o.usb).count();
        let hidden = outs.iter().filter(|o| !connected(o) && o.key != s.sound_out).count() + (jacks > 1 && s.sound_out != ALL_JACKS) as usize;
        for o in outs.iter().filter(|o| self.all_outputs || connected(o) || o.key == s.sound_out) {
            let help = match o.plugged {
                Some(true) => format!("{}, plugged in", o.place),
                Some(false) => format!("{}, nothing plugged in", o.place),
                None => o.place.clone(),
            };
            choice(ui, &o.name, &help, o.key);
        }
        if jacks > 1 && (self.all_outputs || s.sound_out == ALL_JACKS) {
            choice(ui, "Every jack at once", "Speakers, headphones and the other jacks together", ALL_JACKS);
        }
        if hidden > 0 || self.all_outputs {
            let row = ui.row("", "", 52);
            let label = if self.all_outputs { String::from("Show only what's connected") } else { format!("Show every output ({} more)", hidden) };
            let w = text_width(&label, Size::Small, true) + 36;
            ui.button(Rect::new(row.x, row.y + 8, w, 36), &label, false, Act::AllOutputs);
        }
        ui.end_card();
        ui.card("Volume");
        let row = ui.row("How loud", "For everything Theos plays", ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = VOLUMES.iter().map(|&(l, v)| (l, s.volume == v, true, Act::Volume(v))).collect();
        ui.seg(row, &opts);
        ui.end_card();
        // How it sounds (soundfx): for everything too.
        ui.card("How it sounds");
        let row = ui.row("Bass", "Low notes: drums, bass", ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = TONE_STEPS.iter().enumerate().map(|(i, &(l, _))| (l, s.bass == i, true, Act::Bass(i))).collect();
        ui.seg(row, &opts);
        let row = ui.row("Treble", "High notes: cymbals, words", ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = TONE_STEPS.iter().enumerate().map(|(i, &(l, _))| (l, s.treble == i, true, Act::Treble(i))).collect();
        ui.seg(row, &opts);
        let row = ui.row("Clearer voices", "Speech stands out from music and noise, in films and the radio", ROW + 8);
        ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.voices, act: Act::Voices }));
        let row = ui.row("Even out loud and quiet", "Quiet parts louder and loud ones softer, as a TV's night mode", ROW + 8);
        ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.even, act: Act::Even }));
        ui.end_card();
        // Microphones (and line in): what the Voice Recorder records from.
        let ins = kernel::hda::inputs();
        ui.card("Microphones");
        if ins.is_empty() {
            ui.row("No microphone found", "A laptop's built-in one, one plugged into the microphone jack, or a USB one", ROW + 8);
        }
        for i in &ins {
            let help = match i.plugged {
                Some(true) => format!("{}, plugged in", i.place),
                Some(false) => format!("{}, nothing plugged in", i.place),
                None => i.place.clone(),
            };
            ui.row(&i.name, &help, ROW + 8);
        }
        let row = ui.row("Record something", "The Voice Recorder records from the microphone", ROW + 8);
        ui.button(Rect::new(row.x + row.w - 220, row.y + (row.h - 38) / 2, 220, 38), "Open Voice Recorder", false, Act::RecorderApp);
        ui.end_card();
        ui.card("Reading aloud");
        // The natural voice, and what's become of it.
        let (help, usable) = match kernel::speak::natural_status() {
            kernel::speak::Natural::Ready(n) => (format!("{} \u{b7} ready", n), true),
            kernel::speak::Natural::Loading(n, p) => (format!("{} \u{b7} getting it ready ({}%)", n, p), true),
            kernel::speak::Natural::Found(n, place) => (format!("{} \u{b7} in {}", n, place), true),
            kernel::speak::Natural::Failed(n, why) => (format!("{} can't be used: {}", n, why), false),
            kernel::speak::Natural::Missing => (String::from("None found: put a Piper voice (.onnx and .onnx.json) in the Voices folder"), false),
            kernel::speak::Natural::Unknown => (String::from("Looking for one..."), true),
        };
        let help = if kernel::smp::threads() < 2 { String::from("Needs a processor with two cores or more") } else { help };
        let row = ui.row("Natural voice", &help, ROW + 8);
        ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.natural_voice && usable, act: Act::NaturalVoice }));
        let row = ui.row(if s.natural_voice && usable { "Built-in voice" } else { "Voice" }, "When there's no natural voice. Books, Discover and documents have a Read aloud button", ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = VOICES.iter().enumerate().map(|(i, &l)| (l, s.voice == i, true, Act::Voice(i))).collect();
        ui.seg(row, &opts);
        let row = ui.row("Speed", "How quickly it reads", ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = SPEECH_SPEEDS.iter().enumerate().map(|(i, &(l, _))| (l, s.speech_speed == i, true, Act::SpeechSpeed(i))).collect();
        ui.seg(row, &opts);
        let row = ui.row("Read notices aloud", "Messages at the bottom of the screen are read out too", ROW + 8);
        ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.read_notices, act: Act::ReadNotices }));
        let row = ui.row("Hear it", "A sentence in this voice", ROW + 8);
        ui.button(Rect::new(row.x + row.w - 110, row.y + (row.h - 36) / 2, 110, 36), "Try it", false, Act::TrySpeech);
        ui.end_card();
    }

    fn people(&self, ui: &mut Ui, s: &Settings) {
        let (list, me) = kernel::people::STATUS.lock().clone();
        ui.card("People who use this computer");
        if list.is_empty() {
            ui.row("Just one person so far", "To give each person a desktop of their own, start with your name and picture", ROW + 8);
            let row = ui.row("", "", ROW);
            ui.button(Rect::new(row.x, row.y + (row.h - 38) / 2, 230, 38), "Your name and picture", true, Act::Person(PersonAct::Edit));
            ui.end_card();
        } else {
            for p in &list {
                let you = p.id == me;
                let help = match (you, p.has_pin()) {
                    (true, true) => "You: your PIN is asked for when you're picked",
                    (true, false) => "You",
                    (false, true) => "Has a PIN",
                    (false, false) => "",
                };
                let row = ui.row("", "", ROW + 14);
                ui.items.push((Rect::new(row.x, row.y + 8, 52, 52), It::Face { person: p.clone() }));
                let name = kernel::photos::ellipsize(&p.name, row.w - 400, Size::Small, true);
                ui.text(row.x + 66, row.y + if help.is_empty() { 26 } else { 15 }, &name, Size::Small, true, INK);
                if !help.is_empty() {
                    ui.text(row.x + 66, row.y + 38, help, Size::Small, false, DIM);
                }
                let by = row.y + (row.h - 36) / 2;
                if you {
                    let (pin_label, pin_act) = if p.has_pin() { ("No PIN", PersonAct::NoPin) } else { ("Choose a PIN", PersonAct::Pin) };
                    let w1 = text_width(pin_label, Size::Small, true) + 32;
                    ui.button(Rect::new(row.x + row.w - w1, by, w1, 36), pin_label, false, Act::Person(pin_act));
                    if p.has_pin() {
                        ui.button(Rect::new(row.x + row.w - w1 - 8 - 132, by, 132, 36), "Change PIN", false, Act::Person(PersonAct::Pin));
                    }
                    let x = row.x + row.w - w1 - 8 - if p.has_pin() { 140 } else { 0 };
                    ui.button(Rect::new(x - 172, by, 164, 36), "Name and picture", false, Act::Person(PersonAct::Edit));
                } else if p.id != 1 {
                    if self.remove_ask == Some(p.id) {
                        ui.button(Rect::new(row.x + row.w - 170, by, 170, 36), "Yes, remove", true, Act::Person(PersonAct::Remove(p.id)));
                    } else {
                        ui.button(Rect::new(row.x + row.w - 110, by, 110, 36), "Remove", false, Act::AskRemove(p.id));
                    }
                }
            }
            let row = ui.row("", "", ROW);
            ui.button(Rect::new(row.x, row.y + (row.h - 38) / 2, 170, 38), "Add a person", true, Act::Person(PersonAct::Add));
            ui.end_card();
            ui.card("The cook book");
            let row = ui.row("A cook book for each person", "Pinch's cook book is the household's unless this is on", ROW + 8);
            ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.own_cookbooks, act: Act::OwnBooks }));
            ui.end_card();
        }
        ui.card("How it works");
        ui.row("With two or more people", "Theos asks \"Who's using the computer?\" when it starts", ROW + 8);
        ui.row("Switch person", "is in the power menu (bottom right): the open windows close", ROW + 8);
        ui.row("Each person's own", "Background, text size, pointer, colours, voice, kids mode", ROW + 8);
        ui.row("and their own", "Notes, contacts, calendar, favourite photos, places in books and videos, playlists", ROW + 8);
        ui.row("A PIN", "is asked for when the computer starts and when it wakes from sleep", ROW + 8);
        ui.row("Shared by everyone", "Photos, music, videos, documents; the screens, sound and network", ROW + 8);
        ui.row("A child", "can have kids mode on their desktop: give grown-ups a PIN", ROW + 8);
        ui.end_card();
    }

    fn bluetooth(&self, ui: &mut Ui) {
        let st = kernel::bt::STATUS.lock().clone();
        ui.card("Bluetooth");
        let Some(st) = st else {
            ui.row("No Bluetooth adapter found", "Most laptops have one inside; a USB Bluetooth dongle works too", ROW + 8);
            ui.end_card();
            return;
        };
        let adapter = if st.adapter.is_empty() { String::from("Bluetooth adapter") } else { format!("{} Bluetooth adapter", st.adapter) };
        match &st.problem {
            Some(p) => ui.stacked(&adapter, "Not working", p),
            None if st.ready => ui.info(&adapter, "On: your devices can connect"),
            None => ui.info(&adapter, "Starting..."),
        }
        if let Some(m) = &st.message {
            ui.row(m, "", ROW);
        }
        ui.end_card();
        if !st.known.is_empty() {
            ui.card("Your devices");
            for (addr, name, connected) in &st.known {
                let sound = st.audio.iter().any(|a| a.0 == *addr);
                let help = if sound { "Connected: sound plays through it (Settings > Sound chooses)" } else if *connected { "Connected" } else { "Not connected: switch it on, or press a key, to reconnect" };
                let row = ui.row(name, help, ROW + 8);
                ui.button(Rect::new(row.x + row.w - 120, row.y + (row.h - 38) / 2, 120, 38), "Remove", false, Act::BtForget(*addr));
            }
            ui.end_card();
        }
        ui.card("Add a keyboard, mouse, headphones or speaker");
        let row = ui.row("Put it in pairing mode, then search", "Usually by holding its Bluetooth or Connect button until a light blinks", ROW + 8);
        let label = if st.searching { "Searching..." } else { "Search" };
        ui.button(Rect::new(row.x + row.w - 150, row.y + (row.h - 38) / 2, 150, 38), label, !st.searching, if st.ready && !st.searching { Act::BtSearch } else { Act::None });
        for f in st.found.iter().filter(|f| !st.known.iter().any(|k| k.0 == f.addr)) {
            let row = ui.row(&f.name, kernel::bt::kind(f.class), ROW + 8);
            let busy = st.pairing.is_some_and(|p| p.0 == f.addr);
            ui.button(Rect::new(row.x + row.w - 120, row.y + (row.h - 38) / 2, 120, 38), if busy { "Pairing..." } else { "Pair" }, !busy, if busy { Act::None } else { Act::BtPair(f.addr) });
        }
        ui.end_card();
        ui.card("Not yet");
        ui.row("Headphones' own buttons and microphones", "Sound plays through Bluetooth headphones and speakers; their play and volume buttons and their microphones don't work yet", ROW + 8);
        ui.end_card();
    }

    fn this_pc(&self, ui: &mut Ui, s: &Settings) {
        // A laptop's battery first: what people look for here.
        if let Some(p) = kernel::aml::latest().filter(|p| p.has_battery()) {
            ui.card("Battery");
            ui.info("Charge", &kernel::battery::status_text(&p));
            let present: Vec<&kernel::battery::Battery> = p.batteries.iter().filter(|b| b.present).collect();
            for (i, b) in present.iter().enumerate() {
                let Some(info) = &b.info else { continue };
                let label = |what: &str| if present.len() > 1 { format!("{} (battery {})", what, i + 1) } else { String::from(what) };
                // Capacities as people see them on the box: Wh, or Ah for batteries that count charge.
                let amount = |v: u32| format!("{}.{} {}", v / 1000, v % 1000 / 100, if info.mwh { "Wh" } else { "Ah" });
                if present.len() > 1 {
                    if let Some(pc) = b.percent() {
                        ui.info(&label("Charge"), &format!("{}%", pc));
                    }
                }
                match (info.full, b.health()) {
                    (Some(f), Some(h)) => ui.info(&label("Health"), &format!("Holds {} when full: {}% of the {} it held new", amount(f), h, amount(info.design.unwrap_or(f)))),
                    (Some(f), None) => ui.info(&label("Holds"), &format!("{} when full", amount(f))),
                    _ => {}
                }
                if let Some(n) = info.cycles {
                    ui.info(&label("Charge cycles"), &format!("{}", n));
                }
                let name: Vec<&str> = [info.maker.as_str(), info.model.as_str(), info.chemistry.as_str()].into_iter().filter(|t| !t.is_empty()).collect();
                if !name.is_empty() {
                    ui.info(&label("Model"), &name.join(" "));
                }
            }
            ui.end_card();
        }
        let ghz = |mhz: u32| format!("{}.{:02} GHz", mhz / 1000, (mhz % 1000 + 5) / 10 % 100);
        let cpu = kernel::cpu::info();
        let now = kernel::cpu::latest();
        ui.card("Processor");
        ui.info("Name", if cpu.brand.is_empty() { "Not named by the processor" } else { &cpu.brand });
        let n = |k: u32, one: &str, many: &str| format!("{} {}", k, if k == 1 { one } else { many });
        let used = kernel::smp::threads() as u32;
        let use_note = if used >= cpu.threads { String::from("Theos uses them all") } else if used > 1 { format!("Theos uses {}", used) } else { String::from("Theos uses one") };
        // Hybrid processors: performance and efficiency cores.
        let cores = match kernel::cpu::core_kinds() {
            Some((p, e)) => format!("{} performance + {} efficiency cores", p, e),
            None => n(cpu.cores, "core", "cores"),
        };
        ui.info("Cores", &format!("{}, {} ({})", cores, n(cpu.threads, "thread", "threads"), use_note));
        let base = cpu.base_mhz.unwrap_or(cpu.tsc_mhz);
        let boost = cpu.boost_mhz.filter(|&b| b > base).map(|b| format!(", boost up to {}", ghz(b))).unwrap_or_default();
        let speed = match now.mhz {
            Some(m) => format!("{} while busy (base {}{})", ghz(m), ghz(base), boost),
            None => format!("Base {}{}", ghz(base), boost),
        };
        ui.info("Speed", &speed);
        // How the speed is set (Theos, the processor itself, or the firmware's as it was).
        if let Some(how) = kernel::cpuspeed::summary() {
            ui.info("Speed control", &how);
        }
        if let Some(t) = now.temp {
            let mut v = kernel::cpu::celsius(t);
            for &(c, t) in &now.ccd {
                v.push_str(&format!(", chiplet {}: {}", c + 1, kernel::cpu::celsius(t)));
            }
            if cpu.intel {
                v.push_str(" (the hottest core)");
            }
            ui.info("Temperature", &v);
        }
        if let Some(mw) = now.mw {
            ui.info("Power", &format!("{}.{} W for the whole package", mw / 1000, mw % 1000 / 100));
        }
        ui.info("Vector unit", &kernel::cpu::simd_text());
        // 16-bit numbers where this processor is as quick or quicker with them (`g3d::post`,
        // the natural voice's weights): tried both ways on each computer.
        let can = kernel::math::half::available();
        let help = if can { "16-bit numbers where they're as quick here: ray-traced 3D, the natural voice" } else { "This processor has no quick way with 16-bit numbers, so it never uses them" };
        let row = ui.row("Smaller numbers", help, ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = ["Automatic", "On", "Off"].iter().enumerate().map(|(i, &l)| (l, s.numbers as usize == i, can, Act::Numbers(i as u8))).collect();
        ui.seg(row, &opts);
        if let Some((half, full, h)) = kernel::speech::vits::numbers_found() {
            let what = if half { "Its big weights in 16 bits" } else { "Its weights in 32 bits" };
            let v = if full > 0 && h > 0 {
                let pct = (full as i64 - h as i64) * 100 / full as i64;
                format!("{}: a test layer {}% {} with 16-bit", what, pct.abs(), if pct >= 0 { "quicker" } else { "slower" })
            } else {
                format!("{}, as chosen", what)
            };
            ui.info("The natural voice", &v);
        }
        // What the firmware's code says about it (laptops).
        if let Some(f) = kernel::aml::processor_now() {
            if let Some((lo, hi, n, allowed)) = f.speeds {
                let now = if allowed < hi { format!(", no faster than {} for now", ghz(allowed)) } else { String::new() };
                ui.info("Firmware's speeds", &format!("{} to {} in {} steps{}", ghz(lo), ghz(hi), n, now));
            }
            if !f.idle.is_empty() {
                ui.info("Firmware's idle states", &f.idle);
            }
        }
        ui.end_card();
        // Temperatures and fans as the firmware gives them (laptops).
        if let Some(t) = kernel::aml::thermal_now().filter(|t| !t.zones.is_empty() || !t.fans.is_empty()) {
            ui.card("Inside the computer");
            for (name, now, crit) in &t.zones {
                let mut v = now.map_or(String::from("Not given"), kernel::thermal::celsius_text);
                if let Some(c) = crit {
                    v.push_str(&format!(" (Theos turns off at {})", kernel::thermal::celsius_text(*c)));
                }
                ui.info(&format!("Temperature {}", name), &v);
            }
            for (name, rpm) in &t.fans {
                let v = match rpm {
                    Some(0) => String::from("Not turning"),
                    Some(r) => format!("{} RPM", r),
                    None => String::from("Speed not given"),
                };
                ui.info(&format!("Fan {}", name), &v);
            }
            ui.end_card();
        }
        if let Some(b) = kernel::smbios::get() {
            let join = |parts: &[&str]| parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" ");
            ui.card("Motherboard");
            let model = join(&[&b.board_maker, &b.board_product]);
            let model = if model.is_empty() { join(&[&b.system_maker, &b.system_product]) } else { model };
            ui.info("Model", if model.is_empty() { "Not named by the firmware" } else { &model });
            let bios = join(&[&b.bios_vendor, &b.bios_version]);
            ui.info("BIOS", &if b.bios_date.is_empty() { bios } else { format!("{}, {}", bios, b.bios_date) });
            if !b.socket.is_empty() {
                ui.info("Processor socket", &b.socket);
            }
            ui.end_card();
            let fitted: Vec<&kernel::smbios::Dimm> = b.dimms.iter().filter(|d| d.mib > 0).collect();
            if !fitted.is_empty() {
                ui.card("Memory");
                let total: u64 = fitted.iter().map(|d| d.mib).sum();
                let slots = b.dimms.len();
                ui.info("Installed", &format!("{} GB in {} of {} {}", total / 1024, fitted.len(), slots, if slots == 1 { "slot" } else { "slots" }));
                let (heap, used) = kernel::memory::heap_use();
                ui.info("Theos's use", &format!("{} for photos, songs, videos and documents; {} of it in use now", kernel::disk::human(heap as u64), kernel::disk::human(used as u64)));
                for d in fitted {
                    let mut v = format!("{} GB", d.mib / 1024);
                    if !d.kind.is_empty() {
                        v.push_str(&format!(" {}", d.kind));
                    }
                    if d.configured > 0 || d.speed > 0 {
                        v.push_str(&format!(", {} MT/s", if d.configured > 0 { d.configured } else { d.speed }));
                    }
                    let who = join(&[&d.maker, &d.part]);
                    if !who.is_empty() {
                        v.push_str(&format!(", {}", who));
                    }
                    ui.info(if d.slot.is_empty() { "Module" } else { &d.slot }, &v);
                }
                ui.end_card();
            }
        }
        self.security_card(ui);
        self.check_card(ui);
        match kernel::hwmon::latest() {
            Some(r) => {
                ui.card(&format!("Sensors ({})", r.chip));
                for (name, t) in &r.temps {
                    ui.info(name, &kernel::cpu::celsius(*t));
                }
                for (n, rpm) in &r.fans {
                    ui.info(n, &if *rpm == 0 { String::from("Not turning (or nothing connected)") } else { format!("{} RPM", rpm) });
                }
                for (name, mv) in &r.volts {
                    ui.info(name, &format!("{}.{:03} V", mv / 1000, mv % 1000));
                }
                ui.end_card();
            }
            None => {
                ui.card("Sensors");
                ui.row("No sensor chip Theos can read", "Fans, board temperatures and voltages show for Nuvoton NCT67xx, ITE IT86xx/IT87xx and Fintek F718xx chips", ROW + 8);
                ui.end_card();
            }
        }
    }

    /// What keeps this computer safe, as Theos has it now.
    fn security_card(&self, ui: &mut Ui) {
        ui.card("Security");
        ui.info(
            "Secure Boot",
            match kernel::secure_boot() {
                Some("1") => "On: Theos's own signature checked at every start",
                Some("0") => "Off (in the computer's setup)",
                Some("bios") => "None: started the old way, by the BIOS",
                _ => "Not told (an older boot loader on this stick)",
            },
        );
        let (on, said) = kernel::own_parts();
        let row = ui.row("Parts built on this computer", &said, ROW + 8);
        ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on, act: Act::OwnParts }));
        if kernel::a_pc() {
            let (on, pages) = kernel::pti::state();
            let v = if on { format!("Kept out of apps' reach ({}): an app sees {} pages of it", kernel::pti::why(), pages) } else { format!("No need to hide it: {}", kernel::pti::why()) };
            ui.info("Theos's memory", &v);
            let (g, smap, _, nx) = kernel::cpu::guard_state();
            let mut on = Vec::new();
            if nx {
                on.push("no-execute");
            }
            if g & kernel::cpu::GUARD_SMEP != 0 {
                on.push("SMEP");
            }
            if g & kernel::cpu::GUARD_UMIP != 0 {
                on.push("UMIP");
            }
            let v = format!("{}{}", on.join(", "), if smap { " (SMAP offered, not used yet)" } else { "" });
            ui.info("The processor's guards", &v);
        }
        ui.end_card();
    }

    /// Check this computer: the button, how far a check has got, and the last one's results
    /// (what's worth knowing and what's wrong first).
    fn check_card(&self, ui: &mut Ui) {
        use kernel::checkup::{Status, Verdict};
        // How it has felt since Theos started (`feel.rs`): measured as it's used.
        let felt = kernel::feel::in_short();
        if !felt.is_empty() {
            ui.card("How it feels");
            for (name, text) in &felt {
                ui.info(name, text);
            }
            ui.end_card();
        }
        ui.card("Check this computer");
        let status = kernel::checkup::status();
        let running = matches!(status, Some(Status::Running(..)));
        let row = ui.row("Safety, speed and power use", "All of it written to CHECKUP.TXT on the Theos stick", ROW + 8);
        ui.button(Rect::new(row.x + row.w - 170, row.y + (row.h - 38) / 2, 170, 38), if running { "Checking..." } else { "Check now" }, !running, if running { Act::None } else { Act::CheckComputer });
        match status {
            Some(Status::Running(k, n, what)) => ui.info(&format!("Step {} of {}", k, n), what),
            Some(Status::Done(list)) => {
                let count = |v: Verdict| list.iter().filter(|x| x.1 == v).count();
                let (good, notes, problems, stopped) = (count(Verdict::Good), count(Verdict::Note), count(Verdict::Problem), count(Verdict::Stopped));
                let mut sum = format!("{} good, {} worth knowing, {} problem{}", good, notes, problems, if problems == 1 { "" } else { "s" });
                if stopped > 0 {
                    sum.push_str(&format!(", {} that stopped Theos", stopped));
                }
                ui.info("Last check", &sum);
                for v in [Verdict::Stopped, Verdict::Problem, Verdict::Note] {
                    for (title, _, text) in list.iter().filter(|x| x.1 == v) {
                        let label = format!("{}: {}", title, v.word());
                        ui.stacked_long(&label, text, "");
                    }
                }
            }
            None => {}
        }
        ui.end_card();
    }

    fn appearance(&self, ui: &mut Ui, s: &Settings, screen: (usize, usize)) {
        ui.card("Background");
        let row = ui.row("", "", 90);
        ui.items.push((Rect::new(row.x, row.y + 15, 96, 60), It::BgPreview));
        ui.text(row.x + 116, row.y + 24, kernel::wallpaper::name(s.background), Size::Small, true, INK);
        ui.text(row.x + 116, row.y + 46, "The picture or colour behind your windows", Size::Small, false, DIM);
        ui.button(Rect::new(row.x + row.w - 190, row.y + 26, 190, 38), "Change background", false, Act::BgPicker);
        let row = ui.row("Highlight colour", "Buttons, switches, what's chosen", ROW + 8);
        ui.seg(row, &[("Blue", s.accent == 0, true, Act::Accent(0)), ("From the background", s.accent == 1, true, Act::Accent(1))]);
        ui.end_card();
        ui.card("Text and icons");
        let row = ui.row("Size", "Bigger sizes need a bigger screen", ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = SIZES.iter().enumerate().map(|(i, z)| (z.0, s.size == i, kernel::size_fits(i), Act::Size(i))).collect();
        ui.seg(row, &opts);
        let row = ui.row("Bold text", "Every word on the screen thicker and easier to read", ROW + 8);
        ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.bold_text, act: Act::BoldText }));
        ui.end_card();
        ui.card("Seeing");
        let row = ui.row("Colours", "Stronger: darker words, whiter pages. Dark: light words on dark", ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = COLOURS.iter().enumerate().map(|(i, &l)| (l, s.colours == i, true, Act::Colours(i))).collect();
        ui.seg(row, &opts);
        let row = ui.row("Magnifier", "A lens around the pointer. Windows key and + or - also change it", ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = MAGNIFIER.iter().enumerate().map(|(i, &(l, _))| (l, s.magnifier == i, true, Act::Magnifier(i))).collect();
        ui.seg(row, &opts);
        ui.end_card();
    }

    fn date_time(&self, ui: &mut Ui, s: &Settings) {
        ui.card("Clock");
        let row = ui.row("Time format", "", ROW);
        ui.seg(row, &[("12-hour", !s.clock24, true, Act::Clock24(false)), ("24-hour", s.clock24, true, Act::Clock24(true))]);
        let row = ui.row("Show the date", "Next to the clock at the bottom of the screen", ROW + 8);
        ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.show_date, act: Act::ShowDate }));
        let row = ui.row("Daylight saving time", "Moves the clock in March and November, as in the US", ROW + 8);
        ui.items.push((Rect::new(row.x + row.w - 52, row.y + (row.h - 28) / 2, 52, 28), It::Toggle { on: s.dst_auto, act: Act::Dst }));
        ui.end_card();

        ui.card("Where you are");
        let region = self.region.or_else(|| kernel::places::chosen(s.place).map(|p| p.region as usize)).unwrap_or(0);
        let row = ui.row("Region", "For sunrise, sunset, the moon and holidays (nothing is looked up)", ROW + 8);
        let regions = kernel::places::regions();
        ui.drop_right(row, 260, regions.get(region).map_or("", |r| r.as_str()), Act::Open(Drop::Region));
        let town = kernel::places::chosen(s.place).filter(|p| p.region as usize == region).map_or(String::from("Choose a town"), |p| p.name);
        let (y, m, d) = kernel::rtc::date();
        let help = match kernel::places::sky_lines(s, s.place, y, m, d) {
            Some((sun, moon)) => format!("{}; {}", sun, moon),
            None => String::from("The nearest town in your time zone"),
        };
        let row = ui.row("Town", &help, ROW + 8);
        ui.drop_right(row, 260, &town, Act::Open(Drop::Town));
        // Whose holidays the Calendar shows.
        let c = kernel::places::country(s.place);
        let hol = if c == kernel::holidays::Country::Other { String::from("New Year only: holidays for this country aren't known yet") } else { format!("Holidays of {}", c.name()) };
        ui.row("Holidays", &hol, ROW);
        ui.end_card();

        ui.card("Date and time");
        let (y, mo, d, h, mi) = self.t;
        let top = ui.y + 14;
        let x0 = ui.x + 20;
        // The month: header with arrows, weekday letters, then the days.
        let (my, mm) = self.month;
        let cell = (44, 36);
        let head = format!("{} {}", LONG_MONTHS[(mm as usize).clamp(1, 12) - 1], my);
        ui.text(x0 + 6, top + 8, &head, Size::Small, true, INK);
        ui.button(Rect::new(x0 + 7 * cell.0 - 80, top, 38, 34), "<", false, Act::Month(-1));
        ui.button(Rect::new(x0 + 7 * cell.0 - 38, top, 38, 34), ">", false, Act::Month(1));
        for (k, l) in ["S", "M", "T", "W", "T", "F", "S"].iter().enumerate() {
            ui.text(x0 + k as i32 * cell.0 + 17, top + 46, l, Size::Small, true, DIM);
        }
        let first = weekday(my, mm, 1) as i32;
        let today = kernel::rtc::date();
        for day in 1..=days_in_month(my, mm) {
            let k = first + day as i32 - 1;
            let b = Rect::new(x0 + (k % 7) * cell.0, top + 72 + (k / 7) * cell.1, cell.0 - 4, cell.1 - 4);
            let sel = (y, mo, d) == (my, mm, day);
            ui.items.push((b, It::Day { label: format!("{}", day), sel, today: today == (my, mm, day), act: Act::Day(day) }));
        }
        // The time, right of the month (under it if the window is narrow).
        let side = ui.w >= 7 * cell.0 + 40 + 330;
        let (tx, ty) = if side { (x0 + 7 * cell.0 + 48, top) } else { (x0, top + 72 + 6 * cell.1 + 10) };
        ui.text(tx, ty + 8, "Time", Size::Small, true, INK);
        let hour = if s.clock24 { format!("{:02}", h) } else { format!("{}", twelve(h)) };
        ui.drop(Rect::new(tx, ty + 40, 92, 40), &hour, Act::Open(Drop::Hour));
        ui.text(tx + 100, ty + 49, ":", Size::Small, true, INK);
        ui.drop(Rect::new(tx + 114, ty + 40, 92, 40), &format!("{:02}", mi), Act::Open(Drop::Minute));
        if !s.clock24 {
            let row = Rect::new(tx + 220, ty + 40, 108, 40);
            ui.seg(row, &[("AM", h < 12, true, Act::Pm(false)), ("PM", h >= 12, true, Act::Pm(true))]);
        }
        let when = format!("{}, {} {}, {}", DAYS[weekday(y, mo, d)], LONG_MONTHS[mo as usize - 1], d, y);
        ui.text(tx, ty + 100, &when, Size::Small, false, DIM);
        ui.text(tx, ty + 122, &clock_label(h, mi, s.clock24), Size::Small, false, DIM);
        let by = ty + 156;
        ui.button(Rect::new(tx, by, 200, 40), "Set date and time", self.edited, if self.edited { Act::SetClock } else { Act::None });
        if self.edited {
            ui.button(Rect::new(tx + 210, by, 120, 40), "Undo", false, Act::ResetClock);
        }
        let bottom = (top + 72 + 6 * cell.1).max(by + 40);
        let bottom = if side { bottom } else { by + 40 };
        ui.y = bottom + 14;
        ui.end_card();
    }

    fn display(&self, ui: &mut Ui, s: &Settings) {
        let info = kernel::display::INFO.lock().clone().unwrap_or_default();
        ui.card("Screen");
        let modes = res_modes();
        let help = if modes.len() <= 1 {
            String::from("This computer offers only one resolution")
        } else if kernel::display::vbe_present() {
            String::from("Changes at once")
        } else if modes.iter().any(|&m| kernel::display::change_for(m) == kernel::display::Change::Restart) {
            format!("Changes at once up to {} x {}; bigger ones need a restart", info.boot.0, info.boot.1)
        } else {
            String::from("Changes at once (lower ones are scaled to fill the screen)")
        };
        let row = ui.row("Resolution", &help, ROW + 8);
        let mut label = format!("{} x {}", info.current.0, info.current.1);
        if info.native == Some(info.current) {
            label += " (best)";
        }
        ui.drop_right(row, 210, &label, if modes.len() > 1 { Act::Open(Drop::Resolution) } else { Act::None });
        // The refresh rate: for monitors Theos lights itself (the firmware chose the main
        // screen's, which is shown).
        let rates = kernel::display::refresh_choices();
        let help = kernel::display::refresh_help(s.refresh);
        let row = ui.row("Refresh rate", &help, ROW + 8);
        let label = if s.refresh == 0 { String::from("Automatic") } else { kernel::edid::hz_text(s.refresh) };
        ui.drop_right(row, 210, &label, if rates.is_empty() { Act::None } else { Act::Open(Drop::Refresh) });
        // A laptop's screen: how bright (the brightness keys change it too).
        if kernel::backlight::available() {
            let now = kernel::backlight::get().unwrap_or(100);
            let row = ui.row("Brightness", "The brightness keys change it too", ROW + 8);
            let near = BRIGHTNESS.iter().min_by_key(|(_, v)| (*v as i32 - now as i32).abs()).map(|(_, v)| *v).unwrap_or(100);
            let opts: Vec<(&str, bool, bool, Act)> = BRIGHTNESS.iter().map(|&(l, v)| (l, v == near, true, Act::Brightness(v))).collect();
            ui.seg(row, &opts);
        }
        // Graphics and monitors: the value has a line of its own (it can be long).
        let mut graphics = kernel::gpu::main_name().unwrap_or_else(|| String::from("Unknown"));
        if let Some(r) = kernel::nvidia::REPORT.lock().as_ref() {
            graphics = format!("{}: {}", graphics, r.summary);
        }
        if let Some(sum) = kernel::intel::summary() {
            graphics = sum;
        }
        ui.stacked("Graphics", &graphics, kernel::gpu::support());
        // (What stands between this chip and doing more for Theos, said for every maker's.)
        if let Some(way) = kernel::gpu::in_the_way() {
            ui.stacked_long("For the chip to do more", way, "docs/graphics.md says where every maker's chips stand");
        }
        // What the chip's own engines do for Theos right now (Intel Sandy and Ivy Bridge):
        // what `intelgt::Can` holds.
        if let Some(does) = kernel::intelgt::summary() {
            ui.stacked_long("The graphics chip", &does, "Each only after passing its test when Theos starts");
        }
        let n = kernel::display::screens();
        let monitors: Option<String> = kernel::nvidia::REPORT.lock().as_ref().filter(|r| !r.connectors.is_empty()).map(|r| {
            let on: Vec<String> = r
                .connectors
                .iter()
                .filter(|c| c.plugged == Some(true) || c.monitor.is_some())
                .map(|c| match (&c.monitor, c.mode) {
                    (Some(m), Some((w, h, hz))) => format!("{} on {} ({}x{}, {} Hz)", m, c.label, w, h, (hz + 50) / 100),
                    (Some(m), None) => format!("{} on {}", m, c.label),
                    _ => format!("A monitor on {}", c.label),
                })
                .collect();
            if on.is_empty() {
                format!("None found on the card's {} connectors", r.connectors.len())
            } else {
                on.join(", ")
            }
        });
        let monitors = monitors.or_else(kernel::intel::monitors_line);
        let help = if kernel::display::second().is_some() {
            String::from("Theos shows the desktop on two of them (Screens, below)")
        } else if kernel::display::waiting_monitor().is_some() && s.screens == 2 {
            String::from("Theos leaves the second one off: Screens, below, says to use the main screen only")
        } else if kernel::display::waiting_monitor().is_some() {
            String::from("Theos couldn't light the second one (F12 shows why)")
        } else if n > 1 {
            String::from("Theos uses the first; using more is being worked on")
        } else if kernel::intel::drives_second() {
            String::from("Plug a monitor into the HDMI or VGA socket (or a docking station's): Theos lights it")
        } else if monitors.is_some() {
            String::from("Plug a second monitor into a DisplayPort and restart: Theos lights it at start")
        } else {
            String::from("A second monitor needs a driver for this graphics card")
        };
        ui.stacked("Monitors", &monitors.unwrap_or_else(|| format!("{} switched on by the PC", n)), &help);
        let row = ui.row("Monitor", "", ROW);
        let mut m = info.monitor.clone().unwrap_or_else(|| String::from("Unknown"));
        if let Some(hz) = info.refresh {
            m += &format!(", {} Hz", (hz + 50) / 100);
        }
        if let Some((w, h)) = info.native {
            if (w, h) != info.current {
                m += &format!(", best at {} x {}", w, h);
            }
        }
        ui.text(row.x + row.w - text_width(&m, Size::Small, false), row.y + 20, &m, Size::Small, false, INK);
        ui.end_card();

        ui.card("Night light");
        let sun = kernel::places::chosen(s.place).map(|pl| {
            let (y, m, d) = kernel::rtc::date();
            kernel::places::today(&pl, y, m, d)
        });
        let help = match (s.night, &sun) {
            (1, _) => String::from("Warmer from 9 pm to 7 am"),
            (2, _) => String::from("Warmer all the time"),
            (3, Some(t)) => match (t.sun.set, t.sun.rise) {
                (Some(e), Some(r)) => format!("Warmer from sunset ({}) to sunrise ({})", kernel::places::clock(s, e), kernel::places::clock(s, r)),
                _ => String::from("Warmer while the sun is down"),
            },
            (3, None) => String::from("Choose your town in Date & time; until then, 9 pm to 7 am"),
            _ => String::from("Warmer colours late in the day"),
        };
        let row = ui.row("Night light", &help, ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = [0usize, 1, 3, 2].iter().map(|&i| (if i == 3 { "At sunset" } else { NIGHT[i] }, s.night == i, true, Act::Night(i))).collect();
        ui.seg(row, &opts);
        let row = ui.row("How warm", "Like a lamp, or a candle", ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = WARMTH.iter().enumerate().map(|(i, &(l, _))| (l, s.warmth == i, s.night != 0, Act::Warmth(i))).collect();
        ui.seg(row, &opts);
        ui.end_card();

        self.screens(ui, s, &info);

        ui.card("When the computer isn't used");
        let row = ui.row("Show", "The screensaver", ROW + 8);
        ui.drop_right(row, 210, SAVERS[s.saver.min(SAVERS.len() - 1)], Act::Open(Drop::Saver));
        let row = ui.row("Start after", "", ROW);
        ui.drop_right(row, 210, SAVER_WAIT[s.saver_wait.min(SAVER_WAIT.len() - 1)].0, Act::Open(Drop::SaverWait));
        let row = ui.row("Sleep after", "A key, a click, the power button or opening the lid wakes it", ROW + 8);
        ui.drop_right(row, 210, SLEEP_WAIT[s.sleep_wait.min(SLEEP_WAIT.len() - 1)].0, Act::Open(Drop::SleepWait));
        if kernel::sleep::available() {
            // On Intel graphics deep sleep is new: chosen here first.
            let new_here = kernel::intel::can_restore() && !kernel::display::vbe_present();
            let deep = s.deep_sleep && (!new_here || s.deep_chosen);
            let help = if deep {
                "Deep: everything off but the memory; it uses almost no battery"
            } else if new_here {
                "Light. Deep sleep is new on this computer's graphics: try it (if the screen doesn't come back, Theos restarts and saves a log to the stick)"
            } else {
                "Light: screen and disks off, the computer stays on"
            };
            let row = ui.row("Sleep", help, ROW + 8);
            ui.seg(row, &[("Deep", deep, true, Act::DeepSleep(true)), ("Light", !deep, true, Act::DeepSleep(false))]);
        }
        if kernel::aml::lid_open().is_some() {
            let row = ui.row("Closing the lid", "", ROW + 8);
            ui.seg(row, &[("Sleeps", s.lid_sleep, true, Act::LidSleep(true)), ("Does nothing", !s.lid_sleep, true, Act::LidSleep(false))]);
        }
        ui.end_card();
        ui.card("Photos full screen");
        let row = ui.row("Each photo for", "In Photos' slideshow and the photo screensaver", ROW + 8);
        ui.drop_right(row, 210, SLIDE_TIME[s.slide_time.min(SLIDE_TIME.len() - 1)].0, Act::Open(Drop::SlideTime));
        let row = ui.row("Order", "", ROW);
        ui.seg(row, &[("Mixed up", s.shuffle, true, Act::Shuffle(true)), ("In order", !s.shuffle, true, Act::Shuffle(false))]);
        let row = ui.row("Time and date", "Along the bottom of the photos", ROW + 8);
        ui.seg(row, &[("Show", s.slide_clock, true, Act::SlideClock(true)), ("Hide", !s.slide_clock, true, Act::SlideClock(false))]);
        let row = ui.row("Album's name", "In the corner", ROW + 8);
        ui.seg(row, &[("Show", s.slide_album, true, Act::SlideAlbum(true)), ("Hide", !s.slide_album, true, Act::SlideAlbum(false))]);
        let row = ui.row("Each photo", "Filling the screen cuts off its edges", ROW + 8);
        ui.seg(row, &[("Whole", !s.slide_fill, true, Act::SlideFill(false)), ("Fill the screen", s.slide_fill, true, Act::SlideFill(true))]);
        let row = ui.row("Photo Frame", "The slideshow, to leave running as a picture frame", ROW + 8);
        ui.button(Rect::new(row.x + row.w - 210, row.y + (row.h - 38) / 2, 210, 38), "Open Photo Frame", false, Act::FrameApp);
        ui.end_card();
    }

    /// Two screens: a picture of how they're arranged (click one to make it the main one), how
    /// they're used, which is the main one, where the second one is, and how they line up.
    fn screens(&self, ui: &mut Ui, s: &Settings, info: &kernel::display::DisplayInfo) {
        ui.card("Screens");
        let first = info.monitor.clone().unwrap_or_else(|| String::from("Screen 1"));
        let Some((second, res2)) = kernel::display::second().or_else(kernel::display::waiting_monitor) else {
            let how = if kernel::intel::drives_second() {
                "Plug a monitor into the HDMI or VGA socket and the desktop spreads onto it"
            } else if kernel::nvidia::present() {
                "Plug a second monitor into the graphics card and the desktop spreads onto it"
            } else {
                "A second monitor needs Intel graphics (2011 on) or an NVIDIA RTX 20, GTX 16 or RTX 30 card; not this one yet"
            };
            // (The note is long for a narrow window: on as many lines as it needs.)
            let lines = kernel::docshell::wrap_lines(how, ui.w - 40, 3);
            let row = ui.row("", "", ROW + 8 + 20 * (lines.len() as i32 - 1));
            ui.text(row.x, row.y + 12, "One screen", Size::Small, true, INK);
            for (k, l) in lines.iter().enumerate() {
                ui.text(row.x, row.y + 34 + 20 * k as i32, l, Size::Small, false, DIM);
            }
            ui.end_card();
            return;
        };
        let res1 = if info.framebuffer.0 > 0 { info.framebuffer } else { info.current };
        let res2 = if res2.0 > 0 && res2.1 > 0 { res2 } else { (1920, 1080) };
        let ((cw, ch), parts) = kernel::arranged();
        let row = ui.row("", "", 244);
        let (aw, ah) = ((row.w - 40) as usize, 188usize);
        let f = (aw * 1000 / cw.max(1)).min(ah * 1000 / ch.max(1)) as i64;
        let map = |v: usize| (v as i64 * f / 1000) as i32;
        let (ox, oy) = (row.x + (row.w - map(cw)) / 2, row.y + 16 + (ah as i32 - map(ch)) / 2);
        let main = s.main_screen.min(1);
        for (k, (name, res)) in [(&first, res1), (&second, res2)].into_iter().enumerate() {
            let p = parts[k];
            let r = Rect::new(ox + map(p.0) + 3, oy + map(p.1) + 3, map(p.2) - 6, map(p.3) - 6);
            let shows = match s.screens {
                0 => 0,
                _ if k == main => 0,
                1 => 1,
                _ => 2,
            };
            ui.items.push((r, It::Monitor { name: name.clone(), res: format!("{} x {}", res.0, res.1), main: k == main, shows, act: Act::MainScreen(k) }));
        }
        // (Where the second screen is and how the two line up are set by dragging one in the
        // picture, since 28 December 2026: the window's own code follows the drag. There
        // were two rows of buttons for them here.)
        let hint = if s.screens == 0 { "Drag a screen to where it stands; press one to make it the main one" } else { "Press a screen to make it the main one" };
        ui.text(row.x, row.y + 214, hint, Size::Small, false, DIM);
        let help = match s.screens {
            0 => "One desktop across both",
            1 => "The same picture on both",
            _ => "The other screen stays dark",
        };
        let row = ui.row("Use the screens", help, ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = SCREENS.iter().enumerate().map(|(i, l)| (*l, s.screens == i, true, Act::Screens(i))).collect();
        ui.seg(row, &opts);
        let row = ui.row("Main screen", "Has the dock, the clock, messages and new windows", ROW + 8);
        ui.seg(row, &[(first.as_str(), main == 0, true, Act::MainScreen(0)), (second.as_str(), main == 1, true, Act::MainScreen(1))]);
        ui.end_card();
    }

    fn spelling(&self, ui: &mut Ui, s: &Settings) {
        ui.card("Spelling");
        let row = ui.row("Check spelling in", "Writer, Text Editor, spreadsheets, calendar...", ROW + 8);
        let opts: Vec<(&str, bool, bool, Act)> = kernel::spell::CHOICES.iter().enumerate().map(|(i, c)| (*c, s.spelling == i, true, Act::Spell(i))).collect();
        ui.seg(row, &opts);
        ui.end_card();
        ui.card("Words you added");
        let words = kernel::spell::user_words();
        if words.is_empty() {
            ui.row("None yet", "Right-click a word marked in red and choose Add to dictionary", ROW + 8);
        }
        for (i, w) in words.iter().enumerate() {
            let row = ui.row(w, "", 50);
            ui.button(Rect::new(row.x + row.w - 100, row.y + 7, 100, 36), "Remove", false, Act::Remove(i));
        }
        ui.end_card();
    }

    // ---- drop-down lists ----------------------------------------------------------------

    /// A list's choices, how many columns to show them in, and which is chosen.
    pub fn options(&self, d: Drop, s: &Settings) -> (Vec<String>, usize, Option<usize>) {
        let (_, _, _, h, mi) = self.t;
        match d {
            Drop::Hour if s.clock24 => ((0..24).map(|h| format!("{:02}", h)).collect(), 6, Some(h as usize)),
            Drop::Hour => ((0..12).map(|k| format!("{}", if k == 0 { 12 } else { k })).collect(), 4, Some(h as usize % 12)),
            Drop::Minute => ((0..60).map(|m| format!("{:02}", m)).collect(), 6, Some(mi as usize)),
            Drop::Resolution => {
                let info = kernel::display::INFO.lock().clone().unwrap_or_default();
                let modes = res_modes();
                let v = modes
                    .iter()
                    .map(|&(w, h)| {
                        let mut l = format!("{} x {}", w, h);
                        if info.native == Some((w, h)) {
                            l += " (best)";
                        }
                        if kernel::display::change_for((w, h)) == kernel::display::Change::Restart {
                            l += " (restart)";
                        }
                        l
                    })
                    .collect();
                (v, 1, modes.iter().position(|&m| m == info.current))
            }
            Drop::Saver => (SAVERS.iter().map(|x| String::from(*x)).collect(), 1, Some(s.saver)),
            Drop::SaverWait => (SAVER_WAIT.iter().map(|x| String::from(x.0)).collect(), 1, Some(s.saver_wait)),
            Drop::SleepWait => (SLEEP_WAIT.iter().map(|x| String::from(x.0)).collect(), 1, Some(s.sleep_wait)),
            Drop::Bedtime => (BEDTIMES.iter().map(|x| String::from(x.0)).collect(), 1, Some(s.bedtime)),
            Drop::SlideTime => (SLIDE_TIME.iter().map(|x| String::from(x.0)).collect(), 1, Some(s.slide_time)),
            Drop::Region => (kernel::places::regions(), 1, self.region.or_else(|| kernel::places::chosen(s.place).map(|p| p.region as usize))),
            Drop::Town => {
                let region = self.region.or_else(|| kernel::places::chosen(s.place).map(|p| p.region as usize)).unwrap_or(0);
                let towns: Vec<kernel::places::Place> = kernel::places::places().into_iter().filter(|p| p.region as usize == region).collect();
                let cols = if towns.len() > 22 { 3 } else if towns.len() > 10 { 2 } else { 1 };
                (towns.iter().map(|p| p.name.clone()).collect(), cols, towns.iter().position(|p| p.number == s.place))
            }
            Drop::Refresh => {
                let rates = kernel::display::refresh_choices();
                let mut v = vec![String::from("Automatic")];
                v.extend(rates.iter().map(|&r| kernel::edid::hz_text(r)));
                (v, 1, Some(rates.iter().position(|&r| r == s.refresh).map_or(0, |k| k + 1)))
            }
        }
    }

    /// Where the open list's choices are, below its box (above it if there's no room).
    pub fn option_rects(&self, r: Rect, s: &Settings) -> Vec<Rect> {
        let Some((d, anchor)) = self.open else { return Vec::new() };
        let (opts, mut cols, _) = self.options(d, s);
        let ch = 34;
        // A long list (resolutions) flows into more columns so it fits in the window.
        let fit = ((r.h - 40) / ch).max(4) as usize;
        let mut cw = 54;
        let down = cols == 1; // a list fills each column top to bottom
        if cols == 1 {
            cols = opts.len().div_ceil(fit).max(1);
            let widest = opts.iter().map(|o| text_width(o, Size::Small, false) + 40).max().unwrap_or(0);
            cw = if cols == 1 { anchor.w.max(widest) } else { widest };
        } else {
            // (Columns as wide as their widest words: the towns' names. Fewer of them, if
            // that many wouldn't fit in the window.)
            cw = cw.max(opts.iter().map(|o| text_width(o, Size::Small, false) + 24).max().unwrap_or(0));
            while cols > 1 && cols as i32 * cw + 12 > r.w - 16 {
                cols -= 1;
            }
        }
        let rows = opts.len().div_ceil(cols) as i32;
        let (w, h) = (cols as i32 * cw + 12, rows * ch + 12);
        let x = anchor.x.min(r.x + r.w - w - 8).max(r.x + 8);
        let y = if anchor.y + anchor.h + 4 + h <= r.y + r.h { anchor.y + anchor.h + 4 } else { (anchor.y - 4 - h).max(r.y + 8) };
        let rows = rows as usize;
        (0..opts.len())
            .map(|i| {
                let (col, row) = if down { (i / rows, i % rows) } else { (i % cols, i / cols) };
                Rect::new(x + 6 + col as i32 * cw, y + 6 + row as i32 * ch, cw, ch)
            })
            .collect()
    }

}


/// What a press came to, as the Settings window's own Rust had it until 28 December 2026
/// (the part's `pressed` took its place): what it handed the desktop, with the things it did
/// to the kernel itself on the way named too (a spelling word taken out, Bluetooth asked,
/// the clock read again, the background chooser opened, a screen taken hold of).
#[derive(Clone, PartialEq, Debug)]
pub enum Did {
    None,
    Redraw,
    Change(Settings),
    SetClock { y: u16, mo: u8, d: u8, h: u8, mi: u8 },
    Resolution((u32, u32)),
    Screensaver,
    Recorder,
    TestSound(u32),
    Brightness(u8),
    TrySpeech,
    KidsPin { then_on: bool },
    People(PersonAct),
    CheckComputer,
    OwnParts,
    RemoveWord(usize),
    BtSearch,
    BtPair([u8; 6]),
    BtForget([u8; 6]),
    ResetClock,
    Held { which: usize, at: (i32, i32), first: Rect, second: Rect },
}

impl SettingsApp {
    fn step_month(&mut self, delta: i32) {
        let (y, m) = self.month;
        let k = y as i32 * 12 + m as i32 - 1 + delta;
        self.month = ((k / 12).clamp(2000, 2099) as u16, (k % 12 + 1) as u8);
    }

    fn show(&mut self, page: Page, bg_picker: bool) {
        self.page = page;
        self.scroll = 0;
        self.open = None;
        self.bg_picker = bg_picker;
    }

    fn choose(&mut self, d: Drop, i: usize, s: &Settings) -> Did {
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
                let info = kernel::display::INFO.lock().clone().unwrap_or_default();
                if let Some(&m) = res_modes().get(i) {
                    if m != info.current {
                        return Did::Resolution(m);
                    }
                }
            }
            Drop::Saver => n.saver = i,
            Drop::SaverWait => n.saver_wait = i,
            Drop::SleepWait => n.sleep_wait = i,
            Drop::SlideTime => n.slide_time = i,
            Drop::Bedtime => n.bedtime = i,
            Drop::Refresh => n.refresh = if i == 0 { 0 } else { kernel::display::refresh_choices().get(i - 1).copied().unwrap_or(0) },
            Drop::Region => self.region = Some(i),
            Drop::Town => {
                let region = self.region.or_else(|| kernel::places::chosen(s.place).map(|p| p.region as usize)).unwrap_or(0);
                if let Some(p) = kernel::places::places().into_iter().filter(|p| p.region as usize == region).nth(i) {
                    n.place = p.number;
                }
            }
        }
        n.mouse = if n.pointer_speed <= 7 { 0 } else if n.pointer_speed <= 11 { 1 } else { 2 };
        if n != *s {
            Did::Change(n)
        } else {
            Did::Redraw
        }
    }

    pub fn on_press(&mut self, x: i32, y: i32, r: Rect, s: &Settings, screen: (usize, usize)) -> Did {
        let cr = Self::content(r);
        if self.bg_picker {
            for (k, p) in Page::ALL.iter().enumerate() {
                if Self::side_item(r, k).contains(x, y) {
                    self.show(*p, false);
                    return Did::Redraw;
                }
            }
            return self.bg_picker_press(x, y, cr, s);
        }
        if let Some((d, _)) = self.open {
            let picked = self.option_rects(cr, s).iter().position(|b| b.contains(x, y));
            self.open = None;
            return match picked {
                Some(i) => self.choose(d, i, s),
                None => Did::Redraw,
            };
        }
        let items = self.items(r, s, screen, true);
        let body = Rect::new(cr.x, cr.y + 64, cr.w, cr.h - 64);
        let hit = items.iter().rev().find(|(b, it)| b.contains(x, y) && it.act() != Act::None && (matches!(it, It::Side { .. }) || body.contains(x, y)));
        let Some((b, it)) = hit else { return Did::None };
        let (b, act) = (*b, it.act());
        if let (It::Monitor { .. }, Act::MainScreen(which), 0) = (it, act, s.screens) {
            let place = |k: usize| items.iter().find(|(_, i)| matches!(i, It::Monitor { .. }) && i.act() == Act::MainScreen(k)).map(|(r, _)| *r);
            if let (Some(first), Some(second), true) = (place(0), place(1), which < 2) {
                return Did::Held { which, at: (x, y), first, second };
            }
        }
        let (yy, mo, d, h, mi) = self.t;
        let mut n = *s;
        match act {
            Act::None => return Did::None,
            Act::Page(p) => {
                if p != self.page {
                    self.show(p, false);
                }
                return Did::Redraw;
            }
            Act::BgPicker => {
                self.bg_picker = true;
                return Did::Redraw;
            }
            Act::Size(i) => n.size = i,
            Act::Clock24(v) => n.clock24 = v,
            Act::ShowDate => n.show_date = !n.show_date,
            Act::Dst => {
                n.dst_auto = !n.dst_auto;
                n.dst_on = None;
            }
            Act::Month(k) => {
                self.step_month(k);
                return Did::Redraw;
            }
            Act::Day(day) => {
                self.t = (self.month.0, self.month.1, day, h, mi);
                self.edited = true;
                return Did::Redraw;
            }
            Act::Open(dr) => {
                self.open = Some((dr, b));
                return Did::Redraw;
            }
            Act::Pm(pm) => {
                let h = h % 12 + if pm { 12 } else { 0 };
                self.t = (yy, mo, d, h, mi);
                self.edited = true;
                return Did::Redraw;
            }
            Act::SetClock => {
                self.edited = false;
                return Did::SetClock { y: yy, mo, d, h, mi };
            }
            Act::ResetClock => return Did::ResetClock,
            Act::FrameApp => return Did::Screensaver,
            Act::RecorderApp => return Did::Recorder,
            Act::PointerSpeed(v) => n.pointer_speed = v.clamp(1, 20),
            Act::PadSpeed(v) => n.pad_speed = v.clamp(1, 20),
            Act::Slide(pad) => {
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
                return Did::Redraw;
            }
            Act::LayoutPick(i) => match self.pick_layout.take() {
                Some(true) => n.keyboard2 = i,
                _ => n.keyboard = i,
            },
            Act::Scroll(i) => n.scroll = i,
            Act::PointerSize(i) => n.pointer = i,
            Act::PointerDark(v) => n.pointer_dark = v,
            Act::ShakeFind => n.shake_find = !n.shake_find,
            Act::DblSpeed(i) => n.dbl_speed = i,
            Act::Kids if !n.kids && n.kids_pin == NO_PIN => return Did::KidsPin { then_on: true },
            Act::Kids => n.kids = !n.kids,
            Act::KidsApp(i) => n.kids_apps ^= 1 << i,
            Act::KidsBreak(i) => n.kids_break = i,
            Act::KidsPin => return Did::KidsPin { then_on: false },
            Act::Person(a) => {
                self.remove_ask = None;
                return Did::People(a);
            }
            Act::AskRemove(id) => {
                self.remove_ask = Some(id);
                return Did::Redraw;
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
            Act::TrySpeech => return Did::TrySpeech,
            Act::CheckComputer => return Did::CheckComputer,
            Act::OwnParts => return Did::OwnParts,
            Act::OneClick => n.one_click = !n.one_click,
            Act::Steady => n.steady = !n.steady,
            Act::Spell(i) => n.spelling = i,
            Act::Remove(i) => return Did::RemoveWord(i),
            Act::SoundOut(k) => n.sound_out = k,
            Act::AllOutputs => {
                self.all_outputs = !self.all_outputs;
                return Did::Redraw;
            }
            Act::TestSound(k) => return Did::TestSound(k),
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
            Act::BtSearch => return Did::BtSearch,
            Act::BtPair(a) => return Did::BtPair(a),
            Act::BtForget(a) => return Did::BtForget(a),
            Act::Brightness(p) => return Did::Brightness(p),
            Act::Screens(i) => n.screens = i,
            Act::MainScreen(i) => n.main_screen = i,
            Act::Where(i) => n.side = i,
            Act::Align(i) => n.align = i,
        }
        n.mouse = if n.pointer_speed <= 7 { 0 } else if n.pointer_speed <= 11 { 1 } else { 2 };
        if n != *s {
            Did::Change(n)
        } else {
            Did::Redraw
        }
    }

    /// How far the page can scroll (0 when it fits).
    pub fn max_scroll(&self, r: Rect, s: &Settings, screen: (usize, usize)) -> i32 {
        let unscrolled = SettingsApp { scroll: 0, ..*self };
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
}

/// A canvas that only notes what's drawn on it, as the part's strokes (`settingsfacts::Stroke`):
/// what the window's own Rust drew until 29 December 2026, to hold the part's `drawn` to.
#[derive(Default)]
pub struct Rec {
    pub strokes: Vec<crate::settingsfacts::Stroke>,
}

impl Rec {
    #[allow(clippy::too_many_arguments)]
    fn note(&mut self, kind: i64, n: [i32; 6], shade: u32, words: &str, big: bool, strong: bool) {
        self.strokes.push(crate::settingsfacts::Stroke { kind, a: n[0] as i64, b: n[1] as i64, c: n[2] as i64, d: n[3] as i64, e: n[4] as i64, f: n[5] as i64, shade: shade as i64, words: String::from(words), big, strong });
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
    pub fn triangle(&mut self, p: [(i32, i32); 3], col: u32) {
        self.note(6, [p[0].0, p[0].1, p[1].0, p[1].1, p[2].0, p[2].1], col, "", false, false);
    }
    pub fn text(&mut self, x: i32, y: i32, s: &str, size: Size, bold: bool, col: u32) {
        self.note(7, [x, y, 0, 0, 0, 0], col, s, size == Size::Medium, bold);
    }
    pub fn text_centered(&mut self, x: i32, y: i32, s: &str, size: Size, bold: bool, col: u32) {
        self.note(8, [x, y, 0, 0, 0, 0], col, s, size == Size::Medium, bold);
    }
    pub fn set_clip(&mut self, r: Rect) {
        self.note(9, [r.x, r.y, r.w, r.h, 0, 0], 0, "", false, false);
    }
    pub fn outline_rect(&mut self, x: i32, y: i32, w: i32, h: i32, col: u32) {
        self.note(12, [x, y, w, h, 0, 0], col, "", false, false);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn shadow(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, blur: i32, alpha: u32) {
        self.note(13, [x, y, w, h, r, blur], alpha, "", false, false);
    }
    pub fn reset_clip(&mut self) {
        self.note(14, [0; 6], 0, "", false, false);
    }
    /// A small picture of a background, and a person's face: the kernel's own to draw.
    pub fn background(&mut self, b: Rect, bg: usize, selected: bool) {
        self.note(20, [b.x, b.y, b.w, b.h, bg as i32, selected as i32], 0, "", false, false);
    }
    pub fn face(&mut self, x: i32, y: i32, r: i32, id: u32) {
        self.note(21, [x, y, r, 0, id as i32, 0], 0, "", false, false);
    }
}

impl SettingsApp {
    /// The window drawn, as the Settings window's own Rust drew it until 29 December 2026 (the
    /// part's `drawn` took its place), onto a canvas that only notes what's drawn.
    pub fn draw(&self, c: &mut Rec, r: Rect, s: &Settings, screen: (usize, usize), saved: bool, held: Option<&held::ScreenDrag>) {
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
        let held = held.filter(|d| d.moved);
        let is_held = |it: &It| held.is_some_and(|d| matches!(it, It::Monitor { .. }) && it.act() == Act::MainScreen(d.which));
        for (b, it) in items.iter().filter(|(_, it)| !matches!(it, It::Side { .. }) && !is_held(it)) {
            Self::draw_item(self, c, *b, it, s);
        }
        if let (Some(d), Some((_, it))) = (held, items.iter().find(|(_, it)| is_held(it))) {
            let rest = d.rest(s.align);
            c.round_rect_alpha(rest.x, rest.y, rest.w, rest.h, 8, kernel::gfx::accent(), 70);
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
                    c.round_rect(b.x + 2, b.y + 2, b.w - 4, b.h - 4, 6, kernel::gfx::accent());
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

    fn draw_sidebar_only(&self, c: &mut Rec, r: Rect, s: &Settings) {
        for (k, p) in Page::ALL.iter().enumerate() {
            let b = Self::side_item(r, k);
            self.draw_item(c, b, &It::Side { page: *p, on: *p == self.page }, s);
        }
    }

    fn draw_item(&self, c: &mut Rec, b: Rect, it: &It, s: &Settings) {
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
                    (true, true) => (kernel::gfx::accent(), rgb(255, 255, 255)),
                    (_, false) => (rgb(240, 242, 245), rgb(176, 182, 190)),
                    _ => (OFF, INK),
                };
                c.round_rect(b.x, b.y, b.w, b.h, 8, bg);
                c.text_centered(b.x + b.w / 2, b.y + b.h / 2 - 9, label, Size::Small, true, fg);
            }
            It::Seg { label, on, ok, ends, .. } => {
                let bg = if *on { kernel::gfx::accent() } else { OFF };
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
            It::Face { person } => c.face(b.x + b.w / 2, b.y + b.h / 2, b.w / 2, person.id),
            It::Slider { value, max, .. } => {
                // The track with a mark at each step (a bigger one at normal), filled up to
                // the knob.
                let (max, v) = (*max as i32, *value as i32);
                let cy = b.y + b.h / 2;
                let x_of = |k: i32| b.x + 8 + (b.w - 16) * (k - 1) / (max - 1).max(1);
                c.round_rect(b.x, cy - 3, b.w, 6, 3, rgb(214, 218, 224));
                c.round_rect(b.x, cy - 3, x_of(v) - b.x, 6, 3, kernel::gfx::accent());
                for k in 1..=max {
                    let h = if k == 10 { 7 } else { 3 };
                    c.fill_rect(x_of(k), cy + 6, 1, h, if k == 10 { INK } else { DIM });
                }
                c.circle(x_of(v), cy, 10, kernel::gfx::accent());
                c.circle(x_of(v), cy, 7, rgb(255, 255, 255));
            }
            It::Toggle { on, .. } => {
                c.round_rect(b.x, b.y, b.w, b.h, b.h / 2, if *on { kernel::gfx::accent() } else { rgb(204, 208, 214) });
                let k = b.h - 6;
                let kx = if *on { b.x + b.w - 3 - k } else { b.x + 3 };
                c.circle(kx + k / 2, b.y + b.h / 2, k / 2, rgb(255, 255, 255));
            }
            It::Drop { label, act } => {
                let enabled = *act != Act::None;
                let open = matches!((self.open, act), (Some((d, _)), Act::Open(e)) if d == *e);
                c.round_rect(b.x, b.y, b.w, b.h, 8, if open { kernel::gfx::accent() } else { rgb(214, 218, 224) });
                c.round_rect(b.x + 1, b.y + 1, b.w - 2, b.h - 2, 7, rgb(255, 255, 255));
                c.text(b.x + 14, b.y + b.h / 2 - 9, label, Size::Small, false, if enabled { INK } else { DIM });
                if enabled {
                    let (ax, ay) = (b.x + b.w - 22, b.y + b.h / 2 - 2);
                    c.triangle([(ax - 5, ay - 2), (ax + 5, ay - 2), (ax, ay + 4)], DIM);
                }
            }
            It::Day { label, sel, today, .. } => {
                if *sel {
                    c.round_rect(b.x, b.y, b.w, b.h, 8, kernel::gfx::accent());
                } else if *today {
                    c.round_rect(b.x, b.y, b.w, b.h, 8, rgb(222, 234, 252));
                }
                c.text_centered(b.x + b.w / 2, b.y + b.h / 2 - 9, label, Size::Small, *sel || *today, if *sel { rgb(255, 255, 255) } else { INK });
            }
            It::BgPreview => self.draw_bg_tile(c, b, s.background, false),
            It::Radio { on, .. } => {
                let (cx, cy, r) = (b.x + b.w / 2, b.y + b.h / 2, b.w / 2);
                c.circle(cx, cy, r, if *on { kernel::gfx::accent() } else { rgb(190, 196, 204) });
                c.circle(cx, cy, r - 2, rgb(255, 255, 255));
                if *on {
                    c.circle(cx, cy, r - 6, kernel::gfx::accent());
                }
            }
            It::Hit { .. } => {}
            It::Monitor { name, res, main, shows, .. } => {
                c.round_rect(b.x, b.y, b.w, b.h, 8, if *main { kernel::gfx::accent() } else { rgb(70, 76, 88) });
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
                let n = kernel::photos::ellipsize(name, inner.w - 8, Size::Small, true);
                let l2 = kernel::photos::ellipsize(&line2, inner.w - 8, Size::Small, false);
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
                    c.round_rect(b.x + 4, b.y + b.h / 4, 4, b.h / 2, 2, kernel::gfx::accent());
                }
                if b.h >= 46 {
                    c.text(b.x + 18, b.y + 6, page.name(), Size::Small, true, if *on { kernel::gfx::accent() } else { INK });
                    c.text(b.x + 18, b.y + 27, page.blurb(), Size::Small, false, DIM);
                } else {
                    // A short window: the names only.
                    c.text(b.x + 18, b.y + (b.h - 18) / 2, page.name(), Size::Small, true, if *on { kernel::gfx::accent() } else { INK });
                }
            }
        }
    }

    pub fn tile_w(r: Rect) -> i32 {
        ((r.w - 64 - 4 * 16) / 5).min(170)
    }
    pub fn photo_tile(r: Rect, i: usize) -> Rect {
        let tw = Self::tile_w(r);
        Rect::new(r.x + 32 + i as i32 * (tw + 16), r.y + 112, tw, tw * 5 / 8)
    }
    pub fn colour_tile(r: Rect, i: usize) -> Rect {
        let tw = Self::tile_w(r);
        Rect::new(r.x + 32 + i as i32 * (tw + 16), Self::photo_tile(r, 0).y + tw * 5 / 8 + 72, tw, 56)
    }
    pub fn custom_tile(r: Rect) -> Rect {
        let tw = Self::tile_w(r);
        Rect::new(r.x + 32, Self::colour_tile(r, 0).y + 56 + 50, tw, tw * 5 / 8)
    }
    pub fn bg_done(r: Rect) -> Rect {
        Rect::new(r.x + r.w - 148, r.y + 16, 116, 38)
    }

    /// A small picture of background `bg` in `b`: the kernel's own to draw (noted).
    fn draw_bg_tile(&self, c: &mut Rec, b: Rect, bg: usize, selected: bool) {
        c.background(b, bg, selected);
    }

    fn draw_bg_picker(&self, c: &mut Rec, r: Rect, s: &Settings) {
        c.text(r.x + 32, r.y + 22, "Choose a background", Size::Medium, true, INK);
        let b = Self::bg_done(r);
        c.round_rect(b.x, b.y, b.w, b.h, 8, kernel::gfx::accent());
        c.text_centered(b.x + b.w / 2, b.y + b.h / 2 - 9, "Done", Size::Small, true, rgb(255, 255, 255));
        c.text(r.x + 32, Self::photo_tile(r, 0).y - 32, "Nature photos", Size::Small, true, DIM);
        let (photos, colours, first_photo, own_picture) = fact(|f| (f.photos.clone(), f.colours.clone(), f.first_photo as usize, f.own_picture));
        let custom = first_photo + photos.len();
        for (i, p) in photos.iter().enumerate() {
            let b = Self::photo_tile(r, i);
            self.draw_bg_tile(c, b, first_photo + i, s.background == first_photo + i);
            c.text_centered(b.x + b.w / 2, b.y + b.h + 8, p, Size::Small, false, INK);
        }
        c.text(r.x + 32, Self::colour_tile(r, 0).y - 32, "Colours", Size::Small, true, DIM);
        for (i, name) in colours.iter().enumerate() {
            let b = Self::colour_tile(r, i);
            self.draw_bg_tile(c, b, i, s.background == i);
            c.text_centered(b.x + b.w / 2, b.y + 17, name, Size::Small, true, fact(|f| f.inks.get(i).copied().unwrap_or(0) as u32));
        }
        let b = Self::custom_tile(r);
        c.text(r.x + 32, b.y - 32, "Your photo", Size::Small, true, DIM);
        self.draw_bg_tile(c, b, custom, s.background == custom && own_picture);
        let x = b.x + b.w + 24;
        c.text(x, b.y + 10, "To use one of your own photos, open it in Photos", Size::Small, false, INK);
        c.text(x, b.y + 34, "and press \"Desktop picture\" at the top.", Size::Small, false, INK);
        if own_picture && s.background != custom {
            c.text(x, b.y + 66, "Or click the picture on the left to use it again.", Size::Small, false, DIM);
        }
    }


    fn bg_picker_press(&mut self, x: i32, y: i32, r: Rect, s: &Settings) -> Did {
        if Self::bg_done(r).contains(x, y) {
            self.bg_picker = false;
            return Did::Redraw;
        }
        let (photos, colours, first_photo, own_picture) = fact(|f| (f.photos.len(), f.colours.len(), f.first_photo as usize, f.own_picture));
        let mut n = *s;
        for i in 0..photos {
            if Self::photo_tile(r, i).contains(x, y) {
                n.background = first_photo + i;
            }
        }
        for i in 0..colours {
            if Self::colour_tile(r, i).contains(x, y) {
                n.background = i;
            }
        }
        if own_picture && Self::custom_tile(r).contains(x, y) {
            n.background = first_photo + photos;
        }
        if n != *s {
            Did::Change(n)
        } else {
            Did::None
        }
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

/// A screen of the Display page's picture held by the pointer, as the Settings window's own
/// Rust had it until 28 December 2026, when the part's `held_moved`, `held_now`,
/// `held_stands` and `held_rest` took its place; with `Settings::arrange` as it's needed
/// here (the kernel's own still arranges the desktop).
pub mod held {
    use super::kernel::gfx::Rect;

    /// Which screen (0: the one the PC started on), where it was pressed and where the
    /// pointer is now, whether it has moved further than a click's wobble, and where the
    /// two screens were in the picture.
    #[derive(Clone, Copy)]
    pub struct ScreenDrag {
        pub which: usize,
        pub from: (i32, i32),
        pub to: (i32, i32),
        pub moved: bool,
        pub at: [Rect; 2],
    }

    pub fn arrange(side: usize, align: usize, one: (usize, usize), two: (usize, usize)) -> ((usize, usize), [(usize, usize, usize, usize); 2]) {
        let (w1, h1, w2, h2) = (one.0 as i64, one.1 as i64, two.0 as i64, two.1 as i64);
        let line = |len1: i64, len2: i64| match align {
            0 => 0,
            2 => len1 - len2,
            _ => (len1 - len2) / 2,
        };
        let (x2, y2) = match side {
            0 => (-w2, line(h1, h2)),
            2 => (line(w1, w2), -h2),
            3 => (line(w1, w2), h1),
            _ => (w1, line(h1, h2)),
        };
        let (x0, y0) = (x2.min(0), y2.min(0));
        let size = ((w1.max(x2 + w2) - x0) as usize, (h1.max(y2 + h2) - y0) as usize);
        (size, [((-x0) as usize, (-y0) as usize, one.0, one.1), ((x2 - x0) as usize, (y2 - y0) as usize, two.0, two.1)])
    }

    impl ScreenDrag {
        /// The pointer moved with a screen held: it follows. True if the picture changed.
        pub fn drag(&mut self, x: i32, y: i32) -> bool {
            if (x, y) == self.to {
                return false;
            }
            self.to = (x, y);
            self.moved |= (x - self.from.0).abs() > 5 || (y - self.from.1).abs() > 5;
            true
        }

        /// The two screens' places in the picture with the held one where the pointer has it.
        pub fn now(&self) -> [Rect; 2] {
            let mut at = self.at;
            let r = &mut at[self.which];
            *r = Rect::new(r.x + self.to.0 - self.from.0, r.y + self.to.1 - self.from.1, r.w, r.h);
            at
        }

        /// Where the second screen is next to the first, and how the two line up, as the
        /// picture has them now: the side it's furthest out on (for its size), and of the
        /// three ways of lining up the nearest (the one in use, `align`, where it makes no
        /// difference).
        pub fn placed(&self, align: usize) -> (usize, usize) {
            let [a, b] = self.now();
            let (dx, dy) = ((b.x * 2 + b.w) - (a.x * 2 + a.w), (b.y * 2 + b.h) - (a.y * 2 + a.h));
            let beside = (dx.abs() as i64) * (a.h + b.h).max(1) as i64 >= (dy.abs() as i64) * (a.w + b.w).max(1) as i64;
            let nearest = |off: i32, len_a: i32, len_b: i32| {
                let ways = [0, (len_a - len_b) / 2, len_a - len_b];
                let far = |k: usize| (off - ways[k]).abs();
                let best = (0..3).map(far).min().unwrap_or(0);
                if far(align.min(2)) == best { align.min(2) } else { (0..3).find(|&k| far(k) == best).unwrap_or(1) }
            };
            if beside {
                (if dx < 0 { 0 } else { 1 }, nearest(b.y - a.y, a.h, b.h))
            } else {
                (if dy < 0 { 2 } else { 3 }, nearest(b.x - a.x, a.w, b.w))
            }
        }

        /// Where the held screen would come to rest if let go now, next to the other one as
        /// the picture has that one.
        pub fn rest(&self, align: usize) -> Rect {
            let (side, align) = self.placed(align);
            let [a, b] = self.at;
            let (_, parts) = arrange(side, align, (a.w.max(1) as usize, a.h.max(1) as usize), (b.w.max(1) as usize, b.h.max(1) as usize));
            let (other, there) = (self.at[1 - self.which], parts[1 - self.which]);
            let p = parts[self.which];
            Rect::new(other.x + p.0 as i32 - there.0 as i32, other.y + p.1 as i32 - there.1 as i32, p.2 as i32, p.3 as i32)
        }
    }
}
