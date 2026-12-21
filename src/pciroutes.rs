//! Where each PCI device's interrupt pins go, as the firmware's code says (`_PRT` on the PCI
//! root bridges and the bridges under them): straight to an input of the I/O APIC (a global
//! system interrupt), or through a link device (PNP0C0F) whose `_CRS` says which.
//!
//! Theos polls its devices today and leaves their legacy interrupts off; this table is what
//! taking them would need. It's read at start and kept (`aml::pci_route`).
//!
//! This file runs the firmware's code; what each entry and each link device's resources say,
//! and the log's line, are the kernel's part in Bravo `parts/devices.bravo`. Like `battery.rs`
//! this uses only `alloc`, Theos's AML interpreter and `parts::ask`, so `tools/acpitest` runs it
//! against other laptops' tables.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::aml::interp::{Aml, Host, Name, Value};
use crate::battery::{elements, eval};
use crate::parts::Val;

#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    /// The bridge whose `_PRT` it is (its device's path), and its PCI device number there.
    pub bridge: Name,
    pub device: u8,
    /// INTA to INTD (0 to 3).
    pub pin: u8,
    /// The interrupt: a global system interrupt (straight to the I/O APIC), or an IRQ through
    /// a link device (its path).
    pub irq: Option<u32>,
    pub link: Option<Name>,
}

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask("devices", function, args)
}

/// The IRQ a link device is set to (its `_CRS`: an IRQ or an extended interrupt descriptor).
fn link_irq<H: Host>(i: &Aml<H>, link: &Name) -> Option<u32> {
    let Ok(Some(Value::Buffer(b))) = eval(i, link, "_CRS", vec![]) else { return None };
    ask("link_irq", vec![Val::List(b.iter().map(|&x| Val::Whole(x as i64)).collect())])?.maybe().map(|v| v as u32)
}

fn number(v: Option<&Value>) -> Val {
    match v {
        Some(Value::Integer(x)) => Val::Whole(*x as i64),
        _ => Val::Nothing,
    }
}

/// Every `_PRT` entry of every bridge, in the namespace's order.
pub fn find<H: Host>(i: &Aml<H>) -> Vec<Route> {
    let mut out = Vec::new();
    for (p, kind) in i.devices() {
        if kind != "device" {
            continue;
        }
        let Ok(Some(o)) = eval(i, &p, "_PRT", vec![]) else { continue };
        for e in elements(&o).unwrap_or_default() {
            let Some(v) = elements(&e) else { continue };
            // A link device's name is looked up, and its IRQ read, only for an entry it could be.
            let (named, found, irq, link) = match v.get(2) {
                Some(Value::Name(n)) if matches!((v.first(), v.get(1)), (Some(Value::Integer(_)), Some(Value::Integer(_)))) => match i.lookup(n, &p) {
                    Some(l) => (true, true, link_irq(i, &l), Some(l)),
                    None => (true, false, None, Some(n.clone())),
                },
                _ => (false, false, None, None),
            };
            let args = vec![number(v.first()), number(v.get(1)), number(v.get(3)), Val::Truth(named), Val::Truth(found), irq.map_or(Val::Nothing, |x| Val::Whole(x as i64))];
            let Some(r) = ask("route", args) else { continue };
            if let Val::Nothing = r {
                continue;
            }
            out.push(Route { bridge: p.clone(), device: r.field(0).whole() as u8, pin: r.field(1).whole() as u8, irq: r.field(2).maybe().map(|x| x as u32), link });
        }
    }
    out
}

/// One line for the log.
pub fn describe(r: &[Route]) -> String {
    let said = r
        .iter()
        .map(|x| Val::Record(String::from("Said"), vec![Val::Text(format!("{}", x.bridge)), Val::Whole(x.device as i64), Val::Whole(x.pin as i64), x.irq.map_or(Val::Nothing, |v| Val::Whole(v as i64)), Val::Truth(x.link.is_some())]))
        .collect();
    ask("describe_routes", vec![Val::List(said)]).map_or_else(|| String::from("(the devices' part didn't answer)"), |v| v.text())
}
