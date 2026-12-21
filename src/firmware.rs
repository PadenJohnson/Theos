//! What the firmware says about the computer, from its ACPI tables, early at start.
//!
//! On PCs: the interrupt controllers (MADT: each I/O APIC, and the old ISA interrupts that are
//! wired differently, "interrupt source overrides") and the clocks to measure others against
//! (the HPET, and the FADT's ACPI power-management timer). On 64-bit ARM computers (the
//! Raspberry Pi 4's UEFI firmware and QEMU's both have the tables): the interrupt controller
//! and the cores (MADT), PCI configuration space (MCFG), the serial port (SPCR) and how to
//! turn the computer off (FADT: PSCI through HVC or SMC). Power off, sleep and the firmware's
//! code are read elsewhere (`power.rs`, `aml.rs`).
//!
//! This file finds the tables in memory; what they say is the kernel's part in Bravo
//! `parts/tables.bravo`, which reads their bytes.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
use crate::parts::Val;
use crate::sync::Mutex;

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask("tables", function, args)
}

fn bytes_val(b: &[u8]) -> Val {
    Val::List(b.iter().map(|&x| Val::Whole(x as i64)).collect())
}

static RSDP: AtomicU64 = AtomicU64::new(0);

/// Firmware memory mapped so far, by physical page: (virtual address, pages). Limine's direct
/// map on ARM leaves out the firmware's own memory, where the tables are.
static MAPPED: Mutex<BTreeMap<u64, (u64, u64)>> = Mutex::new(BTreeMap::new());

/// `len` bytes of firmware memory at physical `phys`, readable (mapped cached once if it
/// isn't in the direct map).
fn view(phys: u64, len: usize) -> &'static [u8] {
    let hhdm = crate::memory::hhdm();
    let first = phys & !0xFFF;
    let last = (phys + len.max(1) as u64 - 1) & !0xFFF;
    let base = if (first..=last).step_by(4096).all(|p| crate::memory::caching_of(hhdm + p).is_some()) {
        hhdm + first
    } else {
        let mut m = MAPPED.lock();
        match m.range(..=first).next_back() {
            Some((&p, &(v, pages))) if p + pages * 4096 > last => v + (first - p),
            _ => {
                let pages = (last - first) / 4096 + 1;
                let v = crate::memory::map_framebuffer(first, pages * 4096);
                m.insert(first, (v, pages));
                v
            }
        }
    };
    unsafe { core::slice::from_raw_parts((base + (phys - first)) as *const u8, len) }
}

/// A table in memory (physical address), with its length from its header.
fn table_at(phys: u64) -> Option<&'static [u8]> {
    if phys == 0 {
        return None;
    }
    let len = ask("length", alloc::vec![bytes_val(view(phys, 36))])?.maybe()? as usize;
    Some(view(phys, len))
}

/// The tables the root table points to, worked out once (they don't change).
static TABLES: Mutex<Option<Vec<u64>>> = Mutex::new(None);

/// Where the firmware's tables start (the RSDP's physical address, from Limine).
pub fn init(rsdp_phys: u64) {
    RSDP.store(rsdp_phys, Relaxed);
}

/// The ACPI table with this signature.
pub fn table(sig: &[u8; 4]) -> Option<&'static [u8]> {
    find(|t| &t[0..4] == sig)
}

#[cfg(target_arch = "aarch64")]
/// Whether this is a Raspberry Pi 4 started by its UEFI firmware (github.com/pftf/RPi4): its
/// extra tables are named for it (the USB controller's, or the PCI Express one's when the
/// firmware is set to show that instead).
pub fn raspberry_pi4() -> bool {
    find(|t| raspberry_pi(t) == 4).is_some()
}

#[cfg(target_arch = "aarch64")]
/// Which Raspberry Pi a table's header says it's from (4 or 5; 0: neither).
fn raspberry_pi(t: &[u8]) -> i64 {
    ask("raspberry_pi", alloc::vec![bytes_val(&t[..t.len().min(24)])]).map_or(0, |v| v.whole())
}

#[cfg(target_arch = "aarch64")]
/// Whether this is a Raspberry Pi 5 started by its UEFI firmware (github.com/worproject/rpi5-uefi):
/// its tables carry the Pi 5's name.
pub fn raspberry_pi5() -> bool {
    find(|t| raspberry_pi(t) == 5).is_some()
}

/// The DSDT (the firmware's main AML table), which the FADT points to.
#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
pub fn dsdt() -> Option<&'static [u8]> {
    let f = table(b"FACP")?;
    let phys = ask("dsdt_place", alloc::vec![bytes_val(f)])?.whole() as u64;
    table_at(phys)
}

#[cfg(target_arch = "aarch64")]
/// The Raspberry Pi 5's RP1 (the chip with its USB, Ethernet and GPIO, behind the processor's
/// PCI Express): where its peripherals are for the processor. The firmware writes it into the
/// DSDT at start (`Name (PBAR, ...)`, in place of 0xABCDEF0123456789 while RP1 isn't found);
/// else where that firmware puts it. Checked by RP1's chip ID (0x20001927 for the C0 stepping
/// the Pi 5 has; its low 16 bits 0x1927 for any).
pub fn rp1_base() -> Option<u64> {
    const PLACEHOLDER: u64 = 0xABCD_EF01_2345_6789;
    let from_dsdt = dsdt().and_then(|d| ask("rp1_place", alloc::vec![bytes_val(d)])?.maybe().map(|v| v as u64));
    let mut tried = alloc::vec::Vec::new();
    for base in from_dsdt.filter(|&b| b != PLACEHOLDER && b != 0).into_iter().chain(core::iter::once(0x1F_0000_0000)) {
        if tried.contains(&base) {
            continue;
        }
        tried.push(base);
        let v = crate::memory::map_mmio(base, 0x1000);
        let id = unsafe { core::ptr::read_volatile(v as *const u32) };
        kprintln!("rp1: peripherals at {:#x}{}: chip ID {:#010x}", base, if Some(base) == from_dsdt { " (from the firmware's tables)" } else { " (where the firmware puts them)" }, id);
        if id & 0xFFFF == 0x1927 {
            return Some(base);
        }
    }
    None
}

/// Every table with this signature (the SSDTs), in the order the firmware lists them.
pub fn all(sig: &[u8; 4]) -> alloc::vec::Vec<&'static [u8]> {
    let mut out = alloc::vec::Vec::new();
    find(|t| {
        if &t[0..4] == sig {
            out.push(t);
        }
        false
    });
    out
}

/// The first table `want` picks.
fn find(mut want: impl FnMut(&'static [u8]) -> bool) -> Option<&'static [u8]> {
    let places = {
        let mut known = TABLES.lock();
        if known.is_none() {
            *known = Some(walk()?);
        }
        known.clone().unwrap_or_default()
    };
    places.into_iter().filter_map(table_at).find(|t| want(t))
}

/// The tables the root table points to: the XSDT's (ACPI 2.0 and later, 64-bit pointers) or
/// else the RSDT's (32-bit).
fn walk() -> Option<Vec<u64>> {
    let rsdp = RSDP.load(Relaxed);
    if rsdp == 0 {
        return None;
    }
    let root = ask("root", alloc::vec![bytes_val(view(rsdp, 36))])?;
    if let Val::Nothing = root {
        return None;
    }
    let t = table_at(root.field(0).whole() as u64)?;
    let places = ask("pointers", alloc::vec![bytes_val(t), Val::Truth(root.field(1).truth())])?;
    Some(places.wholes().into_iter().map(|p| p as u64).collect())
}

#[cfg(target_arch = "x86_64")]
/// An I/O APIC (PCs): its ID, registers' physical address, and the first interrupt (GSI) it
/// takes.
#[derive(Clone, Copy, Debug)]
pub struct IoApic {
    pub id: u8,
    pub addr: u64,
    pub gsi_base: u32,
}

#[cfg(target_arch = "x86_64")]
/// An old ISA interrupt wired to another input, or another way (MADT interrupt source
/// override): ISA `irq` arrives as `gsi`; `flags` (MPS INTI flags): bits 0-1 polarity (3: active
/// low), bits 2-3 trigger mode (3: level).
#[derive(Clone, Copy, Debug)]
pub struct Override {
    pub irq: u8,
    pub gsi: u32,
    pub flags: u16,
}

#[cfg(target_arch = "x86_64")]
/// What the MADT says on a PC: the I/O APICs, the overrides, and whether there are also the
/// old 8259 PICs (flag PCAT_COMPAT).
pub fn ioapics() -> (Vec<IoApic>, Vec<Override>, bool) {
    let Some(m) = table(b"APIC") else { return (Vec::new(), Vec::new(), true) };
    let Some(v) = ask("ioapics", alloc::vec![bytes_val(m)]) else { return (Vec::new(), Vec::new(), true) };
    let w = |x: &Val, k: usize| x.field(k).whole();
    let apics = v.field(0).items().iter().map(|a| IoApic { id: w(a, 0) as u8, addr: w(a, 1) as u64, gsi_base: w(a, 2) as u32 }).collect();
    let overrides = v.field(1).items().iter().map(|o| Override { irq: w(o, 0) as u8, gsi: w(o, 1) as u32, flags: w(o, 2) as u16 }).collect();
    (apics, overrides, v.field(2).truth())
}

#[cfg(target_arch = "x86_64")]
/// The cores the MADT lists as enabled: their local APIC IDs (x2APIC ones too), in its order.
pub fn local_apics() -> Vec<u32> {
    let Some(m) = table(b"APIC") else { return Vec::new() };
    ask("local_apics", alloc::vec![bytes_val(m)]).map_or_else(Vec::new, |v| v.wholes().into_iter().map(|x| x as u32).collect())
}

#[cfg(target_arch = "x86_64")]
/// Where an ISA interrupt arrives (GSI) and how (polarity and trigger flags, as in `Override`).
pub fn isa_route(overrides: &[Override], irq: u8) -> (u32, u16) {
    let list = Val::List(overrides.iter().map(|o| Val::Record(alloc::string::String::from("Override"), alloc::vec![Val::Whole(o.irq as i64), Val::Whole(o.gsi as i64), Val::Whole(o.flags as i64)])).collect());
    match ask("isa_route", alloc::vec![list, Val::Whole(irq as i64)]) {
        Some(v) => (v.field(0).whole() as u32, v.field(1).whole() as u16),
        None => (irq as u32, 0),
    }
}

#[cfg(target_arch = "x86_64")]
/// The high precision event timer's registers (physical address), if the firmware lists one.
pub fn hpet() -> Option<u64> {
    let t = table(b"HPET")?;
    ask("hpet", alloc::vec![bytes_val(t)])?.maybe().map(|v| v as u64)
}

#[cfg(target_arch = "x86_64")]
/// The ACPI power-management timer (3.579545 MHz): (where it is, in I/O space, or memory if
/// `mmio`; 32 bits wide rather than 24). Not on "hardware-reduced" computers.
pub fn pm_timer() -> Option<(u64, bool, bool)> {
    let f = table(b"FACP")?;
    let v = ask("pm_timer", alloc::vec![bytes_val(f)])?;
    match v {
        Val::Nothing => None,
        v => Some((v.field(0).whole() as u64, v.field(1).truth(), v.field(2).truth())),
    }
}

#[cfg(target_arch = "aarch64")]
/// The generic interrupt controller: (distributor, CPU interface, GIC version), physical
/// addresses (version 2: GIC-400 on the Raspberry Pi 4, and QEMU's "virt" machine).
pub fn gic() -> Option<(u64, u64, u8)> {
    let m = table(b"APIC")?;
    match ask("gic", alloc::vec![bytes_val(m)])? {
        Val::Nothing => None,
        v => Some((v.field(0).whole() as u64, v.field(1).whole() as u64, v.field(2).whole() as u8)),
    }
}

#[cfg(target_arch = "aarch64")]
/// How many cores the firmware lists (enabled ones).
pub fn cpu_count() -> usize {
    let Some(m) = table(b"APIC") else { return 1 };
    ask("cpu_count", alloc::vec![bytes_val(m)]).map_or(1, |v| v.whole().max(1) as usize)
}

#[cfg(target_arch = "aarch64")]
/// PCI configuration space mapped into memory (ECAM): (physical base, segment, first bus,
/// last bus) for each.
pub fn ecam() -> Vec<(u64, u16, u8, u8)> {
    let Some(m) = table(b"MCFG") else { return Vec::new() };
    let Some(v) = ask("ecam", alloc::vec![bytes_val(m)]) else { return Vec::new() };
    v.items().iter().map(|e| (e.field(0).whole() as u64, e.field(1).whole() as u16, e.field(2).whole() as u8, e.field(3).whole() as u8)).collect()
}

#[cfg(target_arch = "aarch64")]
/// The serial port: (physical address, kind). Kind 3 is an ARM PL011 (QEMU, the Raspberry
/// Pi's main UART); 0x10 the Broadcom "mini UART".
pub fn uart() -> Option<(u64, u8)> {
    let s = table(b"SPCR")?;
    match ask("uart", alloc::vec![bytes_val(s)])? {
        Val::Nothing => None,
        v => Some((v.field(0).whole() as u64, v.field(1).whole() as u8)),
    }
}

#[cfg(target_arch = "aarch64")]
/// PSCI, the firmware's call for turning off and restarting: through HVC (in a virtual
/// machine) rather than SMC.
pub fn psci_hvc() -> bool {
    table(b"FACP").is_some_and(|f| ask("psci_hvc", alloc::vec![bytes_val(f)]).is_some_and(|v| v.truth()))
}
