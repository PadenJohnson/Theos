//! The alarms, as the desktop rings them: each a time, a name, once or every day (or
//! weekdays, or weekends), and switched on or off, kept in Theos storage (Clock.txt) a line
//! each: `alarm 07:30 1 on Pills`. An alarm rings with a notice and a chime until it's put
//! away, or put off for 10 minutes, even with the Clock closed.
//!
//! The Clock itself, where alarms are set (and the timer and the stopwatch), is written in
//! Bravo (`apps/bravo/clock.bravo`), and writes Clock.txt the same way.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::settings::weekday;

#[derive(Clone)]
pub struct Alarm {
    pub h: u8,
    pub m: u8,
    pub label: String,
    /// 0: just once, 1: every day, 2: weekdays, 3: weekends.
    pub repeat: u8,
    pub on: bool,
}

impl Alarm {
    /// Whether it goes off on this day (Sunday = 0).
    fn on_day(&self, wd: usize) -> bool {
        match self.repeat {
            2 => (1..=5).contains(&wd),
            3 => wd == 0 || wd == 6,
            _ => true,
        }
    }
    fn name(&self) -> &str {
        if self.label.trim().is_empty() { "Alarm" } else { self.label.trim() }
    }
}

pub fn parse(text: &str) -> Vec<Alarm> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut p = line.splitn(5, ' ');
        if p.next() != Some("alarm") {
            continue;
        }
        let time = p.next().unwrap_or("");
        let (h, m) = time.split_once(':').map(|(h, m)| (h.parse().unwrap_or(7), m.parse().unwrap_or(0))).unwrap_or((7, 0));
        let repeat = p.next().and_then(|s| s.parse().ok()).unwrap_or(0u8).min(3);
        let on = p.next() == Some("on");
        let label = String::from(p.next().unwrap_or(""));
        out.push(Alarm { h: h % 24, m: m % 60, label, repeat, on });
    }
    out
}

pub fn to_text(alarms: &[Alarm]) -> String {
    let mut s = String::new();
    for a in alarms {
        s += &format!("alarm {:02}:{:02} {} {} {}\n", a.h, a.m, a.repeat, if a.on { "on" } else { "off" }, a.label);
    }
    s
}

/// The alarms, as Clock.txt says (read when Theos storage is there, and again whenever the
/// Clock saves it).
pub struct Alarms {
    pub alarms: Vec<Alarm>,
    loaded: bool,
}

impl Alarms {
    pub fn new() -> Alarms {
        Alarms { alarms: Vec::new(), loaded: false }
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn load(&mut self, text: Option<&str>) {
        self.alarms = text.map(parse).unwrap_or_default();
        self.loaded = true;
    }

    /// The minute changed: the alarms that go off now (their names). Alarms set for once switch
    /// themselves off; then the text to save is given too.
    pub fn due(&mut self, date: (u16, u8, u8), h: u8, m: u8) -> (Vec<String>, Option<String>) {
        let wd = weekday(date.0, date.1, date.2);
        let mut rung = Vec::new();
        let mut save = false;
        for a in self.alarms.iter_mut().filter(|a| a.on && a.h == h && a.m == m && a.on_day(wd)) {
            rung.push(String::from(a.name()));
            if a.repeat == 0 {
                a.on = false;
                save = true;
            }
        }
        (rung, save.then(|| to_text(&self.alarms)))
    }
}
