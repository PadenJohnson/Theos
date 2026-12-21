//! The Calendar's events, as the desktop reads them ("Calendar.txt", each person's own): it
//! shows today's under the clock and rings their reminders. The Calendar app itself is
//! written in Bravo (`apps/bravo/calendar_app.bravo`); both read and write the file with the
//! kernel's part in Bravo, `parts/calendar.bravo`.

use alloc::string::String;
use alloc::vec::Vec;

use crate::parts::Val;
use crate::settings::Settings;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repeat {
    Never,
    Weekly,
    Monthly,
    Yearly,
}

impl Repeat {
    const ALL: [Repeat; 4] = [Repeat::Never, Repeat::Weekly, Repeat::Monthly, Repeat::Yearly];
    fn name(self) -> &'static str {
        match self {
            Repeat::Never => "Just once",
            Repeat::Weekly => "Every week",
            Repeat::Monthly => "Every month",
            Repeat::Yearly => "Every year",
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

// The events file, which days an event falls on, the reminders due, the lines under the
// clock and whose birthday it is are the kernel's part in Bravo `parts/calendar.bravo`, which
// the Calendar app asks too (`call::PART`).

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask("calendar", function, args)
}

fn w(n: impl Into<i64>) -> Val {
    Val::Whole(n.into())
}

fn event_val(e: &Event) -> Val {
    let (h, m) = e.time.unwrap_or((0, 0));
    let often = Repeat::ALL.iter().position(|&r| r == e.repeat).unwrap_or(0);
    let remind = Remind::ALL.iter().position(|&r| r == e.remind).unwrap_or(0);
    Val::Record(
        String::from("Event"),
        alloc::vec![w(e.date.0), w(e.date.1), w(e.date.2), Val::Truth(e.time.is_some()), w(h), w(m), w(often as i64), w(e.color), Val::Text(e.title.clone()), w(remind as i64)],
    )
}

fn events_val(events: &[Event]) -> Val {
    Val::List(events.iter().map(event_val).collect())
}

fn day_args(events: &[Event], y: u16, m: u8, d: u8) -> Vec<Val> {
    alloc::vec![events_val(events), w(y), w(m), w(d)]
}

/// Minutes since a fixed day, for comparing moments.
pub fn abs_minutes(date: (u16, u8, u8), h: u8, m: u8) -> i64 {
    ask("abs_minutes", alloc::vec![w(date.0), w(date.1), w(date.2), w(h), w(m)]).map_or(0, |v| v.whole())
}

/// Reminders that are due now: their moment has come within the last hour (so one missed
/// while the computer was off still shows when it starts), and hasn't been shown (`shown`).
pub fn due(events: &[Event], today: (u16, u8, u8), h: u8, m: u8, shown: &[String]) -> Vec<Due> {
    if !events.iter().any(|e| e.remind != Remind::Off) {
        return Vec::new();
    }
    let mut args = day_args(events, today.0, today.1, today.2);
    args.extend([w(h), w(m), Val::of_texts(shown)]);
    let Some(v) = ask("due", args) else { return Vec::new() };
    v.items()
        .iter()
        .map(|x| {
            let n = |k: usize| x.field(k).whole();
            Due { key: x.field(0).text(), title: x.field(1).text(), date: (n(2) as u16, n(3) as u8, n(4) as u8), time: x.field(5).truth().then_some((n(6) as u8, n(7) as u8)) }
        })
        .collect()
}

/// "2026-11-21|14:30|yearly|1|Tom's birthday" per line ("-" for no time). The colour can
/// carry the reminder after a semicolon ("1;2"); without one, timed events remind at their
/// time and all-day ones don't.
/// (None: it couldn't be read, so it mustn't be written over.)
pub fn parse(text: &str) -> Option<Vec<Event>> {
    let v = ask("read_events", alloc::vec![Val::Text(String::from(text))])?;
    Some(v.items()
        .iter()
        .map(|e| {
            let n = |k: usize| e.field(k).whole();
            Event {
                date: (n(0) as u16, n(1) as u8, n(2) as u8),
                time: e.field(3).truth().then_some((n(4) as u8, n(5) as u8)),
                repeat: Repeat::ALL[n(6).clamp(0, 3) as usize],
                color: n(7).clamp(0, 5) as u8,
                title: e.field(8).text(),
                remind: Remind::ALL[n(9).clamp(0, 4) as usize],
            }
        })
        .collect())
}

/// The events file's text (None: it couldn't be made, so it mustn't be saved).
pub fn to_text(events: &[Event]) -> Option<String> {
    let t = ask("events_text", alloc::vec![events_val(events)]);
    if t.is_none() {
        kprintln!("calendar: the events file couldn't be made, so it isn't saved");
    }
    t.map(|v| v.text())
}

impl Event {
    /// Years since the first one (for birthdays and anniversaries).
    fn years(&self, y: u16) -> Option<u16> {
        ask("years", alloc::vec![event_val(self), w(y)]).and_then(|v| v.maybe()).map(|n| n as u16)
    }
}

/// Events on a day, earliest first (all-day ones first).
pub fn on_day(events: &[Event], y: u16, m: u8, d: u8) -> Vec<usize> {
    if events.is_empty() {
        return Vec::new();
    }
    ask("on_day", day_args(events, y, m, d)).map_or_else(Vec::new, |v| v.wholes().into_iter().filter(|&k| k >= 0 && (k as usize) < events.len()).map(|k| k as usize).collect())
}

/// Holidays and special days, in the country of the town chosen (Settings > Date & time;
/// the United States's when none is): `holidays.rs`.
pub fn holiday(y: u16, m: u8, d: u8) -> Option<String> {
    crate::holidays::holiday(y, m, d)
}

/// Whose birthday it is (February 29 birthdays on February 28 in other years).
pub fn birthdays_on(list: &[(u8, u8, String)], y: u16, m: u8, d: u8) -> Vec<String> {
    if list.is_empty() {
        return Vec::new();
    }
    let list = Val::List(list.iter().map(|(bm, bd, n)| Val::Record(String::from("BornOn"), alloc::vec![w(*bm), w(*bd), Val::Text(n.clone())])).collect());
    ask("birthdays_on", alloc::vec![list, w(y), w(m), w(d)]).map_or_else(Vec::new, |v| v.texts())
}

/// What the desktop shows under the clock for today.
pub fn today_lines(events: &[Event], y: u16, m: u8, d: u8, s: &Settings) -> Vec<String> {
    let mut v = Vec::new();
    if let Some(h) = holiday(y, m, d) {
        v.push(h);
    }
    if !events.is_empty() {
        let mut args = day_args(events, y, m, d);
        args.push(Val::Truth(s.clock24));
        v.extend(ask("day_lines", args).map_or_else(Vec::new, |l| l.texts()));
    }
    v
}

/// The events and birthdays, as the desktop keeps them for the lines under the clock and the
/// reminders.
pub struct CalendarApp {
    pub events: Vec<Event>,
    /// From Contacts: (month, day, name).
    pub birthdays: Vec<(u8, u8, String)>,
    loaded: bool,
}

impl CalendarApp {
    pub fn new() -> CalendarApp {
        CalendarApp { events: Vec::new(), birthdays: Vec::new(), loaded: false }
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Calendar.txt read (nothing, or one that couldn't be read: no events).
    pub fn load(&mut self, text: Option<&str>) {
        self.events = match text.map(parse) {
            Some(Some(events)) => events,
            Some(None) => {
                kprintln!("calendar: the events file couldn't be read");
                Vec::new()
            }
            None => Vec::new(),
        };
        self.loaded = true;
    }
}
