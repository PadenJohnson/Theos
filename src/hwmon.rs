//! The motherboard's sensor chip: its "Super I/O" hardware monitor's fan speeds, temperatures
//! and voltages. Six families, as Linux's drivers read them:
//!
//! - **Nuvoton NCT6779D to NCT6799D** (most ASUS and MSI boards since about 2012; `nct6775`):
//!   one register layout, banked (register 0x4e picks the bank). Fans are 16-bit RPM values
//!   (0x4c0 and up); temperatures come from channels each with a source register (1 is the
//!   motherboard's sensor, 2 the CPU socket's, 16 the CPU itself over PECI); the CPU core
//!   voltage is input 0 (8.88 mV a step before the NCT6798D, 8 mV on it and later).
//! - **ITE IT86xx and IT87xx** (most Gigabyte boards, many ASRock; `it87`): temperatures 1-3 at
//!   0x29-0x2b (whole degrees), fans as 16-bit counts (1350000 / (2 x count) RPM), the CPU
//!   core voltage at 0x20 (16, 12 or 10.9 mV a step, by chip).
//! - **Fintek F718xx** (older MSI, ECS and ASRock boards; `f71882fg`): temperatures 1-3 at
//!   0x72-0x76, fans as 16-bit counts (1500000 / count RPM), 3.3 V at 0x20.
//! - **Nuvoton NCT6683D, NCT6686D and NCT6687D** (most MSI boards since about 2019, some
//!   ASRock and Intel ones; `nct6683`): a small controller of its own, read through three
//!   ports (page at base + 4, index + 5, data + 6). 32 monitor channels, each with a source
//!   (0x1a0 and up: thermistors, the CPU over PECI or AMD's TSI, the chip's supply voltages)
//!   and a 16-bit value (0x100 and up); 16 fans in RPM (0x140 and up), those in use marked
//!   at 0x1c0.
//! - **Nuvoton NCT6775F and NCT6776F** (boards of 2010 to 2012; `nct6775`): banked like the
//!   newer ones, with the registers elsewhere: six temperature channels with sources (0x621),
//!   fans as counts at 0x630 (1350000 / count RPM; the NCT6775F with a divider, the NCT6776F
//!   in 13 bits), the core voltage at 0x20 (8 mV a step).
//! - **Winbond W83627EHF, W83627DHG and W83667HG** (boards of 2006 to 2011, ASUS above all;
//!   `w83627ehf`): the ancestor of both: temperatures at 0x27 (motherboard), 0x150 (CPU) and
//!   0x250, fans as 8-bit counts at 0x28-0x2a with dividers spread over 0x47, 0x4b and 0x5d.
//!
//! Each is found through the Super I/O configuration ports (0x2e or 0x4e) with its key (0x87
//! 0x87 for Nuvoton and Fintek, 0x87 0x01 0x55 0x55/0xaa for ITE), its ID in registers
//! 0x20/0x21 (Fintek's maker ID at 0x23/0x24), the monitor's I/O base in its logical device
//! (0x0b, or 0x04) at 0x60/0x61, once at start. After that only the monitor's index and data
//! ports (base + 5 and + 6) are used, and only read: fan control is left to the board.
//!
//! Which chip an ID is, which registers to read, and what their values mean (each family's
//! formulas, and the boards' names for the sensors) are the kernel's part
//! `src/parts/hwmon.bravo`; this file finds the chip and reads the registers it's told.
//!
//! The boot option "testsensors=nuvoton" (or "ite", "fintek", "msi", "nct6775", "nct6776",
//! "winbond", "w83667") adds a pretend chip with made-up readings, for checking without one
//! (QEMU has none).
// Read through I/O ports: PCs only (not started on 64-bit ARM).
#![cfg_attr(target_arch = "aarch64", allow(dead_code))]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU16, Ordering::Relaxed};
use crate::parts::Val;
use crate::sync::Mutex;
use crate::port::Port;

/// Which family, and what differs within it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// `nct6798`: the NCT6798D or NCT6799D (8 mV core steps, the ROG STRIX B550-F's wiring);
    /// `extra`: the temperature channels at 0x670 (NCT6791D and later).
    Nuvoton { nct6798: bool, extra: bool },
    /// The ADC step in hundredths of a millivolt.
    Ite { step: u32 },
    Fintek,
    /// NCT6683D, NCT6686D, NCT6687D: read through the chip's controller ports.
    NuvotonEc,
    /// NCT6775F (fans count in 16 bits with a divider) or NCT6776F (in 13 bits).
    NuvotonOld { nct6776: bool },
    /// Winbond W83627EHF/DHG, W83667HG. `sources`: the W83667HG-B, whose temperature
    /// channels each have a source.
    Winbond { sources: bool },
}

/// The monitor's I/O base (0: none found), the chip and its name.
static BASE: AtomicU16 = AtomicU16::new(0);
static CHIP: Mutex<Option<(Kind, String)>> = Mutex::new(None);
/// The pretend chip's registers (boot option "testsensors").
static TEST: Mutex<Option<fn(u16) -> u8>> = Mutex::new(None);

fn outb(port: u16, v: u8) {
    unsafe { Port::<u8>::new(port).write(v) }
}

fn inb(port: u16) -> u8 {
    unsafe { Port::<u8>::new(port).read() }
}

/// What the chip at a Super I/O port is, by its ID and maker (after the 0x87 0x87 key), or by
/// its ID after ITE's key: its name, its family's `Kind`, and the logical device its monitor
/// is in. The IDs and what they are: the kernel's part in Bravo `parts/hwmon.bravo`.
fn chip_of(id: u16, maker: u16, ite: bool) -> Option<(String, Kind, u8)> {
    let c = crate::parts::ask("hwmon", "chip_of", alloc::vec![Val::Whole(id as i64), Val::Whole(maker as i64), Val::Truth(ite)])?;
    let kind = match c.field(0).whole() {
        1 => Kind::Nuvoton { nct6798: c.field(2).truth(), extra: c.field(3).truth() },
        2 => Kind::Ite { step: c.field(4).whole() as u32 },
        3 => Kind::Fintek,
        4 => Kind::NuvotonEc,
        5 => Kind::NuvotonOld { nct6776: c.field(5).truth() },
        6 => Kind::Winbond { sources: c.field(6).truth() },
        _ => return None,
    };
    Some((c.field(1).text(), kind, c.field(7).whole() as u8))
}

/// A chip as the part takes it.
fn chip_val(kind: Kind, name: &str) -> Val {
    let (family, nct6798, extra, step, nct6776, sources) = match kind {
        Kind::Nuvoton { nct6798, extra } => (1, nct6798, extra, 0, false, false),
        Kind::Ite { step } => (2, false, false, step as i64, false, false),
        Kind::Fintek => (3, false, false, 0, false, false),
        Kind::NuvotonEc => (4, false, false, 0, false, false),
        Kind::NuvotonOld { nct6776 } => (5, false, false, 0, nct6776, false),
        Kind::Winbond { sources } => (6, false, false, 0, false, sources),
    };
    Val::Record(String::from("Chip"), alloc::vec![Val::Whole(family), Val::Text(String::from(name)), Val::Truth(nct6798), Val::Truth(extra), Val::Whole(step), Val::Truth(nct6776), Val::Truth(sources), Val::Whole(0)])
}

/// Look for the chip (once, at start). Returns what was found, for the log.
pub fn init() -> String {
    if let Some((kind, name)) = CHIP.lock().clone() {
        if TEST.lock().is_some() {
            BASE.store(0x290, Relaxed);
            return format!("{} (pretend, boot option \"testsensors\") {:?}", name, kind);
        }
    }
    let mut seen = String::new();
    for sio in [0x2e_u16, 0x4e] {
        let reg = |r: u8| {
            outb(sio, r);
            inb(sio + 1)
        };
        // Nuvoton and Fintek: the 0x87 0x87 key.
        outb(sio, 0x87);
        outb(sio, 0x87);
        let id = (reg(0x20) as u16) << 8 | reg(0x21) as u16;
        let maker = (reg(0x23) as u16) << 8 | reg(0x24) as u16;
        let found = chip_of(id, maker, false);
        // Smaller relatives with layouts of their own (NCT6106D, NCT6116D, W83627UHG).
        if found.is_none() && crate::parts::ask("hwmon", "unread_nuvoton", alloc::vec![Val::Whole(id as i64)]).is_some_and(|v| v.truth()) {
            seen = format!("a Nuvoton chip Theos doesn't read (ID {:#06x}) at {:#x}", id, sio);
        }
        let base = found.as_ref().map_or(0, |(_, _, ldn)| monitor_base(sio, *ldn));
        outb(sio, 0xaa);
        if let Some((name, kind, _)) = found {
            return found_chip(name, kind, id, sio, base);
        }
        // ITE: its own key (the last byte differs by port), and its own way out.
        for b in [0x87, 0x01, 0x55, if sio == 0x2e { 0x55 } else { 0xaa }] {
            outb(sio, b);
        }
        let id = (reg(0x20) as u16) << 8 | reg(0x21) as u16;
        let found = chip_of(id, 0, true);
        let base = found.as_ref().map_or(0, |(_, _, ldn)| monitor_base(sio, *ldn));
        outb(sio, 0x02);
        outb(sio + 1, 0x02);
        if let Some((name, kind, _)) = found {
            return found_chip(name, kind, id, sio, base);
        }
    }
    if seen.is_empty() { String::from("no sensor chip Theos can read") } else { seen }
}

/// The monitor's I/O base in logical device `ldn` (0 if it's switched off); the chip must be
/// in configuration mode.
fn monitor_base(sio: u16, ldn: u8) -> u16 {
    let reg = |r: u8| {
        outb(sio, r);
        inb(sio + 1)
    };
    outb(sio, 0x07);
    outb(sio + 1, ldn);
    let base = ((reg(0x60) as u16) << 8 | reg(0x61) as u16) & !7;
    if reg(0x30) & 1 != 0 { base } else { 0 }
}

fn found_chip(name: String, kind: Kind, id: u16, sio: u16, base: u16) -> String {
    if base == 0 {
        return format!("{} (ID {:#06x}) at {:#x}, monitor switched off", name, id, sio);
    }
    BASE.store(base, Relaxed);
    let line = format!("{} (ID {:#06x}) at {:#x}, monitor at {:#x}", name, id, sio, base);
    *CHIP.lock() = Some((kind, name));
    line
}

/// Boot option "testsensors=nuvoton|ite|fintek|msi|nct6775|nct6776|winbond|w83667": a pretend
/// chip (before `init`).
pub fn set_test(which: &str) {
    let (kind, name, regs): (Kind, &'static str, fn(u16) -> u8) = match which {
        "ite" => (Kind::Ite { step: 1200 }, "ITE IT8686E", test_ite),
        "fintek" => (Kind::Fintek, "Fintek F71882FG", test_fintek),
        "msi" => (Kind::NuvotonEc, "Nuvoton NCT6687D", test_ec),
        "nct6775" => (Kind::NuvotonOld { nct6776: false }, "Nuvoton NCT6775F", test_old75),
        "nct6776" => (Kind::NuvotonOld { nct6776: true }, "Nuvoton NCT6776F", test_old),
        "winbond" => (Kind::Winbond { sources: false }, "Winbond W83627DHG", test_winbond),
        "w83667" => (Kind::Winbond { sources: true }, "Winbond W83667HG-B", test_winbond),
        _ => (Kind::Nuvoton { nct6798: false, extra: true }, "Nuvoton NCT6796D", test_nuvoton),
    };
    *CHIP.lock() = Some((kind, String::from(name)));
    *TEST.lock() = Some(regs);
}

/// A monitor register: Nuvoton's and Winbond's banked (bank in the high byte), the NCT668x's
/// paged through its controller ports, the others' plain.
fn rd(base: u16, kind: Kind, reg: u16) -> u8 {
    if let Some(f) = *TEST.lock() {
        return f(reg);
    }
    if kind == Kind::NuvotonEc {
        outb(base + 4, 0xff);
        outb(base + 4, (reg >> 8) as u8);
        outb(base + 5, reg as u8);
        return inb(base + 6);
    }
    if matches!(kind, Kind::Nuvoton { .. } | Kind::NuvotonOld { .. } | Kind::Winbond { .. }) {
        outb(base + 5, 0x4e);
        outb(base + 6, (reg >> 8) as u8);
    }
    outb(base + 5, reg as u8);
    inb(base + 6)
}

/// What the chip reads now.
#[derive(Clone, Default)]
pub struct Readings {
    pub chip: String,
    /// Name and milli-degrees Celsius.
    pub temps: Vec<(String, i32)>,
    /// Header name and RPM.
    pub fans: Vec<(String, u32)>,
    /// Name and millivolts.
    pub volts: Vec<(String, u32)>,
}

/// The board, for its wiring: ASUS boards put the CPU fan on header 2 and chassis fans
/// around it; the ROG STRIX B550-F halves the core voltage before the chip and divides +5 V
/// and +12 V (LibreHardwareMonitor's board table); MSI wires the CPU fan to the NCT668x's
/// first input and the pump to its second.
fn board() -> (bool, bool, bool) {
    let b = crate::smbios::get();
    let maker = |m: &str| b.is_some_and(|b| b.board_maker.to_ascii_uppercase().starts_with(m));
    let b550f = b.is_some_and(|b| b.board_product.to_ascii_uppercase().starts_with("ROG STRIX B550-F"));
    (maker("ASUS"), b550f, maker("MICRO-STAR"))
}

/// The readings of a Nuvoton NCT6796D whose registers say what `regs` says, for
/// `selftest=parts` (an ordinary board).
pub fn readings_for_test(regs: fn(u16) -> u8) -> Option<Readings> {
    let kind = Kind::Nuvoton { nct6798: false, extra: true };
    let c = chip_val(kind, "Nuvoton NCT6796D");
    let order = crate::parts::ask("hwmon", "registers", alloc::vec![c.clone(), Val::Truth(false)])?;
    let values: Vec<Val> = order.items().iter().map(|r| Val::Whole(regs(r.whole() as u16) as i64)).collect();
    let r = crate::parts::ask("hwmon", "readings", alloc::vec![c, Val::Truth(false), Val::Truth(false), Val::Truth(false), order, Val::List(values)])?;
    let each = |k: usize| r.field(k).items().iter().map(|g| (g.field(0).text(), g.field(1).whole())).collect::<Vec<_>>();
    Some(Readings {
        chip: String::from("Nuvoton NCT6796D"),
        temps: each(0).into_iter().map(|(n, v)| (n, v as i32)).collect(),
        fans: each(1).into_iter().map(|(n, v)| (n, v as u32)).collect(),
        volts: each(2).into_iter().map(|(n, v)| (n, v as u32)).collect(),
    })
}

/// Read everything (None: no chip): the registers the chip's readings come from, each read
/// (and only read), and what their values say: which registers, and what they say, are the
/// kernel's part in Bravo `parts/hwmon.bravo`.
pub fn read() -> Option<Readings> {
    let base = BASE.load(Relaxed);
    let (kind, chip) = CHIP.lock().clone()?;
    if base == 0 {
        return None;
    }
    let (asus, b550f, msi) = board();
    let c = chip_val(kind, &chip);
    let regs = crate::parts::ask("hwmon", "registers", alloc::vec![c.clone(), Val::Truth(b550f)])?;
    let values: Vec<Val> = regs.items().iter().map(|r| Val::Whole(rd(base, kind, r.whole() as u16) as i64)).collect();
    // Leave the chip on bank 0, as the firmware expects to find it.
    if TEST.lock().is_none() && matches!(kind, Kind::Nuvoton { .. } | Kind::NuvotonOld { .. } | Kind::Winbond { .. }) {
        outb(base + 5, 0x4e);
        outb(base + 6, 0);
    }
    let r = crate::parts::ask("hwmon", "readings", alloc::vec![c, Val::Truth(asus), Val::Truth(b550f), Val::Truth(msi), regs, Val::List(values)])?;
    let each = |k: usize| r.field(k).items().iter().map(|g| (g.field(0).text(), g.field(1).whole())).collect::<Vec<_>>();
    Some(Readings {
        chip,
        temps: each(0).into_iter().map(|(n, v)| (n, v as i32)).collect(),
        fans: each(1).into_iter().map(|(n, v)| (n, v as u32)).collect(),
        volts: each(2).into_iter().map(|(n, v)| (n, v as u32)).collect(),
    })
}

fn test_nuvoton(reg: u16) -> u8 {
    match reg {
        0x621 => 1,     // channel 0: the motherboard sensor
        0x027 => 34,    // 34 degrees
        0x622 => 2,     // channel 1: the CPU socket
        0x150 => 40,    // 40.5 degrees (9 bits: whole degrees, then a half in bit 7)
        0x151 => 0x80,
        0xc26 => 16,    // an extra channel: the CPU over PECI
        0x670 => 47,
        0xc27 => 3,     // AUXTIN0: left out (wired differently on every board)
        0x672 => 96,
        0x4c0 => 0x03, // fan 1: 912 RPM
        0x4c1 => 0x90,
        0x4c2 => 0x04, // fan 2: 1250 RPM
        0x4c3 => 0xe2,
        0x4c4 => 0, // fan 3: stopped
        0x4c5 => 0,
        0x480 => 150, // CPU core: 150 x 8.88 mV = 1.332 V
        0x483 => 207, // 3.3 V: 3.312 V
        0x487 => 208,
        0x488 => 196,
        _ => 0xff,
    }
}

fn test_ite(reg: u16) -> u8 {
    match reg {
        0x29 => 33,
        0x2a => 45,
        0x2b => 0x80, // not connected
        0x0c => 0x07, // 16-bit fan counts
        0x0d => 0x6b, // fan 1: count 0x026b = 619 -> 1090 RPM
        0x18 => 0x02,
        0x0e => 0xff, // fan 2: stopped
        0x19 => 0xff,
        0x0f => 0x00, // fan 3: count 0x0300 = 768 -> 878 RPM
        0x1a => 0x03,
        0x80 | 0x81 | 0x82 | 0x83 | 0x4c | 0x4d => 0xff,
        0x20 => 101, // CPU core: 101 x 12 mV = 1.212 V
        _ => 0,
    }
}

/// A pretend NCT6687D on an MSI board.
fn test_ec(reg: u16) -> u8 {
    match reg {
        0x1a0 => 0x20, // channel 0: the CPU over PECI, 41.5 degrees
        0x100 => 41,
        0x101 => 0x80,
        0x1a1 => 0x0b, // channel 1: thermistor 0, 33 degrees
        0x102 => 33,
        0x1a2 => 0x0d, // channel 2: thermistor 2, nothing connected (-64)
        0x104 => 0xc0,
        0x1a3 => 0x60, // channel 3: the 3.3 V supply (104 x 32 mV = 3.328 V)
        0x106 => 104,
        0x1a4 => 0x64, // channel 4: the battery (97 x 32 mV = 3.104 V)
        0x108 => 97,
        0x1a5 => 0x50, // channel 5: a "virtual" source, left out
        0x10a => 50,
        0x1c0 | 0x1c1 | 0x1c2 | 0x1c3 => 0x80, // four fan inputs in use
        0x140 => 0x03,                         // CPU fan: 870 RPM
        0x141 => 0x66,
        0x142 | 0x143 => 0, // pump header: nothing
        0x144 => 0x02,      // system fan 1: 640 RPM
        0x145 => 0x80,
        _ => 0,
    }
}

/// A pretend NCT6776F.
fn test_old(reg: u16) -> u8 {
    match reg {
        0x621 => 1, // SYSTIN: 31 degrees
        0x027 => 31,
        0x622 => 2, // CPUTIN: 37.5 degrees
        0x150 => 37,
        0x151 => 0x80,
        0x623 => 3, // AUXTIN: left out
        0x250 => 90,
        0x624 => 12, // the CPU over PECI: 44 degrees
        0x62b => 44,
        0x630 => 42, // fan 1: 13 bits, 42 << 5 | 6 = 1350 -> 1000 RPM
        0x631 => 6,
        0x632 | 0x633 => 0xff, // fan 2: stopped
        0x634 | 0x635 => 0xff,
        0x20 => 150,  // CPU core: 1.200 V
        0x23 => 207,  // 3.3 V: 3.312 V
        0x550 => 208, // standby
        0x551 => 196, // battery
        _ => 0xff,
    }
}

/// A pretend NCT6775F: as above, but its fans count in 16 bits with a divider, and its
/// fourth source is AMD's TSI.
fn test_old75(reg: u16) -> u8 {
    match reg {
        0x624 => 4,
        0x630 => 0x02, // fan 1: count 675, divider 1 -> 1000 RPM
        0x631 => 0xa3,
        0x506 => 1,
        0x507 => 0,
        _ => test_old(reg),
    }
}

/// A pretend W83627DHG (or W83667HG-B: its sources say motherboard, PECI, AUXTIN).
fn test_winbond(reg: u16) -> u8 {
    match reg {
        0x027 => 35,
        0x150 => 42,
        0x151 => 0x80,
        0x250 => 0x7f,
        0x4a => 0,          // channel 1: SYSTIN
        0x49 => 4 | 2 << 4, // channel 2: PECI agent 1; channel 3: AUXTIN
        0x28 => 168,        // fan 1: 1350000 / (168 << 3) = 1004 RPM
        0x29 => 255,        // fan 2: stopped
        0x2a => 0,
        0x47 => 3 << 4, // fan 1's divider: 3
        0x4b => 0,
        0x5d => 0,
        0x20 => 142, // CPU core: 1.136 V
        0x23 => 205, // 3.3 V: 3.280 V
        0x550 => 206,
        0x551 => 199,
        _ => 0xff,
    }
}

fn test_fintek(reg: u16) -> u8 {
    match reg {
        0x72 => 38,
        0x74 => 31,
        0x76 => 0,
        0xa0 => 0x05, // fan 1: count 0x05dc = 1500 -> 1000 RPM
        0xa1 => 0xdc,
        0xb0 => 0x0f, // fan 2: stopped
        0xb1 => 0xff,
        0xc0 | 0xc1 | 0xd0 | 0xd1 => 0xff,
        0x20 => 206, // 3.3 V: 3.296 V
        _ => 0,
    }
}

/// The latest readings, read at most once a second.
pub fn latest() -> Option<Readings> {
    static CACHE: Mutex<Option<(u64, Readings)>> = Mutex::new(None);
    if BASE.load(Relaxed) == 0 {
        return None;
    }
    let now = crate::interrupts::TICKS.load(Relaxed);
    let mut c = CACHE.lock();
    match c.as_ref() {
        Some((at, r)) if now < at + crate::interrupts::HZ => Some(r.clone()),
        _ => {
            let r = read()?;
            *c = Some((now, r.clone()));
            Some(r)
        }
    }
}

/// The readings in one line, for the log.
pub fn describe(r: &Readings) -> String {
    let temps: Vec<String> = r.temps.iter().map(|(n, t)| format!("{} {}", n, crate::cpu::celsius(*t))).collect();
    let fans: Vec<String> = r.fans.iter().map(|(n, rpm)| format!("{} {}", n, rpm)).collect();
    let volts: Vec<String> = r.volts.iter().map(|(n, mv)| format!("{} {}.{:03} V", n, mv / 1000, mv % 1000)).collect();
    format!("{}; fans (RPM) {}; {}", temps.join(", "), fans.join(", "), volts.join(", "))
}
