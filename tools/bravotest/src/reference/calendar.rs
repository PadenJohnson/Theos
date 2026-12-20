//! The Calendar's events as Theos's kernel worked them out in Rust (`src/calendar.rs`, with
//! `weekday`, `days_in_month` and `clock_text` from `src/settings.rs`, until 20 December
//! 2026), kept here to hold the Bravo part (`src/parts/calendar.bravo`) against.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repeat {
    Never,
    Weekly,
    Monthly,
    Yearly,
}

impl Repeat {
    const ALL: [Repeat; 4] = [Repeat::Never, Repeat::Weekly, Repeat::Monthly, Repeat::Yearly];
    #[allow(dead_code)]
    fn name(self) -> &'static str {
        match self {
            Repeat::Never => "Just once",
            Repeat::Weekly => "Every week",
            Repeat::Monthly => "Every month",
            Repeat::Yearly => "Every year",
        }
    }
    fn code(self) -> &'static str {
        match self {
            Repeat::Never => "once",
            Repeat::Weekly => "weekly",
            Repeat::Monthly => "monthly",
            Repeat::Yearly => "yearly",
        }
    }
}

/// When to remind: a notice with a chime, which stays until it's dismissed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Remind {
    Off,
    /// At the event's time (all-day events: 9 in the morning that day).
    OnTime,
    Min15,
    Hour1,
    /// The day before, at the same time (all-day events: 9 in the morning).
    DayBefore,
}

impl Remind {
    pub const ALL: [Remind; 5] = [Remind::Off, Remind::OnTime, Remind::Min15, Remind::Hour1, Remind::DayBefore];
    #[allow(dead_code)]
    fn label(self) -> &'static str {
        match self {
            Remind::Off => "No",
            Remind::OnTime => "On time",
            Remind::Min15 => "15 min",
            Remind::Hour1 => "1 hour",
            Remind::DayBefore => "1 day",
        }
    }
    /// How long before the event, in minutes.
    pub fn minutes_before(self) -> i64 {
        match self {
            Remind::Off | Remind::OnTime => 0,
            Remind::Min15 => 15,
            Remind::Hour1 => 60,
            Remind::DayBefore => 1440,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Event {
    pub date: (u16, u8, u8),
    pub time: Option<(u8, u8)>,
    pub repeat: Repeat,
    pub color: u8,
    pub title: String,
    pub remind: Remind,
}

/// A reminder that's due: what, and when the event is (minutes counted like `abs_minutes`).
#[derive(Clone, Debug, PartialEq)]
pub struct Due {
    /// Unique per event, occurrence and reminder (so each goes off once).
    pub key: String,
    pub title: String,
    pub date: (u16, u8, u8),
    pub time: Option<(u8, u8)>,
}

/// Minutes since a fixed day, for comparing moments.
pub fn abs_minutes(date: (u16, u8, u8), h: u8, m: u8) -> i64 {
    day_number(date.0, date.1, date.2) * 1440 + h as i64 * 60 + m as i64
}

fn add_days(date: (u16, u8, u8), n: i64) -> (u16, u8, u8) {
    let (mut y, mut m, mut d) = date;
    for _ in 0..n {
        if d < days_in_month(y, m) {
            d += 1;
        } else if m < 12 {
            m += 1;
            d = 1;
        } else {
            y += 1;
            m = 1;
            d = 1;
        }
    }
    (y, m, d)
}

/// Reminders that are due now: their moment has come within the last hour (so one missed
/// while the computer was off still shows when it starts), and hasn't been shown (`shown`).
pub fn due(events: &[Event], today: (u16, u8, u8), h: u8, m: u8, shown: &[String]) -> Vec<Due> {
    let now = abs_minutes(today, h, m);
    let mut out = Vec::new();
    for e in events.iter().filter(|e| e.remind != Remind::Off) {
        // Occurrences today and tomorrow (a day-before reminder is for tomorrow's).
        for k in 0..2 {
            let date = add_days(today, k);
            if !e.on(date.0, date.1, date.2) {
                continue;
            }
            let (eh, em) = e.time.unwrap_or((9, 0));
            let at = abs_minutes(date, eh, em) - e.remind.minutes_before();
            if now >= at && now < at + 60 {
                let key = format!("{}|{:04}-{:02}-{:02}|{:?}", e.title, date.0, date.1, date.2, e.remind);
                if !shown.contains(&key) {
                    out.push(Due { key, title: e.title.clone(), date, time: e.time });
                }
            }
        }
    }
    out
}

/// "2026-11-21|14:30|yearly|1|Tom's birthday" per line ("-" for no time). The colour can
/// carry the reminder after a semicolon ("1;2"); without one, timed events remind at their
/// time and all-day ones don't.
pub fn parse(text: &str) -> Vec<Event> {
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.splitn(5, '|').collect();
        if f.len() < 5 {
            continue;
        }
        let d: Vec<u32> = f[0].split('-').filter_map(|x| x.parse().ok()).collect();
        if d.len() != 3 || !(1..=12).contains(&d[1]) || !(1..=31).contains(&d[2]) {
            continue;
        }
        let time = f[1].split_once(':').and_then(|(h, m)| Some((h.parse::<u8>().ok()?.min(23), m.parse::<u8>().ok()?.min(59))));
        let repeat = Repeat::ALL.iter().copied().find(|r| r.code() == f[2]).unwrap_or(Repeat::Never);
        let (color, remind) = f[3].split_once(';').unwrap_or((f[3], ""));
        let remind = match remind.parse::<usize>() {
            Ok(k) => Remind::ALL.get(k).copied().unwrap_or(Remind::Off),
            Err(_) if time.is_some() => Remind::OnTime,
            Err(_) => Remind::Off,
        };
        out.push(Event { date: (d[0] as u16, d[1] as u8, d[2] as u8), time, repeat, color: color.parse().unwrap_or(0).min(5), title: String::from(f[4]), remind });
    }
    out
}

pub fn to_text(events: &[Event]) -> String {
    let mut s = String::new();
    for e in events {
        let t = e.time.map(|(h, m)| format!("{:02}:{:02}", h, m)).unwrap_or_else(|| String::from("-"));
        let r = Remind::ALL.iter().position(|&x| x == e.remind).unwrap_or(0);
        s += &format!("{:04}-{:02}-{:02}|{}|{}|{};{}|{}\n", e.date.0, e.date.1, e.date.2, t, e.repeat.code(), e.color, r, e.title.replace('\n', " "));
    }
    s
}

pub fn day_number(y: u16, m: u8, d: u8) -> i64 {
    // Days since a fixed point (for comparing dates).
    let (y, m) = if m <= 2 { (y as i64 - 1, m as i64 + 12) } else { (y as i64, m as i64) };
    365 * y + y / 4 - y / 100 + y / 400 + (153 * (m - 3) + 2) / 5 + d as i64
}

impl Event {
    pub fn on(&self, y: u16, m: u8, d: u8) -> bool {
        let (sy, sm, sd) = self.date;
        if day_number(y, m, d) < day_number(sy, sm, sd) {
            return false;
        }
        match self.repeat {
            Repeat::Never => (sy, sm, sd) == (y, m, d),
            Repeat::Weekly => weekday(y, m, d) == weekday(sy, sm, sd),
            // On the 31st every month: the last day of shorter months.
            Repeat::Monthly => d == sd.min(days_in_month(y, m)),
            Repeat::Yearly => m == sm && (d == sd || (sm == 2 && sd == 29 && d == 28 && days_in_month(y, 2) == 28)),
        }
    }

    /// Years since the first one (for birthdays and anniversaries).
    pub fn years(&self, y: u16) -> Option<u16> {
        if self.repeat == Repeat::Yearly && y > self.date.0 {
            Some(y - self.date.0)
        } else {
            None
        }
    }
}

/// Events on a day, earliest first (all-day ones first).
pub fn on_day(events: &[Event], y: u16, m: u8, d: u8) -> Vec<usize> {
    let mut v: Vec<usize> = (0..events.len()).filter(|&i| events[i].on(y, m, d)).collect();
    v.sort_by_key(|&i| events[i].time.map(|(h, mm)| h as u32 * 60 + mm as u32 + 1).unwrap_or(0));
    v
}

/// Whose birthday it is (February 29 birthdays on February 28 in other years).
pub fn birthdays_on(list: &[(u8, u8, String)], y: u16, m: u8, d: u8) -> Vec<String> {
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    list.iter().filter(|(bm, bd, _)| (*bm, *bd) == (m, d) || (!leap && (*bm, *bd) == (2, 29) && (m, d) == (2, 28))).map(|(_, _, n)| n.clone()).collect()
}

/// What the desktop showed under the clock for a day's events (`today_lines`, without the
/// holiday, which is the days' part's).
pub fn today_lines(events: &[Event], y: u16, m: u8, d: u8, clock24: bool) -> Vec<String> {
    let mut v = Vec::new();
    for i in on_day(events, y, m, d) {
        let e = &events[i];
        let t = e.time.map(|(h, mm)| format!("{}  ", clock_text(clock24, h, mm))).unwrap_or_default();
        let years = e.years(y).map(|n| format!(" ({})", n)).unwrap_or_default();
        v.push(format!("{}{}{}", t, e.title, years));
    }
    v
}

/// `Settings::clock_text`.
pub fn clock_text(clock24: bool, h: u8, m: u8) -> String {
    if clock24 {
        format!("{:02}:{:02}", h, m)
    } else {
        let h12 = if h % 12 == 0 { 12 } else { h % 12 };
        format!("{}:{:02} {}", h12, m, if h < 12 { "AM" } else { "PM" })
    }
}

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
