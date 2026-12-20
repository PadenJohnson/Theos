//! Holidays and special days by country: the public holidays and the days most people mark
//! (Mother's Day, Halloween), for the country of the town chosen in Settings > Date & time,
//! or the United States's when none is. Worked out by the kernel's part in Bravo
//! (`parts/dates.bravo`: their rules, Easter and the Orthodox Easter, the UK's, Australia's
//! and New Zealand's days off); here are only the countries, which Settings names, and a
//! month's holidays kept once they're asked for.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Country {
    Us,
    Ca,
    Mx,
    Gb,
    Ie,
    Fr,
    De,
    Nl,
    Es,
    It,
    Pt,
    Se,
    Fi,
    Pl,
    Gr,
    Au,
    Nz,
    /// Somewhere else: only the new year.
    Other,
}

const ALL: [Country; 18] = [
    Country::Us,
    Country::Ca,
    Country::Mx,
    Country::Gb,
    Country::Ie,
    Country::Fr,
    Country::De,
    Country::Nl,
    Country::Es,
    Country::It,
    Country::Pt,
    Country::Se,
    Country::Fi,
    Country::Pl,
    Country::Gr,
    Country::Au,
    Country::Nz,
    Country::Other,
];

impl Country {
    /// By its number (the part's: the order here).
    pub fn numbered(n: u8) -> Country {
        ALL.get(n as usize).copied().unwrap_or(Country::Other)
    }

    pub fn name(self) -> &'static str {
        match self {
            Country::Us => "the United States",
            Country::Ca => "Canada",
            Country::Mx => "Mexico",
            Country::Gb => "the United Kingdom",
            Country::Ie => "Ireland",
            Country::Fr => "France",
            Country::De => "Germany",
            Country::Nl => "the Netherlands",
            Country::Es => "Spain",
            Country::It => "Italy",
            Country::Pt => "Portugal",
            Country::Se => "Sweden",
            Country::Fi => "Finland",
            Country::Pl => "Poland",
            Country::Gr => "Greece",
            Country::Au => "Australia",
            Country::Nz => "New Zealand",
            Country::Other => "",
        }
    }
}

/// The country whose holidays are shown.
static COUNTRY: AtomicU8 = AtomicU8::new(Country::Us as u8);

pub fn set_country(c: Country) {
    COUNTRY.store(c as u8, Relaxed);
}

pub fn country() -> Country {
    Country::numbered(COUNTRY.load(Relaxed))
}

/// The last month asked about: its country, year and month, and each day's holiday ("" for
/// none).
static MONTH: crate::sync::Mutex<Option<(u8, u16, u8, Vec<String>)>> = crate::sync::Mutex::new(None);

/// The holiday or special day on a date in the chosen country.
pub fn holiday(y: u16, m: u8, d: u8) -> Option<String> {
    let c = country() as u8;
    let mut month = MONTH.lock();
    if !month.as_ref().is_some_and(|k| (k.0, k.1, k.2) == (c, y, m)) {
        *month = Some((c, y, m, crate::parts::month_holidays(c, y, m)?));
    }
    month.as_ref()?.3.get((d as usize).checked_sub(1)?).filter(|h| !h.is_empty()).cloned()
}
