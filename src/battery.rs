//! Laptop batteries and the charger, read the way every operating system reads them: by
//! running the firmware's own ACPI code (AML) for the battery devices (PNP0C0A) and the AC
//! adapter (ACPI0003). That code mostly asks the laptop's embedded controller (EC), the small
//! processor that looks after the battery, keyboard and fans.
//!
//! This file finds the devices and asks them; `aml/` runs the code on the machine. What their
//! answers mean (the packages `_BIF`, `_BIX` and `_BST` give, the charge, the time left, the
//! health) is worked out by the kernel's part `src/parts/battery.bravo`. It uses nothing from
//! the kernel but `alloc`, Theos's AML interpreter (`aml::interp`) and `parts::ask`, so the
//! host tool `tools/acpitest` runs this same file against other laptops' ACPI tables (with
//! `tools/bravotest`'s stand-in for the parts).

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::aml::interp::{text as aml_text, Aml, Error, Host, Name, Value};
use crate::parts::Val;

/// The devices the firmware describes.
#[derive(Clone, Debug, Default)]
pub struct Devices {
    pub batteries: Vec<Name>,
    pub adapters: Vec<Name>,
    /// The embedded controller, and its data and command ports.
    pub ec: Option<(Name, u16, u16)>,
}

/// What a battery is (changes rarely: read again now and then).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    /// Capacities in mWh (otherwise mAh, and rates in mA).
    pub mwh: bool,
    pub design: Option<u32>,
    /// What it holds when full now (less than `design` as it ages).
    pub full: Option<u32>,
    /// Design voltage, mV.
    pub voltage: Option<u32>,
    pub cycles: Option<u32>,
    pub model: String,
    pub serial: String,
    pub chemistry: String,
    pub maker: String,
}

/// One battery bay and what's in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Battery {
    /// Where it is in the firmware's namespace (\_SB.BAT0).
    pub name: String,
    pub present: bool,
    pub info: Option<Info>,
    pub charging: bool,
    pub discharging: bool,
    pub critical: bool,
    pub remaining: Option<u32>,
    pub rate: Option<u32>,
    /// The rate smoothed over a couple of minutes (`Power::smooth`), what "time left" goes by.
    pub avg_rate: Option<u32>,
    /// mV
    pub voltage: Option<u32>,
}

// What the firmware's battery packages say, and the charge, the time left and the health
// worked out from that: the kernel's part in Bravo `parts/battery.bravo`.

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask("battery", function, args)
}

fn num(v: Option<u32>) -> Val {
    v.map_or(Val::Nothing, |v| Val::Whole(v as i64))
}

fn got(v: Option<Val>) -> Option<u32> {
    v.and_then(|v| v.maybe()).map(|v| v as u32)
}

impl Battery {
    fn val(&self) -> Val {
        let i = self.info.as_ref();
        Val::Record(
            String::from("Battery"),
            vec![Val::Truth(self.present), Val::Truth(self.charging), Val::Truth(self.discharging), num(self.remaining), num(self.rate), num(self.avg_rate), num(i.and_then(|i| i.full)), num(i.and_then(|i| i.design))],
        )
    }

    /// What it holds when full: now, or else as designed.
    fn full(&self) -> Option<u32> {
        got(ask("full", vec![self.val()]))
    }

    /// Charge, 0-100.
    pub fn percent(&self) -> Option<u8> {
        got(ask("percent", vec![self.val()])).map(|v| v as u8)
    }

    /// What it holds now against what it held new, 0-100.
    pub fn health(&self) -> Option<u8> {
        got(ask("health", vec![self.val()])).map(|v| v as u8)
    }
}

/// Everything at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Power {
    pub batteries: Vec<Battery>,
    /// Plugged in (None if the firmware doesn't say).
    pub on_ac: Option<bool>,
}

impl Power {
    fn present(&self) -> impl Iterator<Item = &Battery> {
        self.batteries.iter().filter(|b| b.present)
    }

    fn all(&self) -> Val {
        Val::List(self.batteries.iter().map(|b| b.val()).collect())
    }

    pub fn has_battery(&self) -> bool {
        self.present().next().is_some()
    }

    /// Charge of all batteries together, 0-100.
    pub fn percent(&self) -> Option<u8> {
        got(ask("all_percent", vec![self.all()])).map(|v| v as u8)
    }

    pub fn charging(&self) -> bool {
        self.present().any(|b| b.charging)
    }

    /// Running on the battery: unplugged, or a battery says it's emptying.
    pub fn on_battery(&self) -> bool {
        let ac = match self.on_ac {
            Some(true) => 1,
            Some(false) => 0,
            None => -1,
        };
        ask("on_battery", vec![self.all(), Val::Whole(ac)]).is_some_and(|v| v.truth())
    }

    /// Smooth the batteries' rates, from the reading `dt` seconds before (`prev`): each rate
    /// averaged over about two minutes (`math::smooth::blend`), so a minute of hard work or of
    /// idling doesn't swing "time left" by hours. Starting to charge or to drain starts over.
    pub fn smooth(&mut self, prev: &Power, dt: f64) {
        for b in self.batteries.iter_mut() {
            let Some(rate) = b.rate.filter(|&r| r > 0) else { continue };
            let old = prev.batteries.iter().find(|o| o.name == b.name && o.charging == b.charging && o.discharging == b.discharging).and_then(|o| o.avg_rate.or(o.rate)).filter(|&r| r > 0);
            b.avg_rate = Some(match old {
                Some(o) => crate::math::smooth::blend(o as f64, rate as f64, dt, 120.0) as u32,
                None => rate,
            });
        }
    }

    pub fn minutes(&self) -> Option<u32> {
        got(ask("all_minutes", vec![self.all()]))
    }
}

fn path(name: &str, scope: &Name) -> Result<Name, Error> {
    Name::from_str(name)?.resolve(scope)
}

/// Evaluate `name` under device `dev` (a method or a plain value). None if it isn't there.
pub fn eval<H: Host>(i: &Aml<H>, dev: &Name, name: &str, args: Vec<Value>) -> Result<Option<Value>, Error> {
    i.eval(&path(name, dev)?, args)
}

/// A package's elements.
pub fn elements(o: &Value) -> Option<Vec<Value>> {
    match o {
        Value::Package(p) => Some(p.iter().map(|e| e.borrow().clone()).collect()),
        _ => None,
    }
}

fn int(o: &Value) -> Option<u64> {
    match o {
        Value::Integer(v) => Some(*v),
        Value::Buffer(b) if !b.is_empty() => Some(b.iter().take(8).rev().fold(0u64, |a, &x| a << 8 | x as u64)),
        Value::String(s) => {
            let s = aml_text(s);
            let s = s.trim();
            match s.strip_prefix("0x").or(s.strip_prefix("0X")) {
                Some(h) => u64::from_str_radix(h, 16).ok(),
                None => s.parse().ok(),
            }
        }
        _ => None,
    }
}

fn text(o: &Value) -> String {
    let s = match o {
        Value::String(s) => aml_text(s),
        Value::Buffer(b) => b.iter().take_while(|&&c| c != 0).map(|&c| if c.is_ascii_graphic() || c == b' ' { c as char } else { ' ' }).collect(),
        Value::Integer(v) if *v != 0 => format!("{}", v),
        _ => String::new(),
    };
    String::from(s.trim_matches(|c: char| c == '\0' || c.is_whitespace()))
}

/// A package's elements as the part takes them: each its number's low 32 bits (if it's a
/// number) and its words.
fn elements_val(p: &[Value]) -> Val {
    Val::List(p.iter().map(|e| Val::Record(String::from("Element"), vec![int(e).map_or(Val::Nothing, |v| Val::Whole(v as u32 as i64)), Val::Text(text(e))])).collect())
}

/// A compressed EISA ID ("PNP0C0A" packed into 32 bits) back as text.
fn eisa(id: u64) -> String {
    let v = (id as u32).swap_bytes();
    let c = |shift: u32| (((v >> shift) & 0x1F) as u8 + 0x40) as char;
    format!("{}{}{}{:04X}", c(26), c(21), c(16), v & 0xFFFF)
}

fn hid<H: Host>(i: &Aml<H>, dev: &Name) -> Option<String> {
    let o = eval(i, dev, "_HID", vec![]).ok()??;
    match &o {
        Value::Integer(v) => Some(eisa(*v)),
        Value::String(s) => Some(aml_text(s)),
        _ => None,
    }
}

/// The embedded controller's ports from its resources: the first I/O port is for data, the
/// second for commands and status.
fn ec_ports<H: Host>(i: &Aml<H>, dev: &Name) -> Option<(u16, u16)> {
    let o = eval(i, dev, "_CRS", vec![]).ok()??;
    let Value::Buffer(b) = &o else { return None };
    let mut ports = Vec::new();
    let mut at = 0;
    while at < b.len() {
        let tag = b[at];
        if tag & 0x80 != 0 {
            // Large item: tag, 16-bit length.
            let len = *b.get(at + 1)? as usize | (*b.get(at + 2)? as usize) << 8;
            at += 3 + len;
            continue;
        }
        let len = (tag & 7) as usize;
        match tag >> 3 {
            0x08 if len >= 7 => ports.push(u16::from_le_bytes([*b.get(at + 2)?, *b.get(at + 3)?])), // I/O port
            0x09 if len >= 3 => ports.push(u16::from_le_bytes([*b.get(at + 1)?, *b.get(at + 2)?]) & 0x3FF), // fixed I/O
            0x0F => break, // end tag
            _ => {}
        }
        at += 1 + len;
    }
    match ports[..] {
        [data, cmd, ..] if data != 0 && cmd != 0 => Some((data, cmd)),
        _ => None,
    }
}

/// Find the batteries, AC adapters and embedded controller.
pub fn find<H: Host>(i: &Aml<H>) -> Devices {
    let mut d = Devices::default();
    for (p, _) in i.devices().into_iter().filter(|(_, k)| *k == "device") {
        match hid(i, &p).as_deref() {
            Some("PNP0C0A") => d.batteries.push(p),
            Some("ACPI0003") => d.adapters.push(p),
            Some("PNP0C09") if d.ec.is_none() => {
                let (data, cmd) = ec_ports(i, &p).unwrap_or((0x62, 0x66));
                d.ec = Some((p, data, cmd));
            }
            _ => {}
        }
    }
    d
}

/// Tell the firmware the embedded controller's address space is ready (`_REG`), as an
/// operating system does once it can reach the EC. Much firmware only uses the EC after this.
pub fn connect_ec<H: Host>(i: &Aml<H>, d: &Devices) -> Result<(), Error> {
    if let Some((ec, ..)) = &d.ec {
        eval(i, ec, "_REG", vec![Value::Integer(3), Value::Integer(1)])?;
    }
    Ok(())
}

/// `_STA`: bit 0 = the device exists, bit 4 = a battery is in it. Without one, both.
fn status<H: Host>(i: &Aml<H>, dev: &Name) -> Result<u64, Error> {
    Ok(match eval(i, dev, "_STA", vec![])? {
        Some(o) => int(&o).unwrap_or(0x1F),
        None => 0x1F,
    })
}

fn package(o: Option<Value>) -> Option<Vec<Value>> {
    elements(&o?)
}

/// What a battery is: `_BIX` (ACPI 4 and later) or else `_BIF`.
pub fn read_info<H: Host>(i: &Aml<H>, dev: &Name) -> Result<Option<Info>, Error> {
    let p = match package(eval(i, dev, "_BIX", vec![])?).filter(|p| p.len() >= 20) {
        Some(p) => Some((true, p)),
        None => package(eval(i, dev, "_BIF", vec![])?).filter(|p| p.len() >= 13).map(|p| (false, p)),
    };
    let Some((bix, p)) = p else { return Ok(None) };
    Ok(ask("info", vec![Val::Truth(bix), elements_val(&p)]).map(|v| Info {
        mwh: v.field(0).truth(),
        design: v.field(1).maybe().map(|v| v as u32),
        full: v.field(2).maybe().map(|v| v as u32),
        voltage: v.field(3).maybe().map(|v| v as u32),
        cycles: v.field(4).maybe().map(|v| v as u32),
        model: v.field(5).text(),
        serial: v.field(6).text(),
        chemistry: v.field(7).text(),
        maker: v.field(8).text(),
    }))
}

/// A battery's state now (`_STA`, `_BST`). Keeps `info` as it was unless `refresh` asks for
/// a new one (or there's none yet).
pub fn read_battery<H: Host>(i: &Aml<H>, dev: &Name, old: Option<&Battery>, refresh: bool) -> Result<Battery, Error> {
    let mut b = Battery { name: dev.as_string(), ..Battery::default() };
    let sta = status(i, dev)?;
    b.present = sta & 1 != 0 && sta & 0x10 != 0;
    if !b.present {
        return Ok(b);
    }
    b.info = match old.and_then(|o| o.info.clone()) {
        Some(info) if !refresh && old.is_some_and(|o| o.present) => Some(info),
        _ => read_info(i, dev)?,
    };
    if let Some(p) = package(eval(i, dev, "_BST", vec![])?).filter(|p| p.len() >= 4) {
        if let Some(v) = ask("state", vec![elements_val(&p)]) {
            b.charging = v.field(0).truth();
            b.discharging = v.field(1).truth();
            b.critical = v.field(2).truth();
            b.remaining = v.field(3).maybe().map(|v| v as u32);
            b.rate = v.field(4).maybe().map(|v| v as u32);
            b.voltage = v.field(5).maybe().map(|v| v as u32);
        }
    }
    Ok(b)
}

/// Everything: each battery and whether the charger is plugged in.
pub fn read<H: Host>(i: &Aml<H>, d: &Devices, old: Option<&Power>, refresh: bool) -> Result<Power, Error> {
    let mut p = Power::default();
    for dev in &d.batteries {
        let name = dev.as_string();
        let prev = old.and_then(|o| o.batteries.iter().find(|b| b.name == name));
        p.batteries.push(read_battery(i, dev, prev, refresh)?);
    }
    for dev in &d.adapters {
        if status(i, dev)? & 1 == 0 {
            continue;
        }
        if let Some(o) = eval(i, dev, "_PSR", vec![])? {
            let on = int(&o).unwrap_or(0) != 0;
            p.on_ac = Some(p.on_ac.unwrap_or(false) || on);
        }
    }
    Ok(p)
}

/// Whether ACPI tables mention a battery at all (the ID "PNP0C0A" as AML stores it, packed or
/// as text), to leave desktops alone.
pub fn mentions_battery(aml: &[u8]) -> bool {
    aml.windows(4).any(|w| w == [0x41, 0xD0, 0x0C, 0x0A]) || aml.windows(7).any(|w| w == b"PNP0C0A")
}

/// "2 h 05 min", "45 min".
pub fn duration_text(minutes: u32) -> String {
    if minutes >= 60 {
        format!("{} h {:02} min", minutes / 60, minutes % 60)
    } else {
        format!("{} min", minutes.max(1))
    }
}

/// How things stand, for people: "54%, about 2 h 10 min left", "87%, charging (1 h 20 min until
/// full)", "100%, plugged in".
pub fn status_text(p: &Power) -> String {
    let Some(pc) = p.percent() else { return String::from("Charge unknown") };
    if p.charging() {
        match p.minutes() {
            Some(m) => format!("{}%, charging ({} until full)", pc, duration_text(m)),
            None => format!("{}%, charging", pc),
        }
    } else if p.on_battery() {
        match p.minutes() {
            Some(m) => format!("{}%, about {} left", pc, duration_text(m)),
            None => format!("{}%, on battery", pc),
        }
    } else {
        format!("{}%, plugged in", pc)
    }
}

/// One line for the log.
pub fn describe(p: &Power) -> String {
    let mut s = String::new();
    for b in &p.batteries {
        if !s.is_empty() {
            s.push_str("; ");
        }
        if !b.present {
            s.push_str(&format!("{}: empty bay", b.name));
            continue;
        }
        let unit = if b.info.as_ref().is_some_and(|i| i.mwh) { "mWh" } else { "mAh" };
        s.push_str(&format!(
            "{}: {}% ({:?} of {:?} {}, design {:?}), {}, rate {:?}, {:?} mV",
            b.name,
            b.percent().map_or(String::from("?"), |v| format!("{}", v)),
            b.remaining,
            b.full(),
            unit,
            b.info.as_ref().and_then(|i| i.design),
            if b.charging { "charging" } else if b.discharging { "discharging" } else { "idle" },
            b.rate,
            b.voltage
        ));
        if let Some(i) = &b.info {
            s.push_str(&format!(", \"{}\" {} {}", i.model, i.chemistry, i.maker));
        }
    }
    match p.on_ac {
        Some(true) => s.push_str("; plugged in"),
        Some(false) => s.push_str("; on battery"),
        None => {}
    }
    s
}
