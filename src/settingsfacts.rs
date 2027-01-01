//! What the Settings window's pages are made from, and what they're made of: the records of
//! the kernel's part `parts/settingsui.bravo`, as Rust. `Facts` is everything the kernel knows
//! that a page shows (gathered by `settingsui.rs`), `Shown` what the window itself remembers,
//! `Item` one thing on a page, `Dropped` a list that's open.
//!
//! Made by `tools/partrecords.py` from the part's own records: change them there, and make
//! this again. Shared with `tools/bravotest`, which holds the part to the Rust it replaced.

// (Both ways are made for every record; a tool or the kernel uses the ones it needs.)
#![allow(dead_code)]

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::parts::Val;

/// Somewhere in the window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub wide: i64,
    pub tall: i64,
}

impl Rect {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Rect"), vec![Val::Whole(self.x), Val::Whole(self.y), Val::Whole(self.wide), Val::Whole(self.tall)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Rect {
        Rect { x: v.field(0).whole(), y: v.field(1).whole(), wide: v.field(2).whole(), tall: v.field(3).whole() }
    }
}

/// What a press asks for: which of the acts below, and the number or the address it goes with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Act {
    pub kind: i64,
    pub value: i64,
    pub bytes: Vec<u8>,
}

impl Act {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Act"), vec![Val::Whole(self.kind), Val::Whole(self.value), Val::Bytes(self.bytes.clone())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Act {
        Act { kind: v.field(0).whole(), value: v.field(1).whole(), bytes: v.field(2).byte_list() }
    }
}

/// One thing on a page: where it is, which kind of thing, and what that kind needs (its words,
/// and a second line of them; thick letters; which ink: 0 the words', 1 the quieter one, 2 a
/// thin line's; whether it's on, and whether it can be pressed; whether it's the first or the
/// last of a row of joined buttons; a number of its own; what a press asks for).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub x: i64,
    pub y: i64,
    pub wide: i64,
    pub tall: i64,
    pub kind: i64,
    pub words: String,
    pub more: String,
    pub strong: bool,
    pub shade: i64,
    pub on: bool,
    pub ok: bool,
    pub begins: bool,
    pub ends: bool,
    pub number: i64,
    pub act: Act,
}

impl Item {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Item"), vec![Val::Whole(self.x), Val::Whole(self.y), Val::Whole(self.wide), Val::Whole(self.tall), Val::Whole(self.kind), Val::Text(self.words.clone()), Val::Text(self.more.clone()), Val::Truth(self.strong), Val::Whole(self.shade), Val::Truth(self.on), Val::Truth(self.ok), Val::Truth(self.begins), Val::Truth(self.ends), Val::Whole(self.number), self.act.val()])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Item {
        Item { x: v.field(0).whole(), y: v.field(1).whole(), wide: v.field(2).whole(), tall: v.field(3).whole(), kind: v.field(4).whole(), words: v.field(5).text(), more: v.field(6).text(), strong: v.field(7).truth(), shade: v.field(8).whole(), on: v.field(9).truth(), ok: v.field(10).truth(), begins: v.field(11).truth(), ends: v.field(12).truth(), number: v.field(13).whole(), act: Act::of(v.field(14)) }
    }
}

/// What the window itself remembers: the page shown; the date and time being set and whether
/// they've been changed; the month the calendar shows; the list that's open (-1: none) and the
/// box it drops from; the region whose towns are listed (-1: the chosen town's); whether the
/// keyboard layouts are listed to choose from (-1: no; 0: the layout; 1: the second); how far
/// the page is scrolled; whether every sound output is shown; who "Remove" was pressed for
/// (-1: nobody).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub page: i64,
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub edited: bool,
    pub calendar_year: i64,
    pub calendar_month: i64,
    pub open: i64,
    pub from: Rect,
    pub region: i64,
    pub layouts: i64,
    pub scrolled: i64,
    pub all_outputs: bool,
    pub remove_asked: i64,
    pub choosing: bool,
}

impl Shown {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Shown"), vec![Val::Whole(self.page), Val::Whole(self.year), Val::Whole(self.month), Val::Whole(self.day), Val::Whole(self.hour), Val::Whole(self.minute), Val::Truth(self.edited), Val::Whole(self.calendar_year), Val::Whole(self.calendar_month), Val::Whole(self.open), self.from.val(), Val::Whole(self.region), Val::Whole(self.layouts), Val::Whole(self.scrolled), Val::Truth(self.all_outputs), Val::Whole(self.remove_asked), Val::Truth(self.choosing)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Shown {
        Shown { page: v.field(0).whole(), year: v.field(1).whole(), month: v.field(2).whole(), day: v.field(3).whole(), hour: v.field(4).whole(), minute: v.field(5).whole(), edited: v.field(6).truth(), calendar_year: v.field(7).whole(), calendar_month: v.field(8).whole(), open: v.field(9).whole(), from: Rect::of(v.field(10)), region: v.field(11).whole(), layouts: v.field(12).whole(), scrolled: v.field(13).whole(), all_outputs: v.field(14).truth(), remove_asked: v.field(15).whole(), choosing: v.field(16).truth() }
    }
}

/// The words of the settings' choices, as `src/settings.rs` lists them, and the numbers that
/// go with two of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Labels {
    pub sizes: Vec<String>,
    pub colours: Vec<String>,
    pub magnifiers: Vec<String>,
    pub pointer_sizes: Vec<String>,
    pub double_clicks: Vec<String>,
    pub scrolls: Vec<String>,
    pub kids_choices: Vec<String>,
    pub breaks: Vec<String>,
    pub bedtimes: Vec<String>,
    pub volumes: Vec<String>,
    pub volume_values: Vec<i64>,
    pub tones: Vec<String>,
    pub voices: Vec<String>,
    pub speech_speeds: Vec<String>,
    pub nights: Vec<String>,
    pub warmths: Vec<String>,
    pub savers: Vec<String>,
    pub saver_waits: Vec<String>,
    pub sleep_waits: Vec<String>,
    pub slide_times: Vec<String>,
    pub screens: Vec<String>,
    pub sides: Vec<String>,
    pub aligns_side: Vec<String>,
    pub aligns_stacked: Vec<String>,
    pub brightness: Vec<String>,
    pub brightness_values: Vec<i64>,
    pub spellings: Vec<String>,
}

impl Labels {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Labels"), vec![Val::List(self.sizes.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.colours.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.magnifiers.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.pointer_sizes.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.double_clicks.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.scrolls.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.kids_choices.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.breaks.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.bedtimes.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.volumes.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.volume_values.iter().map(|n| Val::Whole(*n)).collect()), Val::List(self.tones.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.voices.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.speech_speeds.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.nights.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.warmths.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.savers.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.saver_waits.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.sleep_waits.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.slide_times.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.screens.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.sides.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.aligns_side.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.aligns_stacked.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.brightness.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.brightness_values.iter().map(|n| Val::Whole(*n)).collect()), Val::List(self.spellings.iter().map(|n| Val::Text(n.clone())).collect())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Labels {
        Labels { sizes: v.field(0).texts(), colours: v.field(1).texts(), magnifiers: v.field(2).texts(), pointer_sizes: v.field(3).texts(), double_clicks: v.field(4).texts(), scrolls: v.field(5).texts(), kids_choices: v.field(6).texts(), breaks: v.field(7).texts(), bedtimes: v.field(8).texts(), volumes: v.field(9).texts(), volume_values: v.field(10).wholes(), tones: v.field(11).texts(), voices: v.field(12).texts(), speech_speeds: v.field(13).texts(), nights: v.field(14).texts(), warmths: v.field(15).texts(), savers: v.field(16).texts(), saver_waits: v.field(17).texts(), sleep_waits: v.field(18).texts(), slide_times: v.field(19).texts(), screens: v.field(20).texts(), sides: v.field(21).texts(), aligns_side: v.field(22).texts(), aligns_stacked: v.field(23).texts(), brightness: v.field(24).texts(), brightness_values: v.field(25).wholes(), spellings: v.field(26).texts() }
    }
}

/// Somewhere sound can play (`plugged`: 0 not said, 1 something's plugged in, 2 nothing is),
/// and a microphone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub name: String,
    pub place: String,
    pub number: i64,
    pub monitor: bool,
    pub usb: bool,
    pub plugged: i64,
}

impl Output {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Output"), vec![Val::Text(self.name.clone()), Val::Text(self.place.clone()), Val::Whole(self.number), Val::Truth(self.monitor), Val::Truth(self.usb), Val::Whole(self.plugged)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Output {
        Output { name: v.field(0).text(), place: v.field(1).text(), number: v.field(2).whole(), monitor: v.field(3).truth(), usb: v.field(4).truth(), plugged: v.field(5).whole() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Microphone {
    pub name: String,
    pub place: String,
    pub plugged: i64,
}

impl Microphone {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Microphone"), vec![Val::Text(self.name.clone()), Val::Text(self.place.clone()), Val::Whole(self.plugged)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Microphone {
        Microphone { name: v.field(0).text(), place: v.field(1).text(), plugged: v.field(2).whole() }
    }
}

/// Sound: the outputs and the two that aren't a jack (automatic, every jack at once); what
/// automatic plays through now, if that's said; the microphones; the natural voice (0 ready, 1
/// being made ready, 2 found, 3 can't be used, 4 none found, 5 being looked for: its name, and
/// how far along, where, or why); how many cores Theos uses.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    pub outputs: Vec<Output>,
    pub automatic: i64,
    pub every_jack: i64,
    pub now: Option<String>,
    pub microphones: Vec<Microphone>,
    pub natural: i64,
    pub natural_name: String,
    pub natural_more: String,
    pub cores_used: i64,
}

impl Sound {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Sound"), vec![Val::List(self.outputs.iter().map(Output::val).collect()), Val::Whole(self.automatic), Val::Whole(self.every_jack), self.now.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::List(self.microphones.iter().map(Microphone::val).collect()), Val::Whole(self.natural), Val::Text(self.natural_name.clone()), Val::Text(self.natural_more.clone()), Val::Whole(self.cores_used)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Sound {
        Sound { outputs: v.field(0).items().iter().map(Output::of).collect(), automatic: v.field(1).whole(), every_jack: v.field(2).whole(), now: match v.field(3) { Val::Nothing => None, t => Some(t.text()) }, microphones: v.field(4).items().iter().map(Microphone::of).collect(), natural: v.field(5).whole(), natural_name: v.field(6).text(), natural_more: v.field(7).text(), cores_used: v.field(8).whole() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person {
    pub id: i64,
    pub name: String,
    pub pin: bool,
}

impl Person {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Person"), vec![Val::Whole(self.id), Val::Text(self.name.clone()), Val::Truth(self.pin)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Person {
        Person { id: v.field(0).whole(), name: v.field(1).text(), pin: v.field(2).truth() }
    }
}

/// A Bluetooth device Theos knows, and one found by a search.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub address: Vec<u8>,
    pub name: String,
    pub connected: bool,
    pub sound: bool,
}

impl Known {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Known"), vec![Val::Bytes(self.address.clone()), Val::Text(self.name.clone()), Val::Truth(self.connected), Val::Truth(self.sound)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Known {
        Known { address: v.field(0).byte_list(), name: v.field(1).text(), connected: v.field(2).truth(), sound: v.field(3).truth() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub address: Vec<u8>,
    pub name: String,
    pub kind: String,
    pub pairing: bool,
}

impl Found {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Found"), vec![Val::Bytes(self.address.clone()), Val::Text(self.name.clone()), Val::Text(self.kind.clone()), Val::Truth(self.pairing)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Found {
        Found { address: v.field(0).byte_list(), name: v.field(1).text(), kind: v.field(2).text(), pairing: v.field(3).truth() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bluetooth {
    pub there: bool,
    pub adapter: String,
    pub problem: Option<String>,
    pub ready: bool,
    pub message: Option<String>,
    pub searching: bool,
    pub known: Vec<Known>,
    pub found: Vec<Found>,
}

impl Bluetooth {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Bluetooth"), vec![Val::Truth(self.there), Val::Text(self.adapter.clone()), self.problem.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::Truth(self.ready), self.message.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::Truth(self.searching), Val::List(self.known.iter().map(Known::val).collect()), Val::List(self.found.iter().map(Found::val).collect())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Bluetooth {
        Bluetooth { there: v.field(0).truth(), adapter: v.field(1).text(), problem: match v.field(2) { Val::Nothing => None, t => Some(t.text()) }, ready: v.field(3).truth(), message: match v.field(4) { Val::Nothing => None, t => Some(t.text()) }, searching: v.field(5).truth(), known: v.field(6).items().iter().map(Known::of).collect(), found: v.field(7).items().iter().map(Found::of).collect() }
    }
}

/// A battery that's in the laptop (numbers that aren't known are -1; capacities in thousandths
/// of a watt-hour, or of an ampere-hour).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Battery {
    pub described: bool,
    pub percent: i64,
    pub full: i64,
    pub health: i64,
    pub design: i64,
    pub watt_hours: bool,
    pub cycles: i64,
    pub maker: String,
    pub model: String,
    pub chemistry: String,
}

impl Battery {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Battery"), vec![Val::Truth(self.described), Val::Whole(self.percent), Val::Whole(self.full), Val::Whole(self.health), Val::Whole(self.design), Val::Truth(self.watt_hours), Val::Whole(self.cycles), Val::Text(self.maker.clone()), Val::Text(self.model.clone()), Val::Text(self.chemistry.clone())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Battery {
        Battery { described: v.field(0).truth(), percent: v.field(1).whole(), full: v.field(2).whole(), health: v.field(3).whole(), design: v.field(4).whole(), watt_hours: v.field(5).truth(), cycles: v.field(6).whole(), maker: v.field(7).text(), model: v.field(8).text(), chemistry: v.field(9).text() }
    }
}

/// A name with what's said of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pair {
    pub name: String,
    pub said: String,
}

impl Pair {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Pair"), vec![Val::Text(self.name.clone()), Val::Text(self.said.clone())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Pair {
        Pair { name: v.field(0).text(), said: v.field(1).text() }
    }
}

/// A temperature the firmware gives, with the one Theos turns off at; a fan (-1: its speed
/// isn't given); a voltage, in thousandths.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Zone {
    pub name: String,
    pub now: Option<String>,
    pub critical: Option<String>,
}

impl Zone {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Zone"), vec![Val::Text(self.name.clone()), self.now.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), self.critical.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone()))])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Zone {
        Zone { name: v.field(0).text(), now: match v.field(1) { Val::Nothing => None, t => Some(t.text()) }, critical: match v.field(2) { Val::Nothing => None, t => Some(t.text()) } }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counted {
    pub name: String,
    pub number: i64,
}

impl Counted {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Counted"), vec![Val::Text(self.name.clone()), Val::Whole(self.number)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Counted {
        Counted { name: v.field(0).text(), number: v.field(1).whole() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Module {
    pub slot: String,
    pub megabytes: i64,
    pub kind: String,
    pub speed: i64,
    pub configured: i64,
    pub maker: String,
    pub model: String,
}

impl Module {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Module"), vec![Val::Text(self.slot.clone()), Val::Whole(self.megabytes), Val::Text(self.kind.clone()), Val::Whole(self.speed), Val::Whole(self.configured), Val::Text(self.maker.clone()), Val::Text(self.model.clone())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Module {
        Module { slot: v.field(0).text(), megabytes: v.field(1).whole(), kind: v.field(2).text(), speed: v.field(3).whole(), configured: v.field(4).whole(), maker: v.field(5).text(), model: v.field(6).text() }
    }
}

/// One line of the last check of this computer (`verdict`: 0 good, 1 worth knowing, 2 a
/// problem, 3 it stopped Theos).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checked {
    pub title: String,
    pub verdict: i64,
    pub said: String,
}

impl Checked {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Checked"), vec![Val::Text(self.title.clone()), Val::Whole(self.verdict), Val::Text(self.said.clone())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Checked {
        Checked { title: v.field(0).text(), verdict: v.field(1).whole(), said: v.field(2).text() }
    }
}

/// This PC: the battery, the processor, what the firmware says of them, the motherboard and
/// its memory, what keeps the computer safe, how it has felt, the last check, and the sensor
/// chip. Speeds are in MHz, and -1 where one isn't known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Computer {
    pub has_battery: bool,
    pub charge: String,
    pub batteries: Vec<Battery>,
    pub brand: String,
    pub cores: i64,
    pub threads: i64,
    pub threads_used: i64,
    pub fast_cores: i64,
    pub small_cores: i64,
    pub base: i64,
    pub boost: i64,
    pub now: i64,
    pub speed_control: Option<String>,
    pub heat: Option<String>,
    pub chiplets: Vec<Pair>,
    pub intel: bool,
    pub milliwatts: i64,
    pub vector_unit: String,
    pub small_numbers: bool,
    pub voice_numbers: Vec<i64>,
    pub firmware_speeds: Vec<i64>,
    pub firmware_idle: String,
    pub zones: Vec<Zone>,
    pub fans: Vec<Counted>,
    pub has_board: bool,
    pub board_maker: String,
    pub board_product: String,
    pub system_maker: String,
    pub system_product: String,
    pub bios_vendor: String,
    pub bios_version: String,
    pub bios_date: String,
    pub socket: String,
    pub modules: Vec<Module>,
    pub memory_kept: String,
    pub memory_used: String,
    pub secure_boot: i64,
    pub own_parts: bool,
    pub own_said: String,
    pub a_pc: bool,
    pub memory_hidden: bool,
    pub hidden_why: String,
    pub hidden_pages: i64,
    pub guards: Vec<String>,
    pub smap_offered: bool,
    pub felt: Vec<Pair>,
    pub check: i64,
    pub check_step: i64,
    pub check_steps: i64,
    pub check_doing: String,
    pub checked: Vec<Checked>,
    pub verdicts: Vec<String>,
    pub has_sensors: bool,
    pub sensor_chip: String,
    pub sensor_heat: Vec<Pair>,
    pub sensor_fans: Vec<Counted>,
    pub sensor_volts: Vec<Counted>,
}

impl Computer {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Computer"), vec![Val::Truth(self.has_battery), Val::Text(self.charge.clone()), Val::List(self.batteries.iter().map(Battery::val).collect()), Val::Text(self.brand.clone()), Val::Whole(self.cores), Val::Whole(self.threads), Val::Whole(self.threads_used), Val::Whole(self.fast_cores), Val::Whole(self.small_cores), Val::Whole(self.base), Val::Whole(self.boost), Val::Whole(self.now), self.speed_control.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), self.heat.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::List(self.chiplets.iter().map(Pair::val).collect()), Val::Truth(self.intel), Val::Whole(self.milliwatts), Val::Text(self.vector_unit.clone()), Val::Truth(self.small_numbers), Val::List(self.voice_numbers.iter().map(|n| Val::Whole(*n)).collect()), Val::List(self.firmware_speeds.iter().map(|n| Val::Whole(*n)).collect()), Val::Text(self.firmware_idle.clone()), Val::List(self.zones.iter().map(Zone::val).collect()), Val::List(self.fans.iter().map(Counted::val).collect()), Val::Truth(self.has_board), Val::Text(self.board_maker.clone()), Val::Text(self.board_product.clone()), Val::Text(self.system_maker.clone()), Val::Text(self.system_product.clone()), Val::Text(self.bios_vendor.clone()), Val::Text(self.bios_version.clone()), Val::Text(self.bios_date.clone()), Val::Text(self.socket.clone()), Val::List(self.modules.iter().map(Module::val).collect()), Val::Text(self.memory_kept.clone()), Val::Text(self.memory_used.clone()), Val::Whole(self.secure_boot), Val::Truth(self.own_parts), Val::Text(self.own_said.clone()), Val::Truth(self.a_pc), Val::Truth(self.memory_hidden), Val::Text(self.hidden_why.clone()), Val::Whole(self.hidden_pages), Val::List(self.guards.iter().map(|n| Val::Text(n.clone())).collect()), Val::Truth(self.smap_offered), Val::List(self.felt.iter().map(Pair::val).collect()), Val::Whole(self.check), Val::Whole(self.check_step), Val::Whole(self.check_steps), Val::Text(self.check_doing.clone()), Val::List(self.checked.iter().map(Checked::val).collect()), Val::List(self.verdicts.iter().map(|n| Val::Text(n.clone())).collect()), Val::Truth(self.has_sensors), Val::Text(self.sensor_chip.clone()), Val::List(self.sensor_heat.iter().map(Pair::val).collect()), Val::List(self.sensor_fans.iter().map(Counted::val).collect()), Val::List(self.sensor_volts.iter().map(Counted::val).collect())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Computer {
        Computer { has_battery: v.field(0).truth(), charge: v.field(1).text(), batteries: v.field(2).items().iter().map(Battery::of).collect(), brand: v.field(3).text(), cores: v.field(4).whole(), threads: v.field(5).whole(), threads_used: v.field(6).whole(), fast_cores: v.field(7).whole(), small_cores: v.field(8).whole(), base: v.field(9).whole(), boost: v.field(10).whole(), now: v.field(11).whole(), speed_control: match v.field(12) { Val::Nothing => None, t => Some(t.text()) }, heat: match v.field(13) { Val::Nothing => None, t => Some(t.text()) }, chiplets: v.field(14).items().iter().map(Pair::of).collect(), intel: v.field(15).truth(), milliwatts: v.field(16).whole(), vector_unit: v.field(17).text(), small_numbers: v.field(18).truth(), voice_numbers: v.field(19).wholes(), firmware_speeds: v.field(20).wholes(), firmware_idle: v.field(21).text(), zones: v.field(22).items().iter().map(Zone::of).collect(), fans: v.field(23).items().iter().map(Counted::of).collect(), has_board: v.field(24).truth(), board_maker: v.field(25).text(), board_product: v.field(26).text(), system_maker: v.field(27).text(), system_product: v.field(28).text(), bios_vendor: v.field(29).text(), bios_version: v.field(30).text(), bios_date: v.field(31).text(), socket: v.field(32).text(), modules: v.field(33).items().iter().map(Module::of).collect(), memory_kept: v.field(34).text(), memory_used: v.field(35).text(), secure_boot: v.field(36).whole(), own_parts: v.field(37).truth(), own_said: v.field(38).text(), a_pc: v.field(39).truth(), memory_hidden: v.field(40).truth(), hidden_why: v.field(41).text(), hidden_pages: v.field(42).whole(), guards: v.field(43).texts(), smap_offered: v.field(44).truth(), felt: v.field(45).items().iter().map(Pair::of).collect(), check: v.field(46).whole(), check_step: v.field(47).whole(), check_steps: v.field(48).whole(), check_doing: v.field(49).text(), checked: v.field(50).items().iter().map(Checked::of).collect(), verdicts: v.field(51).texts(), has_sensors: v.field(52).truth(), sensor_chip: v.field(53).text(), sensor_heat: v.field(54).items().iter().map(Pair::of).collect(), sensor_fans: v.field(55).items().iter().map(Counted::of).collect(), sensor_volts: v.field(56).items().iter().map(Counted::of).collect() }
    }
}

/// A resolution the computer offers, and a connector of an NVIDIA card (`plugged`: as an
/// output's; `mode`: wide, tall and hundredths of a hertz, or empty).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mode {
    pub wide: i64,
    pub tall: i64,
    pub restart: bool,
}

impl Mode {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Mode"), vec![Val::Whole(self.wide), Val::Whole(self.tall), Val::Truth(self.restart)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Mode {
        Mode { wide: v.field(0).whole(), tall: v.field(1).whole(), restart: v.field(2).truth() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Connector {
    pub label: String,
    pub plugged: i64,
    pub monitor: Option<String>,
    pub mode: Vec<i64>,
}

impl Connector {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Connector"), vec![Val::Text(self.label.clone()), Val::Whole(self.plugged), self.monitor.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::List(self.mode.iter().map(|n| Val::Whole(*n)).collect())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Connector {
        Connector { label: v.field(0).text(), plugged: v.field(1).whole(), monitor: match v.field(2) { Val::Nothing => None, t => Some(t.text()) }, mode: v.field(3).wholes() }
    }
}

/// A refresh rate that can be chosen, with its words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rate {
    pub rate: i64,
    pub words: String,
}

impl Rate {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Rate"), vec![Val::Whole(self.rate), Val::Text(self.words.clone())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Rate {
        Rate { rate: v.field(0).whole(), words: v.field(1).text() }
    }
}

/// The screens: the resolution now, the best one (0 by 0: not known), the one Theos started
/// in and the picture's own; the monitor's name and rate (hundredths of a hertz, -1 not
/// known); the resolutions offered; whether they change at once; the refresh rates and what's
/// said of the one chosen; a laptop's brightness (-1: it has none to set); the graphics chip
/// and what's said of it; how many screens the PC switched on; an NVIDIA card's connectors
/// (if `has_connectors`), or what Intel's says of its monitors; the second screen, lit or
/// waiting, with its resolution; today's sunset and sunrise; how the two screens are arranged
/// (the whole's width and height, then each screen's left, top, width and height); sleep.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screens {
    pub now_wide: i64,
    pub now_tall: i64,
    pub best_wide: i64,
    pub best_tall: i64,
    pub start_wide: i64,
    pub start_tall: i64,
    pub picture_wide: i64,
    pub picture_tall: i64,
    pub monitor: Option<String>,
    pub rate: i64,
    pub modes: Vec<Mode>,
    pub at_once: bool,
    pub rates: Vec<Rate>,
    pub rate_help: String,
    pub rate_now: String,
    pub brightness: i64,
    pub chip: Option<String>,
    pub nvidia: Option<String>,
    pub intel: Option<String>,
    pub support: String,
    pub in_the_way: Option<String>,
    pub engines: Option<String>,
    pub switched_on: i64,
    pub has_connectors: bool,
    pub connectors: Vec<Connector>,
    pub intel_monitors: Option<String>,
    pub second_lit: bool,
    pub second_waiting: bool,
    pub second: String,
    pub second_wide: i64,
    pub second_tall: i64,
    pub intel_second: bool,
    pub nvidia_card: bool,
    pub town_chosen: bool,
    pub sunset: Option<String>,
    pub sunrise: Option<String>,
    pub arranged: Vec<i64>,
    pub can_sleep: bool,
    pub deep_is_new: bool,
    pub has_lid: bool,
}

impl Screens {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Screens"), vec![Val::Whole(self.now_wide), Val::Whole(self.now_tall), Val::Whole(self.best_wide), Val::Whole(self.best_tall), Val::Whole(self.start_wide), Val::Whole(self.start_tall), Val::Whole(self.picture_wide), Val::Whole(self.picture_tall), self.monitor.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::Whole(self.rate), Val::List(self.modes.iter().map(Mode::val).collect()), Val::Truth(self.at_once), Val::List(self.rates.iter().map(Rate::val).collect()), Val::Text(self.rate_help.clone()), Val::Text(self.rate_now.clone()), Val::Whole(self.brightness), self.chip.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), self.nvidia.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), self.intel.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::Text(self.support.clone()), self.in_the_way.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), self.engines.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::Whole(self.switched_on), Val::Truth(self.has_connectors), Val::List(self.connectors.iter().map(Connector::val).collect()), self.intel_monitors.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::Truth(self.second_lit), Val::Truth(self.second_waiting), Val::Text(self.second.clone()), Val::Whole(self.second_wide), Val::Whole(self.second_tall), Val::Truth(self.intel_second), Val::Truth(self.nvidia_card), Val::Truth(self.town_chosen), self.sunset.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), self.sunrise.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::List(self.arranged.iter().map(|n| Val::Whole(*n)).collect()), Val::Truth(self.can_sleep), Val::Truth(self.deep_is_new), Val::Truth(self.has_lid)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Screens {
        Screens { now_wide: v.field(0).whole(), now_tall: v.field(1).whole(), best_wide: v.field(2).whole(), best_tall: v.field(3).whole(), start_wide: v.field(4).whole(), start_tall: v.field(5).whole(), picture_wide: v.field(6).whole(), picture_tall: v.field(7).whole(), monitor: match v.field(8) { Val::Nothing => None, t => Some(t.text()) }, rate: v.field(9).whole(), modes: v.field(10).items().iter().map(Mode::of).collect(), at_once: v.field(11).truth(), rates: v.field(12).items().iter().map(Rate::of).collect(), rate_help: v.field(13).text(), rate_now: v.field(14).text(), brightness: v.field(15).whole(), chip: match v.field(16) { Val::Nothing => None, t => Some(t.text()) }, nvidia: match v.field(17) { Val::Nothing => None, t => Some(t.text()) }, intel: match v.field(18) { Val::Nothing => None, t => Some(t.text()) }, support: v.field(19).text(), in_the_way: match v.field(20) { Val::Nothing => None, t => Some(t.text()) }, engines: match v.field(21) { Val::Nothing => None, t => Some(t.text()) }, switched_on: v.field(22).whole(), has_connectors: v.field(23).truth(), connectors: v.field(24).items().iter().map(Connector::of).collect(), intel_monitors: match v.field(25) { Val::Nothing => None, t => Some(t.text()) }, second_lit: v.field(26).truth(), second_waiting: v.field(27).truth(), second: v.field(28).text(), second_wide: v.field(29).whole(), second_tall: v.field(30).whole(), intel_second: v.field(31).truth(), nvidia_card: v.field(32).truth(), town_chosen: v.field(33).truth(), sunset: match v.field(34) { Val::Nothing => None, t => Some(t.text()) }, sunrise: match v.field(35) { Val::Nothing => None, t => Some(t.text()) }, arranged: v.field(36).wholes(), can_sleep: v.field(37).truth(), deep_is_new: v.field(38).truth(), has_lid: v.field(39).truth() }
    }
}

/// A town, with its region and its number in the settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Town {
    pub name: String,
    pub region: i64,
    pub number: i64,
}

impl Town {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Town"), vec![Val::Text(self.name.clone()), Val::Whole(self.region), Val::Whole(self.number)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Town {
        Town { name: v.field(0).text(), region: v.field(1).whole(), number: v.field(2).whole() }
    }
}

/// What the kernel knows that the pages show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub labels: Labels,
    pub screen_wide: i64,
    pub screen_tall: i64,
    pub saved: bool,
    pub background: String,
    pub size_fits: Vec<bool>,
    pub today_year: i64,
    pub today_month: i64,
    pub today_day: i64,
    pub regions: Vec<String>,
    pub towns: Vec<Town>,
    pub sky: Option<String>,
    pub holidays: Option<String>,
    pub pointer_percent: i64,
    pub pad_percent: i64,
    pub layouts: Vec<String>,
    pub kids_shown: Vec<bool>,
    pub kids_pin_chosen: bool,
    pub version: String,
    pub started: Option<String>,
    pub chips: Vec<String>,
    pub sound: Sound,
    pub people: Vec<Person>,
    pub me: i64,
    pub bluetooth: Bluetooth,
    pub computer: Computer,
    pub screens: Screens,
    pub words: Vec<String>,
    pub accent: i64,
    pub battery: bool,
    pub photos: Vec<String>,
    pub colours: Vec<String>,
    pub inks: Vec<i64>,
    pub first_photo: i64,
    pub own_picture: bool,
}

impl Facts {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Facts"), vec![self.labels.val(), Val::Whole(self.screen_wide), Val::Whole(self.screen_tall), Val::Truth(self.saved), Val::Text(self.background.clone()), Val::List(self.size_fits.iter().map(|n| Val::Truth(*n)).collect()), Val::Whole(self.today_year), Val::Whole(self.today_month), Val::Whole(self.today_day), Val::List(self.regions.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.towns.iter().map(Town::val).collect()), self.sky.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), self.holidays.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::Whole(self.pointer_percent), Val::Whole(self.pad_percent), Val::List(self.layouts.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.kids_shown.iter().map(|n| Val::Truth(*n)).collect()), Val::Truth(self.kids_pin_chosen), Val::Text(self.version.clone()), self.started.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::List(self.chips.iter().map(|n| Val::Text(n.clone())).collect()), self.sound.val(), Val::List(self.people.iter().map(Person::val).collect()), Val::Whole(self.me), self.bluetooth.val(), self.computer.val(), self.screens.val(), Val::List(self.words.iter().map(|n| Val::Text(n.clone())).collect()), Val::Whole(self.accent), Val::Truth(self.battery), Val::List(self.photos.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.colours.iter().map(|n| Val::Text(n.clone())).collect()), Val::List(self.inks.iter().map(|n| Val::Whole(*n)).collect()), Val::Whole(self.first_photo), Val::Truth(self.own_picture)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Facts {
        Facts { labels: Labels::of(v.field(0)), screen_wide: v.field(1).whole(), screen_tall: v.field(2).whole(), saved: v.field(3).truth(), background: v.field(4).text(), size_fits: v.field(5).items().iter().map(Val::truth).collect(), today_year: v.field(6).whole(), today_month: v.field(7).whole(), today_day: v.field(8).whole(), regions: v.field(9).texts(), towns: v.field(10).items().iter().map(Town::of).collect(), sky: match v.field(11) { Val::Nothing => None, t => Some(t.text()) }, holidays: match v.field(12) { Val::Nothing => None, t => Some(t.text()) }, pointer_percent: v.field(13).whole(), pad_percent: v.field(14).whole(), layouts: v.field(15).texts(), kids_shown: v.field(16).items().iter().map(Val::truth).collect(), kids_pin_chosen: v.field(17).truth(), version: v.field(18).text(), started: match v.field(19) { Val::Nothing => None, t => Some(t.text()) }, chips: v.field(20).texts(), sound: Sound::of(v.field(21)), people: v.field(22).items().iter().map(Person::of).collect(), me: v.field(23).whole(), bluetooth: Bluetooth::of(v.field(24)), computer: Computer::of(v.field(25)), screens: Screens::of(v.field(26)), words: v.field(27).texts(), accent: v.field(28).whole(), battery: v.field(29).truth(), photos: v.field(30).texts(), colours: v.field(31).texts(), inks: v.field(32).wholes(), first_photo: v.field(33).whole(), own_picture: v.field(34).truth() }
    }
}

/// A list that drops down: its choices, how many columns to show them in, and which is chosen
/// (-1: none of them).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dropped {
    pub words: Vec<String>,
    pub across: i64,
    pub chosen: i64,
}

impl Dropped {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Dropped"), vec![Val::List(self.words.iter().map(|n| Val::Text(n.clone())).collect()), Val::Whole(self.across), Val::Whole(self.chosen)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Dropped {
        Dropped { words: v.field(0).texts(), across: v.field(1).whole(), chosen: v.field(2).whole() }
    }
}

/// A screen of Display's picture held by the pointer, to be put where it stands on the desk:
/// which of the two it is (0: the one the PC started on), where it was pressed and where the
/// pointer is now, whether it has moved further than a click's wobble, and where the two
/// screens were in the picture when it was taken hold of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Held {
    pub which: i64,
    pub from_x: i64,
    pub from_y: i64,
    pub to_x: i64,
    pub to_y: i64,
    pub moved: bool,
    pub first: Rect,
    pub second: Rect,
}

impl Held {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Held"), vec![Val::Whole(self.which), Val::Whole(self.from_x), Val::Whole(self.from_y), Val::Whole(self.to_x), Val::Whole(self.to_y), Val::Truth(self.moved), self.first.val(), self.second.val()])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Held {
        Held { which: v.field(0).whole(), from_x: v.field(1).whole(), from_y: v.field(2).whole(), to_x: v.field(3).whole(), to_y: v.field(4).whole(), moved: v.field(5).truth(), first: Rect::of(v.field(6)), second: Rect::of(v.field(7)) }
    }
}

/// Where the second screen stands next to the first (0: on its left, 1: on its right, 2:
/// above it, 3: below it) and how the two line up (0, 1 or 2), as the settings keep them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stands {
    pub side: i64,
    pub align: i64,
}

impl Stands {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Stands"), vec![Val::Whole(self.side), Val::Whole(self.align)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Stands {
        Stands { side: v.field(0).whole(), align: v.field(1).whole() }
    }
}

/// What a press, a choice from a list or a turn of the wheel leaves behind: what the window
/// remembers and the settings, as they are afterwards; a screen of Display's picture taken
/// hold of (`holds`, and then `held`); whether the window is to be drawn again; and what's
/// asked of Theos, for the things only Theos can do (`ask`: one of the asks below, with the
/// number or the address that goes with it).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub shown: Shown,
    pub settings: Option<Val>,
    pub holds: bool,
    pub held: Held,
    pub again: bool,
    pub ask: i64,
    pub value: i64,
    pub bytes: Vec<u8>,
}

impl Outcome {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Outcome"), vec![self.shown.val(), self.settings.clone().unwrap_or(Val::Nothing), Val::Truth(self.holds), self.held.val(), Val::Truth(self.again), Val::Whole(self.ask), Val::Whole(self.value), Val::Bytes(self.bytes.clone())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Outcome {
        Outcome { shown: Shown::of(v.field(0)), settings: Some(v.field(1).clone()), holds: v.field(2).truth(), held: Held::of(v.field(3)), again: v.field(4).truth(), ask: v.field(5).whole(), value: v.field(6).whole(), bytes: v.field(7).byte_list() }
    }
}

/// One thing drawn: which kind, the numbers it takes (in the order the kernel's canvas takes
/// them), its colour, and for words what they say, whether they're the bigger letters and
/// whether thick. The same record, and the same numbers for the kinds, as the Files
/// window's part: one piece of the kernel draws either's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stroke {
    pub kind: i64,
    pub a: i64,
    pub b: i64,
    pub c: i64,
    pub d: i64,
    pub e: i64,
    pub f: i64,
    pub shade: i64,
    pub words: String,
    pub big: bool,
    pub strong: bool,
}

impl Stroke {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Stroke"), vec![Val::Whole(self.kind), Val::Whole(self.a), Val::Whole(self.b), Val::Whole(self.c), Val::Whole(self.d), Val::Whole(self.e), Val::Whole(self.f), Val::Whole(self.shade), Val::Text(self.words.clone()), Val::Truth(self.big), Val::Truth(self.strong)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Stroke {
        Stroke { kind: v.field(0).whole(), a: v.field(1).whole(), b: v.field(2).whole(), c: v.field(3).whole(), d: v.field(4).whole(), e: v.field(5).whole(), f: v.field(6).whole(), shade: v.field(7).whole(), words: v.field(8).text(), big: v.field(9).truth(), strong: v.field(10).truth() }
    }
}

/// The bar a long page is moved by: whether there is one (not while the background chooser
/// is open, nor where the page fits), where it goes (down the page's side of the window,
/// under its heading), how far the page can go and where it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    pub shows: bool,
    pub place: Rect,
    pub furthest: i64,
    pub at: i64,
}

impl Bar {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Bar"), vec![Val::Truth(self.shows), self.place.val(), Val::Whole(self.furthest), Val::Whole(self.at)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Bar {
        Bar { shows: v.field(0).truth(), place: Rect::of(v.field(1)), furthest: v.field(2).whole(), at: v.field(3).whole() }
    }
}
