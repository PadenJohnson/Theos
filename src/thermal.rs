//! Temperatures and fans as the firmware's code describes them: thermal zones (`ThermalZone`:
//! a temperature, `_TMP`, and the limits that go with it: critical `_CRT`, past which the
//! computer must be turned off; hot `_HOT`, past which it should sleep; passive `_PSV`,
//! past which the processor should slow down; active `_AC0` to `_AC9`, past which the fans
//! listed in `_AL0` to `_AL9` go on), and fan devices (PNP0C0B; their speed from `_FST`).
//! What Theos does about them is in `aml/mod.rs`.
//!
//! Temperatures are in tenths of a kelvin, as ACPI gives them (2732 is 0 °C).
//!
//! Like `battery.rs` this uses only `alloc` and Theos's AML interpreter, so `tools/acpitest`
//! runs it against other laptops' tables.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::aml::interp::{Aml, Error, Host, Name, Value};
use crate::battery::{elements, eval};

#[derive(Clone, Debug, Default)]
pub struct Zone {
    pub path: Name,
    pub critical: Option<u32>,
    pub hot: Option<u32>,
    pub passive: Option<u32>,
    /// Active cooling, hottest first (`_AC0` is the hottest): the temperature and the fans or
    /// power resources that go on past it.
    pub active: Vec<(u32, Vec<Name>)>,
    /// How often the firmware says to look (`_TZP`, tenths of a second; 0: when it says).
    pub every: Option<u32>,
}

/// A temperature that makes sense: between -73 °C and 177 °C (some firmware gives 0 or ones
/// for "none").
fn sane(v: u64) -> Option<u32> {
    (2000..4500).contains(&v).then_some(v as u32)
}

fn int<H: Host>(i: &Aml<H>, p: &Name, m: &str) -> Option<u64> {
    match eval(i, p, m, vec![]) {
        Ok(Some(Value::Integer(v))) => Some(v),
        _ => None,
    }
}

/// The objects a package names, found from `scope`.
fn names<H: Host>(i: &Aml<H>, v: &Value, scope: &Name) -> Vec<Name> {
    elements(v)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| match e {
            Value::Name(n) => i.lookup(&n, scope),
            _ => None,
        })
        .collect()
}

/// A zone's limits (read again when the firmware says they changed).
pub fn limits<H: Host>(i: &Aml<H>, path: &Name) -> Zone {
    let mut z = Zone { path: path.clone(), ..Zone::default() };
    z.critical = int(i, path, "_CRT").and_then(sane);
    z.hot = int(i, path, "_HOT").and_then(sane);
    z.passive = int(i, path, "_PSV").and_then(sane);
    z.every = int(i, path, "_TZP").map(|v| v as u32);
    for k in 0..10 {
        let Some(t) = int(i, path, &format!("_AC{}", k)).and_then(sane) else { break };
        let fans = match eval(i, path, &format!("_AL{}", k), vec![]) {
            Ok(Some(v)) => names(i, &v, path),
            _ => Vec::new(),
        };
        z.active.push((t, fans));
    }
    z
}

/// The thermal zones, with their limits. Each is first asked to prefer cooling by fans
/// (`_SCP (0)`), as Linux asks.
pub fn find<H: Host>(i: &Aml<H>) -> Vec<Zone> {
    let mut out = Vec::new();
    for (p, kind) in i.devices() {
        if kind != "thermal zone" {
            continue;
        }
        let _ = eval(i, &p, "_SCP", vec![Value::Integer(0)]);
        out.push(limits(i, &p));
    }
    out
}

/// A zone's temperature now (None: it gave none that makes sense).
pub fn temperature<H: Host>(i: &Aml<H>, z: &Zone) -> Result<Option<u32>, Error> {
    Ok(match eval(i, &z.path, "_TMP", vec![])? {
        Some(Value::Integer(v)) => sane(v),
        _ => None,
    })
}

/// Tenths of a kelvin as degrees Celsius, in tenths.
pub fn tenths_c(dk: u32) -> i32 {
    dk as i32 - 2732
}

/// "52.3 °C".
pub fn celsius_text(dk: u32) -> String {
    let t = tenths_c(dk);
    format!("{}{}.{} °C", if t < 0 { "-" } else { "" }, t.abs() / 10, t.abs() % 10)
}

/// Fan devices (PNP0C0B).
pub fn fans<H: Host>(i: &Aml<H>) -> Vec<Name> {
    i.devices()
        .into_iter()
        .filter(|(_, k)| *k == "device")
        .map(|(p, _)| p)
        .filter(|p| match eval(i, p, "_HID", vec![]) {
            // (PNP0C0B packed: "PNP" and 0C0B.)
            Ok(Some(Value::Integer(v))) => v as u32 == 0x0B0C_D041,
            Ok(Some(Value::String(s))) => s == b"PNP0C0B",
            _ => false,
        })
        .collect()
}

/// A fan's speed in turns a minute (`_FST`, ACPI 4 fans), if it says.
pub fn fan_speed<H: Host>(i: &Aml<H>, fan: &Name) -> Option<u32> {
    let o = eval(i, fan, "_FST", vec![]).ok()??;
    match elements(&o)?.get(2)? {
        Value::Integer(v) if *v != 0xFFFF_FFFF && *v < 100_000 => Some(*v as u32),
        _ => None,
    }
}

/// Switch a fan or a power resource on or off: a power resource by its `_ON` / `_OFF`, a
/// fan device by its power states (`_PS0` on, `_PS3` off).
pub fn switch<H: Host>(i: &Aml<H>, what: &Name, on: bool) -> Result<(), Error> {
    let (m, alt) = if on { ("_ON", "_PS0") } else { ("_OFF", "_PS3") };
    if eval(i, what, m, vec![])?.is_none() {
        eval(i, what, alt, vec![])?;
    }
    Ok(())
}

/// One line for the log: each zone and its limits.
pub fn describe(zones: &[Zone], fans: &[Name]) -> String {
    let mut s = format!("{} thermal zone(s)", zones.len());
    for z in zones {
        s.push_str(&format!("; {}", z.path));
        let mut lims = Vec::new();
        let mut add = |what: &str, v: Option<u32>| {
            if let Some(v) = v {
                lims.push(format!("{} {}", what, celsius_text(v)));
            }
        };
        add("critical", z.critical);
        add("hot", z.hot);
        add("passive", z.passive);
        for (t, f) in &z.active {
            lims.push(format!("fans ({}) at {}", f.len(), celsius_text(*t)));
        }
        if !lims.is_empty() {
            s.push_str(&format!(" ({})", lims.join(", ")));
        }
    }
    if !fans.is_empty() {
        s.push_str(&format!("; {} fan(s)", fans.len()));
    }
    s
}
