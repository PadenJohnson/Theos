//! How Theos feels, measured where it runs: how long a picture takes to draw and to send
//! while something changes on the screen, how long a key, a click or a move of the pointer
//! waits for the picture that shows it, and how long one turn of the main loop takes (while
//! it's busy, nothing else is looked at: its longest turn is the longest Theos didn't
//! answer).
//!
//! Said in the log once a minute when there was anything to say, in Settings > This PC, and
//! by "Check this computer". So a change that's meant to make Theos quicker to use can be
//! judged on the computer it's used on, not only in the test machine.
//!
//! What it keeps is small and fixed: for each of the three, the last 256 times (their
//! middle one is "usually"), the longest, how many there were and how many were longer than
//! a person would notice, since Theos started and in the minute under way. Nothing is
//! measured that the main loop doesn't already know the time of.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::sync::Mutex;

const KEPT: usize = 256;

/// A picture later than this is one that missed the screen's next showing (60 a second).
pub const A_REFRESH_US: u32 = 16_667;
/// A key or a click that waits longer than this for its picture is felt as a wait.
pub const FELT_US: u32 = 100_000;

/// The times of one kind of thing, in microseconds.
#[derive(Clone, Copy)]
struct Times {
    last: [u32; KEPT],
    at: usize,
    count: u64,
    longest: u32,
    late: u64,
    /// The same for the minute under way.
    minute: u32,
    minute_longest: u32,
    minute_late: u32,
    /// Longer than this is late.
    limit: u32,
}

impl Times {
    const fn new(limit: u32) -> Times {
        Times { last: [0; KEPT], at: 0, count: 0, longest: 0, late: 0, minute: 0, minute_longest: 0, minute_late: 0, limit }
    }

    fn add(&mut self, us: u64) {
        let us = us.min(u32::MAX as u64) as u32;
        self.last[self.at] = us;
        self.at = (self.at + 1) % KEPT;
        self.count += 1;
        self.minute = self.minute.saturating_add(1);
        self.longest = self.longest.max(us);
        self.minute_longest = self.minute_longest.max(us);
        if us > self.limit {
            self.late += 1;
            self.minute_late = self.minute_late.saturating_add(1);
        }
    }

    /// The middle one of the last `many` (at most 256; 0 with none).
    fn usual(&self, many: u64) -> u32 {
        let n = many.min(self.count).min(KEPT as u64) as usize;
        if n == 0 {
            return 0;
        }
        let mut v: Vec<u32> = (0..n).map(|k| self.last[(self.at + KEPT - 1 - k) % KEPT]).collect();
        v.sort_unstable();
        v[n / 2]
    }

    fn new_minute(&mut self) {
        (self.minute, self.minute_longest, self.minute_late) = (0, 0, 0);
    }
}

/// What a turn of the main loop went on: the things it did, by name, and how long each
/// took in all (a turn does a dozen kinds of thing; one met twice is added up).
#[derive(Clone, Copy)]
struct Doing {
    /// What's being done now, and since when (microseconds; 0: between turns).
    what: &'static str,
    since: u64,
    spent: [(&'static str, u32); SPENT],
    n: usize,
}

/// (The main loop and the desktop have some three dozen names between them. One more than
/// there's room for would be counted as "other things", never under another's name: with
/// room for 24, on the first day, everything from the twenty-fourth name on was added to
/// it, and a slow picture was said to have gone on the Family Pack.)
const SPENT: usize = 48;
const OTHER: &str = "other things";

impl Doing {
    /// The time up to `now` goes to what was being done.
    fn close(&mut self, now: u64) {
        if self.since == 0 {
            return;
        }
        let us = now.saturating_sub(self.since).min(u32::MAX as u64) as u32;
        match self.spent[..self.n].iter_mut().find(|s| s.0 == self.what) {
            Some(s) => s.1 = s.1.saturating_add(us),
            None if self.n < SPENT - 1 => {
                self.spent[self.n] = (self.what, us);
                self.n += 1;
            }
            // (More kinds than there's room for: the last place is for all the rest.)
            None => {
                if self.n < SPENT {
                    self.spent[SPENT - 1] = (OTHER, 0);
                    self.n = SPENT;
                }
                self.spent[SPENT - 1].1 = self.spent[SPENT - 1].1.saturating_add(us);
            }
        }
        self.since = now;
    }

    /// What took longest this turn, and how long.
    fn most(&self) -> (&'static str, u32) {
        self.spent[..self.n].iter().copied().max_by_key(|s| s.1).unwrap_or(("", 0))
    }
}

/// The longest turn of a stretch of time: how long, and what most of it went on.
#[derive(Clone, Copy)]
struct Worst {
    us: u32,
    what: &'static str,
    what_us: u32,
}

impl Worst {
    const NONE: Worst = Worst { us: 0, what: "", what_us: 0 };

    /// What most of it went on: ", 1180 ms of it on reading aloud" (nothing where there's
    /// no name).
    fn on(&self) -> String {
        if self.what.is_empty() || self.what_us == 0 {
            String::new()
        } else {
            format!(", {} of it on {}", ms(self.what_us), self.what)
        }
    }

    /// "1240 ms, 1180 ms of it on reading aloud".
    fn words(&self) -> String {
        format!("{}{}", ms(self.us), self.on())
    }
}

struct Feel {
    doing: Doing,
    /// The longest turn since Theos started, and of the minute under way.
    worst: Worst,
    minute_worst: Worst,
    /// How many long turns have been said in the log this minute (`SAID_A_MINUTE` at most).
    minute_said: u8,
    /// A picture: drawing it and sending it, together.
    picture: Times,
    /// Something done with the keys, the pointer or a touch, until its picture (or the
    /// pointer in its new place) was on the screen.
    waited: Times,
    /// A turn of the main loop that had something to do.
    turn: Times,
    /// An app that runs separately, from being started to its first picture.
    opened: Times,
    /// A search (the names looked through for what was typed).
    searched: Times,
    /// What drawing and sending took in all (microseconds), since start and this minute.
    drawing: u64,
    sending: u64,
    minute_drawing: u64,
    minute_sending: u64,
}

static FEEL: Mutex<Feel> = Mutex::new(Feel {
    doing: Doing { what: "", since: 0, spent: [("", 0); SPENT], n: 0 },
    worst: Worst::NONE,
    minute_worst: Worst::NONE,
    minute_said: 0,
    picture: Times::new(A_REFRESH_US),
    waited: Times::new(FELT_US),
    turn: Times::new(FELT_US),
    opened: Times::new(1_000_000),
    searched: Times::new(FELT_US),
    drawing: 0,
    sending: 0,
    minute_drawing: 0,
    minute_sending: 0,
});

/// A picture was drawn in `draw` microseconds and sent to the screens in `send`.
pub fn picture(draw: u64, send: u64) {
    let mut f = FEEL.lock();
    f.picture.add(draw + send);
    f.drawing += draw;
    f.sending += send;
    f.minute_drawing += draw;
    f.minute_sending += send;
}

/// Something done with the keys, the pointer or a touch waited so long for the screen to
/// show it.
pub fn waited(us: u64) {
    if SLEPT.load(core::sync::atomic::Ordering::Relaxed) {
        return;
    }
    FEEL.lock().waited.add(us);
}

/// The computer slept (or was put aside and brought back) during the turn under way: how
/// long it took says nothing of how Theos feels, and isn't counted.
static SLEPT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

pub fn slept() {
    SLEPT.store(true, core::sync::atomic::Ordering::Relaxed);
}

/// From now on the main loop is doing `what` (until it says it's doing something else, or
/// the turn is over): so that a turn that took long can be said to have gone on that. The
/// names are things, to follow "on": "USB devices", "drawing". Only the main loop's own
/// core says this; a name costs a look at the clock.
pub fn doing(what: &'static str) {
    let now = crate::cpu::now_us();
    let mut f = FEEL.lock();
    f.doing.close(now);
    f.doing.what = what;
    f.doing.since = now;
}

/// So many long turns are said in the log as they happen, each minute; the rest are in the
/// minute's count.
const SAID_A_MINUTE: u8 = 12;

/// A turn of the main loop took so long. One that a person would feel (longer than a tenth
/// of a second) comes back as words for the log, with what most of it went on: on the
/// computer where it happened, that's what there is to go by.
pub fn turn(us: u64) -> Option<String> {
    let mut f = FEEL.lock();
    f.doing.close(crate::cpu::now_us());
    let (what, what_us) = f.doing.most();
    f.doing.n = 0;
    f.doing.since = 0;
    if SLEPT.swap(false, core::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let w = Worst { us: us.min(u32::MAX as u64) as u32, what, what_us };
    if w.us > f.worst.us {
        f.worst = w;
    }
    if w.us > f.minute_worst.us {
        f.minute_worst = w;
    }
    f.turn.add(us);
    if w.us <= FELT_US || f.minute_said >= SAID_A_MINUTE {
        return None;
    }
    f.minute_said += 1;
    Some(format!("busy for {} without looking at the keys or the pointer{}{}", ms(w.us), w.on(), if f.minute_said == SAID_A_MINUTE { " (no more of these are said this minute)" } else { "" }))
}

/// An app that runs separately showed its first picture so long after it was started.
pub fn opened(us: u64) {
    FEEL.lock().opened.add(us);
}

/// A search took so long (once for each key typed into a search box).
pub fn searched(us: u64) {
    FEEL.lock().searched.add(us);
}

/// Microseconds as "3.4 ms" (under ten), "34 ms", or "3.4 s" (from ten seconds on).
fn ms(us: u32) -> String {
    if us < 10_000 {
        format!("{}.{} ms", us / 1000, us % 1000 / 100)
    } else if us < 10_000_000 {
        format!("{} ms", us / 1000)
    } else {
        format!("{}.{} s", us / 1_000_000, us % 1_000_000 / 100_000)
    }
}

/// The last minute in a line for the log (none: nothing was drawn and nothing was done),
/// and the minute begun again.
pub fn minute() -> Option<String> {
    let mut f = FEEL.lock();
    let (p, w, t, o, q) = (f.picture, f.waited, f.turn, f.opened, f.searched);
    let (drawing, sending) = (f.minute_drawing, f.minute_sending);
    let worst = core::mem::replace(&mut f.minute_worst, Worst::NONE);
    f.minute_said = 0;
    f.picture.new_minute();
    f.waited.new_minute();
    f.turn.new_minute();
    f.opened.new_minute();
    f.searched.new_minute();
    (f.minute_drawing, f.minute_sending) = (0, 0);
    drop(f);
    if p.minute == 0 && w.minute == 0 {
        return None;
    }
    let mut line = String::new();
    if p.minute > 0 {
        let n = p.minute as u64;
        line += &format!(
            "{} picture(s) in the last minute, usually {} (drawing {}, sending {} on average), the slowest {}, {} later than a refresh",
            p.minute,
            ms(p.usual(n)),
            ms((drawing / n) as u32),
            ms((sending / n) as u32),
            ms(p.minute_longest),
            p.minute_late
        );
    }
    if w.minute > 0 {
        if !line.is_empty() {
            line += "; ";
        }
        line += &format!("the keys and the pointer waited {} for the screen as a rule, {} at the most ({} time(s) longer than a tenth of a second)", ms(w.usual(w.minute as u64)), ms(w.minute_longest), w.minute_late);
    }
    if t.minute_longest > FELT_US {
        line += &format!("; the longest Theos was busy without looking: {}", worst.words());
    }
    if o.minute > 0 {
        line += &format!("; {} app(s) opened, the slowest in {}", o.minute, ms(o.minute_longest));
    }
    if q.minute > 0 {
        line += &format!("; {} search(es), usually {}, the slowest {}", q.minute, ms(q.usual(q.minute as u64)), ms(q.minute_longest));
    }
    Some(line)
}

/// Since Theos started, for Settings > This PC and "Check this computer": what a picture
/// takes, what the keys and the pointer wait, and the longest it didn't answer; with the
/// figures themselves (microseconds: a picture usually and at most, a wait usually and at
/// most, the longest turn) for a check to compare with the last one.
pub fn since_start() -> (Vec<String>, [u32; 5]) {
    let f = FEEL.lock();
    let (p, w, t, o, q) = (f.picture, f.waited, f.turn, f.opened, f.searched);
    let (drawing, sending) = (f.drawing, f.sending);
    let worst = f.worst;
    drop(f);
    let mut lines = Vec::new();
    if p.count == 0 {
        lines.push(String::from("Nothing drawn yet"));
    } else {
        lines.push(format!(
            "A picture usually takes {} (of the last {}; {} drawing and {} sending on average over all {}); the slowest took {}, and {} of them {} later than a refresh",
            ms(p.usual(KEPT as u64)),
            p.count.min(KEPT as u64),
            ms((drawing / p.count) as u32),
            ms((sending / p.count) as u32),
            p.count,
            ms(p.longest),
            p.late,
            if p.late == 1 { "was" } else { "were" }
        ));
    }
    if w.count > 0 {
        lines.push(format!(
            "The keys and the pointer usually wait {} for the screen to show what was done ({} at the most; {} of {} times longer than a tenth of a second)",
            ms(w.usual(KEPT as u64)),
            ms(w.longest),
            w.late,
            w.count
        ));
    }
    if t.count > 0 {
        lines.push(format!("The longest Theos was busy without looking at the keys or the pointer: {} ({} time(s) longer than a tenth of a second)", worst.words(), t.late));
    }
    if o.count > 0 {
        lines.push(format!("An app that runs separately usually shows its first picture {} after it's opened ({} at the most, of {})", ms(o.usual(KEPT as u64)), ms(o.longest), o.count));
    }
    if q.count > 0 {
        lines.push(format!("A search usually takes {} for each key typed ({} at the most, of {})", ms(q.usual(KEPT as u64)), ms(q.longest), q.count));
    }
    (lines, [p.usual(KEPT as u64), p.longest, w.usual(KEPT as u64), w.longest, t.longest])
}

/// The same in a few words, for Settings > This PC: a name and what to say beside it.
pub fn in_short() -> Vec<(&'static str, String)> {
    let f = FEEL.lock();
    let (p, w, t, o, q) = (f.picture, f.waited, f.turn, f.opened, f.searched);
    let worst = f.worst;
    drop(f);
    let mut out = Vec::new();
    // (Short enough for a narrow window: a row shows one line.)
    if p.count > 0 {
        out.push(("A picture", format!("usually {}, at most {}", ms(p.usual(KEPT as u64)), ms(p.longest))));
        out.push(("Late pictures", format!("{} of {} missed a refresh", p.late, p.count)));
    }
    if w.count > 0 {
        out.push(("Keys to the screen", format!("usually {}, at most {}", ms(w.usual(KEPT as u64)), ms(w.longest))));
    }
    if t.count > 0 && t.longest > FELT_US {
        out.push(("Longest not looking", if worst.what.is_empty() { ms(t.longest) } else { format!("{} ({})", ms(t.longest), worst.what) }));
    }
    if o.count > 0 {
        out.push(("An app opening", format!("usually {}, at most {}", ms(o.usual(KEPT as u64)), ms(o.longest))));
    }
    if q.count > 0 {
        out.push(("A search, each key", format!("usually {}, at most {}", ms(q.usual(KEPT as u64)), ms(q.longest))));
    }
    out
}
