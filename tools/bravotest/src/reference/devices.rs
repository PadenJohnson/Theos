//! What a computer's devices are, as Theos's kernel worked it out in Rust from the firmware's
//! answers (`src/laptop.rs` and `src/pciroutes.rs`, until 20 December 2026), kept here to
//! hold the Bravo part (`src/parts/devices.bravo`) against. The firmware's code isn't run
//! here: each function takes what its calls gave.

#[derive(Clone, Debug, PartialEq)]
pub enum Attention {
    /// A pin on a GPIO controller (`GpioInt`): the controller's path and the pin.
    Gpio { controller: String, pin: u16, active_low: bool },
    /// An interrupt line (`Interrupt`).
    Irq(u32),
}

/// A compressed EISA ID back as text.
pub fn eisa(id: u64) -> String {
    let v = (id as u32).swap_bytes();
    let c = |shift: u32| (((v >> shift) & 0x1F) as u8 + 0x40) as char;
    format!("{}{}{}{:04X}", c(26), c(21), c(16), v & 0xFFFF)
}

fn cstr(b: &[u8]) -> String {
    b.iter().take_while(|&&c| c != 0).map(|&c| c as char).collect()
}

/// What a device's `_CRS` says about it as an I2C device: (controller, address, speed),
/// its attention pin, and any fixed memory range.
#[allow(clippy::type_complexity)]
pub fn parse_crs(b: &[u8]) -> (Option<(String, u16, u32)>, Option<Attention>, Option<(u64, u32)>) {
    let (mut bus, mut att, mut mem) = (None, None, None);
    let mut at = 0;
    while at < b.len() {
        let tag = b[at];
        if tag & 0x80 == 0 {
            if tag >> 3 == 0x0F {
                break; // end tag
            }
            at += 1 + (tag & 7) as usize;
            continue;
        }
        let Some(len) = b.get(at + 1..at + 3).map(|l| u16::from_le_bytes([l[0], l[1]]) as usize) else { break };
        let Some(d) = b.get(at..at + 3 + len) else { break };
        match tag {
            // I2C serial bus connection.
            0x8E if d.len() >= 18 && d[5] == 1 && bus.is_none() => {
                let tlen = u16::from_le_bytes([d[10], d[11]]) as usize;
                let speed = u32::from_le_bytes([d[12], d[13], d[14], d[15]]);
                let addr = u16::from_le_bytes([d[16], d[17]]);
                let src = d.get(12 + tlen..).map(cstr).unwrap_or_default();
                bus = Some((src, addr, speed));
            }
            // GPIO connection, interrupt kind.
            0x8C if d.len() >= 23 && d[4] == 0 && att.is_none() => {
                let flags = u16::from_le_bytes([d[7], d[8]]);
                let pins = u16::from_le_bytes([d[14], d[15]]) as usize;
                let name = u16::from_le_bytes([d[17], d[18]]) as usize;
                if let Some(p) = d.get(pins..pins + 2) {
                    att = Some(Attention::Gpio { controller: d.get(name..).map(cstr).unwrap_or_default(), pin: u16::from_le_bytes([p[0], p[1]]), active_low: (flags >> 1) & 3 == 1 });
                }
            }
            // Extended interrupt.
            0x89 if d.len() >= 9 && att.is_none() => att = Some(Attention::Irq(u32::from_le_bytes([d[5], d[6], d[7], d[8]]))),
            // 32-bit fixed memory range.
            0x86 if d.len() >= 12 && mem.is_none() => mem = Some((u32::from_le_bytes([d[4], d[5], d[6], d[7]]) as u64, u32::from_le_bytes([d[8], d[9], d[10], d[11]]))),
            _ => {}
        }
        at += 3 + len;
    }
    (bus, att, mem)
}

/// What `find` made of a device's IDs: 1 a lid, 2 a power button, 3 a sleep button, 4 a
/// HID-over-I2C device, 0 none (in the order it looked).
pub fn kind(ids: &[String]) -> u8 {
    let is = |id: &str| ids.iter().any(|x| x == id);
    if is("PNP0C0D") {
        1
    } else if is("PNP0C0C") {
        2
    } else if is("PNP0C0E") {
        3
    } else if is("PNP0C50") || is("ACPI0C50") {
        4
    } else {
        0
    }
}

/// `find`'s guess that a HID-over-I2C device is a touch screen (`name`: its path in capitals).
pub fn screen(name: &str, hid: &str) -> bool {
    name.contains("TCH") || name.contains("TSC") || name.contains("TOUC") || hid.starts_with("ELAN2") || hid.starts_with("WCOM")
}

/// `find`'s order of the backlights: the built-in screen first (their places).
pub fn backlight_order(paths: &[String]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..paths.len()).collect();
    order.sort_by_key(|&k| {
        let s = &paths[k];
        let internal = s.contains("LCD") || s.contains("DD1F") || s.contains("DD02") || s.contains("GFX0");
        let discrete = s.contains("PEG") || s.contains("RP0") || s.contains("PXSX");
        (!internal, discrete)
    });
    order
}

/// The IRQ a link device is set to (its `_CRS`, as bytes: an IRQ or an extended interrupt
/// descriptor).
pub fn link_irq(b: &[u8]) -> Option<u32> {
    let mut at = 0;
    while at < b.len() {
        let tag = b[at];
        if tag & 0x80 == 0 {
            let len = (tag & 7) as usize;
            if tag >> 3 == 0x04 && len >= 2 {
                // IRQ descriptor: a mask of IRQs 0 to 15, the first set.
                let mask = u16::from_le_bytes([*b.get(at + 1)?, *b.get(at + 2)?]);
                return (mask != 0).then(|| mask.trailing_zeros());
            }
            if tag >> 3 == 0x0F {
                break;
            }
            at += 1 + len;
        } else {
            let len = u16::from_le_bytes([*b.get(at + 1)?, *b.get(at + 2)?]) as usize;
            if tag == 0x89 && len >= 6 && *b.get(at + 4)? >= 1 {
                // Extended interrupt: the first of its interrupts.
                return Some(u32::from_le_bytes([*b.get(at + 5)?, *b.get(at + 6)?, *b.get(at + 7)?, *b.get(at + 8)?]));
            }
            at += 3 + len;
        }
    }
    None
}

/// A `_PRT` entry as `find` read it: its address and pin (None: not numbers), the source's
/// index, whether the source is a name, found, and the link's IRQ.
pub fn route(addr: Option<u64>, pin: Option<u64>, index: Option<u64>, named: bool, found: bool, irq: Option<u32>) -> Option<(u8, u8, Option<u32>)> {
    let (Some(addr), Some(pin)) = (addr, pin) else { return None };
    let index = match index {
        Some(x) => x as u32,
        _ => 0,
    };
    let irq = if named {
        if found {
            irq.map(|x| x.wrapping_add(index))
        } else {
            None
        }
    } else {
        Some(index)
    };
    Some(((addr >> 16) as u8, pin as u8, irq))
}

/// A route as `describe` had it (the bridge's path as its `Name` showed it).
#[derive(Clone, Debug)]
pub struct Route {
    pub bridge: String,
    pub device: u8,
    pub pin: u8,
    pub irq: Option<u32>,
    pub linked: bool,
}

/// One line for the log.
pub fn describe(r: &[Route]) -> String {
    if r.is_empty() {
        return String::from("no interrupt routes from the firmware");
    }
    let mut bridges: Vec<&String> = Vec::new();
    for x in r {
        if !bridges.contains(&&x.bridge) {
            bridges.push(&x.bridge);
        }
    }
    let direct = r.iter().filter(|x| !x.linked).count();
    format!(
        "{} interrupt routes on {} bridge(s) ({} straight to the I/O APIC, {} through link devices); e.g. {}",
        r.len(),
        bridges.len(),
        direct,
        r.len() - direct,
        r.iter()
            .take(3)
            .map(|x| format!("{} device {:#x} INT{} -> {}", x.bridge, x.device, (b'A'.wrapping_add(x.pin)) as char, x.irq.map_or(String::from("?"), |v| format!("{}", v))))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
