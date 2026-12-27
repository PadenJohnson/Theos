//! Five more of the kernel's parts in Bravo held against the Rust they replaced on 20
//! December 2026 (kept in `src/reference`): the firmware's devices (IDs, resource templates,
//! PCI interrupt routes), its ACPI tables, the network's words (cards' names, "WiFi.txt"),
//! what an email message says about itself, and the settings. Inputs made as firmware, mail
//! programs and Theos make them, and the same damaged at random.

use std::path::Path;

use bravotest::bravo;
use bravotest::bravo::run::{Kept, Packed, Value};
use bravotest::bravo::share::Counted;

use crate::reference::{devices as rd, mail as rm, network as rn, settings as rs, tables as rt};
use crate::six::{damaged, list, part, record, same, txt, whole, Dice};
use crate::{part_call, Score};

fn sv(v: &Value) -> String {
    match v {
        Value::Nothing => String::from("nothing"),
        Value::Whole(w) => w.to_string(),
        Value::Truth(t) => t.to_string(),
        Value::Text(t) => format!("{:?}", t.to_string()),
        Value::List(l) => format!("[{}]", l.0.iter().map(sv).collect::<Vec<_>>().join(", ")),
        Value::Bytes(b) => format!("[{}]", b.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")),
        Value::Record(_, f) => format!("({})", f.0.iter().map(sv).collect::<Vec<_>>().join(", ")),
        Value::Number(n) => n.to_string(),
        _ => String::from("(something else)"),
    }
}

fn q(s: &str) -> String {
    format!("{:?}", s)
}

fn opt<T: ToString>(o: Option<T>) -> String {
    o.map_or(String::from("nothing"), |v| v.to_string())
}

fn lst(v: Vec<String>) -> String {
    format!("[{}]", v.join(", "))
}

fn rec(v: Vec<String>) -> String {
    format!("({})", v.join(", "))
}

fn truth_v(b: bool) -> Value {
    Value::Truth(b)
}

fn bytes_v(b: &[u8]) -> Value {
    Value::Bytes(Counted::new(Packed(b.to_vec())))
}

fn maybe_v(o: Option<i64>) -> Value {
    o.map_or(Value::Nothing, whole)
}

fn ask(code: &bravo::code::Code, kept: &mut Kept, f: &str, args: Vec<Value>) -> String {
    match part_call(code, f, args, kept) {
        Ok(v) => sv(&v),
        Err(e) => format!("stopped: {}", e),
    }
}

/// Bytes damaged at random: changed, put in, taken out.
fn damaged_bytes(b: &[u8], d: &mut Dice) -> Vec<u8> {
    let mut v = b.to_vec();
    for _ in 0..1 + d.below(4) {
        let at = d.below(v.len() as u64 + 1) as usize;
        match d.below(4) {
            0 if at < v.len() => v[at] = d.next() as u8,
            1 if at < v.len() => {
                v.remove(at);
            }
            2 => v.truncate(at),
            _ => v.insert(at, d.next() as u8),
        }
    }
    v
}

pub fn exact(score: &mut Score, folder: &Path) {
    devices(score, folder);
    tables(score, folder);
    network(score, folder);
    mail(score, folder);
    settings(score, folder);
}

// ---- the firmware's devices -------------------------------------------------------------

fn le16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}

fn le32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

/// A resource template as firmware writes one: I2C buses, GPIO interrupts, interrupts, memory
/// ranges, IRQs, I/O ports, and the end.
fn template(d: &mut Dice) -> Vec<u8> {
    let mut v = Vec::new();
    let names = ["\\_SB.PCI0.I2C1", "\\_SB.I2CA", "\\_SB.GPO0", "\\_SB.PCI0.GPI0", "", "\\_SB.Ü"];
    for _ in 0..d.below(6) {
        match d.below(7) {
            0 => {
                // I2C serial bus connection.
                let name = names[d.below(names.len() as u64) as usize].as_bytes();
                let tlen = 6 + d.below(3) as u16;
                let len = 12 + tlen - 6 + name.len() as u16 + 1 + 3;
                v.push(0x8E);
                le16(&mut v, len);
                v.extend_from_slice(&[1, 0, if d.below(4) == 0 { 2 } else { 1 }, 0, 0, 0, 1]);
                le16(&mut v, tlen);
                le32(&mut v, [100_000, 400_000, 1_000_000][d.below(3) as usize]);
                le16(&mut v, [0x15, 0x2C, 0x4A, 0x10][d.below(4) as usize]);
                for _ in 0..tlen - 6 {
                    v.push(0);
                }
                v.extend_from_slice(name);
                v.push(0);
            }
            1 => {
                // GPIO connection (interrupt or I/O).
                let name = names[d.below(names.len() as u64) as usize].as_bytes();
                let pins = 23u16;
                let total = pins as usize + 2 + name.len() + 1;
                let mut body = vec![0u8; total - 3];
                body[0] = 1;
                body[1] = if d.below(4) == 0 { 1 } else { 0 };
                body[4..6].copy_from_slice(&((d.below(4) as u16) << 1).to_le_bytes());
                body[11..13].copy_from_slice(&pins.to_le_bytes());
                body[14..16].copy_from_slice(&(pins + 2).to_le_bytes());
                let p = (pins - 3) as usize;
                body[p..p + 2].copy_from_slice(&(d.below(200) as u16).to_le_bytes());
                body[p + 2..p + 2 + name.len()].copy_from_slice(name);
                v.push(0x8C);
                le16(&mut v, body.len() as u16);
                v.extend_from_slice(&body);
            }
            2 => {
                v.push(0x89);
                le16(&mut v, 6);
                v.extend_from_slice(&[0x0D, 1]);
                le32(&mut v, d.below(300) as u32);
            }
            3 => {
                v.push(0x86);
                le16(&mut v, 9);
                v.push(1);
                le32(&mut v, 0xFE40_0000 + (d.below(16) as u32) * 0x1000);
                le32(&mut v, 0x1000);
            }
            4 => {
                v.push(0x22 + d.below(2) as u8);
                le16(&mut v, 1 << d.below(16));
                if v[v.len() - 3] == 0x23 {
                    v.push(0x18);
                }
            }
            5 => v.extend_from_slice(&[0x47, 1, 0x60, 0, 0x60, 0, 1, 1]),
            _ => {
                v.push(0x89);
                le16(&mut v, 10);
                v.extend_from_slice(&[0x0D, 2]);
                le32(&mut v, d.below(64) as u32);
                le32(&mut v, d.below(64) as u32);
            }
        }
    }
    if d.below(5) != 0 {
        v.extend_from_slice(&[0x79, 0]);
    }
    v
}

fn attention_text(a: &Option<rd::Attention>) -> String {
    match a {
        None => String::from("nothing"),
        Some(rd::Attention::Gpio { controller, pin, active_low }) => rec(vec![String::from("true"), q(controller), pin.to_string(), active_low.to_string(), String::from("0")]),
        Some(rd::Attention::Irq(n)) => rec(vec![String::from("false"), q(""), String::from("0"), String::from("false"), n.to_string()]),
    }
}

fn devices(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "devices") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0xde71_ce50);
    let mut wrong = Vec::new();
    let mut asked = 0;
    // IDs: real ones, and numbers at random.
    let real: [u64; 8] = [0x0A0CD041, 0x030AD041, 0x0D0CD041, 0x0C0CD041, 0x500CD041, 0x090CD041, 0x0B0CD041, 0x0F0CD041];
    for k in 0..3000 {
        let id = if k < real.len() { real[k] } else if d.below(2) == 0 { d.next() } else { d.below(1 << 32) };
        same(&mut wrong, &format!("EISA ID {:#x}", id), q(&rd::eisa(id)), ask(&code, &mut kept, "eisa", vec![whole(id as i64)]));
        asked += 1;
    }
    let pool = ["PNP0C0D", "PNP0C0C", "PNP0C0E", "PNP0C50", "ACPI0C50", "PNP0C0A", "ACPI0003", "INT33C3", "ELAN0662", "SYNA3602"];
    for _ in 0..2000 {
        let given: Vec<Option<String>> = (0..d.below(5)).map(|_| if d.below(4) == 0 { None } else { Some(String::from(*d.pick(&pool))) }).collect();
        let packed: Vec<Option<u64>> = given.iter().map(|g| if g.is_none() && d.below(2) == 0 { Some(*d.pick(&real)) } else { None }).collect();
        let want: Vec<String> = given.iter().zip(&packed).filter_map(|(g, p)| g.clone().or_else(|| p.map(rd::eisa))).collect();
        let gv = list(given.iter().map(|g| g.as_ref().map_or(Value::Nothing, |s| txt(s))).collect());
        let pv = list(packed.iter().map(|p| maybe_v(p.map(|x| x as i64))).collect());
        same(&mut wrong, &format!("IDs {:?} {:?}", given, packed), lst(want.iter().map(|s| q(s)).collect()), ask(&code, &mut kept, "ids", vec![gv, pv]));
        let iv = list(want.iter().map(|s| txt(s)).collect());
        same(&mut wrong, &format!("kind of {:?}", want), rd::kind(&want).to_string(), ask(&code, &mut kept, "kind", vec![iv]));
        asked += 2;
    }
    // Resource templates, made and damaged.
    for _ in 0..3000 {
        let mut t = template(&mut d);
        if d.below(3) == 0 {
            t = damaged_bytes(&t, &mut d);
        }
        let (bus, att, mem) = rd::parse_crs(&t);
        let want = rec(vec![
            bus.as_ref().map_or(String::from("nothing"), |(c, a, s)| rec(vec![q(c), a.to_string(), s.to_string()])),
            attention_text(&att),
            mem.map_or(String::from("nothing"), |(b, s)| rec(vec![b.to_string(), s.to_string()])),
        ]);
        same(&mut wrong, &format!("resources of {:02x?}", t), want, ask(&code, &mut kept, "resources", vec![bytes_v(&t)]));
        same(&mut wrong, &format!("link IRQ of {:02x?}", t), opt(rd::link_irq(&t)), ask(&code, &mut kept, "link_irq", vec![bytes_v(&t)]));
        asked += 2;
    }
    // The touch-screen guess and the backlights' order.
    let names = ["\\_SB.PCI0.I2C1.TPD0", "\\_SB.PCI0.I2C0.TCH0", "\\_SB.TSC1", "\\_SB.PCI0.I2C1.TOUC", "\\_SB.PCI0.LCD", "\\_SB.PCI0.GFX0.DD1F", "\\_SB.PCI0.PEG0.PEGP.DD02", "\\_SB.PCI0.RP05.PXSX.LCD0", "\\_SB.PCI0.GFX0.DD02", "\\_SB.X"];
    let hids = ["ELAN2097", "WCOM508E", "SYNA3602", "ELAN0662", ""];
    for _ in 0..2000 {
        let (n, h) = (d.pick(&names).to_ascii_uppercase(), *d.pick(&hids));
        same(&mut wrong, &format!("screen {} {}", n, h), rd::screen(&n, h).to_string(), ask(&code, &mut kept, "screen", vec![txt(&n), txt(h)]));
        let paths: Vec<String> = (0..d.below(5)).map(|_| String::from(*d.pick(&names))).collect();
        same(&mut wrong, &format!("backlights {:?}", paths), lst(rd::backlight_order(&paths).iter().map(|k| k.to_string()).collect()), ask(&code, &mut kept, "backlight_order", vec![list(paths.iter().map(|p| txt(p)).collect())]));
        asked += 2;
    }
    // PCI interrupt routes, and the log's line.
    for _ in 0..2000 {
        let mut routes = Vec::new();
        let mut said = Vec::new();
        for _ in 0..d.below(8) {
            let num = |d: &mut Dice| match d.below(6) {
                0 => None,
                1 => Some(d.next()),
                _ => Some(d.below(0x20_0000)),
            };
            let (addr, pin, index) = (num(&mut d), if d.below(6) == 0 { None } else { Some(d.below(5)) }, if d.below(3) == 0 { num(&mut d) } else { Some(d.below(4)) });
            let (named, found) = (d.below(2) == 0, d.below(4) != 0);
            let irq = if d.below(5) == 0 { None } else { Some(if d.below(9) == 0 { d.next() as u32 } else { d.below(24) as u32 }) };
            let want = rd::route(addr, pin, index, named, found, irq);
            let got = ask(&code, &mut kept, "route", vec![maybe_v(addr.map(|x| x as i64)), maybe_v(pin.map(|x| x as i64)), maybe_v(index.map(|x| x as i64)), truth_v(named), truth_v(found), maybe_v(irq.map(|x| x as i64))]);
            same(&mut wrong, &format!("route {:?}", (addr, pin, index, named, found, irq)), want.map_or(String::from("nothing"), |(dv, p, i)| rec(vec![dv.to_string(), p.to_string(), opt(i)])), got);
            if let Some((dv, p, i)) = want {
                let bridge = String::from(*d.pick(&["\\_SB_.PCI0", "\\_SB_.PCI0.RP01", "\\_SB_.PC00"]));
                said.push(record(&code, "Said", vec![txt(&bridge), whole(dv as i64), whole(p as i64), maybe_v(i.map(|x| x as i64)), truth_v(named)]));
                routes.push(rd::Route { bridge, device: dv, pin: p, irq: i, linked: named });
            }
            asked += 1;
        }
        same(&mut wrong, "the routes' line", q(&rd::describe(&routes)), ask(&code, &mut kept, "describe_routes", vec![list(said)]));
    }
    score.check(&format!("parts: the firmware's devices in Bravo are what they were to Rust: IDs, kinds, resource templates (made and damaged), the touch-screen guess, the backlights' order, PCI interrupt routes and their line ({} asked)", asked), wrong.is_empty(), || wrong.join("\n"));
}

// ---- the firmware's tables --------------------------------------------------------------

fn header(sig: &[u8; 4], len: usize, d: &mut Dice) -> Vec<u8> {
    let mut t = vec![0u8; len.max(36)];
    t[0..4].copy_from_slice(sig);
    t[4..8].copy_from_slice(&(len as u32).to_le_bytes());
    t[10..16].copy_from_slice(*d.pick(&[b"BOCHS ", b"DELL  ", b"RPIFDN", b"ALASKA"]));
    t
}

fn madt(d: &mut Dice) -> Vec<u8> {
    let mut t = header(b"APIC", 44, d);
    t[40..44].copy_from_slice(&(d.below(2) as u32).to_le_bytes());
    for _ in 0..d.below(12) {
        let entry: Vec<u8> = match d.below(8) {
            0 => vec![0, 8, d.below(8) as u8, d.below(256) as u8, d.below(2) as u8, 0, 0, 0],
            1 => {
                let mut e = vec![1, 12, d.below(16) as u8, 0];
                le32(&mut e, 0xFEC0_0000 + d.below(4) as u32 * 0x1000);
                le32(&mut e, d.below(3) as u32 * 24);
                e
            }
            2 => {
                let mut e = vec![2, 10, d.below(2) as u8, d.below(16) as u8];
                le32(&mut e, d.below(24) as u32);
                le16(&mut e, d.below(16) as u16);
                e
            }
            3 => {
                let mut e = vec![9, 16, 0, 0];
                le32(&mut e, d.below(512) as u32);
                le32(&mut e, d.below(2) as u32);
                le32(&mut e, d.below(64) as u32);
                e
            }
            4 => {
                let mut e = vec![0u8; 80];
                e[0] = 0x0B;
                e[1] = 80;
                e[12..16].copy_from_slice(&(d.below(2) as u32).to_le_bytes());
                e[32..40].copy_from_slice(&(0x0801_0000u64 + d.below(4) * 0x1000).to_le_bytes());
                e
            }
            5 => {
                let mut e = vec![0u8; 24];
                e[0] = 0x0C;
                e[1] = 24;
                e[8..16].copy_from_slice(&(0x0800_0000u64 + d.below(2) * 0x10_0000).to_le_bytes());
                e[20] = d.below(4) as u8;
                e
            }
            6 => vec![4, 6, 0xFF, 5, 0, 1],
            _ => vec![d.below(20) as u8, d.below(4) as u8],
        };
        t.extend_from_slice(&entry);
    }
    let n = t.len() as u32;
    t[4..8].copy_from_slice(&n.to_le_bytes());
    t
}

fn tables(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "tables") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0x7ab1_e500);
    let mut wrong = Vec::new();
    let mut asked = 0;
    for k in 0..3000 {
        let mut m = madt(&mut d);
        if k % 3 == 1 {
            m = damaged_bytes(&m, &mut d);
            if m.len() < 36 {
                m.resize(36, 0);
            }
        }
        let mv = bytes_v(&m);
        let (apics, overrides, pcat) = rt::ioapics(&m);
        let want = rec(vec![
            lst(apics.iter().map(|a| rec(vec![a.id.to_string(), a.addr.to_string(), a.gsi_base.to_string()])).collect()),
            lst(overrides.iter().map(|o| rec(vec![o.irq.to_string(), o.gsi.to_string(), o.flags.to_string()])).collect()),
            pcat.to_string(),
        ]);
        let got = part_call(&code, "ioapics", vec![mv.clone()], &mut kept);
        same(&mut wrong, &format!("I/O APICs of {:02x?}", m), want, got.as_ref().map_or_else(|e| e.clone(), sv));
        if let Ok(g) = &got {
            let ov = match g {
                Value::Record(_, f) => f.0[1].clone(),
                _ => Value::Nothing,
            };
            for irq in 0..20u8 {
                let (gsi, flags) = rt::isa_route(&overrides, irq);
                same(&mut wrong, &format!("ISA route {} of {:02x?}", irq, m), lst(vec![gsi.to_string(), flags.to_string()]), ask(&code, &mut kept, "isa_route", vec![ov.clone(), whole(irq as i64)]));
            }
        }
        same(&mut wrong, &format!("local APICs of {:02x?}", m), lst(rt::local_apics(&m).iter().map(|x| x.to_string()).collect()), ask(&code, &mut kept, "local_apics", vec![mv.clone()]));
        same(&mut wrong, &format!("GIC of {:02x?}", m), rt::gic(&m).map_or(String::from("nothing"), |(a, b, c)| rec(vec![(a as i64).to_string(), (b as i64).to_string(), c.to_string()])), ask(&code, &mut kept, "gic", vec![mv.clone()]));
        same(&mut wrong, &format!("cores of {:02x?}", m), rt::cpu_count(&m).to_string(), ask(&code, &mut kept, "cpu_count", vec![mv]));
        asked += 24;
        // The other tables: of every length round where their fields are.
        let len = [36, 44, 52, 56, 60, 76, 80, 116, 117, 130, 131, 140, 148, 208, 212, 220, 244, 276][d.below(18) as usize] + d.below(3) as usize;
        let sig = *d.pick(&[b"HPET", b"FACP", b"MCFG", b"SPCR"]);
        let mut t = header(sig, len, &mut d);
        for b in t.iter_mut().skip(36) {
            *b = match d.below(4) {
                0 => 0,
                1 => 1,
                _ => d.next() as u8,
            };
        }
        let tv = bytes_v(&t);
        same(&mut wrong, &format!("HPET of {:02x?}", t), opt(rt::hpet(&t).map(|x| x as i64)), ask(&code, &mut kept, "hpet", vec![tv.clone()]));
        same(&mut wrong, &format!("ACPI timer of {:02x?}", t), rt::pm_timer(&t).map_or(String::from("nothing"), |(p, m, w)| rec(vec![(p as i64).to_string(), m.to_string(), w.to_string()])), ask(&code, &mut kept, "pm_timer", vec![tv.clone()]));
        same(&mut wrong, &format!("ECAM of {:02x?}", t), lst(rt::ecam(&t).iter().map(|(b, s, f, l)| rec(vec![(*b as i64).to_string(), s.to_string(), f.to_string(), l.to_string()])).collect()), ask(&code, &mut kept, "ecam", vec![tv.clone()]));
        same(&mut wrong, &format!("UART of {:02x?}", t), rt::uart(&t).map_or(String::from("nothing"), |(b, k)| rec(vec![(b as i64).to_string(), k.to_string()])), ask(&code, &mut kept, "uart", vec![tv.clone()]));
        same(&mut wrong, &format!("PSCI of {:02x?}", t), rt::psci_hvc(&t).to_string(), ask(&code, &mut kept, "psci_hvc", vec![tv.clone()]));
        // (A FADT too short to hold the DSDT's place stopped the Rust; Bravo says there's none.)
        let place = if t.len() < 44 { 0 } else { rt::dsdt_place(&t) as i64 };
        same(&mut wrong, &format!("DSDT's place of {:02x?}", t), place.to_string(), ask(&code, &mut kept, "dsdt_place", vec![tv.clone()]));
        same(&mut wrong, &format!("length of {:02x?}", &t[..8]), opt(rt::length(&t)), ask(&code, &mut kept, "length", vec![bytes_v(&t[..36])]));
        asked += 7;
        // The root: the RSDP, and the root table's pointers.
        let mut r = vec![0u8; 36];
        r[0..8].copy_from_slice(if d.below(5) == 0 { b"RSD PTX " } else { b"RSD PTR " });
        r[15] = d.below(3) as u8;
        r[16..20].copy_from_slice(&(d.below(1 << 32) as u32).to_le_bytes());
        if d.below(2) == 0 {
            r[24..32].copy_from_slice(&d.next().to_le_bytes());
        }
        same(&mut wrong, &format!("root of {:02x?}", r), rt::root(&r).map_or(String::from("nothing"), |(p, w)| rec(vec![(p as i64).to_string(), w.to_string()])), ask(&code, &mut kept, "root", vec![bytes_v(&r)]));
        let wide = d.below(2) == 0;
        let rt_bytes: Vec<u8> = (0..36 + d.below(70) as usize).map(|_| d.next() as u8).collect();
        same(&mut wrong, "pointers", lst(rt::pointers(&rt_bytes, wide).iter().map(|x| (*x as i64).to_string()).collect()), ask(&code, &mut kept, "pointers", vec![bytes_v(&rt_bytes), truth_v(wide)]));
        // Which Raspberry Pi, by a table's header.
        let mut h = header(b"SSDT", 36, &mut d);
        if d.below(2) == 0 {
            h[10..16].copy_from_slice(b"RPIFDN");
        }
        h[16..24].copy_from_slice(*d.pick(&[b"RPI4XHCI", b"RPI4PCIE", b"RPI5    ", b"RPI4OTHR", b"RPI5DSDT"]));
        let head = &h[..24 - d.below(2) as usize * 2];
        let pi = if rt::raspberry_pi4(head) { 4 } else if rt::raspberry_pi5(head) { 5 } else { 0 };
        same(&mut wrong, &format!("Pi of {:02x?}", head), pi.to_string(), ask(&code, &mut kept, "raspberry_pi", vec![bytes_v(head)]));
        asked += 3;
    }
    // The Raspberry Pi 5's RP1 place, in DSDTs of bytes at random with the name in.
    for _ in 0..300 {
        let mut dsdt: Vec<u8> = (0..d.below(4000) as usize).map(|_| d.next() as u8).collect();
        if d.below(2) == 0 && dsdt.len() > 20 {
            let at = d.below(dsdt.len() as u64 - 14) as usize;
            dsdt[at] = 0x08;
            dsdt[at + 1..at + 5].copy_from_slice(b"PBAR");
            dsdt[at + 5] = if d.below(5) == 0 { 0x0C } else { 0x0E };
            dsdt[at + 6..at + 14].copy_from_slice(&0x1F_0000_0000u64.to_le_bytes());
        }
        same(&mut wrong, "RP1's place", opt(rt::rp1_place(&dsdt).map(|x| x as i64)), ask(&code, &mut kept, "rp1_place", vec![bytes_v(&dsdt)]));
        asked += 1;
    }
    score.check(&format!("parts: the firmware's ACPI tables in Bravo say what they said to Rust: the RSDP and the root's pointers, lengths, I/O APICs, overrides and ISA routes, local APICs, the GIC, cores, HPET, the ACPI timer, ECAM, the serial port, PSCI, the DSDT, which Pi, RP1 (3,000 MADTs made and damaged; {} asked)", asked), wrong.is_empty(), || wrong.join("\n"));
}

// ---- the network ------------------------------------------------------------------------

fn network(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "network") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0x4e7e_0b00);
    let mut wrong = Vec::new();
    let vendors = [0x8086u16, 0x10EC, 0x14E4, 0x168C, 0x1969, 0x17CB, 0x14C3, 0x1814, 0x11AB, 0x1B4B, 0x1AF4, 0x1234];
    let devices = [0x0082u16, 0x0085, 0x422B, 0x4238, 0x0087, 0x0089, 0x008A, 0x008B, 0x0090, 0x0091, 0x0887, 0x0888, 0x0890, 0x0891, 0x4232, 0x4237, 0x4235, 0x4236, 0x08B1, 0x08B2, 0x08B3, 0x08B4, 0x095A, 0x095B, 0x3165, 0x3166, 0x24F3, 0x24F4, 0x24FD, 0x2526, 0x2723, 0x2725, 0x8168, 0x8161, 0x8169, 0x8167, 0x8136, 0x8125, 0x3000, 0x10D3, 0x1000];
    let mut cards = 0;
    for &v in &vendors {
        for &dv in &devices {
            for sub in [0x00u8, 0x80] {
                let (name, wifi) = rn::card_name(&rn::Device { vendor: v, device: dv, subclass: sub });
                same(&mut wrong, &format!("card {:04x}:{:04x} {}", v, dv, sub), rec(vec![q(&name), wifi.to_string()]), ask(&code, &mut kept, "card", vec![whole(v as i64), whole(dv as i64), whole(sub as i64)]));
                cards += 1;
            }
        }
    }
    let mut files = Vec::new();
    for _ in 0..200 {
        let mut saved: Vec<(Vec<u8>, [u8; 32])> = Vec::new();
        for _ in 0..d.below(5) {
            let name: Vec<u8> = (0..1 + d.below(32)).map(|_| if d.below(3) == 0 { d.next() as u8 } else { b'a' + d.below(26) as u8 }).collect();
            let mut key = [0u8; 32];
            key.iter_mut().for_each(|k| *k = d.next() as u8);
            saved.push((name, key));
        }
        files.push(rn::saved_text(&saved));
    }
    files.extend(
        [
            "+a+b +0", "6869 0011223344556677889900aabbccddeeff00112233445566778899aabbccddeeff", "6869 +0+1+2+3+4+5+6+7+8+9+a+b+c+d+e+f+0+1+2+3+4+5+6+7+8+9+a+b+c+d+e+f",
            "4E6574 00112233445566778899AABBCCDDEEFF00112233445566778899AABBCCDDEEFF extra words\r\n", "686 00", "68é9 00", "\n\n  \n", "-1 00", "", "6869",
        ]
        .map(String::from),
    );
    let made = files.clone();
    for f in &made {
        for _ in 0..4 {
            files.push(damaged(f, &mut d));
        }
    }
    for f in &files {
        let want = rn::load_saved(f);
        let wt = lst(want.iter().map(|(n, k)| rec(vec![lst(n.iter().map(|x| x.to_string()).collect()), lst(k.iter().map(|x| x.to_string()).collect())])).collect());
        let got = part_call(&code, "read_saved", vec![txt(f)], &mut kept);
        same(&mut wrong, &format!("WiFi.txt {:?}", f), wt, got.as_ref().map_or_else(|e| e.clone(), sv));
        if let Ok(g) = got {
            same(&mut wrong, &format!("WiFi.txt again {:?}", f), q(&rn::saved_text(&want)), ask(&code, &mut kept, "saved_text", vec![g]));
        }
    }
    score.check(&format!("parts: the network's words in Bravo are Rust's: what {} cards are called, and WiFi.txt read and written ({} files, made and damaged)", cards, files.len()), wrong.is_empty(), || wrong.join("\n"));
}

// ---- email ------------------------------------------------------------------------------

/// A header block as mail programs write them.
fn header_block(d: &mut Dice) -> String {
    let names = ["Ada Lovelace <ada@example.com>", "\"Smith, Jo\" <jo@x.org>", "<only@addr.net>", "plain@addr.net", "=?UTF-8?B?w4l0aWVubmU=?= <e@x.fr>", "=?iso-8859-1?Q?J=F6rg_M=FCller?= <j@x.de>", "\"\" <empty@x>", "Bob <bob@x>, Carol <c@x>"];
    let subjects = [
        "Hello", "=?UTF-8?Q?Caf=C3=A9_tonight?=", "=?utf-8?B?5pel5pys6Kqe?= =?utf-8?B?44Gn44GZ?=", "Re: =?windows-1252?Q?=93quoted=94_text?=", "=?koi8-r?B?8NLJ18XU?=", "=?UTF-8?X?bad?=", "=?UTF-8?Q?no end", "a =?utf-8?q?word?= b",
        "=?UTF-8?B?w4l0aWVubmU=?=   =?UTF-8?B?w4l0aWVubmU=?=", "Tab\tin it", "Ünïcödé raw",
    ];
    let dates = [
        "Tue, 3 Dec 2024 14:05:09 +0100", "3 Dec 24 14:05 -0500", "Mon, 01 Jan 1970 00:00:00 GMT", "Fri, 13 Feb 2009 23:31:30 EST", "Sat, 29 Feb 2020 12:00:00 PDT", "31 December 1999 23:59:59 +1400", "Wed, 2 Feb 99 1:2:3 Z", "garbage",
        "Thu, 5 Mar 2026", "5 Mar", "Sun, 7 Jun 2026 08:00:00 +05:30", "1 jan 2000 00:00:00 UT", "Mon, 32 Foo 2024 10:00 +0000", "1 Jan -5 0:0:0 +0000", "+3 Mar 2024 +1:+2:+3 -0130", "1 Mai 2024 10:00:00 XYZ",
    ];
    let types = [
        "text/plain; charset=utf-8",
        "text/html; charset=\"ISO-8859-1\"",
        "multipart/mixed; boundary=\"----=_Part_1\"",
        "multipart/alternative;\r\n boundary=b1_abc",
        "application/pdf; name=\"report.pdf\"",
        "image/jpeg; name*=UTF-8''%E2%82%AC%20prices.jpg",
        "image/png; name*0*=utf-8'en'caf%C3%A9; name*1=.png",
        "TEXT/PLAIN",
        "",
        "; charset=",
        "application/octet-stream; name==?UTF-8?B?w4l0w6kucGRm?=",
    ];
    let mut s = String::new();
    s += &format!("From: {}\r\n", d.pick(&names));
    if d.below(2) == 0 {
        s += &format!("To: {}\r\n", d.pick(&names));
    }
    if d.below(4) == 0 {
        s += &format!("Cc: {},\r\n\t{}\r\n", d.pick(&names), d.pick(&names));
    }
    s += &format!("Subject: {}\r\n", d.pick(&subjects));
    if d.below(3) == 0 {
        s += " folded on\r\n";
    }
    s += &format!("Date: {}\r\n", d.pick(&dates));
    s += "Message-ID: <abc.123@mail.example.com>\r\n";
    s += &format!("Content-Type: {}\r\n", d.pick(&types));
    match d.below(4) {
        0 => s += "Content-Transfer-Encoding: Base64\r\n",
        1 => s += "Content-Transfer-Encoding: quoted-printable\r\n",
        _ => {}
    }
    match d.below(4) {
        0 => s += &format!("Content-Disposition: attachment; filename=\"{}\"\r\n", d.pick(&["a/b\\c:d.txt", "plain.txt", "  ", "=?UTF-8?Q?=C3=A9t=C3=A9.doc?="])),
        1 => s += "Content-Disposition: inline\r\n",
        _ => {}
    }
    if d.below(3) == 0 {
        s = s.replace("\r\n", "\n");
    }
    s
}

fn mail(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "mail") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0x3a11_f00d);
    let mut wrong = Vec::new();
    let mut blocks: Vec<String> = (0..600).map(|_| header_block(&mut d)).collect();
    let made = blocks.clone();
    for b in &made {
        for _ in 0..3 {
            blocks.push(damaged(b, &mut d));
        }
    }
    let (mut dates, mut left) = (0, 0);
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    for b in &blocks {
        // (Dates with a number of ten figures or more, which the Rust read and then overflowed
        // with or stopped on, Bravo calls unreadable: those aren't held against each other.
        // Nor are those the Rust stopped on otherwise, cutting a zone's letters in two.)
        let digits = b.split(|c: char| !c.is_ascii_digit()).any(|r| r.len() >= 10);
        let want = std::panic::catch_unwind(|| rm::message(b));
        let got = part_call(&code, "message", vec![txt(b)], &mut kept);
        match want {
            Ok((from, name, to, cc, subject, id, date, epoch)) => {
                let w = rec(vec![q(&from), q(&name), q(&to), q(&cc), q(&subject), q(&id), q(&date), if digits { String::from("?") } else { epoch.to_string() }]);
                let g = got.as_ref().map_or_else(|e| e.clone(), |v| {
                    let s = sv(v);
                    if digits {
                        let cut = s.rfind(", ").map_or(s.clone(), |k| format!("{}, ?)", &s[..k]));
                        cut
                    } else {
                        s
                    }
                });
                same(&mut wrong, &format!("message {:?}", b), w, g);
                dates += 1;
            }
            Err(_) => left += 1,
        }
        let (mime, enc, disp, filename, charset, boundary) = rm::part_head(b);
        same(
            &mut wrong,
            &format!("part {:?}", b),
            rec(vec![q(&mime), q(&enc), q(&disp), filename.map_or(String::from("nothing"), |f| q(&f)), q(&charset), boundary.map_or(String::from("nothing"), |f| q(&f))]),
            ask(&code, &mut kept, "part_head", vec![txt(b)]),
        );
    }
    std::panic::set_hook(quiet);
    // Names, attachments' names and their defaults by themselves.
    let addrs = ["Ada Lovelace <ada@x>", "  \"Bob\"  <b@x> ", "<a@b>", "a@b", "\"\"<x@y>", "<>", "x <", "\"q\" \"r\" <s>", ""];
    for a in addrs {
        same(&mut wrong, &format!("name of {:?}", a), q(&rm::display_name(a)), ask(&code, &mut kept, "display_name", vec![txt(a)]));
    }
    for n in ["a/b/c.txt", "C:\\x\\y.doc", "  ", "a:b\u{0}c", "../../etc/passwd", "plain", "dir/", "é/ü:ß"] {
        same(&mut wrong, &format!("safe name of {:?}", n), q(&rm::safe_name(n)), ask(&code, &mut kept, "safe_name", vec![txt(n)]));
    }
    for (m, k) in [("image/jpeg", 0), ("image/png", 4), ("image/gif", 1), ("application/pdf", 9), ("text/x", 2)] {
        same(&mut wrong, &format!("default name {}", m), q(&rm::default_name(m, k)), ask(&code, &mut kept, "default_name", vec![txt(m), whole(k as i64)]));
    }
    score.check(&format!("parts: what an email says about itself in Bravo is what it said to Rust: headers, words in any character set, dates, types, file names ({} header blocks, made and damaged; {} with dates; {} the Rust stopped on)", blocks.len(), dates, left), wrong.is_empty(), || wrong.join("\n"));
}

// ---- the settings -----------------------------------------------------------------------

fn lists(d: &mut Dice) -> rs::Lists {
    rs::Lists {
        backgrounds: 10 + d.below(3) as usize,
        default_background: 4,
        scales: vec![2, 3, 4],
        min_w: 1000,
        min_h: 620,
        mice: 3,
        savers: 7,
        saver_waits: 6,
        slide_times: 5,
        spellings: 3,
        screens: 3,
        sides: 4,
        aligns: 3,
        tones: 4,
        nights: 4,
        warmths: 3,
        sleep_waits: 6,
        pointers: 3,
        double_clicks: 3,
        scrolls: 4,
        places: 122,
        voices: 2,
        speech_speeds: 3,
        colours: 3,
        magnifiers: 4,
        kids_choices: 16,
        breaks: 6,
        bedtimes: 8,
        sound_auto: 0,
        no_pin: 10_000,
        kids_default: 0b1001_0001_1111_1101,
    }
}

fn lists_v(code: &bravo::code::Code, l: &rs::Lists) -> Value {
    let w = |n: usize| whole(n as i64);
    record(
        code,
        "Lists",
        vec![
            w(l.backgrounds),
            w(l.default_background),
            list(l.scales.iter().map(|&s| whole(s as i64)).collect()),
            w(l.min_w),
            w(l.min_h),
            w(l.mice),
            w(l.savers),
            w(l.saver_waits),
            w(l.slide_times),
            w(l.spellings),
            w(l.screens),
            w(l.sides),
            w(l.aligns),
            w(l.tones),
            w(l.nights),
            w(l.warmths),
            w(l.sleep_waits),
            w(l.pointers),
            w(l.double_clicks),
            w(l.scrolls),
            w(l.places),
            w(l.voices),
            w(l.speech_speeds),
            w(l.colours),
            w(l.magnifiers),
            w(l.kids_choices),
            w(l.breaks),
            w(l.bedtimes),
            whole(l.sound_auto as i64),
            whole(l.no_pin as i64),
            whole(l.kids_default as i64),
        ],
    )
}

/// The settings written out in the Bravo record's order.
fn settings_said(s: &rs::Settings) -> String {
    let b = |x: bool| x.to_string();
    rec(vec![
        s.background.to_string(),
        s.size.to_string(),
        b(s.clock24),
        b(s.show_date),
        s.mouse.to_string(),
        b(s.install_notice),
        s.saver.to_string(),
        s.saver_wait.to_string(),
        s.slide_time.to_string(),
        b(s.shuffle),
        b(s.slide_clock),
        b(s.slide_album),
        b(s.slide_fill),
        s.spelling.to_string(),
        s.resolution.0.to_string(),
        s.resolution.1.to_string(),
        s.screens.to_string(),
        s.main_screen.to_string(),
        s.side.to_string(),
        s.align.to_string(),
        b(s.dock_all),
        s.sound_out.to_string(),
        s.volume.to_string(),
        s.bass.to_string(),
        s.treble.to_string(),
        b(s.voices),
        b(s.even),
        s.night.to_string(),
        s.warmth.to_string(),
        s.accent.to_string(),
        b(s.dst_auto),
        match s.dst_on {
            Some(true) => 1,
            Some(false) => 0,
            None => 2,
        }
        .to_string(),
        s.sleep_wait.to_string(),
        b(s.lid_sleep),
        b(s.deep_sleep),
        b(s.deep_chosen),
        b(s.deep_pending),
        s.pointer.to_string(),
        b(s.pointer_dark),
        b(s.shake_find),
        s.dbl_speed.to_string(),
        b(s.one_click),
        b(s.steady),
        s.pointer_speed.to_string(),
        s.pad_speed.to_string(),
        b(s.pointer_accel),
        s.keyboard.to_string(),
        s.keyboard2.to_string(),
        s.scroll.to_string(),
        s.refresh.to_string(),
        s.place.to_string(),
        s.voice.to_string(),
        s.speech_speed.to_string(),
        b(s.read_notices),
        b(s.natural_voice),
        s.colours.to_string(),
        b(s.bold_text),
        s.magnifier.to_string(),
        b(s.kids),
        s.kids_pin.to_string(),
        s.kids_apps.to_string(),
        s.kids_break.to_string(),
        s.bedtime.to_string(),
        s.deep_idle.to_string(),
        s.deeper_idle.to_string(),
        s.numbers.to_string(),
        s.engines.to_string(),
        b(s.local_network),
        b(s.own_cookbooks),
    ])
}

fn settings(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "settings") else { return };
    let mut kept = Kept::default();
    let mut d = Dice(0x5e77_1a95);
    let mut wrong = Vec::new();
    let screens = [(800usize, 600usize), (1280, 800), (1920, 1080), (2400, 1600), (2560, 1440), (3840, 2160), (5120, 2880), (2400, 900), (1000, 620), (0, 0)];
    // (`iommu` is a line Theos wrote until 22 December 2026, and no longer has a setting for:
    // old files have it, and it's to be passed over like any name that means nothing.)
    let keys = [
        "background", "size", "clock24", "show_date", "mouse", "install_notice", "saver", "saver_wait", "slide_time", "shuffle", "slide_clock", "slide_album", "slide_fill", "spelling", "screens", "main_screen", "side", "align", "dock_all",
        "sound_out", "volume", "bass", "treble", "voices", "even", "night", "warmth", "accent", "dst", "dst_on", "sleep_wait", "lid_sleep", "deep_sleep", "deep_chosen", "deep_pending", "pointer", "pointer_dark", "shake_find",
        "dbl_speed", "one_click", "steady", "pointer_speed", "pad_speed", "pointer_accel", "keyboard", "keyboard2", "scroll", "refresh", "place", "voice", "speech_speed", "read_notices", "natural_voice", "colours", "bold_text",
        "magnifier", "kids", "kids_pin", "kids_apps", "kids_break", "bedtime", "deep_idle", "deeper_idle", "iommu", "numbers", "engines", "local_network", "own_cookbooks", "resolution", "nonsense",
    ];
    let values = ["0", "1", "2", "3", "5", "20", "21", "100", "101", "249", "250", "255", "256", "10000", "10001", "65535", "65536", "100000", "4294967295", "4294967296", "18446744073709551615", "18446744073709551616", "+3", "-1", " 7 ", "x", "", "1920x1080", "1x", "x2", " 2560 x 1440 x 9", "0x0"];
    let mut files = Vec::new();
    for _ in 0..400 {
        let l = lists(&mut d);
        let (w, h) = *d.pick(&screens);
        let mut f = String::new();
        for _ in 0..d.below(40) {
            let k = d.pick(&keys);
            match d.below(8) {
                0 => f += &format!("{}\n", k),
                1 => f += &format!(" {} = {}\r\n", k, d.pick(&values)),
                _ => f += &format!("{}={}\n", k, d.pick(&values)),
            }
        }
        if d.below(3) == 0 {
            f = rs::Settings::from_text(&l, &f, w, h).to_text();
        }
        files.push((f, l, w, h));
    }
    let made = files.clone();
    for (f, l, w, h) in &made {
        for _ in 0..2 {
            files.push((damaged(f, &mut d), l.clone(), *w, *h));
        }
    }
    for (f, l, w, h) in &files {
        let lv = lists_v(&code, l);
        let want = rs::Settings::from_text(l, f, *w, *h);
        let got = part_call(&code, "read_settings", vec![txt(f), lv.clone(), whole(*w as i64), whole(*h as i64)], &mut kept);
        same(&mut wrong, &format!("settings {:?} on {}x{}", f, w, h), settings_said(&want), got.as_ref().map_or_else(|e| e.clone(), sv));
        if let Ok(g) = got {
            same(&mut wrong, &format!("settings written {:?}", f), q(&want.to_text()), ask(&code, &mut kept, "settings_text", vec![g]));
        }
    }
    let mut sizes = 0;
    let more: Vec<(usize, usize)> = (0..200).map(|_| (d.below(6000) as usize, d.below(4000) as usize)).collect();
    for (w, h) in screens.into_iter().chain(more) {
        let l = lists(&mut d);
        let lv = lists_v(&code, &l);
        same(&mut wrong, &format!("defaults on {}x{}", w, h), settings_said(&rs::Settings::defaults(&l, w, h)), ask(&code, &mut kept, "defaults", vec![lv.clone(), whole(w as i64), whole(h as i64)]));
        for i in 0..3 {
            same(&mut wrong, &format!("size {} fits {}x{}", i, w, h), rs::Settings::defaults(&l, 1, 1).size_fits(&l, i, w, h).to_string(), ask(&code, &mut kept, "size_fits", vec![lv.clone(), whole(i as i64), whole(w as i64), whole(h as i64)]));
            sizes += 1;
        }
    }
    score.check(&format!("parts: the settings in Bravo are read, written and made as Rust made them ({} files, made and damaged; {} screens' sizes)", files.len(), sizes), wrong.is_empty(), || wrong.join("\n"));
}
