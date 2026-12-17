//! Where each PCI device's interrupt pins go, as the firmware's code says (`_PRT` on the PCI
//! root bridges and the bridges under them): straight to an input of the I/O APIC (a global
//! system interrupt), or through a link device (PNP0C0F) whose `_CRS` says which.
//!
//! Theos polls its devices today and leaves their legacy interrupts off; this table is what
//! taking them would need. It's read at start and kept (`aml::pci_route`).
//!
//! Like `battery.rs` this uses only `alloc` and Theos's AML interpreter, so `tools/acpitest`
//! runs it against other laptops' tables.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::aml::interp::{Aml, Host, Name, Value};
use crate::battery::{elements, eval};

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

/// The IRQ a link device is set to (its `_CRS`: an IRQ or an extended interrupt descriptor).
fn link_irq<H: Host>(i: &Aml<H>, link: &Name) -> Option<u32> {
    let Ok(Some(Value::Buffer(b))) = eval(i, link, "_CRS", vec![]) else { return None };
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
            let (Some(Value::Integer(addr)), Some(Value::Integer(pin))) = (v.first(), v.get(1)) else { continue };
            let index = match v.get(3) {
                Some(Value::Integer(x)) => *x as u32,
                _ => 0,
            };
            let (irq, link) = match v.get(2) {
                Some(Value::Name(n)) => match i.lookup(n, &p) {
                    Some(l) => (link_irq(i, &l).map(|x| x + index), Some(l)),
                    None => (None, Some(n.clone())),
                },
                _ => (Some(index), None),
            };
            out.push(Route { bridge: p.clone(), device: (addr >> 16) as u8, pin: *pin as u8, irq, link });
        }
    }
    out
}

/// One line for the log.
pub fn describe(r: &[Route]) -> String {
    if r.is_empty() {
        return String::from("no interrupt routes from the firmware");
    }
    let mut bridges: Vec<&Name> = Vec::new();
    for x in r {
        if !bridges.contains(&&x.bridge) {
            bridges.push(&x.bridge);
        }
    }
    let direct = r.iter().filter(|x| x.link.is_none()).count();
    format!(
        "{} interrupt routes on {} bridge(s) ({} straight to the I/O APIC, {} through link devices); e.g. {}",
        r.len(),
        bridges.len(),
        direct,
        r.len() - direct,
        r.iter()
            .take(3)
            .map(|x| format!("{} device {:#x} INT{} -> {}", x.bridge, x.device, (b'A' + x.pin) as char, x.irq.map_or(String::from("?"), |v| format!("{}", v))))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
