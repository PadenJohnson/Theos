//! What the firmware's code says about the processor: the speeds it lists (`_PSS`), the fastest
//! of them it allows just now (`_PPC`, lowered when the laptop is hot or on a weak charger),
//! and its idle states (`_CST`: how deep, how long to wake). First Theos tells it what the
//! system handles (`_OSC`, or the older `_PDC`), as Windows and Linux do at start: many
//! laptops only load those tables when told (the Latitude E6530 its idle states and the
//! other cores' speeds).
//!
//! This file runs the firmware's code; what its answers mean (the speeds, how they're asked
//! for, the idle states, what the system tells it it handles, the log's line) is the kernel's
//! part in Bravo `parts/processor.bravo`. Like `battery.rs` this uses only `alloc`, Theos's
//! AML interpreter and `parts::ask`, so `tools/acpitest` runs it against other laptops'
//! tables.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::aml::interp::{Aml, Error, Host, Name, Value};
use crate::battery::{elements, eval};
use crate::parts::Val;

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask("processor", function, args)
}

/// What the system tells the processor it handles, from what the processor says of itself
/// (CPUID 1's ECX and EDX, CPUID 6's EAX), as Linux works it out (`parts/processor.bravo`).
pub fn capabilities(ecx1: u32, edx1: u32, eax6: u32) -> u32 {
    ask("capabilities", vec![Val::Whole(ecx1 as i64), Val::Whole(edx1 as i64), Val::Whole(eax6 as i64)]).map_or(0, |v| v.whole() as u32)
}

/// What an Intel processor with EST, MWAIT and the thermal monitor is told (the Ivy Bridge in
/// the E6530): for `tools/acpitest`.
#[allow(dead_code)] // (for tools/acpitest)
pub fn intel_typical() -> u32 {
    capabilities(1 << 7 | 1 << 3, 1 << 22, 0)
}

/// `_OSC`'s identifier for processors (4077A616-290C-47BE-9EBD-D87058713953), as AML's
/// ToUUID lays it out.
const PROCESSOR_UUID: [u8; 16] = [0x16, 0xA6, 0x77, 0x40, 0x0C, 0x29, 0xBE, 0x47, 0x9E, 0xBD, 0xD8, 0x70, 0x58, 0x71, 0x39, 0x53];

/// One of the speeds the firmware lists, fastest first.
#[derive(Clone, Debug, PartialEq)]
pub struct PState {
    pub mhz: u32,
    pub mw: u32,
    pub latency_us: u32,
    /// What's written to ask for it (on Intel and AMD: the processor's own register's value).
    pub control: u64,
}

/// An idle state.
#[derive(Clone, Debug, PartialEq)]
pub struct CState {
    /// C1, C2 or C3 (the firmware's class: C3 may stop the caches looking after the devices').
    pub class: u8,
    pub latency_us: u32,
    pub mw: u32,
    pub how: Entry,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    /// MWAIT with this hint.
    Mwait(u32),
    /// HLT.
    Halt,
    /// Reading this I/O port (the old way).
    Port(u16),
    Other,
}

#[derive(Clone, Debug, Default)]
pub struct Processors {
    /// The processor objects (`Processor`, or devices with ACPI0007).
    pub paths: Vec<Name>,
    /// How the capabilities were told ("_OSC", "_PDC", or nothing to tell them to).
    pub told: &'static str,
    /// How many of the firmware's tables that loaded.
    pub tables_loaded: u32,
    pub speeds: Vec<PState>,
    /// The speeds are asked for through the processor's own register (`_PCT` FixedHW).
    pub own_register: bool,
    pub allowed: Option<u32>,
    pub idle: Vec<CState>,
}

/// The processor objects, in the namespace's order.
pub fn find<H: Host>(i: &Aml<H>) -> Vec<Name> {
    let mut out = Vec::new();
    for (p, kind) in i.devices() {
        match kind {
            "processor" => out.push(p),
            "device" => {
                if let Ok(Some(Value::String(s))) = eval(i, &p, "_HID", vec![]) {
                    if s == b"ACPI0007" {
                        out.push(p);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Tell each processor object what the system handles: `_OSC` where it's there and
/// accepts it, else `_PDC`. What was used.
pub fn tell<H: Host>(i: &Aml<H>, paths: &[Name], caps: u32) -> &'static str {
    let mut used = "nothing to tell";
    for p in paths {
        let mut buf = vec![0u8; 8];
        buf[4..8].copy_from_slice(&caps.to_le_bytes());
        let osc = eval(i, p, "_OSC", vec![Value::Buffer(PROCESSOR_UUID.to_vec()), Value::Integer(1), Value::Integer(2), Value::Buffer(buf)]);
        // Bits 1 to 3 of the first word say it failed, didn't know the UUID or the revision.
        let ok = matches!(&osc, Ok(Some(Value::Buffer(b))) if b.len() >= 4 && b[0] & 0x0E == 0);
        if ok {
            used = "_OSC";
            continue;
        }
        let mut pdc = vec![0u8; 12];
        pdc[0..4].copy_from_slice(&1u32.to_le_bytes());
        pdc[4..8].copy_from_slice(&1u32.to_le_bytes());
        pdc[8..12].copy_from_slice(&caps.to_le_bytes());
        if let Ok(Some(_)) = eval(i, p, "_PDC", vec![Value::Buffer(pdc)]) {
            if used != "_OSC" {
                used = "_PDC";
            }
        }
    }
    used
}

// What the firmware's code gave back, as the part takes it: a package's elements, each a
// package of its own (or not) whose elements are numbers or buffers.

fn item_val(v: &Value) -> Val {
    let number = match v {
        Value::Integer(x) => Val::Whole(*x as i64),
        _ => Val::Nothing,
    };
    let buffer = match v {
        Value::Buffer(b) => Val::List(b.iter().map(|&x| Val::Whole(x as i64)).collect()),
        _ => Val::Nothing,
    };
    Val::Record(String::from("Item"), vec![number, buffer])
}

fn entry_val(e: &Value) -> Val {
    let items = elements(e).map(|v| v.iter().map(item_val).collect()).unwrap_or_default();
    Val::Record(String::from("Entry"), vec![Val::Truth(matches!(e, Value::Package(_))), Val::List(items)])
}

fn entries_val(o: &Value) -> Val {
    Val::List(elements(o).unwrap_or_default().iter().map(entry_val).collect())
}

fn speed_of(v: &Val) -> PState {
    let n = |k: usize| v.field(k).whole();
    PState { mhz: n(0) as u32, mw: n(1) as u32, latency_us: n(2) as u32, control: n(3) as u64 }
}

fn idle_of(v: &Val) -> CState {
    let n = |k: usize| v.field(k).whole();
    let how = match n(3) {
        1 => Entry::Mwait(n(4) as u32),
        2 => Entry::Halt,
        3 => Entry::Port(n(4) as u16),
        _ => Entry::Other,
    };
    CState { class: n(0) as u8, latency_us: n(1) as u32, mw: n(2) as u32, how }
}

fn processors_val(p: &Processors) -> Val {
    let speeds = p.speeds.iter().map(|s| Val::Record(String::from("Speed"), vec![Val::Whole(s.mhz as i64), Val::Whole(s.mw as i64), Val::Whole(s.latency_us as i64), Val::Whole(s.control as i64)])).collect();
    let idle = p
        .idle
        .iter()
        .map(|c| {
            let (how, hint) = match c.how {
                Entry::Mwait(h) => (1, h as i64),
                Entry::Halt => (2, 0),
                Entry::Port(a) => (3, a as i64),
                Entry::Other => (0, 0),
            };
            Val::Record(String::from("Idle"), vec![Val::Whole(c.class as i64), Val::Whole(c.latency_us as i64), Val::Whole(c.mw as i64), Val::Whole(how), Val::Whole(hint)])
        })
        .collect();
    Val::Record(
        String::from("Processors"),
        vec![Val::Whole(p.paths.len() as i64), Val::Text(String::from(p.told)), Val::Whole(p.tables_loaded as i64), Val::List(speeds), Val::Truth(p.own_register), p.allowed.map_or(Val::Nothing, |a| Val::Whole(a as i64)), Val::List(idle)],
    )
}

/// The speeds the firmware lists, fastest first.
pub fn speeds<H: Host>(i: &Aml<H>, p: &Name) -> Result<Vec<PState>, Error> {
    let Some(o) = eval(i, p, "_PSS", vec![])? else { return Ok(Vec::new()) };
    Ok(ask("speeds", vec![entries_val(&o)]).map_or_else(Vec::new, |v| v.items().iter().map(speed_of).collect()))
}

/// The fastest speed allowed now, as an index into the list (0: all of them).
pub fn allowed<H: Host>(i: &Aml<H>, p: &Name) -> Result<Option<u32>, Error> {
    Ok(match eval(i, p, "_PPC", vec![])? {
        Some(Value::Integer(v)) => Some(v as u32),
        _ => None,
    })
}

/// Whether speeds are asked for through the processor's own register (`_PCT` FixedHW).
fn own_register<H: Host>(i: &Aml<H>, p: &Name) -> bool {
    let Ok(Some(o)) = eval(i, p, "_PCT", vec![]) else { return false };
    ask("own_register", vec![entry_val(&o)]).is_some_and(|v| v.truth())
}

/// The idle states, lightest first.
pub fn idle<H: Host>(i: &Aml<H>, p: &Name) -> Result<Vec<CState>, Error> {
    let Some(o) = eval(i, p, "_CST", vec![])? else { return Ok(Vec::new()) };
    Ok(ask("idle", vec![entries_val(&o)]).map_or_else(Vec::new, |v| v.items().iter().map(idle_of).collect()))
}

/// Everything at start: told, then read from the first processor (the others' are the
/// same on every PC so far).
pub fn start<H: Host>(i: &Aml<H>, caps: u32) -> Processors {
    let paths = find(i);
    let before = i.loaded();
    let told = tell(i, &paths, caps);
    let mut p = Processors { told, tables_loaded: i.loaded() - before, ..Processors::default() };
    if let Some(first) = paths.first() {
        p.speeds = speeds(i, first).unwrap_or_default();
        p.own_register = own_register(i, first);
        p.allowed = allowed(i, first).unwrap_or(None);
        p.idle = idle(i, first).unwrap_or_default();
    }
    p.paths = paths;
    p
}

/// The deepest MWAIT hint the firmware lists (None: it lists no MWAIT states).
pub fn deepest_mwait(p: &Processors) -> Option<u32> {
    ask("deepest_mwait", vec![processors_val(p)]).and_then(|v| v.maybe()).map(|h| h as u32)
}

/// What the speed control is told of the fastest speed allowed: None, nothing (speeds aren't
/// asked for by the processor's own register); else the cap's value (None: no cap).
pub fn cap(p: &Processors) -> Option<Option<u64>> {
    let c = ask("cap", vec![processors_val(p)])?;
    c.field(0).truth().then(|| c.field(1).maybe().map(|v| v as u64))
}

/// What Settings shows: the slowest and fastest speeds (MHz), how many, the fastest allowed
/// now; and the idle states ("C1, C2, C3").
pub fn now(p: &Processors) -> (Option<(u32, u32, usize, u32)>, String) {
    let Some(n) = ask("now", vec![processors_val(p)]) else { return (None, String::new()) };
    let w = |k: usize| n.field(k).whole();
    (n.field(0).truth().then(|| (w(1) as u32, w(2) as u32, w(3) as usize, w(4) as u32)), n.field(5).text())
}

/// One line for the log.
pub fn describe(p: &Processors) -> String {
    ask("describe", vec![processors_val(p)]).map_or_else(|| String::from("(the processor's part didn't answer)"), |v| v.text())
}
