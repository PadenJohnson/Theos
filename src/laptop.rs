//! A laptop's other ACPI devices: the lid (PNP0C0D), the power and sleep buttons (PNP0C0C,
//! PNP0C0E), the screen's brightness methods (`_BCL`, `_BCM`, `_BQC` on the display output)
//! and touchpads and touch screens on I2C (HID over I2C: PNP0C50), with where they are: the
//! I2C controller, the device's address on it, and the pin that says it has something to say.
//!
//! Like `battery.rs` this uses only `alloc` and Theos's AML interpreter, so `tools/acpitest`
//! runs it against other laptops' tables.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::parts::Val;
use crate::aml::interp::{text as aml_text, Aml, Error, Host, Name, Value};
use crate::battery::{elements, eval};

/// HID over I2C's `_DSM`: function 1 gives the HID descriptor's register.
const HID_I2C_DSM: [u8; 16] = [0xF7, 0xF6, 0xDF, 0x3C, 0x67, 0x42, 0x55, 0x45, 0xAD, 0x05, 0xB3, 0x0A, 0x3D, 0x89, 0x38, 0xDE];

#[derive(Clone, Debug, PartialEq)]
pub enum Attention {
    /// A pin on a GPIO controller (`GpioInt`): the controller's path and the pin.
    Gpio { controller: String, pin: u16, active_low: bool },
    /// An interrupt line (`Interrupt`).
    Irq(u32),
}

#[derive(Clone, Debug)]
pub struct I2cHid {
    pub dev: Name,
    pub hid: String,
    /// The I2C controller (its path), the device's 7-bit address and the bus speed (Hz).
    pub controller: String,
    pub address: u16,
    pub speed: u32,
    /// The register holding the HID descriptor (from `_DSM`).
    pub descriptor: Option<u16>,
    pub attention: Option<Attention>,
    /// A touch screen rather than a touchpad, as far as the name tells.
    pub screen: bool,
}

/// An I2C controller: on PCI (Intel's LPSS: device and function from `_ADR`) or at a fixed
/// address (AMD's AMDI0010, older Intel ones in ACPI mode).
#[derive(Clone, Debug, Default)]
pub struct I2cController {
    pub path: String,
    pub pci: Option<(u8, u8)>,
    pub mmio: Option<(u64, u32)>,
    pub hid: Option<String>,
    /// The clock's high and low counts and the data hold time the firmware gives for fast
    /// (400 kHz, `FMCN`) and standard (100 kHz, `SSCN`) speed.
    pub fast: Option<(u16, u16, u16)>,
    pub standard: Option<(u16, u16, u16)>,
}

#[derive(Clone, Debug, Default)]
pub struct Laptop {
    pub lids: Vec<Name>,
    pub power_buttons: Vec<Name>,
    pub sleep_buttons: Vec<Name>,
    /// Display outputs with brightness control, the built-in screen's first.
    pub backlights: Vec<Name>,
    pub i2c_hid: Vec<I2cHid>,
    pub controllers: Vec<I2cController>,
}

fn int(o: &Value) -> Option<u64> {
    match o {
        Value::Integer(v) => Some(*v),
        _ => None,
    }
}

/// A compressed EISA ID back as text.
fn eisa(id: u64) -> String {
    let v = (id as u32).swap_bytes();
    let c = |shift: u32| (((v >> shift) & 0x1F) as u8 + 0x40) as char;
    format!("{}{}{}{:04X}", c(26), c(21), c(16), v & 0xFFFF)
}

fn id_text(o: &Value) -> Option<String> {
    match o {
        Value::Integer(v) => Some(eisa(*v)),
        Value::String(s) => Some(aml_text(s)),
        _ => None,
    }
}

/// `_HID` and every `_CID`.
fn ids<H: Host>(i: &Aml<H>, dev: &Name) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(Some(o)) = eval(i, dev, "_HID", vec![]) {
        out.extend(id_text(&o));
    }
    if let Ok(Some(o)) = eval(i, dev, "_CID", vec![]) {
        match elements(&o) {
            Some(p) => out.extend(p.iter().filter_map(id_text)),
            None => out.extend(id_text(&o)),
        }
    }
    out
}

fn present<H: Host>(i: &Aml<H>, dev: &Name) -> bool {
    match eval(i, dev, "_STA", vec![]) {
        Ok(Some(o)) => int(&o).is_none_or(|v| v & 1 != 0),
        Ok(None) => true,
        Err(_) => false,
    }
}

fn has<H: Host>(i: &Aml<H>, dev: &Name, name: &str) -> bool {
    Name::from_str(name).and_then(|n| n.resolve(dev)).is_ok_and(|p| i.get(&p).is_some())
}

fn buffer(o: Option<Value>) -> Option<Vec<u8>> {
    match o? {
        Value::Buffer(b) => Some(b),
        _ => None,
    }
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

/// The register of a HID-over-I2C device's descriptor (`_DSM` function 1).
fn hid_descriptor<H: Host>(i: &Aml<H>, dev: &Name) -> Option<u16> {
    let args = vec![Value::Buffer(HID_I2C_DSM.to_vec()), Value::Integer(1), Value::Integer(1), Value::Package(Vec::new())];
    let o = eval(i, dev, "_DSM", args).ok()??;
    match &o {
        Value::Integer(v) => Some(*v as u16),
        Value::Buffer(b) if !b.is_empty() => Some(b.iter().take(2).rev().fold(0u16, |a, &x| a << 8 | x as u16)),
        _ => None,
    }
}

fn controller<H: Host>(i: &Aml<H>, from: &Name, path: &str) -> I2cController {
    let mut c = I2cController { path: String::from(path), ..I2cController::default() };
    let Ok(p) = Name::from_str(path).and_then(|n| n.resolve(from)) else { return c };
    c.path = p.as_string();
    if let Ok(Some(o)) = eval(i, &p, "_ADR", vec![]) {
        if let Some(a) = int(&o) {
            c.pci = Some(((a >> 16) as u8, a as u8));
        }
    }
    c.hid = ids(i, &p).into_iter().next();
    let counts = |name: &str| -> Option<(u16, u16, u16)> {
        let o = eval(i, &p, name, vec![]).ok()??;
        let v = elements(&o)?;
        let n = |k: usize| v.get(k).and_then(int).map(|x| x as u16);
        Some((n(0)?, n(1)?, n(2).unwrap_or(0)))
    };
    c.fast = counts("FMCN");
    c.standard = counts("SSCN");
    if let Some(b) = buffer(eval(i, &p, "_CRS", vec![]).ok().flatten()) {
        c.mmio = parse_crs(&b).2;
    }
    c
}

/// Find everything.
pub fn find<H: Host>(i: &Aml<H>) -> Laptop {
    let mut l = Laptop::default();
    for (p, _) in i.devices().into_iter().filter(|(_, k)| *k == "device") {
        let ids = ids(i, &p);
        let is = |id: &str| ids.iter().any(|x| x == id);
        if is("PNP0C0D") {
            l.lids.push(p.clone());
        } else if is("PNP0C0C") {
            l.power_buttons.push(p.clone());
        } else if is("PNP0C0E") {
            l.sleep_buttons.push(p.clone());
        } else if (is("PNP0C50") || is("ACPI0C50")) && present(i, &p) {
            let Some(b) = buffer(eval(i, &p, "_CRS", vec![]).ok().flatten()) else { continue };
            let (bus, attention, _) = parse_crs(&b);
            let Some((ctrl, address, speed)) = bus else { continue };
            let name = p.as_string().to_ascii_uppercase();
            let hid = ids.first().cloned().unwrap_or_default();
            let screen = name.contains("TCH") || name.contains("TSC") || name.contains("TOUC") || hid.starts_with("ELAN2") || hid.starts_with("WCOM");
            let c = controller(i, &p, &ctrl);
            if !l.controllers.iter().any(|x| x.path == c.path) {
                l.controllers.push(c.clone());
            }
            l.i2c_hid.push(I2cHid { descriptor: hid_descriptor(i, &p), dev: p.clone(), hid, controller: c.path, address, speed, attention, screen });
        }
        if has(i, &p, "_BCM") && has(i, &p, "_BCL") {
            l.backlights.push(p.clone());
        }
    }
    // The built-in screen first: an output called LCD or on the processor's graphics
    // (00:02.0), not one of an extra graphics card.
    l.backlights.sort_by_key(|p| {
        let s = p.as_string();
        let internal = s.contains("LCD") || s.contains("DD1F") || s.contains("DD02") || s.contains("GFX0");
        let discrete = s.contains("PEG") || s.contains("RP0") || s.contains("PXSX");
        (!internal, discrete)
    });
    l
}

/// Is the lid open? (`_LID`: zero when closed.)
pub fn lid_open<H: Host>(i: &Aml<H>, lid: &Name) -> Result<Option<bool>, Error> {
    Ok(eval(i, lid, "_LID", vec![])?.as_ref().and_then(int).map(|v| v != 0))
}

/// The brightness levels the screen supports (`_BCL`, per cent, without its first two
/// entries, which are the levels for "plugged in" and "on battery"), lowest first.
/// (Which they are is the kernel's part in Bravo `parts/brightness.bravo`.)
pub fn levels<H: Host>(i: &Aml<H>, dev: &Name) -> Result<Vec<u8>, Error> {
    let Some(o) = eval(i, dev, "_BCL", vec![])? else { return Ok(Vec::new()) };
    let Some(p) = elements(&o) else { return Ok(Vec::new()) };
    let bcl = Val::List(p.iter().map(|e| int(e).map_or(Val::Nothing, |x| Val::Whole(x as i64))).collect());
    Ok(crate::parts::ask("brightness", "levels", vec![bcl]).map_or_else(Vec::new, |v| v.wholes().into_iter().map(|l| l.clamp(0, 100) as u8).collect()))
}

/// Set the brightness (`_BCM`, one of `levels`).
pub fn set_level<H: Host>(i: &Aml<H>, dev: &Name, level: u8) -> Result<(), Error> {
    eval(i, dev, "_BCM", vec![Value::Integer(level as u64)])?;
    Ok(())
}

/// The brightness now (`_BQC`), if the firmware says.
pub fn current_level<H: Host>(i: &Aml<H>, dev: &Name) -> Result<Option<u8>, Error> {
    Ok(eval(i, dev, "_BQC", vec![])?.as_ref().and_then(int).filter(|&v| v <= 100).map(|v| v as u8))
}

/// Tell the graphics device the system handles brightness (`_DOS` on the output's parent:
/// the firmware shouldn't change it by itself, as Linux tells Windows 8-era firmware).
pub fn take_brightness<H: Host>(i: &Aml<H>, output: &Name) {
    if let Ok(parent) = Name::from_str("^").and_then(|n| n.resolve(output)) {
        let _ = eval(i, &parent, "_DOS", vec![Value::Integer(4)]);
    }
}

/// The level of `levels` nearest to `percent` (`parts/brightness.bravo`).
pub fn nearest(levels: &[u8], percent: u8) -> Option<u8> {
    let levels = Val::List(levels.iter().map(|&l| Val::Whole(l as i64)).collect());
    crate::parts::ask("brightness", "nearest", vec![levels, Val::Whole(percent as i64)]).and_then(|v| v.maybe()).map(|l| l.clamp(0, 100) as u8)
}

/// One line for the log.
pub fn describe(l: &Laptop) -> String {
    let mut s = format!(
        "lid {}, power button {}, sleep button {}, brightness {}",
        l.lids.first().map(|p| p.as_string()).unwrap_or_else(|| String::from("none")),
        l.power_buttons.len(),
        l.sleep_buttons.len(),
        l.backlights.first().map(|p| p.as_string()).unwrap_or_else(|| String::from("none"))
    );
    for h in &l.i2c_hid {
        s.push_str(&format!(
            "; I2C HID {} {} on {} at {:#x} ({} kHz), descriptor {:?}, {:?}{}",
            h.dev.as_string(),
            h.hid,
            h.controller,
            h.address,
            h.speed / 1000,
            h.descriptor,
            h.attention,
            if h.screen { ", touch screen" } else { "" }
        ));
    }
    for c in &l.controllers {
        s.push_str(&format!("; I2C controller {} {:?} pci {:?} mmio {:?} fast {:?}", c.path, c.hid, c.pci, c.mmio, c.fast));
    }
    s
}

/// The general-purpose event that wakes the computer for a device (`_PRW`'s first element,
/// when it's a plain number in the first GPE block), after telling the device to arm its wake
/// (`_DSW` for sleep state 3, or the older `_PSW`).
pub fn arm_wake<H: Host>(i: &Aml<H>, dev: &Name, on: bool) -> Option<u32> {
    let has_dsw = has(i, dev, "_DSW");
    if has_dsw {
        let _ = eval(i, dev, "_DSW", vec![Value::Integer(on as u64), Value::Integer(3), Value::Integer(3)]);
    } else if has(i, dev, "_PSW") {
        let _ = eval(i, dev, "_PSW", vec![Value::Integer(on as u64)]);
    }
    let o = eval(i, dev, "_PRW", vec![]).ok()??;
    int(elements(&o)?.first()?).map(|v| v as u32)
}
