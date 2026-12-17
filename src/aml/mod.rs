//! Running the firmware's ACPI code (AML), for laptop batteries and the charger, the lid,
//! the screen's brightness and the buttons and keys the firmware reports (`laptop.rs`).
//!
//! Every PC's firmware describes its devices in ACPI tables, and for some of them it supplies
//! small programs in a bytecode called AML: how to ask the battery for its charge, how to tell
//! whether the charger is plugged in. Windows and Linux run those programs, and so does Theos,
//! with its own interpreter (`interp`, kernel-free so that `tools/acpitest` runs it over real
//! laptops' tables). `battery.rs` finds the devices and reads them.
//!
//! The interpreter runs on a worker core, never the first: it may wait on slow hardware, and
//! firmware code can do things nobody tested. If it panics anyway, the panic handler returns
//! here (`guard`) instead of showing the crash screen, and Theos just goes without the battery
//! icon. The embedded controller (EC), which most laptops' battery code talks to, is reached
//! through its two I/O ports, found in the firmware's description of it (`_CRS`).

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};

pub mod interp;

use alloc::collections::BTreeMap;
use interp::{Aml, Error, Host, Name, Value};
use crate::sync::Mutex;
use crate::port::Port;

use crate::battery::{self, Devices, Power};
use crate::laptop::{self, Laptop};
use crate::{pciroutes, processor, thermal};
use crate::interrupts::{HZ, TICKS};

/// How often the lid and the firmware's events are looked at.
const PERIOD: u64 = HZ;
/// The batteries are read every this many periods.
const BATTERY_EVERY: u32 = 5;
/// Read what each battery is (`_BIF`) again every this many readings.
const INFO_EVERY: u32 = 60;
/// Give up after this many failed readings in a row.
const MAX_ERRORS: u32 = 5;

// ---- the interpreter's view of the machine -----------------------------------------------

/// Physical pages mapped outside the direct map (device registers the firmware's code uses).
static MAPPED: Mutex<BTreeMap<u64, (u64, u64)>> = Mutex::new(BTreeMap::new());

/// A virtual address for `len` bytes at physical `phys`: in the direct map if it's there
/// (RAM, ACPI tables), otherwise mapped uncached once and kept.
fn virt(phys: u64, len: u64) -> u64 {
    let hhdm = crate::memory::hhdm();
    let first = phys & !0xFFF;
    let last = (phys + len.max(1) - 1) & !0xFFF;
    if (first..=last).step_by(4096).all(|p| crate::memory::caching_of(hhdm + p).is_some()) {
        return hhdm + phys;
    }
    let mut m = MAPPED.lock();
    if let Some(&(v, pages)) = m.get(&first) {
        if first + pages * 4096 > last {
            return v + (phys - first);
        }
    }
    let pages = (last - first) / 4096 + 1;
    let v = crate::memory::map_mmio(first, pages * 4096);
    m.insert(first, (v, pages));
    v + (phys - first)
}

fn read_n(a: usize, n: usize) -> u64 {
    let v = virt(a as u64, n as u64);
    unsafe {
        match n {
            1 => read_volatile(v as *const u8) as u64,
            2 if v % 2 == 0 => read_volatile(v as *const u16) as u64,
            4 if v % 4 == 0 => read_volatile(v as *const u32) as u64,
            8 if v % 8 == 0 => read_volatile(v as *const u64),
            _ => (0..n).rev().fold(0, |acc, k| acc << 8 | read_volatile((v + k as u64) as *const u8) as u64),
        }
    }
}

fn write_n(a: usize, n: usize, value: u64) {
    let v = virt(a as u64, n as u64);
    unsafe {
        match n {
            1 => write_volatile(v as *mut u8, value as u8),
            2 if v % 2 == 0 => write_volatile(v as *mut u16, value as u16),
            4 if v % 4 == 0 => write_volatile(v as *mut u32, value as u32),
            8 if v % 8 == 0 => write_volatile(v as *mut u64, value),
            _ => (0..n).for_each(|k| write_volatile((v + k as u64) as *mut u8, (value >> (8 * k)) as u8)),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Os;

impl Host for Os {
    fn read_mem(&self, a: u64, n: usize) -> u64 {
        read_n(a as usize, n)
    }
    fn write_mem(&self, a: u64, n: usize, v: u64) {
        write_n(a as usize, n, v)
    }
    fn read_io(&self, port: u16, n: usize) -> u64 {
        unsafe {
            match n {
                1 => Port::<u8>::new(port).read() as u64,
                2 => Port::<u16>::new(port).read() as u64,
                4 => Port::<u32>::new(port).read() as u64,
                _ => Port::<u32>::new(port).read() as u64 | (Port::<u32>::new(port.wrapping_add(4)).read() as u64) << 32,
            }
        }
    }
    fn write_io(&self, port: u16, n: usize, v: u64) {
        unsafe {
            match n {
                1 => Port::<u8>::new(port).write(v as u8),
                2 => Port::<u16>::new(port).write(v as u16),
                4 => Port::<u32>::new(port).write(v as u32),
                _ => {
                    Port::<u32>::new(port).write(v as u32);
                    Port::<u32>::new(port.wrapping_add(4)).write((v >> 32) as u32);
                }
            }
        }
    }
    fn read_pci(&self, seg: u16, bus: u8, dev: u8, func: u8, off: u16, n: usize) -> u64 {
        if seg != 0 || off >= 256 {
            return u64::MAX;
        }
        let o = off as u8;
        match n {
            1 => crate::pci::read8(bus, dev, func, o) as u64,
            2 => crate::pci::read16(bus, dev, func, o) as u64,
            4 => crate::pci::read32(bus, dev, func, o) as u64,
            _ => crate::pci::read32(bus, dev, func, o) as u64 | (crate::pci::read32(bus, dev, func, o.wrapping_add(4)) as u64) << 32,
        }
    }
    fn write_pci(&self, seg: u16, bus: u8, dev: u8, func: u8, off: u16, n: usize, v: u64) {
        if seg != 0 || off >= 256 {
            return;
        }
        let o = off as u8;
        match n {
            1 => crate::pci::write8(bus, dev, func, o, v as u8),
            2 => crate::pci::write16(bus, dev, func, o, v as u16),
            4 => crate::pci::write32(bus, dev, func, o, v as u32),
            _ => {
                crate::pci::write32(bus, dev, func, o, v as u32);
                crate::pci::write32(bus, dev, func, o.wrapping_add(4), (v >> 32) as u32);
            }
        }
    }
    /// The embedded controller's space (3), once its ports are known.
    fn region(&self, space: u8, addr: u64, n: usize, write: Option<u64>) -> Result<u64, Error> {
        let ports = EC_PORTS.load(SeqCst);
        if space != 3 || ports == 0 {
            return Err(Error::NoHandler(space));
        }
        let ec = Ec { data: (ports >> 16) as u16, cmd: ports as u16 };
        match write {
            Some(v) => ec.write_n(addr, n, v).map(|_| 0),
            None => ec.read_n(addr, n),
        }
    }

    fn nanos(&self) -> u64 {
        crate::cpu::now_us() * 1000
    }
    fn stall(&self, us: u64) {
        let end = crate::cpu::now_us() + us;
        while crate::cpu::now_us() < end {
            core::hint::spin_loop();
        }
    }
    fn sleep(&self, ms: u64) {
        // On a worker core: nothing else to do meanwhile.
        self.stall(ms * 1000);
    }

    fn notify(&self, dev: &Name, value: u64) {
        let mut n = NOTIFIES.lock();
        if n.len() < 64 {
            n.push((dev.clone(), value));
        }
    }

    fn say(&self, words: core::fmt::Arguments) {
        heard(words);
    }
}

// ---- the embedded controller --------------------------------------------------------------

/// The EC's standard interface (ACPI 12.2): a data port and a command/status port. Reading
/// byte `a` is command 0x80, then `a`, then the answer; writing is 0x81, `a`, the value.
struct Ec {
    data: u16,
    cmd: u16,
}

const EC_OBF: u8 = 0x01; // output buffer full: a byte to read
const EC_IBF: u8 = 0x02; // input buffer full: the EC hasn't taken the last byte yet

static EC_TIMEOUTS: AtomicU32 = AtomicU32::new(0);

impl Ec {
    fn status(&self) -> u8 {
        unsafe { Port::<u8>::new(self.cmd).read() }
    }

    fn wait(&self, ready: impl Fn(u8) -> bool) -> Result<(), Error> {
        let end = crate::cpu::now_us() + 50_000;
        loop {
            if ready(self.status()) {
                return Ok(());
            }
            if crate::cpu::now_us() > end {
                if EC_TIMEOUTS.fetch_add(1, SeqCst) < 3 {
                    kprintln!("battery: the embedded controller didn't answer (status {:#x})", self.status());
                }
                return Err(Error::Host(String::from("embedded controller timeout")));
            }
            core::hint::spin_loop();
        }
    }

    fn send(&self, port: u16, v: u8) -> Result<(), Error> {
        self.wait(|s| s & EC_IBF == 0)?;
        unsafe { Port::<u8>::new(port).write(v) };
        Ok(())
    }

    fn read(&self, at: u64) -> Result<u8, Error> {
        let at = u8::try_from(at).map_err(|_| Error::Host(String::from("EC address past 255")))?;
        // A stale byte the firmware left would be taken for the answer.
        if self.status() & EC_OBF != 0 {
            unsafe { Port::<u8>::new(self.data).read() };
        }
        self.send(self.cmd, 0x80)?;
        self.send(self.data, at)?;
        self.wait(|s| s & EC_OBF != 0)?;
        Ok(unsafe { Port::<u8>::new(self.data).read() })
    }

    fn write(&self, at: u64, v: u8) -> Result<(), Error> {
        let at = u8::try_from(at).map_err(|_| Error::Host(String::from("EC address past 255")))?;
        self.send(self.cmd, 0x81)?;
        self.send(self.data, at)?;
        self.send(self.data, v)?;
        self.wait(|s| s & EC_IBF == 0)
    }

    fn read_n(&self, at: u64, n: usize) -> Result<u64, Error> {
        let mut v = 0;
        for k in (0..n).rev() {
            v = v << 8 | self.read(at + k as u64)? as u64;
        }
        Ok(v)
    }

    fn write_n(&self, at: u64, n: usize, v: u64) -> Result<(), Error> {
        for k in 0..n {
            self.write(at + k as u64, (v >> (8 * k)) as u8)?;
        }
        Ok(())
    }
}

// ---- reading the batteries in the background ----------------------------------------------

struct Machine {
    interp: Aml<Os>,
    devices: Devices,
    last: Option<Power>,
    reads: u32,
    errors: u32,
    laptop: Laptop,
    /// The brightness levels of the screen (`_BCL`), lowest first.
    levels: Vec<u8>,
    /// Which device is which, to tell notifications apart.
    ids: Vec<(Name, Dev)>,
    lid_errors: u32,
    /// What the firmware says about the processor (PCs).
    procs: processor::Processors,
    /// Thermal zones and fans; which of each zone's active-cooling levels Theos switched on;
    /// readings in a row past a critical limit; whether past a hot one; how far the speed is
    /// held down for heat; periods until the next look; failed readings.
    zones: Vec<thermal::Zone>,
    fans: Vec<Name>,
    fans_on: Vec<Vec<bool>>,
    over_critical: u32,
    was_hot: bool,
    passive: u32,
    thermal_due: u32,
    thermal_errors: u32,
    /// Readings in a row each zone failed (left alone after three: a `_TMP` that waits on
    /// hardware shouldn't hold a core every ten seconds).
    zone_fails: Vec<u32>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Dev {
    Lid,
    Backlight,
    PowerButton,
    SleepButton,
    Processor,
    Zone(usize),
}

/// What the firmware reported, for the desktop.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    BrightnessUp,
    BrightnessDown,
    PowerButton,
    SleepButton,
}

/// Notifications from the firmware's code: (device, value).
static NOTIFIES: Mutex<alloc::vec::Vec<(Name, u64)>> = Mutex::new(alloc::vec::Vec::new());
static EVENTS: Mutex<alloc::vec::Vec<Event>> = Mutex::new(alloc::vec::Vec::new());
/// The lid: 0 unknown, 1 open, 2 closed.
static LID: AtomicU32 = AtomicU32::new(0);
/// The screen's brightness by the firmware (per cent; 255 unknown) and a wanted one (255 none).
static BRIGHTNESS: AtomicU32 = AtomicU32::new(255);
static WANT_BRIGHTNESS: AtomicU32 = AtomicU32::new(255);
static HAS_BACKLIGHT: AtomicBool = AtomicBool::new(false);
/// The embedded controller's ports, for noticing its events quickly (0: none).
static EC_PORTS: AtomicU32 = AtomicU32::new(0);
/// Touchpads and touch screens on I2C, and their controllers (from the firmware's tables).
static I2C: Mutex<Option<(Vec<laptop::I2cHid>, Vec<laptop::I2cController>)>> = Mutex::new(None);
static CYCLES: AtomicU32 = AtomicU32::new(0);
/// The lid's wake event plus one (0: none).
static WAKE_GPE: AtomicU32 = AtomicU32::new(0);

/// The general-purpose event the lid wakes the computer with (from `_PRW`, armed by
/// `sleep_method("_PTS")`).
#[cfg_attr(target_arch = "aarch64", allow(dead_code))] // deep sleep: PCs only so far
pub fn wake_gpe() -> Option<u32> {
    WAKE_GPE.load(SeqCst).checked_sub(1)
}

static MACHINE: Mutex<Option<Machine>> = Mutex::new(None);
/// The latest reading, and a number that changes with it.
static LATEST: Mutex<Option<Power>> = Mutex::new(None);
static VERSION: AtomicU64 = AtomicU64::new(0);
/// A reading is under way on a worker core.
static BUSY: AtomicBool = AtomicBool::new(false);
/// Never again: no battery, turned off, or the firmware's code failed for good.
static STOPPED: AtomicBool = AtomicBool::new(false);
static NEXT: AtomicU64 = AtomicU64::new(0);

/// The interpreter's warnings go to the log (a few: some firmware warns a lot).
static LOG_LINES: AtomicU32 = AtomicU32::new(0);

fn heard(words: core::fmt::Arguments) {
    if LOG_LINES.fetch_add(1, SeqCst) < 30 {
        kprintln!("acpi: {}", words);
    }
}

/// The RSDP's physical address (0: not started), whether the first reading worked, and
/// boot option "batterycrashtest".
static RSDP: AtomicU64 = AtomicU64::new(0);
static READY: AtomicBool = AtomicBool::new(false);
static CRASH_TEST: AtomicBool = AtomicBool::new(false);

/// Start reading the batteries, if the firmware describes any (on a worker core, as soon as
/// one is free; the first reading arrives a moment later). Boot option "nobattery" leaves
/// the firmware's code alone; "batterycrashtest" checks a panic in it is survived.
pub fn start(rsdp_phys: u64, cmdline: &str) {
    if cmdline.split_whitespace().any(|w| w == "nobattery") {
        kprintln!("battery: not read (boot option nobattery)");
        STOPPED.store(true, SeqCst);
        return;
    }
    if crate::smp::threads() < 2 {
        // The firmware's code doesn't run on the first core (see the top of this file).
        kprintln!("battery: not read (only one processor core in use)");
        STOPPED.store(true, SeqCst);
        return;
    }
    CRASH_TEST.store(cmdline.split_whitespace().any(|w| w == "batterycrashtest"), SeqCst);
    RSDP.store(rsdp_phys, SeqCst);
    NEXT.store(0, SeqCst);
    poll(TICKS.load(SeqCst));
}

/// The first reading: find everything and set up the interpreter.
fn first_reading() {
    let t0 = crate::cpu::now_us();
    let rsdp = RSDP.load(SeqCst);
    let crash = CRASH_TEST.load(SeqCst);
    match crate::guard::run("the firmware's battery code", || {
        if crash {
            panic!("battery crash test requested on the boot command line");
        }
        init(rsdp)
    }) {
        Some(Ok(Some(m))) => {
            kprintln!(
                "battery: {} bay(s), {} charger(s), EC {} ({} ms)",
                m.devices.batteries.len(),
                m.devices.adapters.len(),
                m.devices.ec.as_ref().map_or(String::from("none"), |(p, d, c)| format!("{} at {:#x}/{:#x}", p.as_string(), d, c)),
                (crate::cpu::now_us() - t0) / 1000
            );
            if let Some(p) = &m.last {
                kprintln!("battery: {}", battery::describe(p));
                publish(p.clone());
            }
            if m.devices.batteries.is_empty() {
                kprintln!("battery: none (the firmware describes no battery)");
            }
            *MACHINE.lock() = Some(m);
            READY.store(true, SeqCst);
        }
        Some(Ok(None)) => {
            kprintln!("battery: none (the firmware describes no battery)");
            STOPPED.store(true, SeqCst);
        }
        Some(Err(e)) => {
            kprintln!("battery: can't be read: {}", e);
            STOPPED.store(true, SeqCst);
        }
        None => {
            kprintln!("battery: not read; Theos carries on without it");
            STOPPED.store(true, SeqCst);
        }
    }
}

/// A table's AML: what follows its 36-byte header.
fn aml_of(t: &'static [u8]) -> &'static [u8] {
    let len = u32::from_le_bytes([t[4], t[5], t[6], t[7]]) as usize;
    &t[36.min(t.len())..len.clamp(36, t.len())]
}

fn init(_rsdp: u64) -> Result<Option<Machine>, String> {
    // (crate::firmware has the tables: it was given the RSDP at start.)
    let dsdt = crate::firmware::dsdt().ok_or("no DSDT")?;
    let ssdts = crate::firmware::all(b"SSDT");
    if !core::iter::once(dsdt).chain(ssdts.iter().copied()).any(|t| battery::mentions_battery(aml_of(t)) || mentions_lid(aml_of(t))) {
        return Ok(None);
    }
    let interp = Aml::new(Os, dsdt[8]);
    interp.load_table(aml_of(dsdt)).map_err(|e| format!("DSDT: {:?}", e))?;
    for (k, t) in ssdts.iter().enumerate() {
        if let Err(e) = interp.load_table(aml_of(t)) {
            kprintln!("acpi: SSDT {} stopped loading: {:?}", k + 1, e);
        }
    }
    // As Linux does without an ECDT: devices first, then the EC's address space, then `_REG`.
    interp.initialize();
    // A second graphics chip whose VBIOS the firmware keeps (`_ROM`).
    crate::nvidia::optimus::second_look(&interp);
    let devices = battery::find(&interp);
    let laptop = laptop::find(&interp);
    if devices.batteries.is_empty() && laptop.lids.is_empty() {
        return Ok(None);
    }
    if let Some((_, data, cmd)) = devices.ec {
        EC_PORTS.store((data as u32) << 16 | cmd as u32, SeqCst);
        interp.connect(3);
        if let Err(e) = battery::connect_ec(&interp, &devices) {
            kprintln!("acpi: the EC's _REG failed: {:?}", e);
        }
    }
    let last = if devices.batteries.is_empty() { None } else { Some(battery::read(&interp, &devices, None, true).map_err(|e| format!("first reading: {:?}", e))?) };
    kprintln!("laptop: {}", laptop::describe(&laptop));
    let mut ids = alloc::vec::Vec::new();
    let mut id_of = |p: &Name, d: Dev| ids.push((p.clone(), d));
    laptop.lids.iter().for_each(|p| id_of(p, Dev::Lid));
    laptop.backlights.iter().for_each(|p| id_of(p, Dev::Backlight));
    laptop.power_buttons.iter().for_each(|p| id_of(p, Dev::PowerButton));
    laptop.sleep_buttons.iter().for_each(|p| id_of(p, Dev::SleepButton));
    let mut levels = alloc::vec::Vec::new();
    if let Some(b) = laptop.backlights.first() {
        levels = laptop::levels(&interp, b).unwrap_or_default();
        if levels.len() >= 2 {
            laptop::take_brightness(&interp, b);
            HAS_BACKLIGHT.store(true, SeqCst);
            if let Ok(Some(v)) = laptop::current_level(&interp, b) {
                BRIGHTNESS.store(v as u32, SeqCst);
            }
            kprintln!("laptop: brightness levels {:?}, now {:?}", levels, BRIGHTNESS.load(SeqCst));
        }
    }
    *I2C.lock() = Some((laptop.i2c_hid.clone(), laptop.controllers.clone()));
    // The rest of what the firmware's code says: what the processor may do (its speeds and
    // idle states, once told what Theos handles), temperatures and fans, and where the PCI
    // devices' interrupts go.
    let procs = firmware_processors(&interp);
    procs.paths.iter().for_each(|p| ids.push((p.clone(), Dev::Processor)));
    let zones = thermal::find(&interp);
    let fans = thermal::fans(&interp);
    if !zones.is_empty() || !fans.is_empty() {
        kprintln!("thermal: {}", thermal::describe(&zones, &fans));
    }
    zones.iter().enumerate().for_each(|(k, z)| ids.push((z.path.clone(), Dev::Zone(k))));
    interrupt_routes(&interp);
    let fans_on = zones.iter().map(|z| alloc::vec![false; z.active.len()]).collect();
    let zone_count = zones.len();
    let mut m = Machine {
        interp,
        devices,
        last,
        reads: 1,
        errors: 0,
        laptop,
        levels,
        ids,
        lid_errors: 0,
        procs,
        zones,
        fans,
        fans_on,
        over_critical: 0,
        was_hot: false,
        passive: 0,
        thermal_due: 0,
        thermal_errors: 0,
        zone_fails: alloc::vec![0; zone_count],
    };
    read_lid(&mut m);
    Ok(Some(m))
}

/// What the system handles, for the processor objects' `_OSC` / `_PDC` (as Linux works it
/// out from what the processor has).
#[cfg(target_arch = "x86_64")]
fn capabilities() -> u32 {
    use core::arch::x86_64::__cpuid;
    let (c1, c6) = (__cpuid(1), __cpuid(6));
    let mut caps = processor::CAP_C_STATES | processor::CAP_T_SWCOORD;
    if c1.ecx & (1 << 7) != 0 {
        caps |= processor::CAP_EST;
    }
    if c1.edx & (1 << 22) != 0 {
        caps |= processor::CAP_T_FFH;
    }
    if c6.eax & (1 << 7) != 0 {
        caps |= processor::CAP_COLLAB;
    }
    if c1.ecx & (1 << 3) == 0 {
        caps &= !processor::CAP_MWAIT;
    }
    caps
}

/// Tell the processor objects what Theos handles, read what the firmware then says, and
/// use it: no faster than it allows, no deeper idle than it lists.
#[cfg(target_arch = "x86_64")]
fn firmware_processors(i: &Aml<Os>) -> processor::Processors {
    let p = processor::start(i, capabilities());
    kprintln!("processor: {}", processor::describe(&p));
    if let Some(d) = processor::deepest_mwait(&p) {
        crate::cpu::firmware_idle_limit(d);
    }
    apply_allowed(&p);
    publish_processor(&p);
    p
}

#[cfg(not(target_arch = "x86_64"))]
fn firmware_processors(_i: &Aml<Os>) -> processor::Processors {
    processor::Processors::default()
}

/// The fastest speed the firmware allows now, to the speed control.
fn apply_allowed(p: &processor::Processors) {
    if !p.own_register {
        return;
    }
    let control = match p.allowed {
        Some(k) if k > 0 => p.speeds.get(k as usize).map(|s| s.control),
        _ => None,
    };
    crate::cpuspeed::set_firmware_cap(control);
}

/// What Settings shows of the firmware's processor tables.
#[derive(Clone, Debug)]
pub struct ProcessorNow {
    /// The slowest and fastest speeds it lists (MHz), how many, and the fastest allowed now.
    pub speeds: Option<(u32, u32, usize, u32)>,
    /// Its idle states, as "C1, C2, C3 (MWAIT 0x30)".
    pub idle: String,
}

static PROCESSOR: Mutex<Option<ProcessorNow>> = Mutex::new(None);

fn publish_processor(p: &processor::Processors) {
    let speeds = match (p.speeds.last(), p.speeds.first()) {
        (Some(lo), Some(hi)) => {
            let allowed = p.allowed.and_then(|k| p.speeds.get(k as usize)).map_or(hi.mhz, |s| s.mhz);
            Some((lo.mhz, hi.mhz, p.speeds.len(), allowed))
        }
        _ => None,
    };
    let idle = p.idle.iter().map(|c| format!("C{}", c.class)).collect::<Vec<_>>().join(", ");
    *PROCESSOR.lock() = Some(ProcessorNow { speeds, idle });
}

/// The firmware's processor tables, as Settings shows them (None: not read, or none).
pub fn processor_now() -> Option<ProcessorNow> {
    PROCESSOR.lock().clone()
}

/// Where the PCI devices' interrupt pins go, from the firmware (PCs: told first that the I/O
/// APIC is in use, `\_PIC (1)`, which most firmware's `_PRT` asks about).
static ROUTES: Mutex<Vec<pciroutes::Route>> = Mutex::new(Vec::new());

fn interrupt_routes(i: &Aml<Os>) {
    #[cfg(target_arch = "x86_64")]
    if !crate::firmware::ioapics().0.is_empty() {
        let _ = battery::eval(i, &Name::root(), "_PIC", alloc::vec![Value::Integer(1)]);
    }
    let r = pciroutes::find(i);
    kprintln!("pci: {}", pciroutes::describe(&r));
    *ROUTES.lock() = r;
}

/// The interrupt a PCI device's pin (0 INTA to 3 INTD) goes to, by the firmware's routes
/// (the device's number on the bus its bridge serves). For drivers that take interrupts;
/// Theos's poll so far.
#[allow(dead_code)]
pub fn pci_route(device: u8, pin: u8) -> Option<u32> {
    ROUTES.lock().iter().find(|r| r.device == device && r.pin == pin).and_then(|r| r.irq)
}

// ---- temperatures ------------------------------------------------------------------------

/// Periods between looks at the temperatures (seconds).
const THERMAL_EVERY: u32 = 10;

/// What Settings shows: each zone's name, temperature and critical limit (tenths of a
/// kelvin), each fan's name and speed.
#[derive(Clone, Debug, Default)]
pub struct ThermalNow {
    pub zones: Vec<(String, Option<u32>, Option<u32>)>,
    pub fans: Vec<(String, Option<u32>)>,
}

static THERMAL: Mutex<Option<ThermalNow>> = Mutex::new(None);
/// Too hot, for the desktop: 1 past a hot limit (sleep), 2 past a critical one (turn off).
static TOO_HOT: AtomicU32 = AtomicU32::new(0);

/// The temperatures as last read (None: no thermal zones or fans).
pub fn thermal_now() -> Option<ThermalNow> {
    THERMAL.lock().clone()
}

/// Whether the computer is too hot, once each time it becomes so: 1 sleep, 2 turn off.
pub fn take_too_hot() -> u32 {
    TOO_HOT.swap(0, SeqCst)
}

/// A device's last name segment, for people ("THM", "FAN0").
fn short(p: &Name) -> String {
    p.segs.last().map(|s| s.iter().map(|&c| c as char).collect::<String>().trim_end_matches('_').into()).unwrap_or_default()
}

/// Look at every zone: what Settings shows, and what to do (ACPI 11: critical, hot, passive
/// and active cooling, as Linux does it).
fn thermal_work(m: &mut Machine) {
    let (mut critical, mut hot, mut passive_over, mut passive_clear) = (false, false, false, true);
    let mut shown = Vec::new();
    for k in 0..m.zones.len() {
        let z = m.zones[k].clone();
        if m.zone_fails[k] >= 3 {
            shown.push((short(&z.path), None, z.critical));
            continue;
        }
        let t = match thermal::temperature(&m.interp, &z) {
            Ok(t) => {
                m.zone_fails[k] = 0;
                t
            }
            Err(e) => {
                m.thermal_errors += 1;
                m.zone_fails[k] += 1;
                if m.thermal_errors <= 3 {
                    kprintln!("thermal: {}._TMP failed: {:?}{}", z.path, e, if m.zone_fails[k] >= 3 { " (three times: left alone)" } else { "" });
                }
                None
            }
        };
        shown.push((short(&z.path), t, z.critical));
        let Some(t) = t else { continue };
        critical |= z.critical.is_some_and(|c| t >= c);
        hot |= z.hot.is_some_and(|h| t >= h);
        if let Some(p) = z.passive {
            passive_over |= t >= p;
            // (Let go only once 2 °C below the limit.)
            passive_clear &= t + 20 < p;
        }
        // Active cooling: each level's fans on past its temperature, off again 2 °C below.
        for (lvl, (at, fans)) in z.active.iter().enumerate() {
            let was = m.fans_on[k][lvl];
            let want = if was { t + 20 >= *at } else { t >= *at };
            if want != was {
                for f in fans {
                    if let Err(e) = thermal::switch(&m.interp, f, want) {
                        kprintln!("thermal: {} {} failed: {:?}", f, if want { "on" } else { "off" }, e);
                    }
                }
                m.fans_on[k][lvl] = want;
                kprintln!("thermal: {} at {}: {} fan(s) {}", z.path, thermal::celsius_text(t), fans.len(), if want { "on" } else { "off" });
            }
        }
    }
    // Critical twice in a row (ten seconds apart): turn off now, before the hardware does.
    m.over_critical = if critical { m.over_critical + 1 } else { 0 };
    if m.over_critical == 2 {
        kprintln!("thermal: past the critical temperature twice in a row: turning off");
        TOO_HOT.store(2, SeqCst);
    } else if hot && !m.was_hot && TOO_HOT.load(SeqCst) != 2 {
        kprintln!("thermal: past the hot temperature: going to sleep");
        TOO_HOT.store(1, SeqCst);
    }
    m.was_hot = hot;
    // Passive: the speed held down a step further each look while past the limit, and let
    // go a step at a time once below it.
    let before = m.passive;
    if passive_over {
        m.passive = (m.passive + 1).min(3);
    } else if passive_clear {
        m.passive = m.passive.saturating_sub(1);
    }
    if m.passive != before {
        kprintln!("thermal: {}", if m.passive > before { "past the passive limit: the processor held down further" } else { "below the passive limit: the processor let go a step" });
        crate::cpuspeed::set_thermal_cap(m.passive);
    }
    let fans = m.fans.iter().map(|f| (short(f), thermal::fan_speed(&m.interp, f))).collect();
    *THERMAL.lock() = Some(ThermalNow { zones: shown, fans });
}

fn publish(p: Power) {
    let mut l = LATEST.lock();
    if l.as_ref() != Some(&p) {
        // Log what a person would notice: plugged in or not, and every 10%.
        let step = |p: &Power| (p.on_ac, p.charging(), p.percent().map(|v| v / 10));
        if l.as_ref().map(step) != Some(step(&p)) && l.is_some() {
            kprintln!("battery: {}", battery::describe(&p));
        }
        *l = Some(p);
        VERSION.fetch_add(1, SeqCst);
    }
}

/// Call often (the main loop): starts a reading every few seconds.
pub fn poll(now: u64) {
    if STOPPED.load(SeqCst) || RSDP.load(SeqCst) == 0 || BUSY.load(SeqCst) {
        return;
    }
    // The embedded controller has an event (a key, the lid), or a brightness was asked for:
    // go now rather than at the next second.
    let ec = EC_PORTS.load(SeqCst);
    let urgent = READY.load(SeqCst) && (WANT_BRIGHTNESS.load(SeqCst) != 255 || (ec != 0 && unsafe { Port::<u8>::new(ec as u16).read() } & EC_SCI_EVT != 0));
    if now < NEXT.load(SeqCst) && !urgent {
        return;
    }
    NEXT.store(now + PERIOD, SeqCst);
    BUSY.store(true, SeqCst);
    let task: crate::smp::Task = if READY.load(SeqCst) {
        Box::new(|| {
            next_reading();
            BUSY.store(false, SeqCst);
        })
    } else {
        Box::new(|| {
            first_reading();
            NEXT.store(TICKS.load(SeqCst) + PERIOD, SeqCst);
            BUSY.store(false, SeqCst);
        })
    };
    if crate::smp::spawn(task).is_err() {
        // Every core busy (the boot screen's animation, a video): try again in a second.
        BUSY.store(false, SeqCst);
        NEXT.store(now + HZ, SeqCst);
    }
}

fn next_reading() {
    let r = crate::guard::run("the firmware's battery code", || {
        let mut g = MACHINE.lock();
        let m = g.as_mut()?;
        laptop_work(m);
        if m.devices.batteries.is_empty() || CYCLES.fetch_add(1, SeqCst) % BATTERY_EVERY != 0 {
            return Some(Err((Error::Host(String::new()), u32::MAX)));
        }
        m.reads += 1;
        let refresh = m.reads % INFO_EVERY == 0;
        Some(match battery::read(&m.interp, &m.devices, m.last.as_ref(), refresh) {
            Ok(p) => {
                m.errors = 0;
                m.last = Some(p.clone());
                Ok(p)
            }
            Err(e) => {
                m.errors += 1;
                Err((e, m.errors))
            }
        })
    });
    match r {
        Some(Some(Ok(p))) => publish(p),
        Some(Some(Err((_, u32::MAX)))) => {} // not the batteries' turn
        Some(Some(Err((e, n)))) => {
            kprintln!("battery: reading failed: {:?}", e);
            if n >= MAX_ERRORS {
                kprintln!("battery: giving up after {} failed readings", n);
                STOPPED.store(true, SeqCst);
            }
        }
        Some(None) => STOPPED.store(true, SeqCst),
        // Panicked: the interpreter (and the lock on it) are left as they were, unused.
        None => STOPPED.store(true, SeqCst),
    }
}

/// Changes whenever there's a new reading.
pub fn version() -> u64 {
    VERSION.load(SeqCst)
}

/// The latest reading (None: no battery, or not read yet).
pub fn latest() -> Option<Power> {
    LATEST.lock().clone()
}

// ---- the lid, brightness, buttons and keys ----------------------------------------------------

const EC_SCI_EVT: u8 = 0x20;

/// Whether ACPI tables have a lid (PNP0C0D, packed or as text).
fn mentions_lid(aml: &[u8]) -> bool {
    aml.windows(4).any(|w| w == [0x41, 0xD0, 0x0C, 0x0D]) || aml.windows(7).any(|w| w == b"PNP0C0D")
}

fn read_lid(m: &mut Machine) {
    let Some(lid) = m.laptop.lids.first() else { return };
    if m.lid_errors >= 5 {
        return;
    }
    match laptop::lid_open(&m.interp, lid) {
        Ok(Some(open)) => {
            let v = if open { 1 } else { 2 };
            if LID.swap(v, SeqCst) != v {
                kprintln!("laptop: the lid is {}", if open { "open" } else { "closed" });
            }
        }
        Ok(None) => {}
        Err(e) => {
            m.lid_errors += 1;
            kprintln!("laptop: the lid can't be read: {:?}", e);
        }
    }
}

/// One round: the embedded controller's events, notifications, the lid, a wanted brightness.
fn laptop_work(m: &mut Machine) {
    // Events the embedded controller has queued (each runs the firmware's _Qxx for it).
    if let Some((ec, data, cmd)) = m.devices.ec.clone() {
        let port = Ec { data, cmd };
        for _ in 0..8 {
            if port.status() & EC_SCI_EVT == 0 {
                break;
            }
            if port.status() & EC_OBF != 0 {
                unsafe { Port::<u8>::new(data).read() };
            }
            let q = (|| -> Result<u8, Error> {
                port.send(cmd, 0x84)?;
                port.wait(|s| s & EC_OBF != 0)?;
                Ok(unsafe { Port::<u8>::new(data).read() })
            })();
            match q {
                Ok(0) | Err(_) => break,
                Ok(q) => {
                    let name = format!("_Q{:02X}", q);
                    if let Err(e) = battery::eval(&m.interp, &ec, &name, alloc::vec![]) {
                        kprintln!("laptop: {} failed: {:?}", name, e);
                    }
                }
            }
        }
    }
    // What the firmware's code announced.
    let notes = core::mem::take(&mut *NOTIFIES.lock());
    let mut lid_changed = false;
    for (id, value) in notes {
        let dev = m.ids.iter().find(|(i, _)| *i == id).map(|(_, d)| *d);
        let ev = match (dev, value) {
            (Some(Dev::Backlight), 0x86) => Some(Event::BrightnessUp),
            (Some(Dev::Backlight), 0x87) => Some(Event::BrightnessDown),
            (Some(Dev::PowerButton), 0x80) => Some(Event::PowerButton),
            (Some(Dev::SleepButton), 0x80) => Some(Event::SleepButton),
            (Some(Dev::Lid), _) => {
                lid_changed = true;
                None
            }
            (Some(Dev::Processor), 0x80) => {
                // The fastest speed allowed changed (`_PPC`: hot, or a weaker charger).
                if let Some(first) = m.procs.paths.first().cloned() {
                    m.procs.allowed = processor::allowed(&m.interp, &first).unwrap_or(None);
                    apply_allowed(&m.procs);
                    publish_processor(&m.procs);
                }
                None
            }
            (Some(Dev::Processor), 0x81) => {
                #[cfg(target_arch = "x86_64")]
                if let Some(first) = m.procs.paths.first().cloned() {
                    m.procs.idle = processor::idle(&m.interp, &first).unwrap_or_default();
                    if let Some(d) = processor::deepest_mwait(&m.procs) {
                        crate::cpu::firmware_idle_limit(d);
                    }
                }
                None
            }
            (Some(Dev::Zone(k)), v) => {
                // 0x81: the limits changed; either way, look now.
                if v == 0x81 {
                    let p = m.zones[k].path.clone();
                    m.zones[k] = thermal::limits(&m.interp, &p);
                    m.fans_on[k] = alloc::vec![false; m.zones[k].active.len()];
                }
                m.thermal_due = 0;
                None
            }
            _ => None,
        };
        if let Some(e) = ev {
            kprintln!("laptop: {:?}", e);
            EVENTS.lock().push(e);
        }
    }
    let _ = lid_changed;
    read_lid(m);
    // The temperatures, every ten seconds (at once when the firmware says they changed).
    if !m.zones.is_empty() || !m.fans.is_empty() {
        if m.thermal_due == 0 {
            thermal_work(m);
            m.thermal_due = THERMAL_EVERY;
        }
        m.thermal_due -= 1;
    }
    // A brightness the desktop asked for.
    let want = WANT_BRIGHTNESS.swap(255, SeqCst);
    if want != 255 {
        if let (Some(b), Some(level)) = (m.laptop.backlights.first(), laptop::nearest(&m.levels, want as u8)) {
            match laptop::set_level(&m.interp, b, level) {
                Ok(()) => BRIGHTNESS.store(level as u32, SeqCst),
                Err(e) => kprintln!("laptop: brightness {}% failed: {:?}", level, e),
            }
        }
    }
}

/// Is the lid open? None if there's no lid (or it can't be read).
pub fn lid_open() -> Option<bool> {
    match LID.load(SeqCst) {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// The firmware can change the screen's brightness.
pub fn has_backlight() -> bool {
    HAS_BACKLIGHT.load(SeqCst)
}

/// The brightness the firmware last reported or was given (per cent).
pub fn brightness() -> Option<u8> {
    let v = BRIGHTNESS.load(SeqCst);
    (v <= 100).then_some(v as u8)
}

/// Ask the firmware for a brightness (per cent; it picks its nearest level, soon).
pub fn set_brightness(percent: u8) {
    WANT_BRIGHTNESS.store(percent.min(100) as u32, SeqCst);
}

/// The lowest level the firmware has (for sleeping).
pub fn lowest_level() -> Option<u8> {
    MACHINE.try_lock().and_then(|g| g.as_ref().and_then(|m| m.levels.first().copied()))
}

/// Keys and buttons the firmware reported since last asked.
pub fn take_events() -> alloc::vec::Vec<Event> {
    core::mem::take(&mut *EVENTS.lock())
}

/// The I2C touch devices the firmware describes, once (None until the tables are read).
pub fn take_i2c() -> Option<(Vec<laptop::I2cHid>, Vec<laptop::I2cController>)> {
    I2C.lock().take()
}

/// Run the firmware's `\_PTS` (before sleeping) or `\_WAK` (after) with the sleep state, on a
/// worker core, waiting for it (up to two seconds). Firmware uses them to arm wake-up sources
/// and to put the embedded controller and lid back as they were.
pub fn sleep_method(name: &'static str, state: u64) {
    if !READY.load(SeqCst) || STOPPED.load(SeqCst) {
        return;
    }
    let end = crate::cpu::now_us() + 2_000_000;
    while BUSY.swap(true, SeqCst) {
        if crate::cpu::now_us() > end {
            return;
        }
        core::hint::spin_loop();
    }
    static DONE: AtomicBool = AtomicBool::new(false);
    DONE.store(false, SeqCst);
    let task: crate::smp::Task = Box::new(move || {
        let r = crate::guard::run("the firmware's battery code", || {
            let g = MACHINE.lock();
            let m = g.as_ref()?;
            // The lid wakes the computer: armed before sleeping, disarmed after.
            if let Some(lid) = m.laptop.lids.first() {
                let gpe = laptop::arm_wake(&m.interp, lid, name == "_PTS");
                if name == "_PTS" {
                    kprintln!("acpi: the lid wakes the computer through GPE {:?}", gpe);
                    WAKE_GPE.store(gpe.map(|g| g + 1).unwrap_or(0), SeqCst);
                }
            }
            let root = Name::root();
            Some(battery::eval(&m.interp, &root, name, alloc::vec![Value::Integer(state)]))
        });
        match r {
            Some(Some(Ok(_))) => kprintln!("acpi: {}({}) done", name, state),
            Some(Some(Err(e))) => kprintln!("acpi: {}({}) failed: {:?}", name, state, e),
            _ => {}
        }
        DONE.store(true, SeqCst);
        BUSY.store(false, SeqCst);
    });
    if crate::smp::spawn(task).is_err() {
        BUSY.store(false, SeqCst);
        return;
    }
    while !DONE.load(SeqCst) && crate::cpu::now_us() < end {
        core::hint::spin_loop();
    }
}
