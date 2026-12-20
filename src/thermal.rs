//! Temperatures and fans as the firmware's code describes them: thermal zones (`ThermalZone`:
//! a temperature, `_TMP`, and the limits that go with it: critical `_CRT`, past which the
//! computer must be turned off; hot `_HOT`, past which it should sleep; passive `_PSV`,
//! past which the processor should slow down; active `_AC0` to `_AC9`, past which the fans
//! listed in `_AL0` to `_AL9` go on), and fan devices (PNP0C0B; their speed from `_FST`).
//! What Theos does about them is in `aml/mod.rs`.
//!
//! Temperatures are in tenths of a kelvin, as ACPI gives them (2732 is 0 °C).
//!
//! This file runs the firmware's code; which temperatures make sense, the log's lines and
//! what to do at each look (fans, sleep, turning off, the processor held down) are the
//! kernel's part in Bravo `parts/thermal.bravo`. Like `battery.rs` this uses only `alloc`,
//! Theos's AML interpreter and `parts::ask`, so `tools/acpitest` runs it against other
//! laptops' tables.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::aml::interp::{Aml, Error, Host, Name, Value};
use crate::battery::{elements, eval};
use crate::parts::Val;

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask("thermal", function, args)
}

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
    ask("sane", vec![Val::Whole(v as i64)]).and_then(|v| v.maybe()).map(|t| t as u32)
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

/// "52.3 °C".
pub fn celsius_text(dk: u32) -> String {
    ask("celsius_text", vec![Val::Whole(dk as i64)]).map_or_else(String::new, |v| v.text())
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

fn zones_val(zones: &[Zone]) -> Val {
    let limit = |v: Option<u32>| v.map_or(Val::Nothing, |t| Val::Whole(t as i64));
    Val::List(
        zones
            .iter()
            .map(|z| {
                let active = z.active.iter().map(|(at, fans)| Val::Record(String::from("Active"), vec![Val::Whole(*at as i64), Val::Whole(fans.len() as i64)])).collect();
                Val::Record(String::from("Zone"), vec![Val::Text(format!("{}", z.path)), limit(z.critical), limit(z.hot), limit(z.passive), Val::List(active)])
            })
            .collect(),
    )
}

/// One line for the log: each zone and its limits.
pub fn describe(zones: &[Zone], fans: &[Name]) -> String {
    ask("describe", vec![zones_val(zones), Val::Whole(fans.len() as i64)]).map_or_else(|| String::from("(the thermal part didn't answer)"), |v| v.text())
}

/// What's kept from one look at the temperatures to the next: which levels' fans are on in
/// each zone, how many looks in a row were past a critical limit, whether the last was past
/// a hot one, and how far the processor is held down (0 to 3 steps).
#[derive(Clone, Debug, Default)]
pub struct Cooling {
    pub fans_on: Vec<Vec<bool>>,
    pub over_critical: u32,
    pub was_hot: bool,
    pub passive: u32,
}

/// What a look decided: the fans to switch (a zone's level's, on or off), what's kept now,
/// whether the computer is too hot (1 sleep, 2 turn off), whether the processor's hold
/// changed, and the lines for the log.
pub struct Look {
    pub switches: Vec<(usize, usize, bool)>,
    pub cooling: Cooling,
    pub too_hot: u32,
    pub passive_changed: bool,
    pub lines: Vec<String>,
}

/// A look at every zone, with its temperature now (None: none read, or none that makes
/// sense), what's kept from the last look, and whether the computer was already found too
/// hot (`too_hot_now`). As ACPI's chapter 11 says, and Linux does it.
pub fn look(zones: &[Zone], temps: &[Option<u32>], kept: &Cooling, too_hot_now: u32) -> Option<Look> {
    let fans_on = Val::List(kept.fans_on.iter().map(|z| Val::List(z.iter().map(|&on| Val::Truth(on)).collect())).collect());
    let cooling = Val::Record(String::from("Cooling"), vec![fans_on, Val::Whole(kept.over_critical as i64), Val::Truth(kept.was_hot), Val::Whole(kept.passive as i64)]);
    let temps = Val::List(temps.iter().map(|t| t.map_or(Val::Nothing, |t| Val::Whole(t as i64))).collect());
    let v = ask("look", vec![zones_val(zones), temps, cooling, Val::Whole(too_hot_now as i64)])?;
    let switches = v.field(0).items().iter().map(|s| (s.field(0).whole() as usize, s.field(1).whole() as usize, s.field(2).truth())).collect();
    let c = v.field(1);
    let cooling = Cooling {
        fans_on: c.field(0).items().iter().map(|z| z.items().iter().map(|on| on.truth()).collect()).collect(),
        over_critical: c.field(1).whole() as u32,
        was_hot: c.field(2).truth(),
        passive: c.field(3).whole() as u32,
    };
    Some(Look { switches, cooling, too_hot: v.field(2).whole() as u32, passive_changed: v.field(3).truth(), lines: v.field(4).texts() })
}
