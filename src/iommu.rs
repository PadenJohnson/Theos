//! Devices kept to Theos's own memory: Intel's VT-d (the IOMMU, PCs).
//!
//! A device reads and writes memory by itself (DMA), at whatever address it's given, or
//! whatever address it decides on if it's faulty or made to do harm: a card in an
//! ExpressCard or Thunderbolt port can read every byte of memory unless something stands in
//! the way. VT-d is that something: the chipset looks up each device's addresses in tables
//! of Theos's, and refuses what isn't there.
//!
//! Theos's tables give each device that was there when Theos started exactly the memory
//! Theos hands devices: its two pools (the heap and the small pool below 4 GiB, where every
//! buffer a driver gives a device lives), at their own addresses, and the stretches the
//! firmware says a device needs (RMRR: USB controllers the firmware played a keyboard
//! through, the graphics chip's own memory). Nothing else: not Theos's code or data, not
//! the firmware's memory, not the rest of RAM. A device that turns up later (plugged into
//! a port while Theos runs) gets no entry at all, so it can't reach memory.
//!
//! A unit that looks after nothing but the built-in graphics chip is left off (its memory and the
//! screen depend on things Theos doesn't need to touch); the graphics chip is kept to its
//! own memory by its own tables (the GTT) anyway.
//!
//! **Proven before trusted**, as deep idle was: Settings.txt notes `iommu=1` before it's
//! switched on (a start that finds 1 leaves it off: the last try hung), and `2` a minute
//! later. Meanwhile, and after, the chipset's fault records are read every second: a device
//! Theos let in that was refused something means the tables are missing something it
//! needs, so VT-d is switched off at once (`iommu=4`, and the log says which device and
//! which address); a device that was kept out is only noted. Boot options `noiommu` (leave
//! it off) and `iommu` (try it even after a failed try).

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use crate::sync::Mutex;

/// Settings marks (`Settings::iommu`).
pub const UNTRIED: u8 = 0;
pub const TRYING: u8 = 1;
pub const WORKS: u8 = 2;
pub const FAILED: u8 = 3;
pub const FAULTED: u8 = 4;

const VER: u64 = 0x00;
const CAP: u64 = 0x08;
const ECAP: u64 = 0x10;
const GCMD: u64 = 0x18;
const GSTS: u64 = 0x1C;
const RTADDR: u64 = 0x20;
const CCMD: u64 = 0x28;
const FSTS: u64 = 0x34;

struct Unit {
    regs: u64,
    cap: u64,
    ecap: u64,
    /// Root table (physical): what's programmed into the unit.
    root: u64,
}

/// What's known, for the log, the check and Settings.
#[derive(Clone, Default)]
pub struct Summary {
    pub units: usize,
    pub on: bool,
    pub devices: usize,
    pub regions: usize,
    pub refused: u64,
    pub note: String,
}

static UNITS: Mutex<Vec<Unit>> = Mutex::new(Vec::new());
static SUMMARY: Mutex<Option<Summary>> = Mutex::new(None);
static ON: AtomicBool = AtomicBool::new(false);
/// Faults from a device Theos let in (the trial's verdict), and kept-out devices' faults.
static OWN_FAULT: Mutex<Option<String>> = Mutex::new(None);
static REFUSED: AtomicU64 = AtomicU64::new(0);
/// (bus << 8 | devfn) of every device given an entry.
static LET_IN: Mutex<Vec<u16>> = Mutex::new(Vec::new());

fn r32(a: u64) -> u32 {
    unsafe { core::ptr::read_volatile(a as *const u32) }
}
fn w32(a: u64, v: u32) {
    unsafe { core::ptr::write_volatile(a as *mut u32, v) }
}
fn r64(a: u64) -> u64 {
    r32(a) as u64 | (r32(a + 4) as u64) << 32
}
fn w64(a: u64, v: u64) {
    w32(a, v as u32);
    w32(a + 4, (v >> 32) as u32);
}

fn new_table() -> *mut u64 {
    let p = unsafe { alloc::alloc::alloc_zeroed(core::alloc::Layout::from_size_align(4096, 4096).unwrap()) } as *mut u64;
    assert!(!p.is_null(), "no memory for VT-d tables");
    p
}

/// Every cache line of a table written back, for a unit that doesn't look in the caches.
fn flush_table(t: *const u64) {
    for k in (0..4096).step_by(64) {
        crate::cpu::flush_line(t as usize + k);
    }
}

/// One unit as the DMAR table lists it: its registers, whether it takes every device not
/// listed elsewhere, and the devices it lists (bus, devfn, whether a whole bridge's).
struct Listed {
    base: u64,
    all: bool,
    scope: Vec<(u8, u8, bool)>,
}

/// A device scope's path (device and function pairs, each a bridge but the last) followed
/// from its first bus: the bus and devfn it ends at.
fn follow(start_bus: u8, path: &[u8]) -> Option<(u8, u8)> {
    let pairs: Vec<(u8, u8)> = path.chunks_exact(2).map(|p| (p[0], p[1])).collect();
    let (last, through) = pairs.split_last()?;
    let mut bus = start_bus;
    for &(dev, func) in through {
        bus = crate::pci::read8(bus, dev, func, 0x19);
    }
    Some((bus, last.0 << 3 | last.1))
}

fn scopes(b: &[u8]) -> Vec<(u8, u8, bool)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 6 <= b.len() {
        let (kind, len) = (b[at], b[at + 1] as usize);
        if len < 6 || at + len > b.len() {
            break;
        }
        if kind == 1 || kind == 2 {
            if let Some((bus, devfn)) = follow(b[at + 5], &b[at + 6..at + len]) {
                out.push((bus, devfn, kind == 2));
            }
        }
        at += len;
    }
    out
}

/// The DMAR table: its units, and the stretches devices need (base, end, their devices).
fn read_dmar(t: &[u8]) -> (Vec<Listed>, Vec<(u64, u64, Vec<(u8, u8, bool)>)>) {
    let (mut units, mut regions) = (Vec::new(), Vec::new());
    let mut at = 48;
    while at + 4 <= t.len() {
        let kind = u16::from_le_bytes([t[at], t[at + 1]]);
        let len = u16::from_le_bytes([t[at + 2], t[at + 3]]) as usize;
        if len < 4 || at + len > t.len() {
            break;
        }
        let s = &t[at..at + len];
        let q = |o: usize| u64::from_le_bytes(s[o..o + 8].try_into().unwrap());
        match kind {
            // (Segment 0 only: Theos's devices are all there.)
            0 if len >= 16 && u16::from_le_bytes([s[6], s[7]]) == 0 => units.push(Listed { base: q(8), all: s[4] & 1 != 0, scope: scopes(&s[16..]) }),
            1 if len >= 24 && u16::from_le_bytes([s[6], s[7]]) == 0 => regions.push((q(8), q(16), scopes(&s[24..]))),
            _ => {}
        }
        at += len;
    }
    (units, regions)
}

/// Whether a device is in a scope list (itself, or under a listed bridge).
fn in_scope(scope: &[(u8, u8, bool)], bus: u8, devfn: u8) -> bool {
    scope.iter().any(|&(b, df, bridge)| {
        (b, df) == (bus, devfn) || (bridge && {
            let (sec, sub) = (crate::pci::read8(b, df >> 3, df & 7, 0x19), crate::pci::read8(b, df >> 3, df & 7, 0x1A));
            bus >= sec && bus <= sub && sec != 0
        })
    })
}

/// Second-level tables mapping these stretches (physical, at their own addresses): its top
/// table. 4 levels (48-bit) or 3 (39-bit); 2 MiB pages where the unit has them.
struct Tables {
    top: *mut u64,
    levels: u32,
    big: bool,
    flush: bool,
    made: Vec<*mut u64>,
}

impl Tables {
    fn new(levels: u32, big: bool, flush: bool) -> Tables {
        let top = new_table();
        Tables { top, levels, big, flush, made: vec![top] }
    }

    fn put(&mut self, at: u64, size_level: u32) {
        let hhdm = crate::memory::hhdm();
        let mut table = self.top;
        for level in (size_level + 1..=self.levels).rev() {
            let e = unsafe { table.add(((at >> (12 + 9 * (level - 1))) & 511) as usize) };
            if unsafe { *e } & 3 == 0 {
                let t = new_table();
                self.made.push(t);
                unsafe { *e = crate::memory::phys_of(t) | 3 };
            }
            // (Already inside a 2 MiB page: mapped.)
            if unsafe { *e } & (1 << 7) != 0 {
                return;
            }
            table = ((unsafe { *e } & 0x000F_FFFF_FFFF_F000) + hhdm) as *mut u64;
        }
        let e = unsafe { table.add(((at >> (12 + 9 * (size_level - 1))) & 511) as usize) };
        unsafe { *e = at | 3 | if size_level == 2 { 1 << 7 } else { 0 } };
    }

    /// Map [start, end) (rounded out to pages).
    fn map(&mut self, start: u64, end: u64) {
        let mut at = start & !0xFFF;
        let end = (end + 0xFFF) & !0xFFF;
        while at < end {
            if self.big && at % (2 << 20) == 0 && end - at >= 2 << 20 {
                self.put(at, 2);
                at += 2 << 20;
            } else {
                self.put(at, 1);
                at += 4096;
            }
        }
    }

    fn done(&self) {
        if self.flush {
            for &t in &self.made {
                flush_table(t);
            }
        }
    }
}

/// Wait for a unit's status bit (up to a second).
fn wait_status(regs: u64, bit: u32, set: bool) -> bool {
    let end = crate::cpu::now_us() + 1_000_000;
    while (r32(regs + GSTS) & bit != 0) != set {
        if crate::cpu::now_us() > end {
            return false;
        }
        core::hint::spin_loop();
    }
    true
}

/// A one-shot command (GCMD), the persistent ones it has on kept as they are.
fn command(regs: u64, bit: u32) {
    let keep = r32(regs + GSTS) & 0x96FF_FFFF;
    w32(regs + GCMD, keep | bit);
}

/// Program a unit's root table, forget what it cached, and switch translation on.
fn switch_on(u: &Unit) -> Result<(), &'static str> {
    let regs = u.regs;
    w64(regs + RTADDR, u.root);
    command(regs, 1 << 30);
    if !wait_status(regs, 1 << 30, true) {
        return Err("the unit didn't take its root table");
    }
    // (Some units need their write buffers flushed first.)
    if u.cap & (1 << 4) != 0 {
        command(regs, 1 << 27);
        wait_status(regs, 1 << 27, false);
    }
    // Every cached context entry, then every cached translation, forgotten.
    w64(regs + CCMD, 1 << 63 | 1 << 61);
    let end = crate::cpu::now_us() + 1_000_000;
    while r64(regs + CCMD) & (1 << 63) != 0 {
        if crate::cpu::now_us() > end {
            return Err("the unit didn't forget its context entries");
        }
    }
    let iotlb = regs + ((u.ecap >> 8) & 0x3FF) * 16 + 8;
    w64(iotlb, 1 << 63 | 1 << 60 | 1 << 49 | 1 << 48);
    while r64(iotlb) & (1 << 63) != 0 {
        if crate::cpu::now_us() > end {
            return Err("the unit didn't forget its translations");
        }
    }
    command(regs, 1 << 31);
    if !wait_status(regs, 1 << 31, true) {
        return Err("translation didn't switch on");
    }
    Ok(())
}

fn switch_off(u: &Unit) {
    let keep = r32(u.regs + GSTS) & 0x96FF_FFFF & !(1 << 31);
    w32(u.regs + GCMD, keep);
    wait_status(u.regs, 1 << 31, false);
}

fn find_cap(d: &crate::pci::Device, id: u8) -> Option<u8> {
    if d.read(0x04) & (1 << 20) == 0 {
        return None;
    }
    let mut at = (d.read(0x34) & 0xFC) as u8;
    for _ in 0..48 {
        if at == 0 {
            return None;
        }
        let v = d.read(at);
        if v & 0xFF == id as u32 {
            return Some(at);
        }
        at = ((v >> 8) & 0xFC) as u8;
    }
    None
}

/// "00:1d.0".
fn bdf(sid: u16) -> String {
    format!("{:02x}:{:02x}.{}", sid >> 8, (sid >> 3) & 31, sid & 7)
}

/// At start, after the desktop (devices set up and running): build the tables and switch
/// VT-d on, if the firmware lists it and `mark` (the settings' trial mark) allows. Returns
/// the mark to save first (TRYING) if it's about to be tried; `save` saves it and says
/// whether it was saved (it's only tried once the mark is safe).
pub fn start(mark: u8, save: &mut dyn FnMut(u8) -> bool) {
    let Some(t) = crate::firmware::table(b"DMAR") else {
        kprintln!("iommu: the firmware lists no VT-d (it may be off in the computer's setup)");
        *SUMMARY.lock() = Some(Summary { note: String::from("the firmware lists no VT-d (it may be off in the computer's setup)"), ..Summary::default() });
        return;
    };
    let (listed, regions) = read_dmar(t);
    let mut summary = Summary { units: listed.len(), regions: regions.len(), ..Summary::default() };
    let forced = crate::boot_option("iommu");
    let why_not = if crate::boot_option("noiommu") {
        Some("boot option noiommu")
    } else if !forced && (mark == FAILED || mark == TRYING) {
        Some("a try here before never finished")
    } else if !forced && mark == FAULTED {
        Some("a device here needed memory it wasn't given, the last time")
    } else {
        None
    };
    if let Some(w) = why_not {
        kprintln!("iommu: VT-d listed ({} unit(s), {} reserved stretch(es)); left off: {}", listed.len(), regions.len(), w);
        summary.note = String::from(w);
        *SUMMARY.lock() = Some(summary);
        return;
    }
    if !save(TRYING) {
        kprintln!("iommu: not tried (nowhere to note the trial)");
        summary.note = String::from("not tried: no Theos storage to note the trial in");
        *SUMMARY.lock() = Some(summary);
        return;
    }
    let devices: Vec<crate::pci::Device> = crate::pci::scan().into_iter().filter(|d| d.domain == 0).collect();
    let pools = crate::memory::pools();
    let (mut units, mut let_in) = (Vec::new(), Vec::new());
    let mut notes = Vec::new();
    for (k, l) in listed.iter().enumerate() {
        let scope: Vec<String> = l.scope.iter().map(|&(b, df, br)| format!("{}{}", bdf((b as u16) << 8 | df as u16), if br { " and below" } else { "" })).collect();
        kprintln!("iommu: unit {} at {:#x}: {}", k, l.base, if l.all { String::from("every device not listed elsewhere") } else { scope.join(", ") });
        // The devices this unit looks after.
        let mine: Vec<&crate::pci::Device> = devices
            .iter()
            .filter(|d| {
                let devfn = d.dev << 3 | d.func;
                if l.all {
                    !listed.iter().any(|o| !o.all && in_scope(&o.scope, d.bus, devfn))
                } else {
                    in_scope(&l.scope, d.bus, devfn)
                }
            })
            .collect();
        // (A unit for nothing but the graphics chip: Intel's own, left alone.)
        if !l.all && !mine.is_empty() && mine.iter().all(|d| d.class == 0x03) {
            notes.push(format!("unit {} (the graphics chip's) left off", k));
            continue;
        }
        let regs = crate::memory::map_mmio(l.base, 4096);
        let (cap, ecap) = (r64(regs + CAP), r64(regs + ECAP));
        if r32(regs + GSTS) & (1 << 31) != 0 {
            notes.push(format!("unit {} already on (the firmware's): left as it is", k));
            continue;
        }
        let sagaw = (cap >> 8) & 0x1F;
        let levels = if sagaw & 4 != 0 {
            4
        } else if sagaw & 2 != 0 {
            3
        } else {
            notes.push(format!("unit {}: no address width Theos uses", k));
            continue;
        };
        let flush = ecap & 1 == 0;
        let big = cap & (1 << 34) != 0;
        // (Domain 0 is reserved on units that cache non-present entries.)
        // Tables: one for the devices with nothing of their own to reach, one each for those
        // with reserved stretches.
        let mut shared = Tables::new(levels, big, flush);
        for &(base, len) in pools.iter().filter(|p| p.1 > 0) {
            shared.map(base, base + len);
        }
        shared.done();
        let root = new_table();
        let mut ctx: Vec<*mut u64> = Vec::new();
        // (Domain 1 for the shared tables; 0 is reserved on units that cache misses.)
        let mut next_domain = 2;
        // Requests from devices behind a bridge to old-style PCI arrive under the bridge's
        // secondary bus and devfn 0: that gets the shared tables too.
        let mut also: Vec<(u8, u8)> = Vec::new();
        for d in mine.iter().filter(|d| d.class == 0x06 && d.subclass == 0x04) {
            let pcie = find_cap(d, 0x10);
            let to_pci = match pcie {
                None => true,
                Some(c) => matches!((d.read(c) >> 20) & 0xF, 7 | 8),
            };
            let sec = d.read8(0x19);
            if to_pci && sec != 0 {
                also.push((sec, 0));
            }
        }
        let mut entries: Vec<(u8, u8)> = mine.iter().map(|d| (d.bus, d.dev << 3 | d.func)).collect();
        for a in also {
            if !entries.contains(&a) {
                entries.push(a);
            }
        }
        // (Boot option "iommufaulttest": the network card let in with nothing to reach, so
        // its first frame is refused and the safety net below has something to catch.)
        let empty = crate::boot_option("iommufaulttest").then(new_table);
        let is_net = |bus: u8, devfn: u8| mine.iter().any(|d| d.class == 0x02 && (d.bus, d.dev << 3 | d.func) == (bus, devfn));
        for (d_bus, devfn) in entries {
            let own: Vec<&(u64, u64, Vec<(u8, u8, bool)>)> = regions.iter().filter(|r| in_scope(&r.2, d_bus, devfn)).collect();
            let (top, domain) = if let Some(e) = empty.filter(|_| is_net(d_bus, devfn)) {
                if flush {
                    flush_table(e);
                }
                (e, 99)
            } else if own.is_empty() {
                (shared.top, 1)
            } else {
                let mut t = Tables::new(levels, big, flush);
                for &(base, len) in pools.iter().filter(|p| p.1 > 0) {
                    t.map(base, base + len);
                }
                for r in &own {
                    t.map(r.0, r.1 + 1);
                }
                t.done();
                let dom = next_domain;
                next_domain += 1;
                let top = t.top;
                core::mem::forget(t);
                (top, dom)
            };
            // The bus's context table, made when first needed.
            let re = unsafe { root.add(d_bus as usize * 2) };
            if unsafe { *re } & 1 == 0 {
                let c = new_table();
                ctx.push(c);
                unsafe { *re = crate::memory::phys_of(c) | 1 };
            }
            let c = (unsafe { *re } & !0xFFF) + crate::memory::hhdm();
            let ce = (c as *mut u64).wrapping_add(devfn as usize * 2);
            unsafe {
                *ce.add(1) = (levels as u64 - 2) | (domain as u64) << 8;
                *ce = crate::memory::phys_of(top) | 1;
            }
            let_in.push((d_bus as u16) << 8 | devfn as u16);
        }
        core::mem::forget(shared);
        if flush {
            flush_table(root);
            for &c in &ctx {
                flush_table(c);
            }
        }
        crate::cpu::full_fence();
        units.push(Unit { regs, cap, ecap, root: crate::memory::phys_of(root) });
        summary.devices += mine.len();
        kprintln!("iommu: unit {} (VT-d {}.{}, {}-level tables{}{}): {} device(s) given Theos's pools", k, (r32(regs + VER) >> 4) & 0xF, r32(regs + VER) & 0xF, levels, if big { ", 2 MiB pages" } else { "" }, if flush { ", tables written back from the caches" } else { "" }, mine.len());
    }
    let mut ok = 0;
    for u in &units {
        match switch_on(u) {
            Ok(()) => ok += 1,
            Err(e) => {
                kprintln!("iommu: {}; switched off again", e);
                switch_off(u);
            }
        }
    }
    summary.on = ok > 0 && ok == units.len();
    if units.is_empty() {
        // (Nothing Theos switches on here: the mark goes back to untried.)
        save(UNTRIED);
    } else if !summary.on {
        for u in &units {
            switch_off(u);
        }
        save(FAULTED);
    }
    ON.store(summary.on, Relaxed);
    *LET_IN.lock() = let_in;
    summary.note = notes.join("; ");
    kprintln!(
        "iommu: {}: {} device(s) reach only Theos's heap and low pool ({} MiB){}; anything plugged in from now on is kept out{}",
        if summary.on { "on" } else { "not on" },
        summary.devices,
        pools.iter().map(|p| p.1).sum::<u64>() >> 20,
        if regions.is_empty() { String::new() } else { format!(", with the firmware's {} reserved stretch(es) for the devices it names", regions.len()) },
        if notes.is_empty() { String::new() } else { format!(" ({})", notes.join("; ")) }
    );
    *UNITS.lock() = units;
    *SUMMARY.lock() = Some(summary);
}

/// Each second from the main loop: the units' fault records read and cleared. A device
/// Theos let in that was refused: switched off, and the answer is the mark to save (FAULTED).
pub fn turn() -> Option<u8> {
    if !ON.load(Relaxed) {
        return None;
    }
    let units = UNITS.lock();
    let let_in = LET_IN.lock();
    let mut off = None;
    for u in units.iter() {
        if r32(u.regs + FSTS) & 2 == 0 {
            continue;
        }
        let (fro, nfr) = (((u.cap >> 24) & 0x3FF) * 16, ((u.cap >> 40) & 0xFF) + 1);
        for k in 0..nfr {
            let rec = u.regs + fro + k * 16;
            let hi = r64(rec + 8);
            if hi & (1 << 63) == 0 {
                continue;
            }
            let lo = r64(rec);
            let sid = hi as u16;
            let reason = (hi >> 32) as u8;
            let writing = hi & (1 << 62) == 0;
            // (Cleared by writing its F bit.)
            w32(rec + 12, 1 << 31);
            REFUSED.fetch_add(1, Relaxed);
            let what = format!("device {} was refused {} {:#x} (reason {:#x})", bdf(sid), if writing { "writing at" } else { "reading" }, lo & !0xFFF, reason);
            if let_in.contains(&sid) {
                kprintln!("iommu: {}: it needs memory Theos didn't give it; VT-d switched off", what);
                *OWN_FAULT.lock() = Some(what);
                off = Some(FAULTED);
            } else {
                kprintln!("iommu: {} (it wasn't let in)", what);
            }
        }
        w32(u.regs + FSTS, r32(u.regs + FSTS));
    }
    if off.is_some() {
        for u in units.iter() {
            switch_off(u);
        }
        ON.store(false, Relaxed);
        if let Some(s) = SUMMARY.lock().as_mut() {
            s.on = false;
        }
    }
    off
}

/// After deep sleep or hibernation: the units set up again (their registers were lost; the
/// tables are still in memory).
pub fn after_sleep() {
    if !ON.load(Relaxed) {
        return;
    }
    for u in UNITS.lock().iter() {
        if let Err(e) = switch_on(u) {
            kprintln!("iommu: after sleep: {}", e);
        }
    }
}

/// Before switching off or restarting: translation off, so the firmware and the next system
/// find the chipset as they expect.
pub fn stop() {
    if ON.swap(false, Relaxed) {
        for u in UNITS.lock().iter() {
            switch_off(u);
        }
    }
}

/// For the check of this computer and Settings.
pub fn summary() -> Option<Summary> {
    let mut s = SUMMARY.lock().clone()?;
    s.refused = REFUSED.load(Relaxed);
    if let Some(f) = OWN_FAULT.lock().as_ref() {
        s.note = f.clone();
    }
    Some(s)
}
