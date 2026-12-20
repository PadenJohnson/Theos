//! Calendar: a month at a time with today marked, holidays, and your own events —
//! birthdays (every year), appointments with times, things that happen every week or month.
//! Events are kept in Theos storage ("Calendar.txt"); the desktop shows today's under the clock.
//! The birthdays in Contacts show too (not editable here: they belong to Contacts).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::gfx::{rgb, text_width, Canvas, Rect, Size};
use crate::parts::Val;
use crate::settings::{days_in_month, weekday, Settings, DAYS};
use crate::textfield::{TextEvent, TextField};

const INK: u32 = rgb(28, 32, 40);
const DIM: u32 = rgb(110, 116, 126);
const ACCENT: u32 = rgb(214, 64, 64);
const LONG_MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const COLORS: [u32; 6] = [rgb(46, 124, 232), rgb(214, 64, 64), rgb(30, 150, 80), rgb(150, 70, 200), rgb(230, 130, 20), rgb(90, 100, 116)];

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
    let list = Val::List(list.iter().map(|(bm, bd, n)| Val::Record(String::from("Birthday"), alloc::vec![w(*bm), w(*bd), Val::Text(n.clone())])).collect());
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

struct EventDialog {
    editing: Option<usize>,
    date: (u16, u8, u8),
    title: TextField,
    all_day: bool,
    hour: u8,
    minute: u8,
    repeat: Repeat,
    color: u8,
    remind: Remind,
}

pub enum CalAction {
    None,
    Redraw,
    /// The events changed: save this text.
    Save(String),
}

pub struct CalendarApp {
    pub events: Vec<Event>,
    /// From Contacts: (month, day, name).
    pub birthdays: Vec<(u8, u8, String)>,
    year: u16,
    month: u8,
    sel: (u16, u8, u8),
    today: (u16, u8, u8),
    dialog: Option<EventDialog>,
    last_click: Option<((u16, u8, u8), u64)>,
    loaded: bool,
    /// The event just deleted (the desktop offers to undo it).
    deleted: Option<Event>,
    /// The events file couldn't be read: it isn't written over.
    unread: bool,
}

impl CalendarApp {
    /// The event just deleted, once (the desktop then offers Undo).
    pub fn take_deleted(&mut self) -> Option<Event> {
        self.deleted.take()
    }

    /// Undo: a deleted event comes back. Returns what to save.
    pub fn restore(&mut self, e: Event) -> Option<String> {
        self.events.push(e);
        if self.unread {
            return None;
        }
        to_text(&self.events)
    }

    /// The events changed: what to save (nothing, if the file couldn't be read or made).
    fn saved(&self) -> CalAction {
        if self.unread {
            return CalAction::Redraw;
        }
        to_text(&self.events).map_or(CalAction::Redraw, CalAction::Save)
    }

    pub fn new() -> CalendarApp {
        CalendarApp { events: Vec::new(), birthdays: Vec::new(), year: 2026, month: 1, sel: (2026, 1, 1), today: (2026, 1, 1), dialog: None, last_click: None, loaded: false, deleted: None, unread: false }
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn load(&mut self, text: Option<&str>) {
        self.unread = false;
        self.events = match text.map(parse) {
            Some(Some(events)) => events,
            Some(None) => {
                kprintln!("calendar: the events file couldn't be read, so it won't be written over");
                self.unread = true;
                Vec::new()
            }
            None => Vec::new(),
        };
        self.loaded = true;
    }

    /// Opening: show this month with today chosen.
    pub fn opened(&mut self, today: (u16, u8, u8)) {
        self.today = today;
        self.year = today.0;
        self.month = today.1;
        self.sel = today;
    }

    pub fn set_today(&mut self, today: (u16, u8, u8)) {
        self.today = today;
    }

    // ---- layout ---------------------------------------------------------------------------

    fn side_w(r: Rect) -> i32 {
        (r.w / 3).clamp(240, 340)
    }
    fn grid(r: Rect) -> Rect {
        Rect::new(r.x + 12, r.y + 98, r.w - Self::side_w(r) - 24, r.h - 110)
    }
    fn nav(r: Rect) -> [Rect; 3] {
        let x = r.x + r.w - Self::side_w(r) - 12;
        [Rect::new(x - 90 - 10 - 40 - 6 - 40, r.y + 16, 40, 38), Rect::new(x - 90 - 10 - 40, r.y + 16, 40, 38), Rect::new(x - 90, r.y + 16, 90, 38)]
    }
    fn cell(r: Rect, i: usize) -> Rect {
        let g = Self::grid(r);
        let (cw, ch) = (g.w / 7, g.h / 6);
        Rect::new(g.x + (i % 7) as i32 * cw, g.y + (i / 7) as i32 * ch, cw, ch)
    }
    /// Grid index -> date (cells before the 1st show the previous month, after the end the next).
    fn date_at(&self, i: usize) -> (u16, u8, u8) {
        let first = weekday(self.year, self.month, 1);
        let day = i as i32 - first as i32 + 1;
        let dim = days_in_month(self.year, self.month) as i32;
        if day < 1 {
            let (py, pm) = if self.month == 1 { (self.year - 1, 12) } else { (self.year, self.month - 1) };
            (py, pm, (days_in_month(py, pm) as i32 + day) as u8)
        } else if day > dim {
            let (ny, nm) = if self.month == 12 { (self.year + 1, 1) } else { (self.year, self.month + 1) };
            (ny, nm, (day - dim) as u8)
        } else {
            (self.year, self.month, day as u8)
        }
    }
    fn add_btn(r: Rect) -> Rect {
        let x = r.x + r.w - Self::side_w(r);
        Rect::new(x + 16, r.y + r.h - 56, Self::side_w(r) - 32, 42)
    }
    fn agenda_row(r: Rect, k: usize) -> Rect {
        let x = r.x + r.w - Self::side_w(r);
        Rect::new(x + 12, r.y + 110 + k as i32 * 58, Self::side_w(r) - 24, 52)
    }

    fn dlg(r: Rect) -> Rect {
        let w = 560.min(r.w - 40);
        let h = 470.min(r.h - 8);
        Rect::new(r.x + (r.w - w) / 2, r.y + (r.h - h) / 2, w, h)
    }
    /// Dialog controls: title, all-day, hour -/+, minute -/+, 4 repeats, 6 colours, Save,
    /// Delete, Cancel, then 5 reminder choices.
    fn dlg_parts(r: Rect) -> Vec<Rect> {
        let d = Self::dlg(r);
        let x = d.x + 130;
        let mut v = Vec::from([
            Rect::new(d.x + 24, d.y + 84, d.w - 48, 38),
            Rect::new(x, d.y + 140, 110, 36),
            Rect::new(x + 124, d.y + 140, 36, 36),
            Rect::new(x + 224, d.y + 140, 36, 36),
            Rect::new(x + 276, d.y + 140, 36, 36),
            Rect::new(x + 356, d.y + 140, 36, 36),
        ]);
        for k in 0..4 {
            v.push(Rect::new(x + (k % 2) as i32 * 186, d.y + 196 + (k / 2) as i32 * 44, 176, 36));
        }
        for k in 0..6 {
            v.push(Rect::new(x + k as i32 * 44, d.y + 344, 34, 34));
        }
        v.push(Rect::new(d.x + d.w - 24 - 110, d.y + d.h - 58, 110, 40));
        v.push(Rect::new(d.x + 24, d.y + d.h - 58, 100, 40));
        v.push(Rect::new(d.x + d.w - 24 - 110 - 10 - 100, d.y + d.h - 58, 100, 40));
        let bw = ((d.x + d.w - 24 - x) - 4 * 6) / 5;
        for k in 0..5 {
            v.push(Rect::new(x + k as i32 * (bw + 6), d.y + 294, bw, 36));
        }
        v
    }

    fn button(c: &mut Canvas, b: Rect, label: &str, on: bool, color: u32) {
        c.round_rect(b.x, b.y, b.w, b.h, 8, if on { color } else { rgb(236, 238, 243) });
        c.text_centered(b.x + b.w / 2, b.y + b.h / 2 - 9, label, Size::Small, true, if on { rgb(255, 255, 255) } else { INK });
    }

    fn time_text(s: &Settings, h: u8, m: u8) -> String {
        s.clock_text(h, m)
    }

    pub fn draw(&self, c: &mut Canvas, r: Rect, s: &Settings) {
        c.fill_rect(r.x, r.y, r.w, r.h, rgb(250, 250, 252));
        // Month title and navigation.
        let title = format!("{} {}", LONG_MONTHS[self.month as usize - 1], self.year);
        c.text(r.x + 22, r.y + 20, &title, Size::Large, true, INK);
        let [prev, next, today] = Self::nav(r);
        Self::button(c, prev, "<", false, ACCENT);
        Self::button(c, next, ">", false, ACCENT);
        Self::button(c, today, "Today", false, ACCENT);
        let g = Self::grid(r);
        let cw = g.w / 7;
        for (k, name) in DAYS.iter().enumerate() {
            c.text_centered(g.x + k as i32 * cw + cw / 2, r.y + 72, &name[..3], Size::Small, true, if k == 0 || k == 6 { ACCENT } else { DIM });
        }
        // Days.
        for i in 0..42 {
            let cr = Self::cell(r, i);
            let date = self.date_at(i);
            let this_month = date.1 == self.month;
            let sel = date == self.sel;
            c.fill_rect(cr.x, cr.y, cr.w, cr.h, if sel { rgb(228, 236, 250) } else if this_month { rgb(255, 255, 255) } else { rgb(246, 247, 249) });
            c.fill_rect(cr.x, cr.y, cr.w, 1, rgb(226, 229, 235));
            c.fill_rect(cr.x, cr.y, 1, cr.h, rgb(226, 229, 235));
            let num = format!("{}", date.2);
            let nx = cr.x + 10;
            if date == self.today {
                c.circle(nx + 10, cr.y + 16, 13, ACCENT);
                c.text_centered(nx + 10, cr.y + 8, &num, Size::Small, true, rgb(255, 255, 255));
            } else {
                c.text(nx + 10 - text_width(&num, Size::Small, true) / 2, cr.y + 8, &num, Size::Small, true, if this_month { INK } else { rgb(170, 175, 185) });
            }
            // The moon's new, quarter and full on their days (on the town's clock, else UTC).
            if let Some(q) = crate::places::moon_event_on(s.place, date.0, date.1, date.2) {
                let (mx, my, rr) = (cr.x + cr.w - 16, cr.y + 16, 7);
                let dark = rgb(70, 78, 96);
                match q {
                    0 => c.circle(mx, my, rr, dark),
                    2 => {
                        c.circle(mx, my, rr, dark);
                        c.circle(mx, my, rr - 1, rgb(255, 236, 160));
                    }
                    _ => {
                        // A half: the lit half right for the first quarter, left for the last.
                        c.circle(mx, my, rr, dark);
                        c.circle(mx, my, rr - 1, rgb(255, 236, 160));
                        let x0 = if q == 1 { mx - rr } else { mx };
                        c.fill_rect(x0, my - rr, rr, 2 * rr + 1, if sel { rgb(228, 236, 250) } else if this_month { rgb(255, 255, 255) } else { rgb(246, 247, 249) });
                        c.circle(mx, my, 1, dark);
                    }
                }
            }
            // Chips: the holiday, then events, as many as fit.
            let mut y = cr.y + 34;
            let room = |y: i32| y + 18 <= cr.y + cr.h - 2;
            let mut chips: Vec<(String, u32)> = Vec::new();
            if let Some(h) = holiday(date.0, date.1, date.2) {
                chips.push((String::from(h), rgb(200, 60, 60)));
            }
            for name in birthdays_on(&self.birthdays, date.0, date.1, date.2) {
                chips.push((format!("{}'s birthday", name), rgb(220, 80, 150)));
            }
            for ei in on_day(&self.events, date.0, date.1, date.2) {
                let e = &self.events[ei];
                chips.push((e.title.clone(), COLORS[e.color as usize % COLORS.len()]));
            }
            let fit = (0..chips.len()).take_while(|&k| room(y + k as i32 * 20)).count();
            for (k, (t, col)) in chips.iter().enumerate().take(fit) {
                let more = chips.len() - fit;
                if k + 1 == fit && more > 0 {
                    c.text(cr.x + 8, y, &format!("+{} more", more + 1), Size::Small, false, DIM);
                    break;
                }
                c.round_rect(cr.x + 4, y, cr.w - 8, 18, 4, crate::gfx::mix(*col, 0xFF_FFFF, 200));
                c.fill_rect(cr.x + 4, y, 3, 18, *col);
                let t = crate::photos::ellipsize(t, cr.w - 18, Size::Small, false);
                c.text(cr.x + 10, y + 1, &t, Size::Small, false, INK);
                y += 20;
            }
        }
        // The chosen day.
        let sw = Self::side_w(r);
        let sx = r.x + r.w - sw;
        c.fill_rect(sx, r.y, sw, r.h, rgb(242, 244, 248));
        c.fill_rect(sx, r.y, 1, r.h, rgb(220, 224, 232));
        let (y, m, d) = self.sel;
        c.text(sx + 18, r.y + 22, DAYS[weekday(y, m, d)], Size::Medium, true, INK);
        c.text(sx + 18, r.y + 52, &format!("{} {}, {}", LONG_MONTHS[m as usize - 1], d, y), Size::Small, false, DIM);
        if let Some((sun, moon)) = crate::places::sky_lines(s, s.place, y, m, d) {
            c.text(sx + 18, r.y + 74, &crate::photos::ellipsize(&sun, sw - 30, Size::Small, false), Size::Small, false, DIM);
            c.text(sx + 18, r.y + 94, &crate::photos::ellipsize(&moon, sw - 30, Size::Small, false), Size::Small, false, DIM);
        }
        let mut k = 0;
        if let Some(h) = holiday(y, m, d) {
            let ar = Self::agenda_row(r, k);
            c.round_rect(ar.x, ar.y, ar.w, ar.h, 8, rgb(255, 255, 255));
            c.fill_rect(ar.x, ar.y + 8, 4, ar.h - 16, rgb(200, 60, 60));
            c.text(ar.x + 14, ar.y + 8, "Holiday", Size::Small, false, DIM);
            c.text(ar.x + 14, ar.y + 27, &h, Size::Small, true, INK);
            k += 1;
        }
        let list = on_day(&self.events, y, m, d);
        for &ei in &list {
            let ar = Self::agenda_row(r, k);
            if ar.y + ar.h > Self::add_btn(r).y - 6 {
                break;
            }
            let e = &self.events[ei];
            c.round_rect(ar.x, ar.y, ar.w, ar.h, 8, rgb(255, 255, 255));
            c.fill_rect(ar.x, ar.y + 8, 4, ar.h - 16, COLORS[e.color as usize % COLORS.len()]);
            let when = match e.time {
                Some((h, mm)) => Self::time_text(s, h, mm),
                None => String::from("All day"),
            };
            let extra = match (e.repeat, e.years(y)) {
                (Repeat::Yearly, Some(n)) => format!("  -  {} year{}", n, if n == 1 { "" } else { "s" }),
                (Repeat::Never, _) => String::new(),
                (r, _) => format!("  -  {}", r.name().to_lowercase()),
            };
            c.text(ar.x + 14, ar.y + 8, &format!("{}{}", when, extra), Size::Small, false, DIM);
            c.text(ar.x + 14, ar.y + 27, &crate::photos::ellipsize(&e.title, ar.w - 24, Size::Small, true), Size::Small, true, INK);
            k += 1;
        }
        // Birthdays from Contacts (after the events, which can be clicked).
        for name in birthdays_on(&self.birthdays, y, m, d) {
            let ar = Self::agenda_row(r, k);
            if ar.y + ar.h > Self::add_btn(r).y - 6 {
                break;
            }
            c.round_rect(ar.x, ar.y, ar.w, ar.h, 8, rgb(255, 255, 255));
            c.fill_rect(ar.x, ar.y + 8, 4, ar.h - 16, rgb(220, 80, 150));
            c.text(ar.x + 14, ar.y + 8, "Birthday (from Contacts)", Size::Small, false, DIM);
            c.text(ar.x + 14, ar.y + 27, &crate::photos::ellipsize(&name, ar.w - 24, Size::Small, true), Size::Small, true, INK);
            k += 1;
        }
        if k == 0 {
            c.text(sx + 18, r.y + 116, "Nothing on this day.", Size::Small, false, DIM);
        }
        Self::button(c, Self::add_btn(r), "Add an event", true, ACCENT);
        // Event dialog.
        if let Some(dl) = &self.dialog {
            c.fill_rect_alpha(r.x, r.y, r.w, r.h, 0, 110);
            let d = Self::dlg(r);
            c.shadow(d.x, d.y + 6, d.w, d.h, 14, 22, 100);
            c.round_rect(d.x, d.y, d.w, d.h, 14, rgb(255, 255, 255));
            let (y, m, dd) = dl.date;
            let head = if dl.editing.is_some() { "Change event" } else { "New event" };
            c.text(d.x + 24, d.y + 20, head, Size::Medium, true, INK);
            c.text(d.x + 24, d.y + 52, &format!("{}, {} {}, {}", DAYS[weekday(y, m, dd)], LONG_MONTHS[m as usize - 1], dd, y), Size::Small, false, DIM);
            let p = Self::dlg_parts(r);
            dl.title.draw(c, p[0]);
            if dl.title.text.is_empty() {
                c.text(p[0].x + 12, p[0].y + 11, "What is it? (for example: Tom's birthday)", Size::Small, false, rgb(160, 166, 176));
            }
            c.text(d.x + 24, p[1].y + 9, "Time", Size::Small, true, INK);
            Self::button(c, p[1], "All day", dl.all_day, ACCENT);
            if !dl.all_day {
                Self::button(c, p[2], "-", false, ACCENT);
                let t = Self::time_text(s, dl.hour, dl.minute);
                c.text_centered(p[2].x + 82, p[2].y + 9, &t, Size::Small, true, INK);
                Self::button(c, p[3], "+", false, ACCENT);
                Self::button(c, p[4], "-15", false, ACCENT);
                Self::button(c, p[5], "+15", false, ACCENT);
            } else {
                c.text(p[2].x, p[2].y + 9, "(no set time)", Size::Small, false, DIM);
            }
            c.text(d.x + 24, p[6].y + 9, "Happens", Size::Small, true, INK);
            for (k, rp) in Repeat::ALL.iter().enumerate() {
                Self::button(c, p[6 + k], rp.name(), dl.repeat == *rp, ACCENT);
            }
            c.text(d.x + 24, p[19].y + 9, "Remind me", Size::Small, true, INK);
            for (k, rm) in Remind::ALL.iter().enumerate() {
                let label = if *rm == Remind::OnTime && dl.all_day { "Morning" } else { rm.label() };
                Self::button(c, p[19 + k], label, dl.remind == *rm, ACCENT);
            }
            c.text(d.x + 24, p[10].y + 8, "Colour", Size::Small, true, INK);
            for k in 0..6 {
                let b = p[10 + k];
                if dl.color as usize == k {
                    c.round_rect(b.x - 3, b.y - 3, b.w + 6, b.h + 6, 9, INK);
                }
                c.round_rect(b.x, b.y, b.w, b.h, 7, COLORS[k]);
            }
            Self::button(c, p[16], "Save", true, ACCENT);
            if dl.editing.is_some() {
                Self::button(c, p[17], "Delete", false, ACCENT);
            }
            Self::button(c, p[18], "Cancel", false, ACCENT);
            dl.title.draw_menu(c, p[0]);
        }
    }

    fn open_dialog(&mut self, editing: Option<usize>, date: (u16, u8, u8)) {
        let d = match editing {
            Some(i) => {
                let e = &self.events[i];
                EventDialog { editing, date: e.date, title: TextField::any(&e.title, 80, false), all_day: e.time.is_none(), hour: e.time.map(|t| t.0).unwrap_or(9), minute: e.time.map(|t| t.1).unwrap_or(0), repeat: e.repeat, color: e.color, remind: e.remind }
            }
            None => EventDialog { editing, date, title: TextField::any("", 80, false), all_day: true, hour: 9, minute: 0, repeat: Repeat::Never, color: 0, remind: Remind::OnTime },
        };
        self.dialog = Some(d);
    }

    fn save_dialog(&mut self) -> CalAction {
        let Some(d) = self.dialog.take() else { return CalAction::None };
        let title = String::from(d.title.text.trim());
        if title.is_empty() {
            self.dialog = Some(d);
            return CalAction::Redraw;
        }
        let ev = Event { date: d.date, time: if d.all_day { None } else { Some((d.hour, d.minute)) }, repeat: d.repeat, color: d.color, title, remind: d.remind };
        match d.editing {
            Some(i) if i < self.events.len() => self.events[i] = ev,
            _ => self.events.push(ev),
        }
        self.saved()
    }

    fn shift_month(&mut self, delta: i32) {
        let mi = self.year as i32 * 12 + self.month as i32 - 1 + delta;
        self.year = (mi / 12).clamp(1900, 2200) as u16;
        self.month = (mi % 12 + 1) as u8;
        let d = self.sel.2.min(days_in_month(self.year, self.month));
        self.sel = (self.year, self.month, d);
    }

    fn select(&mut self, date: (u16, u8, u8)) {
        self.sel = date;
        self.year = date.0;
        self.month = date.1;
    }

    pub fn on_press(&mut self, x: i32, y: i32, r: Rect, now: u64) -> CalAction {
        if let Some(d) = &mut self.dialog {
            let p = Self::dlg_parts(r);
            let hit = |k: usize| p[k].contains(x, y);
            if hit(1) {
                d.all_day = !d.all_day;
            } else if !d.all_day && hit(2) {
                d.hour = (d.hour + 23) % 24;
            } else if !d.all_day && hit(3) {
                d.hour = (d.hour + 1) % 24;
            } else if !d.all_day && hit(4) {
                let t = (d.hour as i32 * 60 + d.minute as i32 - 15).rem_euclid(1440);
                d.hour = (t / 60) as u8;
                d.minute = (t % 60) as u8;
            } else if !d.all_day && hit(5) {
                let t = (d.hour as i32 * 60 + d.minute as i32 + 15).rem_euclid(1440);
                d.hour = (t / 60) as u8;
                d.minute = (t % 60) as u8;
            } else if let Some(k) = (0..4).find(|&k| hit(6 + k)) {
                d.repeat = Repeat::ALL[k];
            } else if let Some(k) = (0..6).find(|&k| hit(10 + k)) {
                d.color = k as u8;
            } else if let Some(k) = (0..5).find(|&k| hit(19 + k)) {
                d.remind = Remind::ALL[k];
            } else if hit(16) {
                return self.save_dialog();
            } else if hit(17) && d.editing.is_some() {
                let i = d.editing.unwrap();
                self.dialog = None;
                if i < self.events.len() {
                    self.deleted = Some(self.events.remove(i));
                }
                return self.saved();
            } else if hit(18) {
                self.dialog = None;
            }
            return CalAction::Redraw;
        }
        let [prev, next, today] = Self::nav(r);
        if prev.contains(x, y) {
            self.shift_month(-1);
            return CalAction::Redraw;
        }
        if next.contains(x, y) {
            self.shift_month(1);
            return CalAction::Redraw;
        }
        if today.contains(x, y) {
            let t = self.today;
            self.select(t);
            return CalAction::Redraw;
        }
        if Self::add_btn(r).contains(x, y) {
            let s = self.sel;
            self.open_dialog(None, s);
            return CalAction::Redraw;
        }
        for i in 0..42 {
            if Self::cell(r, i).contains(x, y) {
                let date = self.date_at(i);
                let double = matches!(self.last_click, Some((dd, t)) if dd == date && crate::clicks::double(t, now));
                self.last_click = Some((date, now));
                self.select(date);
                if double {
                    self.open_dialog(None, date);
                }
                return CalAction::Redraw;
            }
        }
        // An event in the day list.
        let (y0, m0, d0) = self.sel;
        let offset = if holiday(y0, m0, d0).is_some() { 1 } else { 0 };
        let list = on_day(&self.events, y0, m0, d0);
        for (k, &ei) in list.iter().enumerate() {
            if Self::agenda_row(r, k + offset).contains(x, y) {
                self.open_dialog(Some(ei), self.sel);
                return CalAction::Redraw;
            }
        }
        CalAction::None
    }

    pub fn on_wheel(&mut self, delta: i8) -> bool {
        self.shift_month(if delta > 0 { 1 } else { -1 });
        true
    }

    /// None = not handled (Esc closes the window).
    pub fn on_key(&mut self, sc: u8) -> Option<CalAction> {
        if let Some(d) = &mut self.dialog {
            return Some(match d.title.on_key(sc) {
                TextEvent::Submit => self.save_dialog(),
                TextEvent::Cancel => {
                    self.dialog = None;
                    CalAction::Redraw
                }
                TextEvent::Changed => CalAction::Redraw,
                TextEvent::None => CalAction::None,
            });
        }
        if sc & 0x80 != 0 {
            return Some(CalAction::None);
        }
        let (y, m, d) = self.sel;
        let step = |days: i64| -> (u16, u8, u8) {
            // Walk day by day (short distances only).
            let (mut y, mut m, mut d) = (y, m, d as i64);
            d += days;
            while d < 1 {
                if m == 1 {
                    y -= 1;
                    m = 12;
                } else {
                    m -= 1;
                }
                d += days_in_month(y, m) as i64;
            }
            while d > days_in_month(y, m) as i64 {
                d -= days_in_month(y, m) as i64;
                if m == 12 {
                    y += 1;
                    m = 1;
                } else {
                    m += 1;
                }
            }
            (y, m, d as u8)
        };
        match sc {
            0x4B => self.select(step(-1)),
            0x4D => self.select(step(1)),
            0x48 => self.select(step(-7)),
            0x50 => self.select(step(7)),
            0x49 => self.shift_month(-1),
            0x51 => self.shift_month(1),
            0x14 => {
                let t = self.today;
                self.select(t);
            }
            0x1C => {
                let s = self.sel;
                self.open_dialog(None, s);
            }
            0x01 => return None,
            _ => return Some(CalAction::None),
        }
        Some(CalAction::Redraw)
    }
}
