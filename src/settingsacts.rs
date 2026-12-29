//! What the Settings window's Rust still names for itself: its pages, the lists that drop
//! down, what People is asked, and the things a press leaves for Theos to do (`Asked`), each
//! from what the kernel's part `parts/settingsui.bravo` gives. Nothing here asks the kernel
//! anything, so `tools/bravotest` reads it too.

use crate::settingsfacts as told;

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

/// The lists that drop down, in the part's order.
pub const DROPS: [Drop; 11] = [Drop::Hour, Drop::Minute, Drop::Resolution, Drop::Saver, Drop::SaverWait, Drop::SlideTime, Drop::SleepWait, Drop::Bedtime, Drop::Refresh, Drop::Region, Drop::Town];

/// What Settings > People is asked, from the number the part gives it.
pub fn person_act(v: i64) -> PersonAct {
    match v % 8 {
        0 => PersonAct::Add,
        1 => PersonAct::Edit,
        2 => PersonAct::Pin,
        3 => PersonAct::NoPin,
        _ => PersonAct::Remove((v / 8) as u32),
    }
}

/// What a press leaves for Theos to do, the things only Theos can: as the part names them
/// (`Outcome::ask` in `parts/settingsui.bravo`, with the number or the address that goes
/// with it).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Asked {
    Nothing,
    /// The clock set to the time the window has; the time being set read from the clock again.
    SetClock,
    ResetClock,
    /// The Photo Frame app and the Voice Recorder opened.
    Frame,
    Recorder,
    /// The grown-up PIN chosen (and then kids mode turned on).
    KidsPin(bool),
    Person(PersonAct),
    TrySpeech,
    Check,
    /// This one of the person's own spelling words taken out.
    RemoveWord(usize),
    TestSound(u32),
    Brightness(u8),
    BtSearch,
    BtPair([u8; 6]),
    BtForget([u8; 6]),
    /// Started again in this one of the resolutions offered.
    Resolution(usize),
}

pub fn asked(out: &told::Outcome) -> Asked {
    let address = || {
        let mut six = [0u8; 6];
        if out.bytes.len() == 6 {
            six.copy_from_slice(&out.bytes);
        }
        six
    };
    match out.ask {
        1 => Asked::SetClock,
        2 => Asked::ResetClock,
        3 => Asked::Frame,
        4 => Asked::Recorder,
        5 => Asked::KidsPin(out.value != 0),
        6 => Asked::Person(person_act(out.value)),
        7 => Asked::TrySpeech,
        8 => Asked::Check,
        9 => Asked::RemoveWord(out.value.max(0) as usize),
        10 => Asked::TestSound(out.value as u32),
        11 => Asked::Brightness(out.value as u8),
        12 => Asked::BtSearch,
        13 => Asked::BtPair(address()),
        14 => Asked::BtForget(address()),
        15 => Asked::Resolution(out.value.max(0) as usize),
        _ => Asked::Nothing,
    }
}
