//! The Settings window's pages (25 December 2026): laid out by the kernel's part
//! `settingsui.bravo` and by the Rust that laid them out before (`reference/settingsui.rs`),
//! from the same made-up facts, settings and window, and compared thing for thing: where each
//! is, what kind, its words, and what a press on it asks for; then every list that drops down
//! and where its choices are. The words' widths are made up, the same for both.

use crate::host_parts::{Val, Value};
use crate::reference::settings as rs;
use crate::reference::settingsui::{self as old, kernel};
use crate::settingsfacts as sf;
use crate::six::Dice;
use crate::Score;

thread_local! {
    /// How many times as wide the made-up letters are, for the window being made.
    static WIDER: std::cell::Cell<i32> = const { std::cell::Cell::new(1) };
}

/// How wide words are (made up: each letter by what it is, thick letters a little wider). In
/// some windows the letters are narrow, so that three dots and a letter or two fit where
/// words are squeezed most; in others two or three times as wide, so that long words run
/// onto a second line and a third.
pub fn wide(s: &str, bold: bool) -> i32 {
    WIDER.with(|w| w.get()) * s.chars().map(|c| 3 + (c as u32 % 4) as i32 + bold as i32).sum::<i32>()
}

/// Whoever answers the part's drawing words: only how wide words are.
struct Measures {
    bold: bool,
}

impl bravotest::bravo::run::Host for Measures {
    fn show(&mut self, _line: &str) {}

    fn kit(&mut self, _kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        match function {
            "bold" => {
                self.bold = args.first().is_some_and(Value::truth);
                Ok(Value::Nothing)
            }
            "written_wide" => Ok(Value::Number(wide(args.first().map_or("", Value::text), self.bold) as f64)),
            _ => Err(format!("the Settings window's part asked for `{}`", function)),
        }
    }
}

/// The settings as the part takes them: the kernel's own `Settings::to_val`, word for word.
fn settings_val(s: &rs::Settings) -> Val {
        let w = |n: u64| Val::Whole(n as i64);
        let b = Val::Truth;
        
        Val::Record(
            String::from("Settings"),
            vec![
                w(s.background as u64), w(s.size as u64), b(s.clock24), b(s.show_date), w(s.mouse as u64), b(s.install_notice), w(s.saver as u64), w(s.saver_wait as u64), w(s.slide_time as u64), b(s.shuffle), b(s.slide_clock), b(s.slide_album),
                b(s.slide_fill), w(s.spelling as u64), w(s.resolution.0 as u64), w(s.resolution.1 as u64), w(s.screens as u64), w(s.main_screen as u64), w(s.side as u64), w(s.align as u64), b(s.dock_all), w(s.sound_out as u64),
                w(s.volume as u64), w(s.bass as u64), w(s.treble as u64), b(s.voices), b(s.even), w(s.night as u64), w(s.warmth as u64), w(s.accent as u64), b(s.dst_auto),
                w(match s.dst_on {
                    Some(true) => 1,
                    Some(false) => 0,
                    None => 2,
                }),
                w(s.sleep_wait as u64), b(s.lid_sleep), b(s.deep_sleep), b(s.deep_chosen), b(s.deep_pending), w(s.pointer as u64), b(s.pointer_dark), b(s.shake_find), w(s.dbl_speed as u64), b(s.one_click), b(s.steady),
                w(s.pointer_speed as u64), w(s.pad_speed as u64), b(s.pointer_accel), w(s.keyboard as u64), w(s.keyboard2 as u64), w(s.scroll as u64), w(s.refresh as u64), w(s.place as u64), w(s.voice as u64), w(s.speech_speed as u64),
                b(s.read_notices), b(s.natural_voice), w(s.colours as u64), b(s.bold_text), w(s.magnifier as u64), b(s.kids), w(s.kids_pin as u64), w(s.kids_apps as u64), w(s.kids_break as u64), w(s.bedtime as u64), w(s.deep_idle as u64),
                w(s.deeper_idle as u64), w(s.numbers as u64), w(s.engines as u64), b(s.local_network), b(s.own_cookbooks),
            ],
        )
}

fn words(d: &mut Dice) -> String {
    let all = ["", "Ann", "A", "Speakers", "Realtek ALC892", "HDMI 1", "Dell U2412M", "Caf\u{e9} \u{263a}", "A name that goes on for rather a long time to see where it's cut short", "two  spaces", "ends with a space ", "a long line of words that is broken between two of them and ends with a space ", "x y z w v u t s r q p o n m l k j i h g f e d c b a", "NoSpacesAtAllInThisOneWhichIsLongEnoughToRunPastTheEdgeOfAnyRowThereIsInTheWindowAtAll"];
    String::from(*d.pick(&all))
}

fn name(d: &mut Dice) -> String {
    let w = words(d);
    if w.is_empty() {
        String::from("Thing")
    } else {
        w
    }
}

fn maybe(d: &mut Dice) -> Option<String> {
    (d.below(2) == 0).then(|| words(d))
}

fn or_none(d: &mut Dice, most: u64) -> i64 {
    match d.below(8) {
        0 | 1 => -1,
        2 => 0,
        _ => d.below(most) as i64,
    }
}

fn texts(of: &[&str]) -> Vec<String> {
    of.iter().map(|t| String::from(*t)).collect()
}

fn firsts<T>(of: &[(&str, T)]) -> Vec<String> {
    of.iter().map(|t| String::from(t.0)).collect()
}

/// Settings of every kind the pages show.
fn settings(d: &mut Dice, towns: usize, layouts: usize) -> rs::Settings {
    let l = rs::Lists { backgrounds: 10, default_background: 4, scales: vec![2, 3, 4], min_w: 1000, min_h: 620, mice: 3, savers: 7, saver_waits: 6, slide_times: 5, spellings: 3, screens: 3, sides: 4, aligns: 3, tones: 4, nights: 4, warmths: 3, sleep_waits: 6, pointers: 3, double_clicks: 3, scrolls: 4, places: 122, voices: 2, speech_speeds: 3, colours: 3, magnifiers: 4, kids_choices: 16, breaks: 6, bedtimes: 8, sound_auto: 0, no_pin: 10_000, kids_default: 0b1001_0001_1111_1101 };
    let mut s = rs::Settings::defaults(&l, 1920, 1080);
    let b = |d: &mut Dice| d.below(2) == 0;
    s.size = d.below(3) as usize;
    s.clock24 = b(d);
    s.show_date = b(d);
    s.saver = d.below(9) as usize;
    s.saver_wait = d.below(8) as usize;
    s.slide_time = d.below(7) as usize;
    s.shuffle = b(d);
    s.slide_clock = b(d);
    s.slide_album = b(d);
    s.slide_fill = b(d);
    s.spelling = d.below(3) as usize;
    s.screens = d.below(3) as usize;
    s.main_screen = d.below(3) as usize;
    s.side = d.below(4) as usize;
    s.align = d.below(3) as usize;
    s.sound_out = d.below(8) as u32;
    s.volume = *d.pick(&[25u8, 50, 75, 100, 60]);
    s.bass = d.below(4) as usize;
    s.treble = d.below(4) as usize;
    s.voices = b(d);
    s.even = b(d);
    s.night = d.below(4) as usize;
    s.warmth = d.below(3) as usize;
    s.accent = d.below(2) as usize;
    s.dst_auto = b(d);
    s.sleep_wait = d.below(8) as usize;
    s.lid_sleep = b(d);
    s.deep_sleep = b(d);
    s.deep_chosen = b(d);
    s.pointer = d.below(3) as usize;
    s.pointer_dark = b(d);
    s.shake_find = b(d);
    s.dbl_speed = d.below(3) as usize;
    s.one_click = b(d);
    s.steady = b(d);
    s.pointer_speed = 1 + d.below(20) as u8;
    s.pad_speed = 1 + d.below(20) as u8;
    s.pointer_accel = b(d);
    s.keyboard = d.below(layouts as u64 + 2) as u8;
    s.keyboard2 = d.below(layouts as u64 + 3) as u8;
    s.scroll = d.below(4) as usize;
    s.refresh = *d.pick(&[0u32, 6000, 5994, 14400, 7500]);
    s.place = d.below(towns as u64 + 3) as u16;
    s.voice = d.below(2) as usize;
    s.speech_speed = d.below(3) as usize;
    s.read_notices = b(d);
    s.natural_voice = b(d);
    s.own_cookbooks = b(d);
    s.colours = d.below(3) as usize;
    s.bold_text = b(d);
    s.magnifier = d.below(4) as usize;
    s.kids = b(d);
    s.kids_pin = *d.pick(&[10_000u32, 1234, 0]);
    s.kids_apps = d.next() as u32 & 0xFFFF;
    s.kids_break = d.below(6) as usize;
    s.bedtime = d.below(8) as usize;
    s.numbers = d.below(3) as u8;
    s
}

fn address(d: &mut Dice) -> Vec<u8> {
    (0..6).map(|_| d.below(3) as u8).collect()
}

/// What a kernel might know, of every kind: nothing there, a little, a great deal.
fn facts(d: &mut Dice, s: &rs::Settings, towns: Vec<sf::Town>, layouts: Vec<String>) -> sf::Facts {
    use kernel::settings as k;
    let b = |d: &mut Dice| d.below(2) == 0;
    let labels = sf::Labels {
        sizes: firsts(&k::SIZES),
        colours: texts(&k::COLOURS),
        magnifiers: firsts(&k::MAGNIFIER),
        pointer_sizes: firsts(&k::POINTER_SIZES),
        double_clicks: firsts(&k::DOUBLE_CLICK),
        scrolls: firsts(&k::SCROLL_SPEEDS),
        kids_choices: firsts(&k::KIDS_CHOICES),
        breaks: firsts(&k::BREAKS),
        bedtimes: firsts(&k::BEDTIMES),
        volumes: firsts(&k::VOLUMES),
        volume_values: k::VOLUMES.iter().map(|v| v.1 as i64).collect(),
        tones: firsts(&k::TONE_STEPS),
        voices: texts(&k::VOICES),
        speech_speeds: firsts(&k::SPEECH_SPEEDS),
        nights: texts(&k::NIGHT),
        warmths: firsts(&k::WARMTH),
        savers: texts(&k::SAVERS),
        saver_waits: firsts(&k::SAVER_WAIT),
        sleep_waits: firsts(&k::SLEEP_WAIT),
        slide_times: firsts(&k::SLIDE_TIME),
        screens: texts(&k::SCREENS),
        sides: texts(&k::SIDES),
        aligns_side: texts(&k::ALIGNS_SIDE),
        aligns_stacked: texts(&k::ALIGNS_STACKED),
        brightness: firsts(&k::BRIGHTNESS),
        brightness_values: k::BRIGHTNESS.iter().map(|v| v.1 as i64).collect(),
        spellings: texts(&kernel::spell::CHOICES),
    };
    let threads = 1 + d.below(16) as i64;
    let threads_used = *d.pick(&[1, 2, threads, threads + 1]);
    let sound = sf::Sound {
        outputs: (0..d.below(7)).map(|k| sf::Output { name: name(d), place: words(d), number: if d.below(5) == 0 { s.sound_out as i64 } else { 2 + k as i64 }, monitor: d.below(4) == 0, usb: d.below(4) == 0, plugged: d.below(3) as i64 }).collect(),
        automatic: kernel::hda::AUTO as i64,
        every_jack: kernel::hda::ALL_JACKS as i64,
        now: maybe(d),
        microphones: (0..d.below(4)).map(|_| sf::Microphone { name: name(d), place: words(d), plugged: d.below(3) as i64 }).collect(),
        natural: d.below(6) as i64,
        natural_name: name(d),
        natural_more: words(d),
        cores_used: threads_used,
    };
    let known: Vec<sf::Known> = (0..d.below(4)).map(|_| sf::Known { address: address(d), name: name(d), connected: b(d), sound: d.below(3) == 0 }).collect();
    // (Two devices of one address, as a made-up list may have: sound plays through both or neither.)
    let mut known = known;
    let loud: Vec<Vec<u8>> = known.iter().filter(|k| k.sound).map(|k| k.address.clone()).collect();
    for k in known.iter_mut() {
        k.sound = loud.contains(&k.address);
    }
    let mut found: Vec<sf::Found> = (0..d.below(5)).map(|_| sf::Found { address: address(d), name: name(d), kind: words(d), pairing: false }).collect();
    // (Now and then one that's found is known already: it isn't offered again.)
    if !found.is_empty() && !known.is_empty() && d.below(2) == 0 {
        let (a, b) = (d.below(found.len() as u64) as usize, d.below(known.len() as u64) as usize);
        found[a].address = known[b].address.clone();
    }
    if !found.is_empty() && b(d) {
        // (One at the most is being paired with; the others with its address are too.)
        let which = found[d.below(found.len() as u64) as usize].address.clone();
        for f in found.iter_mut().filter(|f| f.address == which) {
            f.pairing = true;
        }
    }
    let bluetooth = sf::Bluetooth { there: d.below(5) != 0, adapter: words(d), problem: (d.below(4) == 0).then(|| words(d)), ready: b(d), message: maybe(d), searching: b(d), known, found };
    let pairs = |d: &mut Dice, most: u64| -> Vec<sf::Pair> { (0..d.below(most)).map(|_| sf::Pair { name: name(d), said: words(d) }).collect() };
    let counted = |d: &mut Dice, most: u64, top: u64| -> Vec<sf::Counted> { (0..d.below(most)).map(|_| sf::Counted { name: name(d), number: if d.below(4) == 0 { 0 } else { d.below(top) as i64 } }).collect() };
    let base = 800 + d.below(4000) as i64;
    let guards: Vec<String> = ["no-execute", "SMEP", "UMIP"].iter().filter(|_| d.below(2) == 0).map(|g| String::from(*g)).collect();
    let computer = sf::Computer {
        has_battery: b(d),
        charge: words(d),
        batteries: (0..d.below(4))
            .map(|_| sf::Battery { described: d.below(5) != 0, percent: or_none(d, 101), full: or_none(d, 99_999), health: or_none(d, 120), design: or_none(d, 99_999), watt_hours: b(d), cycles: or_none(d, 3000), maker: words(d), model: words(d), chemistry: words(d) })
            .collect(),
        brand: words(d),
        cores: 1 + d.below(16) as i64,
        threads,
        threads_used,
        fast_cores: or_none(d, 9),
        small_cores: d.below(17) as i64,
        base,
        boost: *d.pick(&[-1, base, base - 100, base + 900, 5995, 4996]),
        now: or_none(d, 6000),
        speed_control: maybe(d),
        heat: maybe(d),
        chiplets: (0..d.below(4)).map(|k| sf::Pair { name: format!("{}", k + 1), said: words(d) }).collect(),
        intel: b(d),
        milliwatts: or_none(d, 250_000),
        vector_unit: words(d),
        small_numbers: b(d),
        voice_numbers: if b(d) { Vec::new() } else { vec![d.below(2) as i64, *d.pick(&[0i64, 1, 100, 1000, 37, 999]), *d.pick(&[0i64, 1, 100, 1300, 36, 1001, 400])] },
        firmware_speeds: if b(d) { Vec::new() } else { vec![800 + d.below(400) as i64, 2000 + d.below(2000) as i64, d.below(17) as i64, 1500 + d.below(3000) as i64] },
        firmware_idle: words(d),
        zones: (0..d.below(4)).map(|_| sf::Zone { name: name(d), now: maybe(d), critical: maybe(d) }).collect(),
        fans: (0..d.below(3)).map(|_| sf::Counted { name: name(d), number: *d.pick(&[-1i64, 0, 900, 2400]) }).collect(),
        has_board: d.below(4) != 0,
        board_maker: words(d),
        board_product: words(d),
        system_maker: words(d),
        system_product: words(d),
        bios_vendor: words(d),
        bios_version: words(d),
        bios_date: words(d),
        socket: words(d),
        modules: (0..d.below(5)).map(|_| sf::Module { slot: words(d), megabytes: *d.pick(&[0i64, 4096, 8192, 16384, 1000, 1023]), kind: words(d), speed: *d.pick(&[0i64, 1, 2400, 3200]), configured: *d.pick(&[0i64, 1, 2133, 3600]), maker: words(d), model: words(d) }).collect(),
        memory_kept: words(d),
        memory_used: words(d),
        secure_boot: d.below(4) as i64,
        own_parts: b(d),
        own_said: words(d),
        a_pc: b(d),
        memory_hidden: b(d),
        hidden_why: words(d),
        hidden_pages: d.below(900) as i64,
        guards,
        smap_offered: b(d),
        felt: pairs(d, 4),
        check: d.below(3) as i64,
        check_step: d.below(20) as i64,
        check_steps: d.below(20) as i64,
        check_doing: words(d),
        checked: (0..d.below(8)).map(|_| sf::Checked { title: name(d), verdict: d.below(4) as i64, said: words(d) }).collect(),
        verdicts: texts(&["good", "worth knowing", "a problem", "stopped Theos"]),
        has_sensors: b(d),
        sensor_chip: words(d),
        sensor_heat: pairs(d, 4),
        sensor_fans: counted(d, 4, 4000),
        // (Voltages at the edges of how their thousandths are written: .009, .010, .099, .100.)
        sensor_volts: (0..d.below(5)).map(|_| sf::Counted { name: name(d), number: *d.pick(&[0i64, 5, 9, 10, 99, 100, 101, 999, 1000, 3300, 5010, 12_100, 1099]) }).collect(),
    };
    let many = if d.below(6) == 0 { 40 } else { 9 };
    let modes: Vec<sf::Mode> = (0..d.below(many)).map(|_| sf::Mode { wide: *d.pick(&[1024i64, 1280, 1920, 2560, 3840]), tall: *d.pick(&[768i64, 1080, 1200, 1440]), restart: d.below(4) == 0 }).collect();
    // (No resolution twice: a computer's list has each once.)
    let mut modes = modes;
    let mut seen = Vec::new();
    modes.retain(|m| !seen.contains(&(m.wide, m.tall)) && { seen.push((m.wide, m.tall)); true });
    let now = if modes.is_empty() || d.below(4) == 0 { (1920i64, 1080i64) } else { let m = d.pick(&modes); (m.wide, m.tall) };
    let best = match d.below(4) {
        0 => (0, 0),
        1 => now,
        _ => (*d.pick(&[1920i64, 2560, 3840]), *d.pick(&[1080i64, 1440])),
    };
    let nvidia = maybe(d);
    let connectors: Vec<sf::Connector> = (0..d.below(5)).map(|_| sf::Connector { label: name(d), plugged: d.below(3) as i64, monitor: maybe(d), mode: if b(d) { Vec::new() } else { vec![1920, 1080, *d.pick(&[5994i64, 6000, 14399, 7449])] } }).collect();
    let at_once = b(d);
    let rates: Vec<i64> = [6000i64, 5994, 14400, 7500, 12000].iter().copied().filter(|_| d.below(2) == 0).collect();
    let screens = sf::Screens {
        now_wide: now.0,
        now_tall: now.1,
        best_wide: best.0,
        best_tall: best.1,
        start_wide: 1024 + d.below(900) as i64,
        start_tall: 768 + d.below(300) as i64,
        picture_wide: *d.pick(&[0i64, 1920, 1280]),
        picture_tall: *d.pick(&[1080i64, 720]),
        monitor: maybe(d),
        rate: *d.pick(&[-1i64, 6000, 5994, 14399, 7449]),
        modes,
        at_once,
        rates: rates.iter().map(|r| sf::Rate { rate: *r, words: kernel::edid::hz_text(*r as u32) }).collect(),
        rate_help: words(d),
        rate_now: kernel::edid::hz_text(s.refresh),
        brightness: *d.pick(&[-1i64, 0, 20, 29, 30, 31, 50, 70, 99, 100]),
        chip: maybe(d),
        has_connectors: nvidia.is_some() && !connectors.is_empty(),
        nvidia,
        intel: (d.below(4) == 0).then(|| words(d)),
        support: words(d),
        in_the_way: maybe(d),
        engines: maybe(d),
        switched_on: d.below(4) as i64,
        connectors,
        intel_monitors: maybe(d),
        second_lit: d.below(3) == 0,
        second_waiting: d.below(3) == 0,
        second: name(d),
        second_wide: *d.pick(&[0i64, 1920, 1280, 2560]),
        second_tall: *d.pick(&[0i64, 1080, 1024, 1440]),
        intel_second: b(d),
        nvidia_card: b(d),
        town_chosen: (1..=towns.len()).contains(&(s.place as usize)),
        sunset: maybe(d),
        sunrise: maybe(d),
        arranged: {
            let (w1, h1, w2, h2) = (*d.pick(&[1920i64, 1280, 0]), *d.pick(&[1080i64, 1024, 0]), *d.pick(&[1920i64, 2560]), *d.pick(&[1080i64, 1440]));
            if d.below(8) == 0 {
                (0..10).map(|_| d.below(3) as i64).collect()
            } else {
                vec![w1 + w2, h1.max(h2), 0, d.below(300) as i64, w1, h1, w1, d.below(300) as i64, w2, h2]
            }
        },
        can_sleep: b(d),
        deep_is_new: b(d) && !at_once,
        has_lid: b(d),
    };
    let people: Vec<sf::Person> = (0..d.below(6)).map(|k| sf::Person { id: 1 + k as i64, name: name(d), pin: b(d) }).collect();
    let (battery, colours) = (computer.has_battery, d.below(7));
    sf::Facts {
        labels,
        screen_wide: *d.pick(&[1024i64, 1920, 3840]),
        screen_tall: *d.pick(&[768i64, 1080, 2160]),
        saved: b(d),
        background: words(d),
        size_fits: vec![b(d), b(d), b(d)],
        today_year: 2026 + d.below(2) as i64,
        today_month: 1 + d.below(12) as i64,
        today_day: 1 + d.below(28) as i64,
        regions: (0..d.below(9)).map(|_| name(d)).collect(),
        sky: (d.below(2) == 0).then(|| format!("Sun up {}; moon {}", d.below(24), d.below(100))),
        holidays: maybe(d),
        pointer_percent: k::pointer_percent(s.pointer_speed) as i64,
        pad_percent: k::pointer_percent(s.pad_speed) as i64,
        kids_shown: (0..16).map(|_| d.below(5) != 0).collect(),
        kids_pin_chosen: s.kids_pin != k::NO_PIN,
        version: words(d),
        started: maybe(d),
        chips: (0..d.below(4)).map(|_| name(d)).collect(),
        sound,
        me: 1 + d.below(people.len() as u64 + 1) as i64,
        people,
        bluetooth,
        computer,
        screens,
        words: (0..d.below(9)).map(|_| name(d)).collect(),
        towns,
        layouts,
        // What the drawing goes by: the highlight colour, a battery (as This PC's facts say),
        // the backgrounds' names and inks, and whether there's a picture of one's own.
        accent: d.below(1 << 24) as i64,
        battery,
        photos: (0..d.below(7)).map(|_| name(d)).collect(),
        inks: (0..colours).map(|_| d.below(1 << 24) as i64).collect(),
        colours: (0..colours).map(|_| name(d)).collect(),
        first_photo: colours as i64,
        own_picture: d.below(2) == 0,
    }
}

/// What a press asks for, as the part says it.
fn asked(a: old::Act) -> sf::Act {
    use old::Act::*;
    let n = |kind: i64, value: i64| sf::Act { kind, value, bytes: Vec::new() };
    match a {
        None => n(0, 0),
        LayoutList(second) => n(1, second as i64),
        LayoutPick(k) => n(2, k as i64),
        Page(p) => n(3, p as i64),
        BgPicker => n(4, 0),
        Size(k) => n(5, k as i64),
        Clock24(on) => n(6, on as i64),
        ShowDate => n(7, 0),
        Dst => n(8, 0),
        Month(k) => n(9, k as i64),
        Day(day) => n(10, day as i64),
        Open(list) => n(11, list as i64),
        Pm(on) => n(12, on as i64),
        SetClock => n(13, 0),
        ResetClock => n(14, 0),
        FrameApp => n(15, 0),
        RecorderApp => n(16, 0),
        PointerSize(k) => n(17, k as i64),
        PointerDark(on) => n(18, on as i64),
        ShakeFind => n(19, 0),
        DblSpeed(k) => n(20, k as i64),
        Kids => n(21, 0),
        KidsApp(k) => n(22, k as i64),
        KidsBreak(k) => n(23, k as i64),
        KidsPin => n(24, 0),
        Colours(k) => n(25, k as i64),
        BoldText => n(26, 0),
        Magnifier(k) => n(27, k as i64),
        Night(k) => n(28, k as i64),
        Numbers(k) => n(29, k as i64),
        Warmth(k) => n(30, k as i64),
        Accent(k) => n(31, k as i64),
        Voice(k) => n(32, k as i64),
        SpeechSpeed(k) => n(33, k as i64),
        ReadNotices => n(34, 0),
        NaturalVoice => n(35, 0),
        TrySpeech => n(36, 0),
        CheckComputer => n(37, 0),
        OneClick => n(38, 0),
        Steady => n(39, 0),
        PointerSpeed(v) => n(40, v as i64),
        PadSpeed(v) => n(41, v as i64),
        Slide(pad) => n(42, pad as i64),
        PointerAccel => n(43, 0),
        Scroll(k) => n(44, k as i64),
        Spell(k) => n(45, k as i64),
        Remove(k) => n(46, k as i64),
        Screens(k) => n(47, k as i64),
        MainScreen(k) => n(48, k as i64),
        Where(k) => n(49, k as i64),
        Align(k) => n(50, k as i64),
        SoundOut(key) => n(51, key as i64),
        TestSound(key) => n(52, key as i64),
        Volume(v) => n(53, v as i64),
        Bass(k) => n(54, k as i64),
        Treble(k) => n(55, k as i64),
        Voices => n(56, 0),
        Even => n(57, 0),
        AllOutputs => n(58, 0),
        Brightness(v) => n(59, v as i64),
        LidSleep(on) => n(60, on as i64),
        Shuffle(on) => n(61, on as i64),
        SlideClock(on) => n(62, on as i64),
        SlideAlbum(on) => n(63, on as i64),
        SlideFill(on) => n(64, on as i64),
        BtSearch => n(65, 0),
        BtPair(a) => sf::Act { kind: 66, value: 0, bytes: a.to_vec() },
        BtForget(a) => sf::Act { kind: 67, value: 0, bytes: a.to_vec() },
        DeepSleep(on) => n(68, on as i64),
        Person(p) => n(
            69,
            match p {
                old::PersonAct::Add => 0,
                old::PersonAct::Edit => 1,
                old::PersonAct::Pin => 2,
                old::PersonAct::NoPin => 3,
                old::PersonAct::Remove(id) => 4 + 8 * id as i64,
            },
        ),
        AskRemove(id) => n(70, id as i64),
        OwnBooks => n(71, 0),
        OwnParts => n(72, 0),
    }
}

/// One of the old layout's things, as the part lists it.
fn as_item(r: &kernel::gfx::Rect, it: &old::It) -> sf::Item {
    let mut i = sf::Item { x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64, ..sf::Item::default() };
    match it {
        old::It::Card => i.kind = 0,
        old::It::Text { s, size, bold, col } => {
            assert!(*size == kernel::gfx::Size::Small, "the pages' words are all of one size");
            (i.kind, i.words, i.strong) = (1, s.clone(), *bold);
            i.shade = [old::INK, old::DIM, old::LINE].iter().position(|c| c == col).expect("one of the three inks") as i64;
        }
        old::It::Button { label, primary, act } => (i.kind, i.words, i.on, i.act) = (2, label.clone(), *primary, asked(*act)),
        old::It::Seg { label, on, ok, ends, act } => (i.kind, i.words, i.on, i.ok, i.begins, i.ends, i.act) = (3, label.clone(), *on, *ok, ends.0, ends.1, asked(*act)),
        old::It::Toggle { on, act } => (i.kind, i.on, i.act) = (4, *on, asked(*act)),
        old::It::Drop { label, act } => (i.kind, i.words, i.act) = (5, label.clone(), asked(*act)),
        old::It::Day { label, sel, today, act } => (i.kind, i.words, i.on, i.ok, i.act) = (6, label.clone(), *sel, *today, asked(*act)),
        old::It::BgPreview => i.kind = 7,
        old::It::Side { page, on } => (i.kind, i.number, i.on) = (8, *page as i64, *on),
        old::It::Monitor { name, res, main, shows, act } => (i.kind, i.words, i.more, i.on, i.number, i.act) = (9, name.clone(), res.clone(), *main, *shows as i64, asked(*act)),
        old::It::Radio { on, act } => (i.kind, i.on, i.act) = (10, *on, asked(*act)),
        old::It::Hit { act } => (i.kind, i.act) = (11, asked(*act)),
        old::It::Face { person } => (i.kind, i.number) = (12, person.id as i64),
        old::It::Slider { value, max, act } => {
            assert!(*max == 20, "the sliders have twenty steps");
            (i.kind, i.number, i.act) = (13, *value as i64, asked(*act));
        }
    }
    i
}

/// What the window remembers, as the part takes it.
fn shown_of(app: &old::SettingsApp) -> sf::Shown {
    sf::Shown {
        page: old::Page::ALL.iter().position(|p| *p == app.page).unwrap_or(0) as i64,
        year: app.t.0 as i64,
        month: app.t.1 as i64,
        day: app.t.2 as i64,
        hour: app.t.3 as i64,
        minute: app.t.4 as i64,
        edited: app.edited,
        calendar_year: app.month.0 as i64,
        calendar_month: app.month.1 as i64,
        open: app.open.map_or(-1, |(d, _)| DROPS.iter().position(|x| *x == d).unwrap_or(0) as i64),
        from: app.open.map_or(sf::Rect::default(), |(_, b)| sf::Rect { x: b.x as i64, y: b.y as i64, wide: b.w as i64, tall: b.h as i64 }),
        region: app.region.map_or(-1, |k| k as i64),
        layouts: app.pick_layout.map_or(-1, |second| second as i64),
        scrolled: app.scroll as i64,
        all_outputs: app.all_outputs,
        remove_asked: app.remove_ask.map_or(-1, |id| id as i64),
        choosing: app.bg_picker,
    }
}

/// A press at a point, by the Rust that took presses before and by the part's `pressed`:
/// what the window remembers afterwards, the settings afterwards, and what's asked of Theos
/// must be the same. Why not, if they aren't.
#[allow(clippy::too_many_arguments)]
fn press_same(app: &old::SettingsApp, f: &sf::Facts, s: &rs::Settings, r: kernel::gfx::Rect, x: i32, y: i32) -> Result<(), String> {
    use crate::settingsacts::Asked;
    let mut a = old::SettingsApp { ..*app };
    let did = a.on_press(x, y, r, s, (f.screen_wide as usize, f.screen_tall as usize));
    let window = sf::Rect { x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64 };
    let out = ask("pressed", vec![f.val(), shown_of(app).val(), settings_val(s), window.val(), Val::Whole(x as i64), Val::Whole(y as i64)]).map(|v| sf::Outcome::of(&v)).ok_or("the part gave nothing for a press")?;
    let wrong = |what: &str| Err(format!("{}: the Rust did {:?} and remembers {:?}; the part asks {:?} (value {}, again {}, holds {}) and remembers {:?}", what, did, shown_of(&a), crate::settingsacts::asked(&out), out.value, out.again, out.holds, out.shown));
    if let old::Did::Held { which, at, first, second } = &did {
        let rect_of = |b: &kernel::gfx::Rect| sf::Rect { x: b.x as i64, y: b.y as i64, wide: b.w as i64, tall: b.h as i64 };
        let held = sf::Held { which: *which as i64, from_x: at.0 as i64, from_y: at.1 as i64, to_x: at.0 as i64, to_y: at.1 as i64, moved: false, first: rect_of(first), second: rect_of(second) };
        return if out.holds && out.held == held && out.shown == shown_of(&a) && out.settings == Some(settings_val(s)) { Ok(()) } else { wrong("a screen taken hold of") };
    }
    if out.holds {
        return wrong("the part took hold of a screen");
    }
    if out.shown != shown_of(&a) {
        return wrong("what the window remembers");
    }
    let (asked, settings) = match &did {
        old::Did::None | old::Did::Redraw => (Asked::Nothing, *s),
        old::Did::Change(n) => (Asked::Nothing, *n),
        old::Did::SetClock { .. } => (Asked::SetClock, *s),
        old::Did::Resolution(m) => match crate::settingsacts::asked(&out) {
            Asked::Resolution(i) if f.screens.modes.get(i).is_some_and(|mode| (mode.wide as u32, mode.tall as u32) == *m) => (Asked::Resolution(i), *s),
            _ => return wrong("the resolution asked for"),
        },
        old::Did::Screensaver => (Asked::Frame, *s),
        old::Did::Recorder => (Asked::Recorder, *s),
        old::Did::TestSound(k) => (Asked::TestSound(*k), *s),
        old::Did::Brightness(p) => (Asked::Brightness(*p), *s),
        old::Did::TrySpeech => (Asked::TrySpeech, *s),
        old::Did::KidsPin { then_on } => (Asked::KidsPin(*then_on), *s),
        old::Did::People(who) => match crate::settingsacts::asked(&out) {
            Asked::Person(p) if format!("{:?}", p) == format!("{:?}", who) => (Asked::Person(p), *s),
            _ => return wrong("what People is asked"),
        },
        old::Did::CheckComputer => (Asked::Check, *s),
        old::Did::OwnParts => (Asked::OwnParts, *s),
        old::Did::RemoveWord(i) => (Asked::RemoveWord(*i), *s),
        old::Did::BtSearch => (Asked::BtSearch, *s),
        old::Did::BtPair(address) => (Asked::BtPair(*address), *s),
        old::Did::BtForget(address) => (Asked::BtForget(*address), *s),
        old::Did::ResetClock => (Asked::ResetClock, *s),
        old::Did::Held { .. } => unreachable!(),
    };
    if crate::settingsacts::asked(&out) != asked {
        return wrong("what's asked of Theos");
    }
    if out.settings != Some(settings_val(&settings)) {
        return Err(format!("the settings after a press: the Rust did {:?}; the part's settings are {:?}", did, out.settings));
    }
    if out.again != (did != old::Did::None) {
        return wrong("whether it's drawn again");
    }
    Ok(())
}

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::host_parts::ask_hosted("settingsui", function, args, &mut Measures { bold: false })
}

/// Everything in rounds of made-up windows: how many things, lists and places were the same,
/// and the first that weren't.
fn same(rounds: usize) -> Result<(usize, usize, usize, usize, usize), String> {
    let mut d = Dice(0x5e77_1a65);
    let (mut things, mut lists, mut places, mut presses, mut strokes) = (0, 0, 0, 0, 0);
    for round in 0..rounds {
        WIDER.with(|w| w.set(*d.pick(&[1, 1, 2, 3])));
        let many = if d.below(4) == 0 { 60 } else { 14 };
        // (Now and then a region of just as many towns as fill one column, or two, or one more.)
        let (many, regions) = if d.below(5) == 0 { (*d.pick(&[10u64, 11, 22, 23]) + 1, 1) } else { (many, 4) };
        let towns: Vec<sf::Town> = (0..d.below(many).max(many.min(24) - 1) * (regions == 1) as u64 + d.below(many) * (regions != 1) as u64).map(|k| sf::Town { name: name(&mut d), region: d.below(regions) as i64, number: k as i64 + 1 }).collect();
        let many = if d.below(3) == 0 { 30 } else { 5 };
        let layouts: Vec<String> = (0..1 + d.below(many)).map(|_| name(&mut d)).collect();
        let s = settings(&mut d, towns.len(), layouts.len());
        let f = facts(&mut d, &s, towns, layouts);
        old::told(&f);
        // The window: of every size, showing every page, scrolled or not.
        let r = kernel::gfx::Rect::new(d.below(300) as i32, d.below(200) as i32, match d.below(4) {
            0 => 300 + d.below(1700) as i32,
            // (Narrow enough that a row's buttons come up against its words.)
            1 => 560 + d.below(240) as i32,
            _ => *d.pick(&[400i32, 760, 1000, 1280, 1900]) + d.below(50) as i32,
        }, *d.pick(&[60i32, 300, 420, 620, 680, 900, 1400]) + d.below(50) as i32);
        for page in 0..11usize {
            let open = (d.below(3) == 0).then(|| (d.below(11) as usize, kernel::gfx::Rect::new(r.x + d.below(900) as i32, r.y + d.below(900) as i32, 92 + d.below(200) as i32, 38)));
            let app = old::SettingsApp {
                page: old::Page::ALL[page],
                t: (*d.pick(&[1900u16, 2000, 2024, 2026, 2027, 2100, 2400]) + d.below(4) as u16, 1 + d.below(12) as u8, 1 + d.below(28) as u8, d.below(24) as u8, d.below(60) as u8),
                edited: d.below(2) == 0,
                // (February often, and in years that end a century, where its length is told by more.)
                month: (*d.pick(&[1900u16, 2000, 2024, 2026, 2027, 2100, 2400]) + if d.below(2) == 0 { 0 } else { d.below(4) as u16 }, if d.below(3) == 0 { 2 } else { 1 + d.below(12) as u8 }),
                open: open.map(|(k, b)| (DROPS[k], b)),
                // (Now and then the background chooser is open over the page.)
                bg_picker: d.below(8) == 0,
                region: (d.below(3) == 0).then(|| d.below(5) as usize),
                pick_layout: [None, Some(false), Some(true)][d.below(3) as usize],
                scroll: if d.below(2) == 0 { 0 } else { d.below(1500) as i32 },
                all_outputs: d.below(2) == 0,
                remove_ask: (d.below(2) == 0).then(|| 1 + d.below(6) as u32),
            };
            let shown = shown_of(&app);
            let said = || format!("round {}, the page {:?} in a window {:?}\n        settings {:?}\n        shown {:?}\n        facts {:?}", round, old::Page::ALL[page], r, s, shown, f);
            let window = sf::Rect { x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64 };
            // What's on the page.
            let was: Vec<sf::Item> = app.items(r, &s, (f.screen_wide as usize, f.screen_tall as usize), f.saved).iter().map(|(b, it)| as_item(b, it)).collect();
            let Some(got) = ask("items", vec![f.val(), shown.val(), settings_val(&s), window.val()]) else { return Err(format!("the part gave no page\n        {}", said())) };
            let is: Vec<sf::Item> = got.items().iter().map(sf::Item::of).collect();
            if was != is {
                let k = was.iter().zip(&is).position(|(a, b)| a != b).unwrap_or(was.len().min(is.len()));
                return Err(format!("thing {} of {} (the part has {}): {:?} by the Rust, {:?} by Bravo\n        {}", k + 1, was.len(), is.len(), was.get(k), is.get(k), said()));
            }
            things += was.len();
            // Every list that drops down.
            for (k, list) in DROPS.iter().enumerate() {
                let (words, across, chosen) = app.options(*list, &s);
                let was = sf::Dropped { words, across: across as i64, chosen: chosen.map_or(-1, |c| c as i64) };
                let is = ask("dropped", vec![f.val(), shown.val(), settings_val(&s), Val::Whole(k as i64)]).map(|v| sf::Dropped::of(&v));
                if is.as_ref() != Some(&was) {
                    return Err(format!("the list {:?}: {:?} by the Rust, {:?} by Bravo\n        {}", list, was, is, said()));
                }
                lists += 1;
            }
            // Where the open one's choices are.
            let inside = old::SettingsApp::content(r);
            let was: Vec<sf::Rect> = app.option_rects(inside, &s).iter().map(|b| sf::Rect { x: b.x as i64, y: b.y as i64, wide: b.w as i64, tall: b.h as i64 }).collect();
            let inside = sf::Rect { x: inside.x as i64, y: inside.y as i64, wide: inside.w as i64, tall: inside.h as i64 };
            let is: Option<Vec<sf::Rect>> = ask("dropped_places", vec![f.val(), shown.val(), settings_val(&s), inside.val()]).map(|v| v.items().iter().map(sf::Rect::of).collect());
            if is.as_ref() != Some(&was) {
                return Err(format!("where the open list's choices are: {:?} by the Rust, {:?} by Bravo\n        {}", was, is, said()));
            }
            places += was.len();
            // Presses: on two of the things that ask for something, on one of the open
            // list's choices, and somewhere in the window.
            let screen = (f.screen_wide as usize, f.screen_tall as usize);
            let laid = app.items(r, &s, screen, true);
            let asking: Vec<&kernel::gfx::Rect> = laid.iter().filter(|(_, it)| it.act() != old::Act::None).map(|(b, _)| b).collect();
            let choices = app.option_rects(old::SettingsApp::content(r), &s);
            let mut points: Vec<(i32, i32)> = vec![(r.x + d.below(r.w.max(1) as u64) as i32, r.y + d.below(r.h.max(1) as u64) as i32)];
            for _ in 0..2 {
                if !asking.is_empty() {
                    let b = *d.pick(&asking);
                    points.push((b.x + d.below(b.w.max(1) as u64) as i32, b.y + d.below(b.h.max(1) as u64) as i32));
                }
            }
            if !choices.is_empty() {
                let b = d.pick(&choices);
                points.push((b.x + d.below(b.w.max(1) as u64) as i32, b.y + d.below(b.h.max(1) as u64) as i32));
            }
            if app.bg_picker {
                // (The chooser's small pictures and its "Done".)
                let inside = old::SettingsApp::content(r);
                let tiles = [old::SettingsApp::photo_tile(inside, d.below(6) as usize), old::SettingsApp::colour_tile(inside, d.below(6) as usize), old::SettingsApp::custom_tile(inside), old::SettingsApp::bg_done(inside)];
                for b in [*d.pick(&tiles), *d.pick(&tiles)] {
                    points.push((b.x + d.below(b.w.max(1) as u64) as i32, b.y + d.below(b.h.max(1) as u64) as i32));
                }
            }
            for (x, y) in points {
                press_same(&app, &f, &s, r, x, y).map_err(|why| format!("a press at ({}, {}): {}\n        {}", x, y, why, said()))?;
                presses += 1;
            }
            // The wheel, and how far the page goes.
            let steps = d.below(7) as i8 - 3;
            let mut turned = old::SettingsApp { ..app };
            turned.on_wheel(steps, r, &s, screen);
            let is = ask("wheeled", vec![f.val(), shown.val(), settings_val(&s), window.val(), Val::Whole(steps as i64)]).map(|v| sf::Shown::of(&v));
            if is != Some(shown_of(&turned)) {
                return Err(format!("the wheel turned {}: {:?} by the Rust, {:?} by Bravo\n        {}", steps, shown_of(&turned), is, said()));
            }
            let far = ask("furthest", vec![f.val(), shown.val(), settings_val(&s), window.val()]).map(|v| v.whole());
            if far != Some(app.max_scroll(r, &s, screen) as i64) {
                return Err(format!("how far the page goes: {} by the Rust, {:?} by Bravo\n        {}", app.max_scroll(r, &s, screen), far, said()));
            }
            // The bar a long page is moved by (the Rust's `scroll_info`: none while the
            // background chooser is open or where the page fits; down the page's side of
            // the window, under its heading), and whether the page is drawn again by itself.
            let far = app.max_scroll(r, &s, screen) as i64;
            let was = sf::Bar { shows: !app.bg_picker && far > 0, place: sf::Rect { x: window.x + 220, y: window.y + 64, wide: window.wide - 220, tall: window.tall - 64 }, furthest: if app.bg_picker { 0 } else { far }, at: shown.scrolled };
            let is = ask("scroll_bar", vec![f.val(), shown.val(), settings_val(&s), window.val()]).map(|v| sf::Bar::of(&v));
            if is.as_ref() != Some(&was) {
                return Err(format!("the page's bar: {:?} by the Rust, {:?} by Bravo\n        {}", was, is, said()));
            }
            let is = ask("is_live", vec![shown.val()]).map(|v| v.truth());
            if is != Some(app.live()) {
                return Err(format!("drawn again by itself: {} by the Rust, {:?} by Bravo\n        {}", app.live(), is, said()));
            }
            presses += 4;
            // Esc, and a key that does nothing.
            for key in [1u8, 0x1c] {
                let mut keyed = old::SettingsApp { ..app };
                keyed.on_key(key);
                let is = ask("keyed", vec![shown.val(), Val::Whole(key as i64)]).map(|v| sf::Shown::of(&v));
                if is != Some(shown_of(&keyed)) {
                    return Err(format!("the key {:#x}: {:?} by the Rust, {:?} by Bravo\n        {}", key, shown_of(&keyed), is, said()));
                }
                presses += 1;
            }
            // The window drawn: every stroke, in order. With one of the two screens of
            // Display's picture held, half the time there are two.
            let screens: Vec<kernel::gfx::Rect> = (0..2).filter_map(|k| laid.iter().find(|(_, it)| matches!(it, old::It::Monitor { .. }) && it.act() == old::Act::MainScreen(k)).map(|(b, _)| *b)).collect();
            let held = (screens.len() == 2 && d.below(2) == 0).then(|| {
                let which = d.below(2) as usize;
                let from = (screens[which].x + d.below(screens[which].w.max(1) as u64) as i32, screens[which].y + d.below(screens[which].h.max(1) as u64) as i32);
                let mut held = old::held::ScreenDrag { which, from, to: from, moved: false, at: [screens[0], screens[1]] };
                // (Not moved, a wobble, or somewhere else.)
                match d.below(4) {
                    0 => {}
                    1 => { held.drag(from.0 + d.below(9) as i32 - 4, from.1 + d.below(9) as i32 - 4); }
                    _ => { held.drag(from.0 + d.below(601) as i32 - 300, from.1 + d.below(401) as i32 - 200); }
                }
                held
            });
            let mut canvas = old::Rec::default();
            app.draw(&mut canvas, r, &s, screen, f.saved, held.as_ref());
            let rect_of = |b: &kernel::gfx::Rect| sf::Rect { x: b.x as i64, y: b.y as i64, wide: b.w as i64, tall: b.h as i64 };
            let told = held.as_ref().map_or(sf::Held::default(), |h| sf::Held { which: h.which as i64, from_x: h.from.0 as i64, from_y: h.from.1 as i64, to_x: h.to.0 as i64, to_y: h.to.1 as i64, moved: h.moved, first: rect_of(&h.at[0]), second: rect_of(&h.at[1]) });
            let Some(is) = ask("drawn", vec![f.val(), shown.val(), settings_val(&s), window.val(), Val::Truth(held.is_some()), told.val()]).map(|v| v.items().iter().map(sf::Stroke::of).collect::<Vec<_>>()) else { return Err(format!("the part drew nothing\n        {}", said())) };
            if is != canvas.strokes {
                let k = canvas.strokes.iter().zip(&is).position(|(a, b)| a != b).unwrap_or(canvas.strokes.len().min(is.len()));
                return Err(format!("stroke {} of {} (the part has {}): {:?} by the Rust, {:?} by Bravo; held {:?}\n        {}", k + 1, canvas.strokes.len(), is.len(), canvas.strokes.get(k), is.get(k), told, said()));
            }
            strokes += is.len();
        }
    }
    Ok((things, lists, places, presses, strokes))
}

/// How long a page takes to lay out, the Rust's way and the part's (with what the kernel's
/// Rust does around the part: the facts made what the part takes, its things made the
/// window's): `bravotest settings speed`.
pub fn speed() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let mut d = Dice(0x5e77_1a65);
    let towns: Vec<sf::Town> = (0..122).map(|k| sf::Town { name: name(&mut d), region: d.below(8) as i64, number: k as i64 + 1 }).collect();
    let layouts: Vec<String> = (0..24).map(|_| name(&mut d)).collect();
    let s = settings(&mut d, towns.len(), layouts.len());
    let f = facts(&mut d, &s, towns, layouts);
    old::told(&f);
    WIDER.with(|w| w.set(2));
    let r = kernel::gfx::Rect::new(115, 90, 1050, 595);
    let window = sf::Rect { x: 115, y: 90, wide: 1050, tall: 595 };
    let timed = |work: &mut dyn FnMut() -> usize| {
        let mut best = f64::MAX;
        let mut n = 0;
        for _ in 0..7 {
            let t = std::time::Instant::now();
            for _ in 0..20 {
                n = std::hint::black_box(work());
            }
            best = best.min(t.elapsed().as_secs_f64() / 20.0);
        }
        (best * 1e6, n)
    };
    for page in 0..11usize {
        let app = old::SettingsApp { page: old::Page::ALL[page], t: (2026, 12, 25, 10, 0), edited: false, month: (2026, 12), open: None, bg_picker: false, region: None, pick_layout: None, scroll: 0, all_outputs: false, remove_ask: None };
        let shown = sf::Shown { page: page as i64, year: 2026, month: 12, day: 25, hour: 10, minute: 0, edited: false, calendar_year: 2026, calendar_month: 12, open: -1, from: sf::Rect::default(), region: -1, layouts: -1, scrolled: 0, all_outputs: false, remove_asked: -1, choosing: false };
        let (was, things) = timed(&mut || app.items(r, &s, (1920, 1080), true).len());
        let (told, _) = timed(&mut || {
            let v = vec![f.val(), shown.val(), settings_val(&s), window.val()];
            std::hint::black_box(&v);
            v.len()
        });
        let (asked, _) = timed(&mut || ask("items", vec![f.val(), shown.val(), settings_val(&s), window.val()]).map_or(0, |v| v.items().len()));
        let (all, _) = timed(&mut || ask("items", vec![f.val(), shown.val(), settings_val(&s), window.val()]).map_or(0, |v| v.items().iter().map(|i| sf::Item::of(i)).count()));
        println!("      {:?}: {} things; the Rust {:.0} millionths of a second; with the part {:.0} ({:.0} of them the facts made what it takes, {:.0} its things made the window's)", old::Page::ALL[page], things, was, all, told, all - asked);
    }
}

const DROPS: [old::Drop; 11] = [old::Drop::Hour, old::Drop::Minute, old::Drop::Resolution, old::Drop::Saver, old::Drop::SaverWait, old::Drop::SlideTime, old::Drop::SleepWait, old::Drop::Bedtime, old::Drop::Refresh, old::Drop::Region, old::Drop::Town];

/// A screen of Display's picture held and moved about, in rounds of made-up pictures: the
/// part's `held_moved`, `held_now`, `held_stands` and `held_rest` against the Rust that did
/// it before (`reference::settingsui::held`). How many answers were the same, or the first
/// that wasn't.
fn held_same(rounds: usize) -> Result<usize, String> {
    use old::held::{arrange, ScreenDrag};
    let mut d = Dice(0x4e1d_5c2e);
    let mut answers = 0;
    let rect_of = |r: &kernel::gfx::Rect| sf::Rect { x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64 };
    let back = |r: &sf::Rect| kernel::gfx::Rect::new(r.x as i32, r.y as i32, r.wide as i32, r.tall as i32);
    for round in 0..rounds {
        // Two screens in a picture: of any sizes (now and then of no size at all); the
        // second anywhere, or just where one of the twelve arrangements has it, or a dot or
        // two off that, where two ways of lining up are as near as each other; or where the
        // first is.
        let size = |d: &mut Dice| match d.below(8) {
            0 => (d.below(3) as i32, d.below(3) as i32),
            1 => (160, 100),
            _ => (20 + d.below(300) as i32, 20 + d.below(200) as i32),
        };
        let ((w1, h1), (w2, h2)) = (size(&mut d), size(&mut d));
        let first = kernel::gfx::Rect::new(d.below(1500) as i32, d.below(900) as i32, w1, h1);
        let second = if d.below(10) == 0 {
            // (One right over the other, their middles in one place: neither beside nor
            // above, which counts as beside.)
            first
        } else if d.below(3) == 0 {
            kernel::gfx::Rect::new(d.below(1800) as i32 - 150, d.below(1100) as i32 - 100, w2, h2)
        } else {
            let (_, p) = arrange(d.below(4) as usize, d.below(3) as usize, (w1.max(1) as usize, h1.max(1) as usize), (w2.max(1) as usize, h2.max(1) as usize));
            kernel::gfx::Rect::new(first.x + p[1].0 as i32 - p[0].0 as i32 + d.below(5) as i32 - 2, first.y + p[1].1 as i32 - p[0].1 as i32 + d.below(5) as i32 - 2, w2, h2)
        };
        let which = d.below(2) as usize;
        let from = (d.below(2000) as i32, d.below(1200) as i32);
        // (The lining-up in use: one of the three, or a number past them, taken as the last.)
        let align = d.below(4) as usize;
        let mut was = ScreenDrag { which, from, to: from, moved: false, at: [first, second] };
        let mut held = sf::Held { which: which as i64, from_x: from.0 as i64, from_y: from.1 as i64, to_x: from.0 as i64, to_y: from.1 as i64, moved: false, first: rect_of(&first), second: rect_of(&second) };
        // Moved a few times: a wobble, a little, a long way, and back to where it was.
        for step in 0..1 + d.below(4) {
            let to = match d.below(5) {
                0 => from,
                1 => (from.0 + d.below(13) as i32 - 6, from.1 + d.below(13) as i32 - 6),
                2 => (from.0 + d.below(81) as i32 - 40, from.1 + d.below(81) as i32 - 40),
                _ => (d.below(2400) as i32 - 200, d.below(1500) as i32 - 150),
            };
            // Let go of there (the Rust's `on_release`): one that's moved stands on the side
            // it was left on, lined up the nearest way; one that isn't is the main screen.
            {
                let mut gone = was;
                gone.drag(to.0, to.1);
                let mut before = settings(&mut d, 3, 3);
                before.align = align;
                let mut after = before;
                if gone.moved {
                    (after.side, after.align) = gone.placed(before.align);
                } else {
                    after.main_screen = which;
                }
                let is = ask("held_let_go", vec![held.val(), Val::Whole(to.0 as i64), Val::Whole(to.1 as i64), settings_val(&before)]);
                if is != Some(settings_val(&after)) {
                    return Err(format!("round {}, move {}: let go of at {:?}, the settings are {:?} by the Rust, {:?} by Bravo; held {:?}", round, step, to, settings_val(&after), is, held));
                }
                answers += 1;
            }
            let wrong = |what: &str, wanted: String, got: String| format!("round {}, move {}: {} (the Rust: {}; the part: {}); first {:?}, second {:?}, which {}, from {:?}, to {:?}, lining-up {}", round, step, what, wanted, got, first, second, which, from, to, align);
            was.drag(to.0, to.1);
            let moved = ask("held_moved", vec![held.val(), Val::Whole(to.0 as i64), Val::Whole(to.1 as i64)]).ok_or_else(|| wrong("`held_moved` gave nothing", String::new(), String::new()))?;
            held = sf::Held::of(&moved);
            if (held.to_x, held.to_y, held.moved, held.which, back(&held.first), back(&held.second)) != (to.0 as i64, to.1 as i64, was.moved, which as i64, first, second) {
                return Err(wrong("the held screen after a move", format!("{:?} moved {}", was.to, was.moved), format!("{:?}", held)));
            }
            let now = ask("held_now", vec![held.val()]).map(|v| v.items().iter().map(|r| back(&sf::Rect::of(r))).collect::<Vec<_>>()).unwrap_or_default();
            if now != was.now() {
                return Err(wrong("where the two screens are drawn", format!("{:?}", was.now()), format!("{:?}", now)));
            }
            let stands = ask("held_stands", vec![held.val(), Val::Whole(align as i64)]).map(|v| sf::Stands::of(&v)).unwrap_or_default();
            let placed = was.placed(align);
            if (stands.side, stands.align) != (placed.0 as i64, placed.1 as i64) {
                return Err(wrong("the side and the lining-up", format!("{:?}", placed), format!("{:?}", stands)));
            }
            let rest = ask("held_rest", vec![held.val(), Val::Whole(align as i64)]).map(|v| back(&sf::Rect::of(&v)));
            if rest != Some(was.rest(align)) {
                return Err(wrong("where it would come to rest", format!("{:?}", was.rest(align)), format!("{:?}", rest)));
            }
            answers += 4;
        }
    }
    Ok(answers)
}

pub fn exact(score: &mut Score) {
    // (As the kernel runs it: with machine code. `SETTINGS_PLAIN=1`: as instructions.)
    if std::env::var_os("SETTINGS_PLAIN").is_none() {
        crate::host_parts::with_machine_code(|code| {
            bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
        });
    }
    let rounds = std::env::var("SETTINGS_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(3000);
    let quiet = std::panic::take_hook();
    if std::env::var("SETTINGS_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(|| same(rounds)).unwrap_or_else(|e| Err(format!("something stopped the program: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (things, lists, places, presses, strokes) = *done.as_ref().unwrap_or(&(0, 0, 0, 0, 0));
    score.check(
        &format!("settings window: {} windows of every page, {} things on them, {} lists that drop down and {} places of their choices are the Rust's; {} presses, keys and turns of the wheel leave what the Rust's left; {} strokes drawn are the Rust's, each in its turn", rounds * 11, things, lists, places, presses, strokes),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
    // A screen of Display's picture held and moved about.
    let held = held_same(rounds * 20);
    score.check(
        &format!("settings window: a screen of Display's picture held and moved, {} pictures: {} answers (where it's drawn, the side and the lining-up it's left on, where it would rest) are the Rust's", rounds * 20, held.as_ref().copied().unwrap_or(0)),
        held.is_ok(),
        || held.clone().err().unwrap_or_default(),
    );
}
