//! What the Settings window's pages are made of, as its Rust keeps them: the pages, the lists
//! that drop down, what a press asks for (`Act`) and the things on a page (`It`), and each
//! made from what the kernel's part `parts/settingsui.bravo` gives (`settingsfacts::Item`).
//! Nothing here asks the kernel anything, so `tools/bravotest` reads it too.

use alloc::string::String;

use crate::gfx::{Rect, Size};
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
    /// People: each person has a cook book of their own in Pinch, or the household has one.
    OwnBooks,
}

/// One thing on a page.
#[derive(Clone, PartialEq, Debug)]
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
    /// A person's picture (whose: their number among the people).
    Face { id: u32 },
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


/// The lists that drop down, in the part's order.
pub const DROPS: [Drop; 11] = [Drop::Hour, Drop::Minute, Drop::Resolution, Drop::Saver, Drop::SaverWait, Drop::SlideTime, Drop::SleepWait, Drop::Bedtime, Drop::Refresh, Drop::Region, Drop::Town];

/// The three inks of a page's words: the words', the quieter one, a thin line's.
pub const INKS: [u32; 3] = [crate::gfx::rgb(32, 36, 44), crate::gfx::rgb(108, 114, 126), crate::gfx::rgb(226, 229, 234)];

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
    /// The background chooser opened.
    Background,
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
        16 => Asked::Background,
        _ => Asked::Nothing,
    }
}

/// What a press asks for, from what the part says it does (anything it shouldn't say: nothing).
pub fn act_of(a: &told::Act) -> Act {
    let (v, on, k) = (a.value, a.value != 0, a.value.max(0) as usize);
    let address = || {
        let mut six = [0u8; 6];
        if a.bytes.len() == 6 {
            six.copy_from_slice(&a.bytes);
        }
        six
    };
    match a.kind {
        1 => Act::LayoutList(on),
        2 => Act::LayoutPick(v as u8),
        3 => Page::ALL.get(k).map_or(Act::None, |p| Act::Page(*p)),
        4 => Act::BgPicker,
        5 => Act::Size(k),
        6 => Act::Clock24(on),
        7 => Act::ShowDate,
        8 => Act::Dst,
        9 => Act::Month(v as i32),
        10 => Act::Day(v as u8),
        11 => DROPS.get(k).map_or(Act::None, |d| Act::Open(*d)),
        12 => Act::Pm(on),
        13 => Act::SetClock,
        14 => Act::ResetClock,
        15 => Act::FrameApp,
        16 => Act::RecorderApp,
        17 => Act::PointerSize(k),
        18 => Act::PointerDark(on),
        19 => Act::ShakeFind,
        20 => Act::DblSpeed(k),
        21 => Act::Kids,
        22 => Act::KidsApp(k),
        23 => Act::KidsBreak(k),
        24 => Act::KidsPin,
        25 => Act::Colours(k),
        26 => Act::BoldText,
        27 => Act::Magnifier(k),
        28 => Act::Night(k),
        29 => Act::Numbers(v as u8),
        30 => Act::Warmth(k),
        31 => Act::Accent(k),
        32 => Act::Voice(k),
        33 => Act::SpeechSpeed(k),
        34 => Act::ReadNotices,
        35 => Act::NaturalVoice,
        36 => Act::TrySpeech,
        37 => Act::CheckComputer,
        38 => Act::OneClick,
        39 => Act::Steady,
        40 => Act::PointerSpeed(v as u8),
        41 => Act::PadSpeed(v as u8),
        42 => Act::Slide(on),
        43 => Act::PointerAccel,
        44 => Act::Scroll(k),
        45 => Act::Spell(k),
        46 => Act::Remove(k),
        47 => Act::Screens(k),
        48 => Act::MainScreen(k),
        49 => Act::Where(k),
        50 => Act::Align(k),
        51 => Act::SoundOut(v as u32),
        52 => Act::TestSound(v as u32),
        53 => Act::Volume(v as u8),
        54 => Act::Bass(k),
        55 => Act::Treble(k),
        56 => Act::Voices,
        57 => Act::Even,
        58 => Act::AllOutputs,
        59 => Act::Brightness(v as u8),
        60 => Act::LidSleep(on),
        61 => Act::Shuffle(on),
        62 => Act::SlideClock(on),
        63 => Act::SlideAlbum(on),
        64 => Act::SlideFill(on),
        65 => Act::BtSearch,
        66 => Act::BtPair(address()),
        67 => Act::BtForget(address()),
        68 => Act::DeepSleep(on),
        69 => Act::Person(person_act(v)),
        70 => Act::AskRemove(v as u32),
        71 => Act::OwnBooks,
        _ => Act::None,
    }
}

/// One of the part's things, as the window draws it and takes presses on it.
pub fn thing(i: &told::Item) -> (Rect, It) {
    let act = act_of(&i.act);
    let it = match i.kind {
        0 => It::Card,
        2 => It::Button { label: i.words.clone(), primary: i.on, act },
        3 => It::Seg { label: i.words.clone(), on: i.on, ok: i.ok, ends: (i.begins, i.ends), act },
        4 => It::Toggle { on: i.on, act },
        5 => It::Drop { label: i.words.clone(), act },
        6 => It::Day { label: i.words.clone(), sel: i.on, today: i.ok, act },
        7 => It::BgPreview,
        8 => It::Side { page: Page::ALL[(i.number.max(0) as usize).min(Page::ALL.len() - 1)], on: i.on },
        9 => It::Monitor { name: i.words.clone(), res: i.more.clone(), main: i.on, shows: i.number as u8, act },
        10 => It::Radio { on: i.on, act },
        11 => It::Hit { act },
        12 => It::Face { id: i.number as u32 },
        13 => It::Slider { value: i.number as u8, max: 20, act },
        _ => It::Text { s: i.words.clone(), size: Size::Small, bold: i.strong, col: INKS[(i.shade.max(0) as usize).min(2)] },
    };
    (Rect::new(i.x as i32, i.y as i32, i.wide as i32, i.tall as i32), it)
}
