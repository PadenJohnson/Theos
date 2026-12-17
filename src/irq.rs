//! Devices that interrupt instead of being asked (PCs): message-signalled interrupts (MSI and
//! MSI-X, which every PCI Express device has) for the devices whose drivers ask for them.
//!
//! Theos's drivers look at their devices in the main loop, as they always have; what changes
//! is when the loop runs. A device that's been heard from wakes the first core at once, so
//! the loop no longer has to wake every 30 milliseconds just in case (a USB mouse, a
//! Bluetooth adapter, the local network). Three rules keep it quick, frugal and safe:
//!
//! - **The interrupt only rings a doorbell.** No driver code runs inside it: it notes which
//!   device it was, counts it, acknowledges it and returns, and the device's own code runs in
//!   the main loop as before. Nothing a device sends can reach further than one bit.
//! - **Proven before trusted.** Each device is made to send one interrupt on purpose when it's
//!   set up (`prove`). Only if it arrives does Theos stop asking that device; otherwise it
//!   carries on asking, as before, and the log says so.
//! - **A storm guard.** A device that sends more than 20,000 interrupts a second for a whole
//!   tenth of a second (a fault, or a device that means harm) is silenced: its interrupt
//!   switched off and the device asked again, with a line in the log.
//!
//! Every source's count goes to the log once a minute (`report`), with the doorbell's wakes.
//! After deep sleep or hibernation each source is set up again (`after_sleep`): the
//! firmware puts back a device's header, not its interrupt registers.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use crate::pci::Device;
use crate::sync::Mutex;

/// The vectors handed out: 0x90 to 0xCF (one each).
const FIRST: u8 = 0x90;
const COUNT: usize = 64;

/// More than this many in a tenth of a second is a storm.
const STORM: u32 = 2_000;

#[derive(Clone, Copy, PartialEq, Debug)]
enum How {
    Msi { cap: u8 },
    MsiX { cap: u8, entry: u64 },
}

struct Source {
    name: String,
    dev: Device,
    how: How,
    proven: bool,
    silenced: bool,
}

static SOURCES: Mutex<Vec<Source>> = Mutex::new(Vec::new());
/// Per vector: rung since last looked at, the count since the last report, the count in the
/// current tenth of a second, and that tenth's number.
static RUNG: [AtomicBool; COUNT] = [const { AtomicBool::new(false) }; COUNT];
static SEEN: [AtomicU64; COUNT] = [const { AtomicU64::new(0) }; COUNT];
static BURST: [AtomicU32; COUNT] = [const { AtomicU32::new(0) }; COUNT];
static WINDOW: [AtomicU64; COUNT] = [const { AtomicU64::new(0) }; COUNT];
/// A source the storm guard silenced (its vector's bit), for the main loop to see to.
static STORMED: AtomicU64 = AtomicU64::new(0);

/// Whether a vector is one of these.
pub fn owns(vector: u8) -> bool {
    (FIRST..FIRST + COUNT as u8).contains(&vector)
}

/// In the interrupt (with interrupts off): ring the doorbell, count, watch for a storm. The
/// local APIC is acknowledged by the caller.
pub fn arrived(vector: u8) {
    let k = (vector - FIRST) as usize;
    RUNG[k].store(true, Relaxed);
    SEEN[k].fetch_add(1, Relaxed);
    let tenth = crate::cpu::now_us() / 100_000;
    if WINDOW[k].swap(tenth, Relaxed) != tenth {
        BURST[k].store(0, Relaxed);
    }
    if BURST[k].fetch_add(1, Relaxed) + 1 == STORM {
        STORMED.fetch_or(1 << k, Relaxed);
        // Masked at once (MSI-X: the entry's own mask; MSI: at the device's command, below,
        // by the main loop, since the capability may not have one).
        silence_now(k);
    }
}

/// The MSI address for the first core (physical destination, fixed delivery).
fn address() -> u32 {
    0xFEE0_0000 | (crate::interrupts::first_core_id() & 0xFF) << 12
}

fn find_cap(d: &Device, id: u8) -> Option<u8> {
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

/// Program a source's registers for its vector (also after deep sleep).
fn program(s: &Source, vector: u8) {
    let d = &s.dev;
    match s.how {
        How::Msi { cap } => {
            let ctl = (d.read(cap) >> 16) as u16;
            let wide = ctl & (1 << 7) != 0;
            d.write(cap + 4, address());
            let data_at = if wide {
                d.write(cap + 8, 0);
                cap + 12
            } else {
                cap + 8
            };
            // (The data register is 16 bits; the word's top half, the mask's low bits on some
            // devices, isn't touched.)
            let old = d.read(data_at);
            d.write(data_at, (old & 0xFFFF_0000) | vector as u32);
            // One message, enabled.
            let ctl = (ctl & !(7 << 4)) | 1;
            d.write(cap, (d.read(cap) & 0xFFFF) | (ctl as u32) << 16);
        }
        How::MsiX { cap, entry } => {
            let ctl = (d.read(cap) >> 16) as u16;
            // Enabled, the whole function masked while entry 0 is written.
            d.write(cap, (d.read(cap) & 0xFFFF) | ((ctl | 0x8000 | 0x4000) as u32) << 16);
            unsafe {
                core::ptr::write_volatile(entry as *mut u32, address());
                core::ptr::write_volatile((entry + 4) as *mut u32, 0);
                core::ptr::write_volatile((entry + 8) as *mut u32, vector as u32);
                core::ptr::write_volatile((entry + 12) as *mut u32, 0);
            }
            let ctl = (d.read(cap) >> 16) as u16;
            d.write(cap, (d.read(cap) & 0xFFFF) | ((ctl & !0x4000) as u32) << 16);
        }
    }
}

/// Switch a source's interrupt off (back to being asked), and its old-style interrupt line
/// with it (the command register's "interrupt disable"), which a device falls back to once
/// MSI is off.
fn switch_off(s: &Source) {
    let d = &s.dev;
    d.write(0x04, (d.read(0x04) & 0xFFFF) | 1 << 10);
    match s.how {
        How::Msi { cap } => {
            let ctl = (d.read(cap) >> 16) & !1;
            d.write(cap, (d.read(cap) & 0xFFFF) | ctl << 16);
        }
        How::MsiX { cap, entry } => {
            unsafe { core::ptr::write_volatile((entry + 12) as *mut u32, 1) };
            let ctl = (d.read(cap) >> 16) & !0x8000;
            d.write(cap, (d.read(cap) & 0xFFFF) | ctl << 16);
        }
    }
}

/// In the interrupt: switch the source off at once where that needs no lock (an MSI-X
/// entry's own mask; MSI where configuration space is reached through memory); else the
/// main loop does it at its next turn (`turn`).
fn silence_now(k: usize) {
    if let Some(g) = SOURCES.try_lock() {
        if let Some(s) = g.get(k) {
            match s.how {
                How::MsiX { entry, .. } => unsafe { core::ptr::write_volatile((entry + 12) as *mut u32, 1) },
                How::Msi { .. } if crate::pci::config_lock_free() => switch_off(s),
                How::Msi { .. } => {}
            }
        }
    }
}

/// Boot option "irqstormtest": the first source's vector sent to this core over and over, as
/// a device gone wrong would, until the storm guard silences it.
pub fn storm_test() {
    if SOURCES.lock().is_empty() {
        kprintln!("irq: storm test: no source to try it on");
        return;
    }
    let mut sent = 0;
    while STORMED.load(Relaxed) & 1 == 0 && sent < 100_000 {
        crate::interrupts::send_ipi(crate::interrupts::first_core_id(), FIRST as u32);
        sent += 1;
    }
    kprintln!("irq: storm test: {} interrupts sent", sent);
}

/// A handle on one device's interrupt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line(u8);

/// Give a device an interrupt of its own: MSI-X (its first entry) if it has it, else MSI.
/// None if it has neither, it's behind an Intel VMD controller, or the vectors are all taken
/// (then it's asked, as before). Not yet proven: see `prove`.
pub fn attach(dev: &Device, name: &str) -> Option<Line> {
    attach_as(dev, name, true)
}

/// The same with MSI only, for a device whose MSI-X wants more setting up than one entry
/// (Intel's network cards map their causes to entries themselves).
pub fn attach_msi(dev: &Device, name: &str) -> Option<Line> {
    attach_as(dev, name, false)
}

fn attach_as(dev: &Device, name: &str, msix: bool) -> Option<Line> {
    // (Boot option "nomsi": every device asked, as before.)
    if dev.domain != 0 || !crate::interrupts::apic_timer() || crate::boot_option("nomsi") {
        return None;
    }
    let mut g = SOURCES.lock();
    // (Set up again, after deep sleep or a restart of the device: the same vector.)
    if let Some(k) = g.iter().position(|s| (s.dev.bus, s.dev.dev, s.dev.func) == (dev.bus, dev.dev, dev.func)) {
        g[k].proven = false;
        g[k].silenced = false;
        STORMED.fetch_and(!(1 << k), Relaxed);
        program(&g[k], FIRST + k as u8);
        return Some(Line(k as u8));
    }
    if g.len() >= COUNT {
        return None;
    }
    let how = if let Some(cap) = find_cap(dev, 0x11).filter(|_| msix) {
        let table = dev.read(cap + 4);
        let (bir, off) = ((table & 7) as u8, (table & !7) as u64);
        let (bar, _) = dev.bar(bir)?;
        let entry = crate::memory::map_mmio(bar + off, 16);
        How::MsiX { cap, entry }
    } else if let Some(cap) = find_cap(dev, 0x05) {
        How::Msi { cap }
    } else {
        return None;
    };
    let k = g.len();
    let s = Source { name: String::from(name), dev: *dev, how, proven: false, silenced: false };
    RUNG[k].store(false, Relaxed);
    program(&s, FIRST + k as u8);
    g.push(s);
    Some(Line(k as u8))
}

/// Make the device send one interrupt (`trigger`, which the driver knows how to do) and wait
/// up to 50 ms for it. True: it came, and the device may be heard instead of asked. False:
/// its interrupt is switched off again, and it's asked as before.
pub fn prove(line: Line, trigger: impl FnOnce()) -> bool {
    let k = line.0 as usize;
    RUNG[k].store(false, Relaxed);
    trigger();
    let end = crate::cpu::now_us() + 50_000;
    let came = loop {
        // (Taken, or waiting at the APIC if interrupts are held off just now.)
        if RUNG[k].load(Relaxed) || crate::interrupts::apic_pending(FIRST + k as u8) {
            break true;
        }
        if crate::cpu::now_us() > end {
            break false;
        }
        core::hint::spin_loop();
    };
    let mut g = SOURCES.lock();
    let s = &mut g[k];
    s.proven = came;
    if came {
        kprintln!("irq: {} interrupts by {} on vector {:#x}: proven", s.name, kind(s.how), FIRST as usize + k);
    } else {
        switch_off(s);
        kprintln!("irq: {}'s interrupt ({}) never came: it's asked, as before", s.name, kind(s.how));
    }
    came
}

fn kind(h: How) -> &'static str {
    match h {
        How::Msi { .. } => "MSI",
        How::MsiX { .. } => "MSI-X",
    }
}

/// Whether the device's interrupt came since this was last asked (the doorbell, taken).
pub fn rung(line: Option<Line>) -> bool {
    line.is_some_and(|Line(k)| RUNG[k as usize].swap(false, Relaxed))
}

/// Whether a device's interrupts can be relied on now (proven, and not silenced).
pub fn heard(line: Option<Line>) -> bool {
    let Some(Line(k)) = line else { return false };
    if STORMED.load(Relaxed) & (1 << k) != 0 {
        return false;
    }
    SOURCES.lock().get(k as usize).is_some_and(|s| s.proven && !s.silenced)
}

/// The main loop, each turn: a source the storm guard caught is switched off for good, and
/// said so.
pub fn turn() {
    let stormed = STORMED.load(Relaxed);
    if stormed == 0 {
        return;
    }
    let mut g = SOURCES.lock();
    for (k, s) in g.iter_mut().enumerate() {
        if stormed & (1 << k) != 0 && !s.silenced {
            s.silenced = true;
            switch_off(s);
            kprintln!("irq: {} sent over {} interrupts in a tenth of a second: silenced, and asked again", s.name, STORM);
        }
    }
}

/// After deep sleep or hibernation: every proven source set up again.
pub fn after_sleep() {
    let g = SOURCES.lock();
    for (k, s) in g.iter().enumerate() {
        if s.proven && !s.silenced {
            program(s, FIRST + k as u8);
        }
    }
}

/// For the log, once a minute: each source's interrupts since the last.
pub fn report() -> Option<String> {
    let g = SOURCES.lock();
    if g.is_empty() {
        return None;
    }
    let parts: Vec<String> = g
        .iter()
        .enumerate()
        .map(|(k, s)| {
            let n = SEEN[k].swap(0, Relaxed);
            let state = if s.silenced {
                " (silenced)"
            } else if !s.proven {
                " (asked)"
            } else {
                ""
            };
            format!("{} {}{}", s.name, n, state)
        })
        .collect();
    Some(format!("interrupts in the last minute: {}", parts.join(", ")))
}

/// How many sources are proven (for the check of this computer).
pub fn proven() -> Vec<(String, &'static str)> {
    SOURCES.lock().iter().filter(|s| s.proven && !s.silenced).map(|s| (s.name.clone(), kind(s.how))).collect()
}
