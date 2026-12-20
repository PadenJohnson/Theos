//! What the firmware's processor packages meant, as Theos's kernel worked it out in Rust
//! (`src/processor.rs`, and `capabilities`, `apply_allowed` and `publish_processor` from
//! `src/aml/mod.rs`, until 20 December 2026), kept here to hold the Bravo part
//! (`src/parts/processor.bravo`) against. The firmware's code isn't run here: each function
//! takes what its call gave back (`V`, the values of Theos's AML interpreter that matter).

/// A value the firmware's code gives back.
#[derive(Clone, Debug)]
pub enum V {
    Integer(u64),
    Buffer(Vec<u8>),
    Package(Vec<V>),
    String(Vec<u8>),
}

pub const CAP_C_STATES: u32 = 0x0318;
pub const CAP_T_SWCOORD: u32 = 0x0080;
pub const CAP_EST: u32 = 0x082B;
pub const CAP_T_FFH: u32 = 0x0004;
pub const CAP_COLLAB: u32 = 0x1000;
pub const CAP_MWAIT: u32 = 0x0300;

#[derive(Clone, Debug, PartialEq)]
pub struct PState {
    pub mhz: u32,
    pub mw: u32,
    pub latency_us: u32,
    pub control: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CState {
    pub class: u8,
    pub latency_us: u32,
    pub mw: u32,
    pub how: Entry,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    Mwait(u32),
    Halt,
    Port(u16),
    Other,
}

#[derive(Clone, Debug, Default)]
pub struct Processors {
    /// (How many processor objects: the original kept their paths.)
    pub objects: usize,
    pub told: String,
    pub tables_loaded: u32,
    pub speeds: Vec<PState>,
    pub own_register: bool,
    pub allowed: Option<u32>,
    pub idle: Vec<CState>,
}

/// `battery::elements`.
fn elements(o: &V) -> Option<Vec<V>> {
    match o {
        V::Package(p) => Some(p.clone()),
        _ => None,
    }
}

fn int(v: &V) -> Option<u64> {
    match v {
        V::Integer(x) => Some(*x),
        _ => None,
    }
}

/// `capabilities` in `aml/mod.rs`, from CPUID 1's ECX and EDX and CPUID 6's EAX.
pub fn capabilities(c1_ecx: u32, c1_edx: u32, c6_eax: u32) -> u32 {
    let mut caps = CAP_C_STATES | CAP_T_SWCOORD;
    if c1_ecx & (1 << 7) != 0 {
        caps |= CAP_EST;
    }
    if c1_edx & (1 << 22) != 0 {
        caps |= CAP_T_FFH;
    }
    if c6_eax & (1 << 7) != 0 {
        caps |= CAP_COLLAB;
    }
    if c1_ecx & (1 << 3) == 0 {
        caps &= !CAP_MWAIT;
    }
    caps
}

/// A Generic Register descriptor (ACPI 6.4.3.7) in a resource template: (space, bit width,
/// bit offset, address).
fn register(b: &[u8]) -> Option<(u8, u8, u8, u64)> {
    if b.len() < 15 || b[0] != 0x82 {
        return None;
    }
    Some((b[3], b[4], b[5], u64::from_le_bytes(b[7..15].try_into().ok()?)))
}

/// The speeds the firmware lists, fastest first (`o`: what `_PSS` gave).
pub fn speeds(o: &V) -> Vec<PState> {
    let mut out = Vec::new();
    for e in elements(o).unwrap_or_default() {
        let Some(v) = elements(&e) else { continue };
        let n = |k: usize| v.get(k).and_then(int);
        if let (Some(mhz), Some(control)) = (n(0), n(4)) {
            out.push(PState { mhz: mhz as u32, mw: n(1).unwrap_or(0) as u32, latency_us: n(2).unwrap_or(0) as u32, control });
        }
    }
    out
}

/// Whether speeds are asked for through the processor's own register (`o`: what `_PCT`
/// gave).
pub fn own_register(o: &V) -> bool {
    let Some(v) = elements(o) else { return false };
    matches!(v.first(), Some(V::Buffer(b)) if register(b).is_some_and(|r| r.0 == 0x7F))
}

/// The idle states, lightest first (`o`: what `_CST` gave).
pub fn idle(o: &V) -> Vec<CState> {
    let mut out = Vec::new();
    for e in elements(o).unwrap_or_default().into_iter().skip(1) {
        let Some(v) = elements(&e) else { continue };
        let Some(V::Buffer(reg)) = v.first() else { continue };
        let (class, latency, mw) = (v.get(1).and_then(int), v.get(2).and_then(int), v.get(3).and_then(int));
        let Some(class) = class else { continue };
        let how = match register(reg) {
            Some((0x7F, 1, 2, a)) => Entry::Mwait(a as u32),
            Some((0x7F, _, 1, _)) => Entry::Halt,
            Some((0x01, _, _, a)) => Entry::Port(a as u16),
            Some((0x7F, ..)) if class == 1 => Entry::Halt,
            _ => Entry::Other,
        };
        out.push(CState { class: class as u8, latency_us: latency.unwrap_or(0) as u32, mw: mw.unwrap_or(0) as u32, how });
    }
    out
}

/// The deepest MWAIT hint the firmware lists (None: it lists no MWAIT states).
pub fn deepest_mwait(p: &Processors) -> Option<u32> {
    p.idle.iter().filter_map(|c| match c.how {
        Entry::Mwait(h) => Some(h),
        _ => None,
    }).max_by_key(|h| (h >> 4, h & 0xF))
}

/// What `apply_allowed` told the speed control: None if nothing, else the cap.
pub fn applied(p: &Processors) -> Option<Option<u64>> {
    if !p.own_register {
        return None;
    }
    let control = match p.allowed {
        Some(k) if k > 0 => p.speeds.get(k as usize).map(|s| s.control),
        _ => None,
    };
    Some(control)
}

/// What `publish_processor` published: the speeds (slowest, fastest, how many, the fastest
/// allowed) and the idle states.
pub fn published(p: &Processors) -> (Option<(u32, u32, usize, u32)>, String) {
    let speeds = match (p.speeds.last(), p.speeds.first()) {
        (Some(lo), Some(hi)) => {
            let allowed = p.allowed.and_then(|k| p.speeds.get(k as usize)).map_or(hi.mhz, |s| s.mhz);
            Some((lo.mhz, hi.mhz, p.speeds.len(), allowed))
        }
        _ => None,
    };
    let idle = p.idle.iter().map(|c| format!("C{}", c.class)).collect::<Vec<_>>().join(", ");
    (speeds, idle)
}

/// One line for the log.
pub fn describe(p: &Processors) -> String {
    let mut s = format!("{} processor object(s), capabilities told by {}", p.objects, p.told);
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
