//! What the firmware's code says about the processor: the speeds it lists (`_PSS`), the fastest
//! of them it allows just now (`_PPC`, lowered when the laptop is hot or on a weak charger),
//! and its idle states (`_CST`: how deep, how long to wake). First Theos tells it what the
//! system handles (`_OSC`, or the older `_PDC`), as Windows and Linux do at start: many
//! laptops only load those tables when told (the Latitude E6530 its idle states and the
//! other cores' speeds).
//!
//! Like `battery.rs` this uses only `alloc` and Theos's AML interpreter, so `tools/acpitest`
//! runs it against other laptops' tables.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::aml::interp::{Aml, Error, Host, Name, Value};
use crate::battery::{elements, eval};

/// What the system handles, as Intel's processor interface (and AMD's, which follows it)
/// numbers it. Linux gives these: C1 and the deeper states on each core by MWAIT (bits 3, 4,
/// 8, 9), throttling coordinated by software (7); and where the processor has them, speeds
/// by its own register with their coordination by software or hardware (0, 1, 5, 11: EST),
/// throttling by its own register (2) and speeds by collaboration (12: Intel's HWP).
pub const CAP_C_STATES: u32 = 0x0318;
pub const CAP_T_SWCOORD: u32 = 0x0080;
pub const CAP_EST: u32 = 0x082B;
pub const CAP_T_FFH: u32 = 0x0004;
pub const CAP_COLLAB: u32 = 0x1000;
pub const CAP_MWAIT: u32 = 0x0300;

/// The capabilities Linux gives a processor with EST, MWAIT and the thermal monitor (the
/// Ivy Bridge in the E6530): for `tools/acpitest`.
#[allow(dead_code)] // (for tools/acpitest)
pub const INTEL_TYPICAL: u32 = CAP_C_STATES | CAP_T_SWCOORD | CAP_EST | CAP_T_FFH;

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

fn int(v: &Value) -> Option<u64> {
    match v {
        Value::Integer(x) => Some(*x),
        _ => None,
    }
}

/// A Generic Register descriptor (ACPI 6.4.3.7) in a resource template: (space, bit width,
/// bit offset, address).
fn register(b: &[u8]) -> Option<(u8, u8, u8, u64)> {
    if b.len() < 15 || b[0] != 0x82 {
        return None;
    }
    Some((b[3], b[4], b[5], u64::from_le_bytes(b[7..15].try_into().ok()?)))
}

/// The speeds the firmware lists, fastest first.
pub fn speeds<H: Host>(i: &Aml<H>, p: &Name) -> Result<Vec<PState>, Error> {
    let Some(o) = eval(i, p, "_PSS", vec![])? else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for e in elements(&o).unwrap_or_default() {
        let Some(v) = elements(&e) else { continue };
        let n = |k: usize| v.get(k).and_then(int);
        if let (Some(mhz), Some(control)) = (n(0), n(4)) {
            out.push(PState { mhz: mhz as u32, mw: n(1).unwrap_or(0) as u32, latency_us: n(2).unwrap_or(0) as u32, control });
        }
    }
    Ok(out)
}

/// The fastest speed allowed now, as an index into the list (0: all of them).
pub fn allowed<H: Host>(i: &Aml<H>, p: &Name) -> Result<Option<u32>, Error> {
    Ok(eval(i, p, "_PPC", vec![])?.as_ref().and_then(int).map(|v| v as u32))
}

/// Whether speeds are asked for through the processor's own register (`_PCT` FixedHW).
fn own_register<H: Host>(i: &Aml<H>, p: &Name) -> bool {
    let Ok(Some(o)) = eval(i, p, "_PCT", vec![]) else { return false };
    let Some(v) = elements(&o) else { return false };
    matches!(v.first(), Some(Value::Buffer(b)) if register(b).is_some_and(|r| r.0 == 0x7F))
}

/// The idle states, lightest first.
pub fn idle<H: Host>(i: &Aml<H>, p: &Name) -> Result<Vec<CState>, Error> {
    let Some(o) = eval(i, p, "_CST", vec![])? else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for e in elements(&o).unwrap_or_default().into_iter().skip(1) {
        let Some(v) = elements(&e) else { continue };
        let Some(Value::Buffer(reg)) = v.first() else { continue };
        let (class, latency, mw) = (v.get(1).and_then(int), v.get(2).and_then(int), v.get(3).and_then(int));
        let Some(class) = class else { continue };
        let how = match register(reg) {
            // Fixed hardware, Intel's (vendor 1), class 1 (C1 by HLT) or 2 (MWAIT).
            Some((0x7F, 1, 2, a)) => Entry::Mwait(a as u32),
            Some((0x7F, _, 1, _)) => Entry::Halt,
            Some((0x01, _, _, a)) => Entry::Port(a as u16),
            Some((0x7F, ..)) if class == 1 => Entry::Halt,
            _ => Entry::Other,
        };
        out.push(CState { class: class as u8, latency_us: latency.unwrap_or(0) as u32, mw: mw.unwrap_or(0) as u32, how });
    }
    Ok(out)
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
    p.idle.iter().filter_map(|c| match c.how {
        Entry::Mwait(h) => Some(h),
        _ => None,
    }).max_by_key(|h| (h >> 4, h & 0xF))
}

/// One line for the log.
pub fn describe(p: &Processors) -> String {
    let mut s = format!("{} processor object(s), capabilities told by {}", p.paths.len(), p.told);
    if p.tables_loaded > 0 {
        s.push_str(&format!(" (the firmware loaded {} more table(s))", p.tables_loaded));
    }
    match (p.speeds.last(), p.speeds.first()) {
        (Some(lo), Some(hi)) => s.push_str(&format!(
            "; speeds {} to {} MHz in {} steps{}, the fastest allowed now {}",
            lo.mhz,
            hi.mhz,
            p.speeds.len(),
            if p.own_register { " (by the processor's own register)" } else { "" },
            match p.allowed {
                Some(k) if (k as usize) < p.speeds.len() => format!("{} MHz", p.speeds[k as usize].mhz),
                _ => String::from("unknown"),
            }
        )),
        _ => s.push_str("; no speeds listed"),
    }
    if p.idle.is_empty() {
        s.push_str("; no idle states listed");
    } else {
        s.push_str("; idle states");
        for (k, c) in p.idle.iter().enumerate() {
            let how = match c.how {
                Entry::Mwait(h) => format!("MWAIT {:#04x}", h),
                Entry::Halt => String::from("HLT"),
                Entry::Port(a) => format!("port {:#x}", a),
                Entry::Other => String::from("?"),
            };
            s.push_str(&format!("{} C{} ({}, {} µs)", if k == 0 { "" } else { "," }, c.class, how, c.latency_us));
        }
    }
    s
}
