//! The kernel's parts written in Bravo (`src/parts/*.bravo`), Theos's own language: made
//! ready ahead of time when the kernel is built (`build.rs` runs `bravoc`, from
//! `tools/bravotest`: read, checked, made instructions and machine code for this processor),
//! and carried in the kernel: each program's bytes (`bravo/image.rs`) among its data, and
//! its machine code (once: the program's bytes only say how long it is and a sum of it)
//! among its own code, where code may run. A part is read back the first
//! time it's needed, and its functions are called as Rust's are (`bravo::run::call`), one
//! call at a time. The kernel has no Bravo compiler: only what runs a program made ready.
//!
//! Machine code made for values laid out other than they are here isn't used (the bytes say
//! which layout it was made for); the part then runs as instructions, said once in the log.
//!
//! The first is the EDID reader (`edid.bravo`): what a monitor says about itself, which
//! `edid.rs` asks of it, keeping its Rust reader for when the part can't answer. The second
//! is the alarms (`alarms.bravo`, which the Clock uses too): the desktop asks every minute
//! which ring (`Alarms`). Then the days (`dates.bravo`: the holidays, and when daylight
//! saving begins and ends) and the towns with the sun and the moon over them (`sky.bravo`),
//! which `holidays.rs` and `places.rs` ask, and the Calendar, running separately, through
//! `call::DAYS`. And the keys (`keys.bravo`, with the 40 layouts in `layouts.bravo`), which
//! `keys.rs` asks for every key pressed; and the SMBIOS reader (`smbios.bravo`), what the
//! firmware says the computer is made of, which `smbios.rs` hands the tables to once.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::bravo::code::Code;
use crate::bravo::run::{self, Host, Limits};
pub use crate::bravo::run::Value;
use crate::bravo::share::Counted;
use crate::sync::Mutex;
pub use crate::appabi::bravo_values::Val;

/// A part: its name, the program made ready (as bytes), its machine code where it is in the
/// kernel's code, and the program once it's been read back (None: not yet; then None if it
/// couldn't be), with its constants once they're worked out.
struct Part {
    name: &'static str,
    made: &'static [u8],
    code: fn() -> &'static [u8],
    ready: Mutex<Option<Option<(Code, run::Kept)>>>,
}

/// A part carried in the kernel: its program's bytes among the kernel's data, and its
/// machine code among the kernel's code (`.text`), on a sixteen-byte boundary, between two
/// marks.
macro_rules! part {
    ($part:ident, $name:literal, $start:ident, $end:ident) => {
        core::arch::global_asm!(concat!(
            ".pushsection .text.theos_parts, \"ax\"\n",
            ".balign 16\n",
            ".globl ", stringify!($start), "\n",
            stringify!($start), ":\n",
            ".incbin \"", env!("THEOS_PARTS"), "/", $name, ".code\"\n",
            ".globl ", stringify!($end), "\n",
            stringify!($end), ":\n",
            ".popsection\n",
        ));
        extern "C" {
            static $start: u8;
            static $end: u8;
        }
        static $part: Part = Part {
            name: $name,
            made: include_bytes!(concat!(env!("THEOS_PARTS"), "/", $name, ".bravo-made")),
            code: || {
                // SAFETY: the two marks are the ends of the bytes `global_asm!` put in the
                // kernel's code above, which are never written.
                unsafe {
                    let (a, b) = (&raw const $start, &raw const $end);
                    core::slice::from_raw_parts(a, b as usize - a as usize)
                }
            },
            ready: Mutex::new(None),
        };
    };
}

part!(EDID, "edid", theos_part_edid, theos_part_edid_end);
part!(ALARMS, "alarms", theos_part_alarms, theos_part_alarms_end);
part!(DATES, "dates", theos_part_dates, theos_part_dates_end);
part!(SKY, "sky", theos_part_sky, theos_part_sky_end);
part!(KEYS, "keys", theos_part_keys, theos_part_keys_end);
part!(SMBIOS, "smbios", theos_part_smbios, theos_part_smbios_end);
part!(LATER, "later", theos_part_later, theos_part_later_end);
part!(PEOPLE, "people", theos_part_people, theos_part_people_end);
part!(CONTACTS, "contacts", theos_part_contacts, theos_part_contacts_end);
part!(HWMON, "hwmon", theos_part_hwmon, theos_part_hwmon_end);
part!(BATTERY, "battery", theos_part_battery, theos_part_battery_end);
part!(SPELL, "spell", theos_part_spell, theos_part_spell_end);
part!(FUZZY, "fuzzy", theos_part_fuzzy, theos_part_fuzzy_end);
part!(SEARCH, "search", theos_part_search, theos_part_search_end);
part!(NOTES, "notes", theos_part_notes, theos_part_notes_end);
part!(CALENDAR, "calendar", theos_part_calendar, theos_part_calendar_end);
part!(PROCESSOR, "processor", theos_part_processor, theos_part_processor_end);
part!(THERMAL, "thermal", theos_part_thermal, theos_part_thermal_end);
part!(BRIGHTNESS, "brightness", theos_part_brightness, theos_part_brightness_end);
part!(DEVICES, "devices", theos_part_devices, theos_part_devices_end);
part!(TABLES, "tables", theos_part_tables, theos_part_tables_end);
part!(NETWORK, "network", theos_part_network, theos_part_network_end);
part!(MAIL, "mail", theos_part_mail, theos_part_mail_end);
part!(SETTINGS, "settings", theos_part_settings, theos_part_settings_end);
part!(TAGS, "tags", theos_part_tags, theos_part_tags_end);
part!(FATDRIVE, "fatdrive", theos_part_fatdrive, theos_part_fatdrive_end);
part!(EXFAT, "exfat", theos_part_exfat, theos_part_exfat_end);
part!(NTFS, "ntfs", theos_part_ntfs, theos_part_ntfs_end);
part!(LINUX, "linux", theos_part_linux, theos_part_linux_end);
part!(ACPI, "acpi", theos_part_acpi, theos_part_acpi_end);
part!(ISO, "iso", theos_part_iso, theos_part_iso_end);
part!(UDF, "udf", theos_part_udf, theos_part_udf_end);
part!(MAC, "mac", theos_part_mac, theos_part_mac_end);
part!(PARTITIONS, "partitions", theos_part_partitions, theos_part_partitions_end);
part!(SPEAKING, "speaking", theos_part_speaking, theos_part_speaking_end);
part!(HID, "hid", theos_part_hid, theos_part_hid_end);

/// What a part may ask of the kernel: nothing but showing a line (in the log). A part does
/// its work in Bravo and its `machine` words; it has no screen, files or sound.
struct Kernel;

impl Host for Kernel {
    fn show(&mut self, line: &str) {
        kprintln!("parts: {}", line);
    }
}

/// One of a part's functions called with what it's given: what it gives back, or why it
/// couldn't (it's logged once). The program is read back the first time.
fn call(part: &Part, function: &str, args: Vec<Value>) -> Option<Value> {
    with(part, |code, kept| run_it(part, code, kept, function, args)).flatten()
}

fn run_it(part: &Part, code: &Code, kept: &mut run::Kept, function: &str, args: Vec<Value>) -> Option<Value> {
    match run::call_keeping(code, function, args, &mut Kernel, Limits { share: false, ..Limits::default() }, kept) {
        Ok(v) => Some(v),
        Err(s) => {
            kprintln!("parts: {}'s `{}` stopped at line {}: {}", part.name, function, s.line, s.message);
            None
        }
    }
}

/// The parts that can be asked for by name (`ask`).
fn named(name: &str) -> Option<&'static Part> {
    [&EDID, &ALARMS, &DATES, &SKY, &KEYS, &SMBIOS, &LATER, &PEOPLE, &CONTACTS, &HWMON, &BATTERY, &SPELL, &FUZZY, &SEARCH, &NOTES, &CALENDAR, &PROCESSOR, &THERMAL, &BRIGHTNESS, &DEVICES, &TABLES, &NETWORK, &MAIL, &SETTINGS, &TAGS, &FATDRIVE, &EXFAT, &NTFS, &LINUX, &ACPI, &ISO, &UDF, &MAC, &PARTITIONS, &SPEAKING, &HID].into_iter().find(|p| p.name == name)
}

/// One of a part's functions called with Bravo's own values and a host that answers its
/// sub-languages' words (the ACPI part's `firmware`, `aml::interp`): what it gives back, or
/// why it stopped. (The firmware's code nests deeply: the calls may go far down.)
pub fn run_with(part: &str, function: &str, args: Vec<Value>, host: &mut dyn Host) -> Result<Value, String> {
    let p = named(part).ok_or_else(|| alloc::format!("there's no part called {}", part))?;
    with(p, |code, kept| {
        run::call_keeping(code, function, args, host, Limits { share: false, depth: 100_000, ..Limits::default() }, kept).map_err(|s| alloc::format!("{} stopped at line {}: {}", function, s.line, s.message))
    })
    .unwrap_or_else(|| Err(alloc::format!("{} couldn't be read back", part)))
}

/// The same where what's given back is kept by whoever asked (an open volume, its folders'
/// entries: `fs::told`): it's its holder's alone when it leaves the part's lock, as
/// `ask_values`' answers are.
pub fn ask_with(part: &str, function: &str, args: Vec<Value>, host: &mut dyn Host) -> Result<Value, String> {
    let p = named(part).ok_or_else(|| alloc::format!("there's no part called {}", part))?;
    with(p, |code, kept| {
        let mut v = run::call_keeping(code, function, args, host, Limits { share: false, ..Limits::default() }, kept).map_err(|s| alloc::format!("{} stopped at line {}: {}", function, s.line, s.message))?;
        v.own(0).then_some(v).ok_or_else(|| alloc::format!("{} gave back something too deep", function))
    })
    .unwrap_or_else(|| Err(alloc::format!("{} couldn't be read back", part)))
}

/// The same for a function handed things to change (the ACPI part's interpreter, handed to
/// each call rather than copied in it): what it gives back or why it stopped, and what each of
/// those holds after it (as far as it got, if it stopped).
pub fn run_changing(part: &str, function: &str, args: Vec<Value>, host: &mut dyn Host) -> (Result<Value, String>, Vec<Value>) {
    let Some(p) = named(part) else { return (Err(alloc::format!("there's no part called {}", part)), Vec::new()) };
    with(p, |code, kept| {
        let (said, changed) = run::call_changing(code, function, args, host, Limits { share: false, depth: 100_000, ..Limits::default() }, kept);
        (said.map_err(|s| alloc::format!("{} stopped at line {}: {}", function, s.line, s.message)), changed)
    })
    .unwrap_or_else(|| (Err(alloc::format!("{} couldn't be read back", part)), Vec::new()))
}

/// The same for one whose first value is handed to it to change (a volume that's written to):
/// what it gives back or why it stopped, and that value after it, both Rust's own.
pub fn change_with(part: &str, function: &str, args: Vec<Value>, host: &mut dyn Host) -> (Result<Value, String>, Option<Value>) {
    let Some(p) = named(part) else { return (Err(alloc::format!("there's no part called {}", part)), None) };
    with(p, |code, kept| {
        let (mut said, changed) = run::call_changing(code, function, args, host, Limits { share: false, ..Limits::default() }, kept);
        let owned = said.as_mut().map_or(true, |v| v.own(0));
        let first = changed.into_iter().next().and_then(|mut v| v.own(0).then_some(v));
        let said = said.map_err(|s| alloc::format!("{} stopped at line {}: {}", function, s.line, s.message));
        (if owned { said } else { Err(alloc::format!("{} gave back something too deep", function)) }, first)
    })
    .unwrap_or_else(|| (Err(alloc::format!("{} couldn't be read back", part)), None))
}

/// The same with the kernel's own answers for the part's words, for what's told a part over and
/// over (a mouse's reports): what it gave, if it did (why it stopped goes in the log, the first
/// few times), and the value it was handed to change.
pub fn change(part: &str, function: &str, args: Vec<Value>) -> (Option<Value>, Option<Value>) {
    static SAID: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
    let (said, now) = change_with(part, function, args, &mut Kernel);
    if let Err(why) = &said {
        if SAID.fetch_add(1, core::sync::atomic::Ordering::Relaxed) < 10 {
            kprintln!("parts: {}: {}", part, why);
        }
    }
    (said.ok(), now)
}

/// Where a record is among a part's records (for values made to hand it).
pub fn record_of(part: &str, record: &str) -> Option<u32> {
    let p = named(part)?;
    with(p, |code, _| code.records.iter().position(|r| r.name == record).map(|k| k as u32)).flatten()
}

/// One of a part's functions asked for by name, with values as an app hands them (`bravo_values`;
/// `call::PART`), and what it gives back likewise. Everything it's handed is held to the
/// function's parameters' types first, inside lists and records too (what machine code is
/// made for counts on each value being what its type says): None if it isn't, or there's no
/// such function, or it stopped.
pub fn ask(part: &str, function: &str, args: Vec<Val>) -> Option<Val> {
    let p = named(part)?;
    with(p, |code, kept| {
        let f = code.functions.iter().find(|f| f.name == function)?;
        if args.len() != f.params.len() || f.params.iter().any(|c| *c) || f.types.len() != args.len() {
            return None;
        }
        let mut values = Vec::with_capacity(args.len());
        for (a, t) in args.into_iter().zip(&f.types) {
            values.push(from_val(code, a, t, 0)?);
        }
        Some(to_val(code, &run_it(p, code, kept, function, values)?))
    })
    .flatten()
}

/// The same with Bravo's own values, and what the function gives back as it is: nothing
/// made again on the way in or out (a name stays the text the part made, a list of bytes
/// the bytes handed over), for the kernel's own Rust that asks often or is given much (a
/// folder's names). What's handed over is held to the function's types as `ask`'s is,
/// looked at where it lies. What's given back is its holder's alone when it leaves the
/// part's lock (`Value::own`): anything in it that the part keeps for itself too, or that
/// was handed in and is still held by whoever asked, is a copy.
pub fn ask_values(part: &str, function: &str, args: Vec<Value>) -> Option<Value> {
    let p = named(part)?;
    with(p, |code, kept| {
        let f = code.functions.iter().find(|f| f.name == function)?;
        if args.len() != f.params.len() || f.params.iter().any(|c| *c) || f.types.len() != args.len() || !args.iter().zip(&f.types).all(|(a, t)| fits(code, a, t, 0)) {
            return None;
        }
        let mut answer = run_it(p, code, kept, function, args)?;
        answer.own(0).then_some(answer)
    })
    .flatten()
}

/// Whether a Bravo value is of a type, inside lists and records too: what `from_val` would
/// make, looked at instead of made.
fn fits(code: &Code, v: &Value, t: &crate::bravo::code::Type, deep: u32) -> bool {
    use crate::bravo::code::Type;
    if deep > 16 {
        return false;
    }
    match (t, v) {
        (Type::Maybe(_), Value::Nothing) => true,
        (Type::Maybe(inner), v) => fits(code, v, inner, deep + 1),
        (Type::Whole, Value::Whole(_)) | (Type::Number, Value::Number(_)) | (Type::Truth, Value::Truth(_)) | (Type::Text, Value::Text(_)) => true,
        (Type::List(item), Value::Bytes(_)) => matches!(**item, Type::Byte),
        (Type::List(item), Value::Int16s(_)) => matches!(**item, Type::Int16),
        (Type::List(item), Value::Int32s(_)) => matches!(**item, Type::Int32),
        (Type::List(item), Value::List(items)) => matches!(**item, Type::Whole | Type::Number | Type::Truth | Type::Text | Type::List(_) | Type::Record(_) | Type::Maybe(_)) && items.iter().all(|i| fits(code, i, item, deep + 1)),
        (Type::Record(r), Value::Record(k, fields)) => *k as usize == *r && code.records.get(*r).is_some_and(|info| info.fields.len() == fields.len() && fields.iter().zip(&info.fields).all(|(f, (_, ft))| fits(code, f, ft, deep + 1))),
        _ => false,
    }
}

/// A value handed over made a Bravo value, if it's of the type (None: it isn't).
fn from_val(code: &Code, v: Val, t: &crate::bravo::code::Type, deep: u32) -> Option<Value> {
    use crate::bravo::code::Type;
    use crate::bravo::run::Items;
    if deep > 16 {
        return None;
    }
    Some(match (t, v) {
        (Type::Maybe(_), Val::Nothing) => Value::Nothing,
        (Type::Maybe(inner), v) => from_val(code, v, inner, deep + 1)?,
        (Type::Whole, Val::Whole(w)) => Value::Whole(w),
        (Type::Number, Val::Number(n)) => Value::Number(n),
        (Type::Truth, Val::Truth(b)) => Value::Truth(b),
        (Type::Text, Val::Text(s)) => Value::Text(Counted::new(s)),
        // (A list of bytes: as bytes, or as whole numbers from 0 to 255.)
        (Type::List(item), Val::Bytes(b)) if matches!(**item, Type::Byte) => Value::Bytes(Counted::new(crate::bravo::run::Packed(b))),
        (Type::List(item), Val::List(items)) if matches!(**item, Type::Byte) => {
            let mut out = Vec::with_capacity(items.len());
            for i in items {
                match i {
                    Val::Whole(w) => out.push(u8::try_from(w).ok()?),
                    _ => return None,
                }
            }
            Value::Bytes(Counted::new(crate::bravo::run::Packed(out)))
        }
        (Type::List(item), Val::List(items)) if matches!(**item, Type::Whole | Type::Number | Type::Truth | Type::Text | Type::List(_) | Type::Record(_) | Type::Maybe(_)) => {
            let mut out = Vec::with_capacity(items.len());
            for i in items {
                out.push(from_val(code, i, item, deep + 1)?);
            }
            Value::List(Counted::new(Items(out)))
        }
        (Type::Record(r), Val::Record(name, fields)) => {
            let info = code.records.get(*r)?;
            if info.name != name || info.fields.len() != fields.len() {
                return None;
            }
            let mut out = Vec::with_capacity(fields.len());
            for (f, (_, ft)) in fields.into_iter().zip(&info.fields) {
                out.push(from_val(code, f, ft, deep + 1)?);
            }
            Value::Record(*r as u32, Counted::new(Items(out)))
        }
        _ => return None,
    })
}

/// A Bravo value as it's handed back.
fn to_val(code: &Code, v: &Value) -> Val {
    match v {
        Value::Whole(w) => Val::Whole(*w),
        Value::Number(n) => Val::Number(*n),
        Value::Truth(b) => Val::Truth(*b),
        Value::Text(t) => Val::Text(String::from(t.as_str())),
        Value::List(items) => Val::List(items.iter().map(|i| to_val(code, i)).collect()),
        Value::Bytes(b) => Val::Bytes(b.0.clone()),
        Value::Record(r, fields) => Val::Record(code.records.get(*r as usize).map_or(String::new(), |i| i.name.clone()), fields.iter().map(|f| to_val(code, f)).collect()),
        _ => Val::Nothing,
    }
}

/// With a part's program (read back the first time) and what's kept between its calls.
fn with<R>(part: &Part, f: impl FnOnce(&Code, &mut run::Kept) -> R) -> Option<R> {
    let mut ready = part.ready.lock();
    if ready.is_none() {
        // (A part asked before the processor's clock is measured, as the firmware's tables
        // are, isn't timed: measuring it then would wait for the timer.)
        let clock = crate::cpu::us_known();
        let t = if clock { crate::cpu::now_us() } else { 0 };
        let machine = (part.code)();
        let code = crate::bravo::image::from_bytes_apart(part.made, machine, &mut |m| Some(m.as_ptr() as usize));
        let took = if clock { alloc::format!("in {} us", crate::cpu::now_us() - t) } else { String::from("before the clock") };
        match &code {
            Some(c) if c.enter != 0 => kprintln!("parts: {} ready {}, with {} bytes of machine code", part.name, took, machine.len()),
            Some(_) => kprintln!("parts: {} ready {}, as instructions (its machine code was made for values laid out otherwise)", part.name, took),
            None => kprintln!("parts: {} couldn't be read back (its bytes aren't this kernel's Bravo's)", part.name),
        }
        *ready = Some(code.map(|c| (c, run::Kept::default())));
    }
    let (code, kept) = ready.as_mut()?.as_mut()?;
    Some(f(code, kept))
}

fn bytes(b: &[u8]) -> Value {
    Value::Bytes(Counted::new(crate::bravo::run::Packed(b.to_vec())))
}

/// The EDID reader in Bravo, for `edid.rs` (`edid::set_reader`, as Theos starts).
pub static EDID_READER: crate::edid::Reader = crate::edid::Reader { timings: edid_timings, is_hdmi: |e| edid_truth(e, "is_hdmi"), range_selectable: |e| edid_truth(e, "range_selectable") };

/// Every timing the monitor offers (`edid::timings`). None: the part couldn't answer.
fn edid_timings(e: &[u8]) -> Option<Vec<crate::edid::Timing>> {
    let Value::List(items) = call(&EDID, "timings", vec![bytes(e)])? else { return None };
    let mut out = Vec::with_capacity(items.len());
    for item in items.iter() {
        let Value::Record(_, f) = item else { return None };
        let n = |k: usize| match f.get(k) {
            Some(Value::Whole(w)) => u32::try_from(*w).ok(),
            _ => None,
        };
        let yes = |k: usize| matches!(f.get(k), Some(Value::Truth(true)));
        out.push(crate::edid::Timing { clock_khz: n(0)?, hact: n(1)?, hss: n(2)?, hse: n(3)?, htot: n(4)?, vact: n(5)?, vss: n(6)?, vse: n(7)?, vtot: n(8)?, hpos: yes(9), vpos: yes(10) });
    }
    Some(out)
}

/// Whether it's HDMI, or lets the range be said.
fn edid_truth(e: &[u8], function: &str) -> Option<bool> {
    call(&EDID, function, vec![bytes(e)]).map(|v| matches!(v, Value::Truth(true)))
}

/// The alarms, as the desktop rings them (`alarms.bravo`): Clock.txt's words, as last read
/// or saved, once Theos storage is there.
pub struct Alarms {
    text: Option<String>,
}

impl Alarms {
    pub const fn new() -> Alarms {
        Alarms { text: None }
    }

    pub fn loaded(&self) -> bool {
        self.text.is_some()
    }

    /// Clock.txt read (nothing: there isn't one, so there are no alarms).
    pub fn load(&mut self, text: Option<&str>) {
        self.text = Some(String::from(text.unwrap_or("")));
    }

    /// The Clock's timer, if one's going: the seconds until it's to ring (below nought: since
    /// it was), and what to say. `wall`: the date and the time; `up`: how long Theos has been
    /// running, in seconds (which of the two counts: `alarms.bravo`, `until`).
    pub fn timer(&self, date: (u16, u8, u8), time: (u8, u8, u8), up: f64) -> Option<(f64, String)> {
        let text = self.text.as_ref().filter(|t| t.contains("timer going"))?;
        let at = [date.0 as i64, date.1 as i64, date.2 as i64, time.0 as i64, time.1 as i64, time.2 as i64].map(Value::Whole).to_vec();
        let wall = call(&ALARMS, "moment", at)?;
        match call(&ALARMS, "ringing", vec![Value::Text(Counted::new(text.clone())), wall, Value::Number(up)])? {
            Value::Record(_, f) => match (f.first(), f.get(1)) {
                (Some(Value::Number(left)), Some(Value::Text(words))) => Some((*left, String::from(words.as_str()))),
                _ => None,
            },
            _ => None,
        }
    }

    /// The timer has rung: Clock.txt as it is now, to be saved.
    pub fn timer_rung(&mut self) -> Option<String> {
        let words = Value::Text(Counted::new(self.text.clone()?));
        let Some(Value::Text(t)) = call(&ALARMS, "rung", vec![words]) else { return None };
        self.text = Some(String::from(t.as_str()));
        self.text.clone()
    }

    /// The minute changed: the alarms that go off now (their names); and, where one set for
    /// just once switched itself off, Clock.txt as it is now, to be saved.
    pub fn due(&mut self, date: (u16, u8, u8), h: u8, m: u8) -> (Vec<String>, Option<String>) {
        let Some(text) = &self.text else { return (Vec::new(), None) };
        let words = Value::Text(Counted::new(text.clone()));
        let weekday = crate::settings::weekday(date.0, date.1, date.2) as i64;
        let Some(Value::Record(_, f)) = call(&ALARMS, "due", vec![words, Value::Whole(weekday), Value::Whole(h as i64), Value::Whole(m as i64)]) else { return (Vec::new(), None) };
        let names = match f.first() {
            Some(Value::List(items)) => items.iter().filter_map(|n| if let Value::Text(t) = n { Some(String::from(t.as_str())) } else { None }).collect(),
            _ => Vec::new(),
        };
        let file = match (f.get(1), f.get(2)) {
            (Some(Value::Text(t)), Some(Value::Truth(true))) => Some(String::from(t.as_str())),
            _ => None,
        };
        if let Some(t) = &file {
            self.text = Some(t.clone());
        }
        (names, file)
    }
}

fn whole(n: i64) -> Value {
    Value::Whole(n)
}

fn texts(v: Value) -> Option<Vec<String>> {
    let Value::List(items) = v else { return None };
    items.iter().map(|t| if let Value::Text(t) = t { Some(String::from(t.as_str())) } else { None }).collect()
}

fn wholes(v: Value) -> Option<Vec<i64>> {
    let Value::List(items) = v else { return None };
    items.iter().map(|t| if let Value::Whole(w) = t { Some(*w) } else { None }).collect()
}

fn maybe_number(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => Some(*n),
        Some(Value::Whole(w)) => Some(*w as f64),
        _ => None,
    }
}

/// A month's holidays in a country (`dates.bravo`): each day's ("" for none), the 1st first.
pub fn month_holidays(country: u8, y: u16, m: u8) -> Option<Vec<String>> {
    texts(call(&DATES, "month_holidays", vec![whole(country as i64), whole(y as i64), whole(m as i64)])?)
}

/// Whether the US's summer time is on at an hour (`dates.bravo`; `clock_in_dst`: the
/// clock shows summer time now).
pub fn us_dst(y: u16, m: u8, d: u8, h: u8, clock_in_dst: bool) -> Option<bool> {
    match call(&DATES, "us_dst", vec![whole(y as i64), whole(m as i64), whole(d as i64), whole(h as i64), Value::Truth(clock_in_dst)])? {
        Value::Truth(t) => Some(t),
        _ => None,
    }
}

/// The towns (`sky.bravo`): each one, the regions of their list, and each one's country.
pub fn towns() -> Option<(Vec<crate::places::Place>, Vec<String>, Vec<u8>)> {
    let names = texts(call(&SKY, "town_names", Vec::new())?)?;
    let regions = wholes(call(&SKY, "town_regions", Vec::new())?)?;
    let countries = wholes(call(&SKY, "countries", Vec::new())?)?;
    let region_names = texts(call(&SKY, "region_names", Vec::new())?)?;
    let places = names.into_iter().zip(regions).enumerate().map(|(k, (name, region))| crate::places::Place { name, region: region as u8, number: k as u16 + 1 }).collect();
    Some((places, region_names, countries.into_iter().map(|c| c as u8).collect()))
}

/// The sun and the moon over a town on a date (`sky.bravo`).
pub fn sky(place: u16, y: u16, m: u8, d: u8) -> Option<crate::places::SunToday> {
    let Value::Record(_, f) = call(&SKY, "sky", vec![whole(place as i64), whole(y as i64), whole(m as i64), whole(d as i64)])? else { return None };
    let sun = crate::places::SunDay { rise: maybe_number(f.get(0)), set: maybe_number(f.get(1)), noon: maybe_number(f.get(2))?, dawn: maybe_number(f.get(3)), dusk: maybe_number(f.get(4)), up_all_day: matches!(f.get(5), Some(Value::Truth(true))) };
    let moon = crate::places::Moon { elongation: maybe_number(f.get(6))?, lit: maybe_number(f.get(7))? };
    Some(crate::places::SunToday { sun, moon })
}

/// The moon's phase by its angle from the sun, as a number: 0 new moon, 1 waxing crescent
/// ... 7 waning crescent (`sky.bravo`'s names, in order).
pub fn moon_phase(elongation: f64) -> u8 {
    let names = ["New moon", "Waxing crescent", "First quarter", "Waxing gibbous", "Full moon", "Waning gibbous", "Last quarter", "Waning crescent"];
    match call(&SKY, "moon_name", vec![Value::Number(elongation)]) {
        Some(Value::Text(t)) => names.iter().position(|n| *n == t.as_str()).unwrap_or(0) as u8,
        _ => 0,
    }
}

/// A day's sun and moon in words over a town (`sky.bravo`).
pub fn sky_words(place: u16, y: u16, m: u8, d: u8, hours24: bool) -> Option<(String, String)> {
    let at = || vec![whole(place as i64), whole(y as i64), whole(m as i64), whole(d as i64)];
    let mut with_clock = at();
    with_clock.push(Value::Truth(hours24));
    let (Value::Text(sun), Value::Text(moon)) = (call(&SKY, "sun_words", with_clock)?, call(&SKY, "moon_words", at())?) else { return None };
    Some((String::from(sun.as_str()), String::from(moon.as_str())))
}

/// A month's days over a town for the Calendar (`sky.bravo`, with `dates.bravo`'s
/// holidays), as an app is given them (`call::DAYS`): a line a day, its holiday, the
/// moon's phase on it (-1 none), and its sun's and moon's lines, a tab between each.
pub fn month_days(place: u16, y: u16, m: u8, hours24: bool) -> Option<String> {
    let Value::List(days) = call(&SKY, "month_days", vec![whole(place as i64), whole(y as i64), whole(m as i64), Value::Truth(hours24)])? else { return None };
    let mut out = String::new();
    for day in days.iter() {
        let Value::Record(_, f) = day else { return None };
        let text = |k: usize| match f.get(k) {
            Some(Value::Text(t)) => String::from(t.as_str()),
            _ => String::new(),
        };
        let moon = match f.get(1) {
            Some(Value::Whole(k)) => *k,
            _ => -1,
        };
        out += &alloc::format!("{}\t{}\t{}\t{}\n", text(0), moon, text(2), text(3));
    }
    Some(out)
}

/// The keyboard layouts' names (`layouts.bravo`, through `keys.bravo`), in Settings' order.
pub fn layout_names() -> Option<Vec<String>> {
    texts(call(&KEYS, "layout_names", Vec::new())?)
}

/// A key turned into what it types (`keys.bravo`): given the state kept between keys (Shift
/// 1, Ctrl 2, Alt 4, Caps Lock 8, AltGr 16, the 0xE0 mark 32, "as labelled" 64), the accent
/// that waits ('\0' none), the key's scancode and the layout in use (from 0): the state
/// after, the accent that waits after, and what the key made.
pub fn key_fed(state: u64, waiting: char, sc: u8, layout: usize) -> Option<(u64, char, Option<crate::keys::Key>)> {
    use crate::keys::Key;
    let dead = if waiting == '\0' { String::new() } else { String::from(waiting) };
    let Value::Record(_, f) = call(&KEYS, "feed", vec![whole(state as i64), Value::Text(Counted::new(dead)), whole(sc as i64), whole(layout as i64 + 1)])? else { return None };
    let n = |k: usize| if let Some(Value::Whole(w)) = f.get(k) { *w } else { 0 };
    let first = |k: usize| if let Some(Value::Text(t)) = f.get(k) { t.chars().next().unwrap_or('\0') } else { '\0' };
    let key = match n(2) {
        1 => Some(Key::Char(first(3))),
        2 => Some(Key::Enter),
        3 => Some(Key::Backspace),
        4 => Some(Key::Delete),
        5 => Some(Key::Tab),
        6 => Some(Key::Esc),
        7 => Some(Key::Left),
        8 => Some(Key::Right),
        9 => Some(Key::Up),
        10 => Some(Key::Down),
        11 => Some(Key::Home),
        12 => Some(Key::End),
        13 => Some(Key::PageUp),
        14 => Some(Key::PageDown),
        15 => Some(Key::Ctrl(first(3))),
        16 => Some(Key::F(n(4) as u8)),
        17 => Some(Key::Menu),
        _ => None,
    };
    Some((n(0) as u64, first(1), key))
}

/// Where the SMBIOS tables are, from the entry point's first 32 bytes (`smbios.bravo`):
/// its kind (3 or 2; 0, none there), the tables' address and length, and whether they're
/// worth reading.
pub fn smbios_tables(head: &[u8]) -> Option<(u8, u64, usize, bool)> {
    let t = call(&SMBIOS, "tables_at", vec![bytes(head)])?;
    let usable = matches!(call(&SMBIOS, "usable", vec![t.clone()])?, Value::Truth(true));
    let Value::Record(_, f) = t else { return None };
    let n = |k: usize| if let Some(Value::Whole(w)) = f.get(k) { *w } else { 0 };
    Some((n(0) as u8, n(1) as u64, n(2) as usize, usable))
}

/// What the SMBIOS tables say (`smbios.bravo`), and the lines for the log.
pub fn smbios_board(t: &[u8]) -> Option<(crate::smbios::Board, Vec<String>)> {
    use crate::smbios::{Board, Dimm};
    let board = call(&SMBIOS, "read_board", vec![bytes(t)])?;
    let said = texts(call(&SMBIOS, "said", vec![board.clone()])?)?;
    let Value::Record(_, f) = board else { return None };
    let text = |f: &[Value], k: usize| if let Some(Value::Text(t)) = f.get(k) { String::from(t.as_str()) } else { String::new() };
    let n = |f: &[Value], k: usize| if let Some(Value::Whole(w)) = f.get(k) { *w } else { 0 };
    let mut dimms = Vec::new();
    if let Some(Value::List(items)) = f.get(10) {
        for d in items.iter() {
            let Value::Record(_, g) = d else { return None };
            dimms.push(Dimm { slot: text(g, 0), mib: n(g, 2) as u64, kind: text(g, 3), speed: n(g, 4) as u32, configured: n(g, 5) as u32, maker: text(g, 6), part: text(g, 7) });
        }
    }
    let b = Board {
        bios_vendor: text(&f, 0),
        bios_version: text(&f, 1),
        bios_date: text(&f, 2),
        system_maker: text(&f, 3),
        system_product: text(&f, 4),
        board_maker: text(&f, 5),
        board_product: text(&f, 6),
        socket: text(&f, 8),
        dimms,
    };
    Some((b, said))
}

/// Boot option "selftest=parts": each part held against the Rust it stands for, here, on
/// this computer (the EDID reader on monitors' EDIDs made as `tools/bravotest` makes them,
/// and on the monitors this computer has), and timed.
pub fn self_test(monitors: &[Vec<u8>]) -> Result<String, String> {
    let mut made: Vec<Vec<u8>> = crate::edid::examples().into_iter().map(|(_, e)| e).collect();
    made.extend(monitors.iter().cloned());
    let (mut same, mut bravo_us, mut rust_us) = (0, 0, 0);
    for e in &made {
        let t = crate::cpu::now_us();
        let b = (edid_timings(e), edid_truth(e, "is_hdmi"), edid_truth(e, "range_selectable"));
        bravo_us += crate::cpu::now_us() - t;
        let t = crate::cpu::now_us();
        let r = (crate::edid::timings_in_rust(e), crate::edid::is_hdmi_in_rust(e), crate::edid::range_selectable_in_rust(e));
        rust_us += crate::cpu::now_us() - t;
        if b == (Some(r.0), Some(r.1), Some(r.2)) {
            same += 1;
        }
    }
    let said = alloc::format!("{} of {} EDIDs read the same in Bravo as in Rust ({} us in Bravo, {} in Rust)", same, made.len(), bravo_us, rust_us);
    // And the alarms: one for just once at 7:30 rings on a Monday and switches itself off;
    // one for weekdays doesn't ring on a Saturday.
    let mut a = Alarms::new();
    a.load(Some("alarm 07:30 0 on Pills\nalarm 07:30 2 on Work\n"));
    let t = crate::cpu::now_us();
    let monday = a.due((2026, 12, 14), 7, 30);
    let saturday = a.due((2026, 12, 19), 7, 30);
    let alarms_us = crate::cpu::now_us() - t;
    let rang = monday == (alloc::vec![String::from("Pills"), String::from("Work")], Some(String::from("alarm 07:30 0 off Pills\nalarm 07:30 2 on Work\n"))) && saturday == (Vec::new(), None);
    let said = alloc::format!("{}; the alarms {} ({} us for two minutes)", said, if rang { "rang as they should" } else { "DIDN'T ring as they should" }, alarms_us);
    // And the days: Thanksgiving 2026 in the US, the UK's Christmas day off in 2021,
    // summer time's start in 2026, and the sun over Washington on midsummer's day.
    let t = crate::cpu::now_us();
    let days = month_holidays(0, 2026, 11).is_some_and(|h| h.get(25).is_some_and(|d| d == "Thanksgiving"))
        && month_holidays(3, 2021, 12).is_some_and(|h| h.get(26).is_some_and(|d| d == "Christmas Day (day off)"))
        && us_dst(2026, 3, 8, 2, false) == Some(true)
        && us_dst(2026, 3, 8, 1, false) == Some(false);
    let washington = towns().and_then(|(p, _, _)| p.iter().position(|t| t.name == "Washington, DC")).map(|k| k as u16 + 1);
    let sky_ok = washington.and_then(|w| sky(w, 2026, 6, 21)).is_some_and(|s| s.sun.rise.is_some_and(|r| (r - 343.0).abs() < 3.0) && s.sun.set.is_some_and(|e| (e - 1237.0).abs() < 3.0));
    let days_us = crate::cpu::now_us() - t;
    let said = alloc::format!("{}; the days {} and the sun {} ({} us)", said, if days { "fell as they should" } else { "DIDN'T fall as they should" }, if sky_ok { "rose and set over Washington as it should" } else { "DIDN'T rise and set as it should" }, days_us);
    // And the keys: "é" on a French keyboard (the key that says 2), then on the US
    // international one an accent that waits (the key left of 1) and a letter after it.
    let t = crate::cpu::now_us();
    let names = layout_names().unwrap_or_default();
    let french = names.iter().position(|n| n == "French");
    let intl = names.iter().position(|n| n == "English (US intl.)");
    let e = french.and_then(|f| key_fed(0, '\0', 0x03, f)).map(|r| r.2);
    let grave = intl.and_then(|l| key_fed(0, '\0', 0x29, l));
    let a = intl.zip(grave).and_then(|(l, g)| key_fed(g.0, g.1, 0x1E, l)).map(|r| r.2);
    let keys = names.len() == 40 && e == Some(Some(crate::keys::Key::Char('é'))) && a == Some(Some(crate::keys::Key::Char('à')));
    let keys_us = crate::cpu::now_us() - t;
    let said = alloc::format!("{}; the keys {} ({} us for three)", said, if keys { "typed as they should" } else { "DIDN'T type as they should" }, keys_us);
    // And the SMBIOS reader, on tables made as a laptop's firmware makes them: the system,
    // and a 64 GB memory stick, whose size is further on than a smaller one's.
    let mut t: Vec<u8> = Vec::new();
    let mut add = |kind: u8, part: &[(usize, &[u8])], length: usize, strings: &[&str]| {
        let start = t.len();
        t.extend([kind, length as u8, 0, 0]);
        t.resize(start + length, 0);
        for (o, b) in part {
            t[start + o..start + o + b.len()].copy_from_slice(b);
        }
        for s in strings {
            t.extend(s.as_bytes());
            t.push(0);
        }
        if strings.is_empty() {
            t.push(0);
        }
        t.push(0);
    };
    add(1, &[(4, &[1, 2])], 8, &["Dell Inc.", "Latitude E6530"]);
    add(17, &[(0x0C, &[0xFF, 0x7F]), (0x10, &[1, 0, 0x1A]), (0x15, &3200u16.to_le_bytes()), (0x17, &[2, 0, 0, 3]), (0x1C, &65536u32.to_le_bytes()), (0x20, &2933u16.to_le_bytes())], 0x22, &["DIMM A", "Samsung", "M378A8K43CB2  "]);
    add(127, &[], 4, &[]);
    let t0 = crate::cpu::now_us();
    let board = smbios_board(&t);
    let smbios_us = crate::cpu::now_us() - t0;
    let want = ["system \"Dell Inc. Latitude E6530\", board \"\", BIOS \"\" (), socket \"\"", "   DIMM A: 65536 MiB DDR4 3200 MT/s (running at 2933), Samsung M378A8K43CB2"];
    let smbios_ok = board.as_ref().is_some_and(|(b, lines)| lines.iter().map(|l| l.as_str()).eq(want) && b.dimms.len() == 1 && b.dimms[0].mib == 65536);
    let own = match crate::smbios::get() {
        Some(b) => alloc::format!("this computer's said \"{} {}\" with {} memory slots", b.system_maker, b.system_product, b.dimms.len()),
        None => String::from("this computer has none"),
    };
    let said = alloc::format!("{}; the SMBIOS tables {} ({} us; {})", said, if smbios_ok { "read as they should" } else { "DIDN'T read as they should" }, smbios_us, own);
    // And the six of 20 December, each on something it should know.
    let t0 = crate::cpu::now_us();
    let mut six: Vec<&str> = Vec::new();
    let later = crate::later::read_list_for_test("Encyclopedia/w.zim\t123\r\nMusic/a.flac\t5\tMusic/b.flac\tMusic/c.flac\r\nbad line\n");
    if later != [("Encyclopedia/w.zim", 123, "Encyclopedia/w.zim", ""), ("Music/a.flac", 5, "Music/b.flac", "Music/c.flac")].map(|(a, b, c, d)| (String::from(a), b, String::from(c), String::from(d))) {
        six.push("Later.txt");
    }
    let people = crate::people::People::from_text("1|0|10000|Ann\n3|12|42|Bob|by\n3|1|1|Twice\n");
    if people.list.len() != 2 || people.list[1].name != "Bob|by" || people.list[1].colour != 2 || crate::people::own_file("Notes.txt", 3) != "Notes-3.txt" || crate::people::base_name("calendar-3.txt") != "calendar.txt" {
        six.push("People.txt");
    }
    let card = crate::contacts::parse("BEGIN:VCARD\r\nN:Smith;Ann;;;\r\nTEL;TYPE=HOME:555\r\nBDAY:1945-06-04\r\nEND:VCARD\r\n").unwrap_or_default();
    if card.len() != 1 || card[0].name != "Ann Smith" || card[0].home != "555" || card[0].birthday != Some((6, 4, 1945)) || crate::contacts::birthday_text((6, 4, 1945), (2026, 6, 4)) != "June 4, 1945 (81 today)" {
        six.push("contacts");
    }
    let regs = |r: u16| match r {
        0x621 => 1,
        0x027 => 34,
        0x4c0 => 0x03,
        0x4c1 => 0x90,
        0x480 => 150,
        _ => 0xff,
    };
    if !crate::hwmon::readings_for_test(regs).is_some_and(|r| r.temps.first() == Some(&(String::from("Motherboard"), 34000)) && r.fans.first() == Some(&(String::from("Fan header 1"), 912)) && r.volts.first() == Some(&(String::from("CPU core"), 1332))) {
        six.push("sensor chips");
    }
    let bat = crate::battery::Battery { present: true, discharging: true, remaining: Some(30_000), rate: Some(10_000), info: Some(crate::battery::Info { full: Some(60_000), design: Some(80_000), ..Default::default() }), ..Default::default() };
    let power = crate::battery::Power { batteries: alloc::vec![bat.clone()], on_ac: Some(false) };
    if bat.percent() != Some(50) || bat.health() != Some(75) || power.minutes() != Some(180) || !power.on_battery() {
        six.push("battery");
    }
    if !crate::spell::suggest("teh", 5).iter().any(|s| s == "the") || crate::spell::check("recieve") {
        six.push("spelling");
    }
    // (What an app hands over that isn't what the function takes is turned down.)
    if ask("contacts", "read_vcard", alloc::vec![Val::Whole(5)]).is_some() || ask("contacts", "vcard", alloc::vec![Val::List(alloc::vec![Val::Record(String::from("Nobody"), Vec::new())])]).is_some() || ask("people", "no_such", Vec::new()).is_some() {
        six.push("asking");
    }
    let six_ok = six.is_empty();
    let said = alloc::format!("{}; the six of 20 December {} ({} us)", said, if six_ok { String::from("answered as they should") } else { alloc::format!("DIDN'T answer as they should: {}", six.join(", ")) }, crate::cpu::now_us() - t0);
    // And the seven of later that day.
    let t0 = crate::cpu::now_us();
    let mut seven: Vec<&str> = Vec::new();
    let words = [String::from("calendar")];
    if crate::search::ranks(&["calendar", "a calendar", "xcalx", "calender"], &words, true) != [Some(0), Some(1), None, Some(4)] || crate::search::words(" Two  WORDS ") != ["two", "words"] {
        seven.push("search and fuzzy");
    }
    let file = "~~~ note 2 2026-11-21 14:30 pin\nShopping\n\\~~~ Milk\n";
    let notes = crate::notes::parse(file).unwrap_or_default();
    if notes.len() != 1 || notes[0].text != "Shopping\n~~~ Milk" || !notes[0].pinned || notes[0].color != 2 || crate::notes::to_text(&notes).as_deref() != Some(file) {
        seven.push("notes");
    }
    let events = crate::calendar::parse("2026-11-21|14:30|yearly|1|Tom's birthday\n2026-01-31|-|monthly|0;4|Rent\n").unwrap_or_default();
    let due = crate::calendar::due(&events, (2027, 2, 27), 9, 30, &[]);
    if events.len() != 2 || crate::calendar::on_day(&events, 2027, 11, 21) != [0] || crate::calendar::on_day(&events, 2027, 2, 28) != [1] || due.len() != 1 || due[0].key != "Rent|2027-02-28|DayBefore" {
        seven.push("calendar");
    }
    let idle = |h: u32| crate::processor::CState { class: 2, latency_us: 59, mw: 500, how: crate::processor::Entry::Mwait(h) };
    let procs = crate::processor::Processors { idle: alloc::vec![idle(0x10), idle(0x20), idle(0x00)], ..crate::processor::Processors::default() };
    if crate::processor::capabilities(1 << 7 | 1 << 3, 1 << 22, 0) != 0x0BBF || crate::processor::deepest_mwait(&procs) != Some(0x20) {
        seven.push("processor");
    }
    let zone = crate::thermal::Zone { critical: Some(3700), ..crate::thermal::Zone::default() };
    let hot = |kept: &crate::thermal::Cooling| crate::thermal::look(core::slice::from_ref(&zone), &[Some(3750)], kept, 0);
    let first = hot(&crate::thermal::Cooling { fans_on: alloc::vec![Vec::new()], ..crate::thermal::Cooling::default() });
    let second = first.as_ref().and_then(|l| hot(&l.cooling));
    if crate::thermal::celsius_text(3232) != "50.0 °C" || first.map(|l| l.too_hot) != Some(0) || second.map(|l| l.too_hot) != Some(2) {
        seven.push("thermal");
    }
    if crate::laptop::nearest(&[10, 40, 70, 100], 55) != Some(40) {
        seven.push("brightness");
    }
    let seven_ok = seven.is_empty();
    let said = alloc::format!("{}; the seven of 20 December, later, {} ({} us)", said, if seven_ok { String::from("answered as they should") } else { alloc::format!("DIDN'T answer as they should: {}", seven.join(", ")) }, crate::cpu::now_us() - t0);
    // And the five of last of all.
    let t0 = crate::cpu::now_us();
    let mut five: Vec<&str> = Vec::new();
    // A touchpad's resources: on I2C bus "\_SB.I2C1" at 0x2C, 400 kHz, calling on interrupt 109.
    let mut crs: Vec<u8> = alloc::vec![0x8E, 0x19, 0x00, 1, 0, 1, 0, 0, 0, 1, 6, 0];
    crs.extend_from_slice(&400_000u32.to_le_bytes());
    crs.extend_from_slice(&[0x2C, 0]);
    crs.extend_from_slice(b"\\_SB.I2C1\0");
    crs.extend_from_slice(&[0x89, 6, 0, 0x0D, 1, 109, 0, 0, 0, 0x79, 0]);
    let (bus, attention, _) = crate::laptop::parse_crs(&crs);
    let eisa = ask("devices", "eisa", alloc::vec![Val::Whole(0x0A0C_D041)]).map(|v| v.text());
    if bus != Some((String::from("\\_SB.I2C1"), 0x2C, 400_000)) || attention != Some(crate::laptop::Attention::Irq(109)) || eisa.as_deref() != Some("PNP0C0A") {
        five.push("devices");
    }
    let mut rsdp = alloc::vec![0u8; 36];
    rsdp[..8].copy_from_slice(b"RSD PTR ");
    rsdp[15] = 2;
    rsdp[24..32].copy_from_slice(&0x7FE1_234Au64.to_le_bytes());
    let bytes = |b: &[u8]| Val::List(b.iter().map(|&x| Val::Whole(x as i64)).collect());
    let root = ask("tables", "root", alloc::vec![bytes(&rsdp)]);
    if !root.as_ref().is_some_and(|r| r.field(0).whole() == 0x7FE1_234A && r.field(1).truth()) {
        five.push("tables");
    }
    let card = ask("network", "card", alloc::vec![Val::Whole(0x8086), Val::Whole(0x0085), Val::Whole(0x80)]);
    if !card.as_ref().is_some_and(|c| c.field(0).text() == "Intel Centrino Advanced-N 6205 Wi-Fi (8086:0085)" && c.field(1).truth()) {
        five.push("network");
    }
    let head = ask("mail", "message", alloc::vec![Val::Text(String::from("From: =?UTF-8?Q?Ren=C3=A9e?= <r@x>\r\nSubject: Hi\r\nDate: Thu, 1 Jan 1970 00:01:00 +0000\r\n"))]);
    if !head.as_ref().is_some_and(|h| h.field(1).text() == "Renée" && h.field(4).text() == "Hi" && h.field(7).whole() == 60) {
        five.push("mail");
    }
    let s = crate::settings::Settings::from_text("volume=75\nsize=9\npointer_speed=12\n", 1920, 1080);
    if s.volume != 75 || s.size != 0 || s.pointer_speed != 12 || !s.to_text().is_some_and(|t| t.contains("volume=75\n")) {
        five.push("settings");
    }
    let five_ok = five.is_empty();
    let said = alloc::format!("{}; the five of 20 December, last, {} ({} us)", said, if five_ok { String::from("answered as they should") } else { alloc::format!("DIDN'T answer as they should: {}", five.join(", ")) }, crate::cpu::now_us() - t0);
    // And what taking memory costs here: a part's work is full of it (each text, list and
    // record it makes), so this is the figure its speed stands on. A piece of 32 bytes
    // taken and given back a million times, and a thousand taken before any is given back,
    // a thousand times.
    let t = crate::cpu::now_us();
    for k in 0..1_000_000u64 {
        core::hint::black_box(alloc::boxed::Box::new([k; 4]));
    }
    let single = crate::cpu::now_us() - t;
    let t = crate::cpu::now_us();
    for k in 0..1_000u64 {
        let held: Vec<alloc::boxed::Box<[u64; 4]>> = (0..1_000).map(|i| alloc::boxed::Box::new([k + i; 4])).collect();
        core::hint::black_box(&held);
    }
    let many = crate::cpu::now_us() - t;
    // And a folder's names asked of a part both ways: made again as Rust's own values, and
    // handed over as they are (a block of twenty names of an ext volume, a thousand times).
    let mut block = alloc::vec![0u8; 1024];
    for k in 0..20usize {
        let p = k * 48;
        block[p..p + 4].copy_from_slice(&(12 + k as u32).to_le_bytes());
        block[p + 4..p + 6].copy_from_slice(&(if k == 19 { 1024 - 19 * 48 } else { 48 } as u16).to_le_bytes());
        let name = alloc::format!("a file with quite a long name {:05}", k);
        block[p + 6] = name.len() as u8;
        block[p + 7] = 1;
        block[p + 8..p + 8 + name.len()].copy_from_slice(name.as_bytes());
    }
    let t = crate::cpu::now_us();
    let mut names = 0;
    for _ in 0..1_000 {
        names += ask("linux", "dir_names", alloc::vec![Val::Bytes(block.clone()), Val::Whole(1024), Val::Truth(true)]).map_or(0, |v| v.items().len());
    }
    let again = crate::cpu::now_us() - t;
    let t = crate::cpu::now_us();
    for _ in 0..1_000 {
        names += ask_values("linux", "dir_names", alloc::vec![Value::of_bytes(block.clone()), Value::Whole(1024), Value::Truth(true)]).map_or(0, |v| v.items().len());
    }
    let as_is = crate::cpu::now_us() - t;
    let named = names == 40_000;
    let said = alloc::format!(
        "{}; memory: 32 bytes taken and given back in {} ns, {} ns each with a thousand held; twenty names of an ext folder {} in {} us made again as Rust's values, {} us handed over as they are",
        said,
        single / 1_000,
        many / 1_000,
        if named { "read" } else { "NOT read" },
        again / 1_000,
        as_is / 1_000
    );
    if same == made.len() && rang && days && sky_ok && keys && smbios_ok && six_ok && seven_ok && five_ok && named { Ok(said) } else { Err(said) }
}
