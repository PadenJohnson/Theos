//! Towns to say where the computer is (Settings > Date & time), for the sun and the moon, the
//! holidays and the clock: 122 of them, US state capitals and big cities first, then Canada
//! and Mexico, Europe and Africa, Asia and Oceania, South America. The towns themselves
//! (their latitude and longitude, time zone and daylight saving), and the sun and the moon
//! over them, are the kernel's part in Bravo (`parts/sky.bravo`, with `dates.bravo`'s
//! daylight saving): this is what the rest of the kernel asks of it, in its own terms.
//! Offline: nothing is looked up.

use alloc::string::String;
use alloc::vec::Vec;

/// A town: its name, the region of the list it's shown in, and its number (its place in
/// the list plus one, as `Settings::place` keeps it).
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub region: u8,
    pub number: u16,
}

/// A day's sun over a town, in minutes after the town's midnight (None when it doesn't get
/// that high or low: the midnight sun, which `up_all_day` says, or the polar night).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SunDay {
    pub rise: Option<f64>,
    pub set: Option<f64>,
    pub noon: f64,
    /// Civil twilight: the sun 6 degrees below the horizon.
    pub dawn: Option<f64>,
    pub dusk: Option<f64>,
    pub up_all_day: bool,
}

/// The moon at the day's middle: the angle from the sun to it along the sky, 0 to 360 (0
/// new, 180 full), and the part of it lit, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Moon {
    pub elongation: f64,
    pub lit: f64,
}

/// A day's sunrise and sunset (and twilight) on the town's clock, and the moon.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SunToday {
    pub sun: SunDay,
    pub moon: Moon,
}

/// The towns, the regions their list is cut into, and each town's country, once they've
/// been asked for.
static TOWNS: crate::sync::Mutex<Option<(Vec<Place>, Vec<String>, Vec<u8>)>> = crate::sync::Mutex::new(None);

fn towns<R>(look: impl FnOnce(&[Place], &[String], &[u8]) -> R) -> R {
    let mut t = TOWNS.lock();
    if t.is_none() {
        *t = crate::parts::towns();
    }
    match t.as_ref() {
        Some((places, regions, countries)) => look(places, regions, countries),
        None => look(&[], &[], &[]),
    }
}

/// The regions the list is cut into (one drop-down each, short enough for small screens).
pub fn regions() -> Vec<String> {
    towns(|_, r, _| r.to_vec())
}

/// Every town, in the list's order.
pub fn places() -> Vec<Place> {
    towns(|p, _, _| p.to_vec())
}

/// How many towns there are.
pub fn count() -> usize {
    towns(|p, _, _| p.len())
}

/// The town chosen (`Settings::place`: 0 none, else its number in the list plus one).
pub fn chosen(n: u16) -> Option<Place> {
    towns(|p, _, _| p.get((n as usize).checked_sub(1)?).cloned())
}

/// The town chosen in Settings now, as the desktop last said (for an app that asks about
/// the sun and the moon, `appabi::about`, and for the Calendar's days).
static CHOSEN: core::sync::atomic::AtomicU16 = core::sync::atomic::AtomicU16::new(0);

pub fn set_chosen(n: u16) {
    CHOSEN.store(n, core::sync::atomic::Ordering::Relaxed);
}

pub fn chosen_now() -> u16 {
    CHOSEN.load(core::sync::atomic::Ordering::Relaxed)
}

/// The country whose holidays a town keeps (0: no town, the United States).
pub fn country(n: u16) -> crate::holidays::Country {
    if n == 0 {
        return crate::holidays::Country::Us;
    }
    towns(|_, _, c| crate::holidays::Country::numbered(c.get(n as usize - 1).copied().unwrap_or(17)))
}

/// The sun and moon over the town on a date, in the town's clock time (nothing known if
/// the part couldn't say).
pub fn today(pl: &Place, y: u16, m: u8, d: u8) -> SunToday {
    crate::parts::sky(pl.number, y, m, d).unwrap_or_default()
}

/// The moon's phase that falls on a date on a town's clock (UTC's, for none): 0 new, 1
/// first quarter, 2 full, 3 last quarter.
pub fn moon_event_on(place: u16, y: u16, m: u8, d: u8) -> Option<u8> {
    crate::parts::moon_event(place, y, m, d)
}

/// "Sunrise 7:04 AM, sunset 4:32 PM" (or the midnight sun, or the polar night), and
/// "Waxing crescent, 12% lit", for a day over a town (None: no town is chosen).
pub fn sky_lines(s: &crate::settings::Settings, place: u16, y: u16, m: u8, d: u8) -> Option<(String, String)> {
    if place == 0 {
        return None;
    }
    crate::parts::sky_words(place, y, m, d, s.clock24)
}

/// Minutes after midnight as the clock shows them ("7:04 AM").
pub fn clock(s: &crate::settings::Settings, minutes: f64) -> String {
    let t = (real::round(minutes) as i64).rem_euclid(1440);
    s.clock_text((t / 60) as u8, (t % 60) as u8)
}
