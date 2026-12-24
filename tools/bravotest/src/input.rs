//! Keyboards, mice, touchpads, touch screens, tablets and game controllers in Bravo
//! (`src/parts/hid.bravo`) held to the Rust they were until 24 December 2026
//! (`reference/input`): report descriptors of real devices, of devices made up, and broken ones,
//! each read by both, field for field; then rows of reports to each device, each report's keys,
//! movements, places and touches the same; laptops' PS/2 touchpads' packets, Xbox-style
//! controllers' reports and plain keyboards' likewise; and every key's code.
//!
//! The one sum with fractions in it all, smoothing a finger's place, was in 32 bits in the Rust
//! and is in 64 in Bravo. So the Rust is built twice, with its sums in each: the part has to
//! do exactly what the one with 64 bits does, and it's said how far the two are apart.

use crate::host_parts::{ask_values, change_with, Value};
use crate::six::Dice;
use crate::Score;

/// The Rust as it was.
#[path = "reference/input/single.rs"]
mod single;
/// The same with its fractions in 64 bits.
#[path = "reference/input/double.rs"]
mod double;

struct Nobody;
impl bravotest::bravo::run::Host for Nobody {
    fn show(&mut self, _: &str) {}
}

fn bytes(b: &[u8]) -> Value {
    Value::of_bytes(b.to_vec())
}

/// One of the part's functions that change what's handed to them: what it gives, and that after.
fn changing(function: &str, args: Vec<Value>, state: &mut Value) -> Result<Vec<i64>, String> {
    let (said, after) = change_with("hid", function, args, &mut Nobody);
    *state = after.ok_or("nothing came back of what's held")?;
    said.map(|v| v.items().iter().map(Value::whole).collect())
}

macro_rules! flat {
    ($name:ident, $m:ident) => {
        /// What the Rust made of a report, as the part says it: six numbers for each thing.
        fn $name(outs: &[$m::hid::Out]) -> Vec<i64> {
            use $m::hid::{Media, Out};
            outs.iter()
                .flat_map(|o| match *o {
                    Out::Key(k) => [0, k as i64, 0, 0, 0, 0],
                    Out::Move { dx, dy, buttons, wheel } => [1, dx as i64, dy as i64, buttons as i64, wheel as i64, 0],
                    Out::Pad { dx, dy, buttons, wheel } => [2, dx as i64, dy as i64, buttons as i64, wheel as i64, 0],
                    Out::Point { x, y, buttons } => [3, x as i64, y as i64, buttons as i64, 0, 0],
                    Out::Touch { n, pts } => [4, n as i64, pts[0].0 as i64, pts[0].1 as i64, pts[1].0 as i64, pts[1].1 as i64],
                    Out::Media(m) => {
                        let all = [Media::VolumeUp, Media::VolumeDown, Media::Mute, Media::PlayPause, Media::Next, Media::Previous, Media::Stop, Media::BrightnessUp, Media::BrightnessDown, Media::Sleep];
                        [5, all.iter().position(|x| *x == m).unwrap_or(99) as i64, 0, 0, 0, 0]
                    }
                })
                .collect()
        }
    };
}
flat!(flat_single, single);
flat!(flat_double, double);

// ---- devices -------------------------------------------------------------------------------------

/// A finger as Windows' precision touchpads and touch screens describe one: tip, confidence, a
/// contact's number, and where it is (0 to `w` and `h`).
fn finger(w: u16, h: u16, sure: bool) -> Vec<u8> {
    let (w, h) = (w.to_le_bytes(), h.to_le_bytes());
    let mut v = vec![0x05, 0x0D, 0x09, 0x22, 0xA1, 0x02, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x01, 0x09, 0x42, 0x81, 0x02];
    if sure {
        v.extend([0x09, 0x47, 0x81, 0x02, 0x95, 0x06, 0x81, 0x03]);
    } else {
        v.extend([0x95, 0x07, 0x81, 0x03]);
    }
    v.extend([0x75, 0x08, 0x25, 0x7F, 0x95, 0x01, 0x09, 0x51, 0x81, 0x02, 0x05, 0x01, 0x75, 0x10, 0x26, w[0], w[1], 0x09, 0x30, 0x81, 0x02, 0x26, h[0], h[1], 0x09, 0x31, 0x81, 0x02, 0xC0]);
    v
}

/// Descriptors of the kinds of device there are.
fn known() -> Vec<(&'static str, Vec<u8>)> {
    let mut out: Vec<(&'static str, Vec<u8>)> = vec![
        ("QEMU's tablet", vec![
            0x05, 0x01, 0x09, 0x02, 0xa1, 0x01, 0x09, 0x01, 0xa1, 0x00, 0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x15, 0x00, 0x25, 0x01, 0x95, 0x03, 0x75, 0x01, 0x81, 0x02, 0x95, 0x01, 0x75, 0x05, 0x81, 0x01,
            0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x15, 0x00, 0x26, 0xff, 0x7f, 0x35, 0x00, 0x46, 0xff, 0x7f, 0x75, 0x10, 0x95, 0x02, 0x81, 0x02, 0x05, 0x01, 0x09, 0x38, 0x15, 0x81, 0x25, 0x7f, 0x35, 0x00,
            0x45, 0x00, 0x75, 0x08, 0x95, 0x01, 0x81, 0x06, 0xc0, 0xc0,
        ]),
        ("a wheel mouse", vec![
            0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x09, 0x01, 0xA1, 0x00, 0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x15, 0x00, 0x25, 0x01, 0x95, 0x03, 0x75, 0x01, 0x81, 0x02, 0x95, 0x01, 0x75, 0x05, 0x81, 0x03,
            0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x09, 0x38, 0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x03, 0x81, 0x06, 0xC0, 0xC0,
        ]),
        // Eight buttons, 16 bits of movement each way, a wheel that tilts, media keys beside it.
        ("a gaming mouse", vec![
            0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x85, 0x01, 0x09, 0x01, 0xA1, 0x00, 0x05, 0x09, 0x19, 0x01, 0x29, 0x08, 0x15, 0x00, 0x25, 0x01, 0x95, 0x08, 0x75, 0x01, 0x81, 0x02, 0x05, 0x01, 0x16, 0x01, 0x80,
            0x26, 0xFF, 0x7F, 0x75, 0x10, 0x95, 0x02, 0x09, 0x30, 0x09, 0x31, 0x81, 0x06, 0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x01, 0x09, 0x38, 0x81, 0x06, 0x05, 0x0C, 0x0A, 0x38, 0x02, 0x95, 0x01, 0x81,
            0x06, 0xC0, 0xC0, 0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x03, 0x75, 0x10, 0x95, 0x02, 0x15, 0x01, 0x26, 0x8C, 0x02, 0x19, 0x01, 0x2A, 0x8C, 0x02, 0x81, 0x00, 0xC0,
        ]),
        ("media keys", vec![0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x03, 0x19, 0x00, 0x2A, 0xFF, 0x03, 0x75, 0x10, 0x95, 0x01, 0x81, 0x00, 0xC0]),
        ("a gamepad", vec![
            0x05, 0x01, 0x09, 0x05, 0xA1, 0x01, 0x15, 0x00, 0x25, 0x01, 0x35, 0x00, 0x45, 0x01, 0x75, 0x01, 0x95, 0x0C, 0x05, 0x09, 0x19, 0x01, 0x29, 0x0C, 0x81, 0x02, 0x95, 0x04, 0x81, 0x01, 0x05, 0x01, 0x25,
            0x07, 0x46, 0x3B, 0x01, 0x75, 0x04, 0x95, 0x01, 0x65, 0x14, 0x09, 0x39, 0x81, 0x42, 0x65, 0x00, 0x95, 0x01, 0x81, 0x01, 0x26, 0xFF, 0x00, 0x46, 0xFF, 0x00, 0x09, 0x30, 0x09, 0x31, 0x75, 0x08, 0x95,
            0x02, 0x81, 0x02, 0xC0,
        ]),
        // Signed axes, and a hat that counts from 1.
        ("a joystick", vec![
            0x05, 0x01, 0x09, 0x04, 0xA1, 0x01, 0x16, 0x00, 0x80, 0x26, 0xFF, 0x7F, 0x75, 0x10, 0x95, 0x02, 0x09, 0x30, 0x09, 0x31, 0x81, 0x02, 0x15, 0x01, 0x25, 0x08, 0x75, 0x04, 0x95, 0x01, 0x09, 0x39, 0x81,
            0x42, 0x05, 0x09, 0x19, 0x01, 0x29, 0x0C, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x0C, 0x81, 0x02, 0xC0,
        ]),
        ("a keyboard with a bit for each key", vec![
            0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, 0x01, 0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02, 0x19, 0x00, 0x29, 0x67, 0x95, 0x68, 0x81, 0x02, 0xC0,
        ]),
        // The keys that are held, six at most; and media keys, and the lights, beside them.
        ("a keyboard of six keys at once", vec![
            0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, 0x01, 0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02, 0x95, 0x01, 0x75, 0x08, 0x81, 0x03, 0x95, 0x05, 0x75,
            0x01, 0x05, 0x08, 0x19, 0x01, 0x29, 0x05, 0x91, 0x02, 0x95, 0x01, 0x75, 0x03, 0x91, 0x03, 0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x05, 0x07, 0x19, 0x00, 0x2A, 0xFF, 0x00, 0x81, 0x00,
            0xC0, 0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x02, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x09, 0xE9, 0x09, 0xEA, 0x09, 0xE2, 0x09, 0xCD, 0x09, 0xB5, 0x09, 0xB6, 0x09, 0x6F, 0x09, 0x32,
            0x81, 0x02, 0xC0,
        ]),
        // A pen that hovers, touches, and says how hard.
        ("a drawing tablet", vec![
            0x05, 0x0D, 0x09, 0x02, 0xA1, 0x01, 0x85, 0x07, 0x09, 0x20, 0xA1, 0x00, 0x09, 0x42, 0x09, 0x44, 0x09, 0x45, 0x09, 0x3C, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x04, 0x81, 0x02, 0x95, 0x01, 0x81,
            0x03, 0x09, 0x32, 0x81, 0x02, 0x95, 0x02, 0x81, 0x03, 0x05, 0x01, 0x09, 0x30, 0x75, 0x10, 0x95, 0x01, 0x26, 0x10, 0x57, 0x81, 0x02, 0x09, 0x31, 0x26, 0xB8, 0x36, 0x81, 0x02, 0x05, 0x0D, 0x09, 0x30,
            0x26, 0xFF, 0x1F, 0x81, 0x02, 0xC0, 0xC0,
        ]),
    ];
    // Touchpads and touch screens of 1, 2 and 5 fingers.
    for (n, w, h) in [(1usize, 1000u16, 1000u16), (2, 1231, 731), (5, 3200, 2000)] {
        let mut pad = vec![0x05, 0x0D, 0x09, 0x05, 0xA1, 0x01, 0x85, 0x01];
        (0..n).for_each(|_| pad.extend(finger(w, h, true)));
        pad.extend([
            0x05, 0x0D, 0x27, 0xFF, 0xFF, 0x00, 0x00, 0x75, 0x10, 0x95, 0x01, 0x09, 0x56, 0x81, 0x02, 0x25, 0x7F, 0x75, 0x08, 0x09, 0x54, 0x81, 0x02, 0x05, 0x09, 0x09, 0x01, 0x25, 0x01, 0x75, 0x01, 0x81, 0x02,
            0x95, 0x07, 0x81, 0x03, 0x05, 0x0D, 0x85, 0x02, 0x09, 0x55, 0x25, 0x0F, 0x75, 0x08, 0x95, 0x01, 0xB1, 0x02, 0xC0, 0x05, 0x0D, 0x09, 0x0E, 0xA1, 0x01, 0x85, 0x03, 0x09, 0x22, 0xA1, 0x02, 0x09, 0x52,
            0x15, 0x00, 0x25, 0x0A, 0x75, 0x08, 0x95, 0x01, 0xB1, 0x02, 0xC0, 0xC0,
        ]);
        out.push(("a touchpad", pad));
        let mut screen = vec![0x05, 0x0D, 0x09, 0x04, 0xA1, 0x01, 0x85, 0x04];
        (0..n).for_each(|_| screen.extend(finger(w, h, n == 5)));
        screen.extend([0x05, 0x0D, 0x09, 0x54, 0x25, 0x0A, 0x75, 0x08, 0x95, 0x01, 0x81, 0x02, 0xC0]);
        out.push(("a touch screen", screen));
    }
    out
}

/// A short item: its kind and tag, and a number in as few bytes as it takes (or more).
fn item(out: &mut Vec<u8>, head: u8, v: i64, d: &mut Dice) {
    let mut n = if v == 0 && d.below(3) == 0 { 0 } else if (-128..128).contains(&v) { 1 } else if (-32768..65536).contains(&v) { 2 } else { 4 };
    if d.below(9) == 0 && n > 0 {
        n = 4;
    }
    out.push(head | [0, 1, 2, 2, 3][n]);
    out.extend(&v.to_le_bytes()[..n]);
}

/// A device nobody made: applications of every kind, their fields of any page, usage, size and
/// range, some in collections of their own, some with what holds put by and taken back; and
/// settings.
fn made_up(d: &mut Dice) -> Vec<u8> {
    let mut out = Vec::new();
    let numbered = d.below(2) == 0;
    for k in 0..1 + d.below(3) {
        let (page, usage) = [(1i64, 2i64), (1, 6), (1, 5), (1, 4), (13, 5), (13, 4), (13, 2), (12, 1), (1, 1), (0xFF00, 1)][d.below(10) as usize];
        item(&mut out, 0x04, page, d);
        item(&mut out, 0x08, usage, d);
        out.extend([0xA1, 0x01]);
        if numbered {
            item(&mut out, 0x84, 1 + k as i64 + d.below(2) as i64, d);
        }
        let mut open = 0;
        for _ in 0..1 + d.below(9) {
            match d.below(12) {
                0 => {
                    out.extend([0xA1, d.below(3) as u8]);
                    open += 1;
                }
                1 if open > 0 => {
                    out.push(0xC0);
                    open -= 1;
                }
                2 => out.push([0xA4u8, 0xB4][d.below(2) as usize]),
                3 => out.extend([0xFE, 2, 0x33, 7, 7]),
                _ => {
                    let page = [1i64, 1, 1, 7, 7, 9, 9, 12, 13, 13, 13, 0xFF01][d.below(12) as usize];
                    item(&mut out, 0x04, page, d);
                    let some: Vec<i64> = match page {
                        1 => vec![0x30, 0x31, 0x38, 0x39, 0x32],
                        7 => vec![0, 1, 4, 0x2C, 0xE0, 0xE6, 0x65],
                        9 => vec![1, 2, 3, 4, 10, 17],
                        12 => vec![0xE9, 0xEA, 0xE2, 0xCD, 0xB5, 0x6F, 0x32, 0x238, 0],
                        13 => vec![0x42, 0x47, 0x51, 0x54, 0x56, 0x52, 0x30],
                        _ => vec![1, 2],
                    };
                    if d.below(3) == 0 {
                        let from = *d.pick(&some);
                        item(&mut out, 0x18, from, d);
                        let more = d.below(120) as i64;
                        item(&mut out, 0x28, from + more, d);
                    } else {
                        for _ in 0..1 + d.below(3) {
                            let mut u = *d.pick(&some);
                            if d.below(12) == 0 {
                                u |= [1i64, 7, 9, 13][d.below(4) as usize] << 16;
                            }
                            item(&mut out, 0x08, u, d);
                        }
                    }
                    let (low, high) = [(0i64, 1i64), (0, 1), (0, 255), (0, 7), (1, 8), (-127, 127), (-32768, 32767), (0, 4095), (0, 0x7FFF_FFFF), (-1, 1), (0, 65535), (3, 90)][d.below(12) as usize];
                    item(&mut out, 0x14, low, d);
                    item(&mut out, 0x24, high, d);
                    item(&mut out, 0x74, [1i64, 1, 2, 4, 8, 8, 16, 16, 12, 32, 3, 0, 40][d.below(13) as usize], d);
                    item(&mut out, 0x94, [1i64, 1, 1, 2, 3, 5, 8, 14, 0][d.below(9) as usize], d);
                    let flags = [2i64, 2, 2, 6, 0, 1, 3, 0x42][d.below(8) as usize];
                    item(&mut out, if d.below(8) == 0 { 0xB0 } else { 0x80 }, flags, d);
                }
            }
        }
        (0..open).for_each(|_| out.push(0xC0));
        out.push(0xC0);
    }
    out
}

/// A device opened by the part: what it says of it, what its descriptor says, what's held on it.
fn opened(desc: &[u8]) -> Option<(Value, Value, Value)> {
    let v = ask_values("hid", "opened", vec![bytes(desc)])?;
    let (about, held) = (v.field(4)?.clone(), v.field(5)?.clone());
    Some((v, about, held))
}

/// A descriptor read by both: the device's name, its reports' length, its fields one by one and
/// its settings, and the report that has a touchpad send its fingers.
fn same_device(name: &str, desc: &[u8], was: &double::hid::Descriptor, now: &Value, about: &Value) -> Result<usize, String> {
    let field = |f: &double::hid::Field| format!("{} {} {} {} {:?} {} {} {} {} {}", f.report_id, f.bit, f.size, f.count, f.usages, f.min, f.max, f.variable, f.relative, f.app);
    let said = |v: Option<&Value>| -> Vec<String> {
        v.map_or(&[][..], Value::items)
            .iter()
            .map(|f| {
                let n = |k: usize| f.field(k).map_or(0, Value::whole);
                let t = |k: usize| f.field(k).is_some_and(Value::truth);
                format!("{} {} {} {} {:?} {} {} {} {} {}", n(0), n(1), n(2), n(3), f.field(4).map_or(&[][..], Value::items).iter().map(|u| u.whole() as u32).collect::<Vec<_>>(), n(5), n(6), t(7), t(8), n(9))
            })
            .collect()
    };
    let show = |what: &str, a: String, b: String| Err(format!("{} ({:02x?}): {}: Rust {}, Bravo {}", name, &desc[..desc.len().min(400)], what, a, b));
    let (a, b) = (was.fields.iter().map(field).collect::<Vec<_>>(), said(about.field(0)));
    if a != b {
        let k = (0..a.len().max(b.len())).find(|&k| a.get(k) != b.get(k)).unwrap_or(0);
        return show(&format!("field {}", k), format!("{:?}", a.get(k)), format!("{:?}", b.get(k)));
    }
    let (a, b) = (was.features.iter().map(field).collect::<Vec<_>>(), said(about.field(1)));
    if a != b {
        return show("its settings", format!("{:?}", a), format!("{:?}", b));
    }
    let dev = double::hid::Device::new(was.clone());
    let a = format!("{:?} {} {:?} {} {} {:?}", double::hid::describe(was), dev.report_len(), was.touchpad_mode_report().unwrap_or_default(), was.fields.len(), was.uses_ids, was.apps);
    let b = format!(
        "{:?} {} {:?} {} {} {:?}",
        now.field(0).map_or("", Value::text),
        now.field(1).map_or(0, Value::whole),
        now.field(2).map_or(&[][..], Value::bytes),
        now.field(3).map_or(0, Value::whole),
        about.field(2).is_some_and(Value::truth),
        about.field(3).map_or(&[][..], Value::items).iter().map(|u| u.whole() as u32).collect::<Vec<_>>()
    );
    if a != b {
        return show("what it is", a, b);
    }
    Ok(was.fields.len())
}

/// The next report of a row: the last with a few of its bits, bytes or 16-bit numbers changed; now
/// and then of all noughts, any bytes, or too short. (Its number mostly one the device has.)
fn next_report(d: &mut Dice, last: &mut Vec<u8>, long: usize, numbers: &[u8]) -> Vec<u8> {
    match d.below(20) {
        0 => last.iter_mut().for_each(|b| *b = 0),
        1 => last.iter_mut().for_each(|b| *b = d.next() as u8),
        _ => {
            for _ in 0..1 + d.below(3) {
                if last.is_empty() {
                    break;
                }
                let at = d.below(last.len() as u64) as usize;
                match d.below(5) {
                    0 | 1 => last[at] ^= 1 << d.below(8),
                    2 => last[at] = [0u8, 1, 0xFF, 0x7F, 0x80, 4, 0x1E][d.below(7) as usize],
                    3 if at + 1 < last.len() => {
                        // (A place that moves a little: a finger's, a stick's.)
                        let v = u16::from_le_bytes([last[at], last[at + 1]]).wrapping_add((d.below(61) as i32 - 30) as u16);
                        last[at..at + 2].copy_from_slice(&v.to_le_bytes());
                    }
                    _ => last[at] = d.next() as u8,
                }
            }
        }
    }
    let mut r = last.clone();
    if !numbers.is_empty() && !r.is_empty() && d.below(15) != 0 {
        r[0] = numbers[d.below(numbers.len() as u64) as usize];
    }
    if d.below(25) == 0 {
        r.truncate(d.below(long as u64 + 1) as usize);
    }
    r
}

/// A finger or two or three on a pad as people move them, as the pad's own reports: put down,
/// moved (slowly, quickly, not at all but for the wobble), lifted; two scroll; a tap.
struct Hand {
    fingers: Vec<(i32, i32)>,
    way: (i32, i32),
    left: u32,
    scan: u32,
}

impl Hand {
    fn new() -> Hand {
        Hand { fingers: Vec::new(), way: (0, 0), left: 0, scan: 0 }
    }
    /// The next moment, on a pad `w` by `h`.
    fn next(&mut self, d: &mut Dice, w: i32, h: i32, most: u64) {
        self.scan = self.scan.wrapping_add(60 + d.below(60) as u32);
        if self.left == 0 {
            if self.fingers.is_empty() || d.below(3) == 0 {
                let n = if self.fingers.is_empty() { 1 + d.below(most) as usize } else { 0 };
                self.fingers = (0..n).map(|_| (d.below(w as u64) as i32, d.below(h as u64) as i32)).collect();
            }
            let fast = [0u64, 2, 8, 40, 120][d.below(5) as usize];
            self.way = (d.below(2 * fast + 1) as i32 - fast as i32, d.below(2 * fast + 1) as i32 - fast as i32);
            self.left = 1 + d.below(25) as u32;
        }
        self.left -= 1;
        for f in &mut self.fingers {
            f.0 = (f.0 + self.way.0 + d.below(5) as i32 - 2).clamp(0, w);
            f.1 = (f.1 + self.way.1 + d.below(5) as i32 - 2).clamp(0, h);
        }
    }
    /// It as a report of the touchpad in `known` that has room for `n` fingers.
    fn report(&self, n: usize, pressed: bool) -> Vec<u8> {
        let mut r = vec![1u8];
        for k in 0..n {
            match self.fingers.get(k) {
                Some(&(x, y)) => {
                    r.extend([3, k as u8 + 1]);
                    r.extend((x as u16).to_le_bytes());
                    r.extend((y as u16).to_le_bytes());
                }
                None => r.extend([0; 6]),
            }
        }
        r.extend((self.scan as u16).to_le_bytes());
        r.extend([self.fingers.len() as u8, pressed as u8]);
        r
    }
}

pub fn exact(score: &mut Score) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let first_only = std::env::var_os("HID_FIRST").is_some();
    let mut d = Dice(0x41d_c0de);
    let mut wrong: Vec<String> = Vec::new();
    let (mut devices, mut fields, mut reports, mut told, mut stopped) = (0usize, 0usize, 0usize, 0usize, 0usize);
    // Every key's code, through a keyboard with a bit for each.
    for u in 0..=255u8 {
        let was = single::hid::key_scancode(u).unwrap_or(0) as i64;
        let now = ask_values("hid", "code_of", vec![Value::Whole(u as i64)]).map(|v| v.whole());
        if now != Some(was) {
            wrong.push(format!("the code of the key with usage {:#x}: Rust {}, Bravo {:?}", u, was, now));
        }
    }
    // Devices that describe themselves.
    let known = known();
    let rounds = 1500;
    for k in 0..rounds {
        if first_only && !wrong.is_empty() {
            break;
        }
        let (name, desc) = match known.get(k) {
            Some((n, b)) => (n.to_string(), b.clone()),
            None => {
                let (name, mut b) = if d.below(3) == 0 {
                    let (n, b) = d.pick(&known).clone();
                    (format!("{}, broken", n), b)
                } else {
                    (String::from("a made-up device"), made_up(&mut d))
                };
                // (Some of its bytes others, or its end missing.)
                if name.ends_with("broken") || d.below(4) == 0 {
                    for _ in 0..1 + d.below(4) {
                        let at = d.below(b.len() as u64) as usize;
                        b[at] = if d.below(2) == 0 { b[at] ^ (1 << d.below(8)) } else { d.next() as u8 };
                    }
                    if d.below(4) == 0 {
                        b.truncate(d.below(b.len() as u64) as usize);
                    }
                }
                (name, b)
            }
        };
        let name = format!("device {} ({})", k, name);
        let Some((said, about, held)) = opened(&desc) else {
            wrong.push(format!("{}: the part didn't open it: {:02x?}", name, desc));
            continue;
        };
        let Ok(was) = std::panic::catch_unwind(|| double::hid::parse(&desc)) else {
            stopped += 1;
            continue;
        };
        devices += 1;
        match same_device(&name, &desc, &was, &said, &about) {
            Ok(n) => fields += n,
            Err(e) => {
                wrong.push(e);
                continue;
            }
        }
        // Rows of reports to it.
        let numbers: Vec<u8> = if was.uses_ids { was.fields.iter().map(|f| f.report_id).collect() } else { Vec::new() };
        let long = double::hid::Device::new(was.clone()).report_len().min(64);
        for _ in 0..2 {
            let mut dev = double::hid::Device::new(was.clone());
            let mut held = held.clone();
            let mut last: Vec<u8> = vec![0; long];
            for n in 0..60 {
                let r = next_report(&mut d, &mut last, long, &numbers);
                let now = changing("reported", vec![about.clone(), held.clone(), bytes(&r)], &mut held);
                // (The Rust stopped where a device says its most is less than its least, and where a
                // sum of its numbers doesn't fit 32 bits: Theos would have stopped with it.)
                let Ok(old) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| flat_double(&dev.report(&r)))) else {
                    stopped += 1;
                    if let Err(e) = now {
                        wrong.push(format!("{}: a report the Rust stopped on: the part {}", name, e));
                    }
                    break;
                };
                reports += 1;
                told += old.len() / 6;
                if now.as_ref() != Ok(&old) {
                    wrong.push(format!("{} ({:02x?}): report {} ({:02x?}): Rust {:?}, Bravo {:?}", name, &desc[..desc.len().min(300)], n, r, old, now));
                    break;
                }
            }
        }
    }
    // Touchpads as hands move on them, and how far the Rust with 32 bits was from this.
    let (mut hands, mut apart, mut farthest) = (0usize, 0usize, 0i64);
    for (fingers, w, h, desc) in [(1usize, 1000, 1000, 9usize), (2, 1231, 731, 11), (5, 3200, 2000, 13)] {
        let desc = &known[desc].1;
        let Some((_, about, held)) = opened(desc) else { continue };
        for _ in 0..12 {
            if first_only && !wrong.is_empty() {
                break;
            }
            let (mut a, mut b) = (single::hid::Device::new(single::hid::parse(desc)), double::hid::Device::new(double::hid::parse(desc)));
            let mut held = held.clone();
            let mut hand = Hand::new();
            let (mut pa, mut pb) = ((0i64, 0i64), (0i64, 0i64));
            for n in 0..500 {
                hand.next(&mut d, w, h, fingers.min(3) as u64);
                let r = hand.report(fingers, d.below(60) == 0);
                let (x, y) = (flat_single(&a.report(&r)), flat_double(&b.report(&r)));
                let now = changing("reported", vec![about.clone(), held.clone(), bytes(&r)], &mut held);
                hands += 1;
                if now.as_ref() != Ok(&y) {
                    wrong.push(format!("a touchpad of {} fingers, report {} ({:02x?}): Rust {:?}, Bravo {:?}", fingers, n, r, y, now));
                    break;
                }
                apart += (x != y) as usize;
                x.chunks(6).for_each(|c| pa = (pa.0 + c[1], pa.1 + c[2]));
                y.chunks(6).for_each(|c| pb = (pb.0 + c[1], pb.1 + c[2]));
                farthest = farthest.max((pa.0 - pb.0).abs()).max((pa.1 - pb.1).abs());
            }
        }
    }
    // Laptops' PS/2 touchpads: packets as hands move, and any bytes.
    let mut packets = 0usize;
    for k in 0..60 {
        if first_only && !wrong.is_empty() {
            break;
        }
        use double::pstouch::{alps_count, alps_position, alps_stick, Decoder, Kind};
        let (alps, rushmore) = (k % 3 != 2, k % 3 == 1);
        let mut old = Decoder::new(if alps { Kind::Alps } else { Kind::Synaptics });
        old.rushmore = rushmore;
        let Some(mut pad) = ask_values("hid", "ps2_pad", vec![Value::Truth(alps), Value::Truth(rushmore)]) else { continue };
        let mut hand = Hand::new();
        let mut ms = d.next() as u32;
        for n in 0..400 {
            ms = ms.wrapping_add([0u32, 10, 12, 14, 30, 5000][d.below(6) as usize]);
            let mut row: Vec<Vec<u8>> = Vec::new();
            match d.below(12) {
                0 => row.push((0..6).map(|_| d.next() as u8).collect()),
                1 => row.push((0..[3usize, 3, 5, 0][d.below(4) as usize]).map(|_| d.next() as u8).collect()),
                2 if alps => {
                    let mut p = alps_stick(d.below(256) as i32 - 128, d.below(256) as i32 - 128, d.below(8) as u8);
                    // (All its bits: the stick is touched, and no more.)
                    if d.below(6) == 0 {
                        (p[1], p[2], p[4]) = (0x7F, 0x7F, 0x7F);
                    }
                    row.push(p.to_vec());
                }
                _ if alps => {
                    hand.next(&mut d, 2000, 1000, 3);
                    let n = hand.fingers.len();
                    let (x, y) = hand.fingers.first().copied().unwrap_or((0, 0));
                    let buttons = if d.below(20) == 0 { d.below(8) as u8 } else { 0 };
                    row.push(alps_position(x, y, if n > 0 { 40 } else { 0 }, buttons, n > 1).to_vec());
                    if n > 1 {
                        let mut c = alps_count(n as u8);
                        if rushmore {
                            c[0] &= !0x40;
                            // (It counts in two places.)
                            c[5] |= 0x40 | (d.below(4) as u8) << 2;
                        }
                        row.push(c.to_vec());
                    }
                }
                _ => {
                    hand.next(&mut d, 6000, 5000, 3);
                    let n = hand.fingers.len();
                    let (x, y) = hand.fingers.first().copied().unwrap_or((1, 1));
                    let (z, w) = (if n > 0 { 60u8 } else { 0 }, [4u8, 4, 0, 1][n.min(3)]);
                    let buttons = if d.below(20) == 0 { d.below(4) as u8 } else { 0 };
                    row.push(vec![0x80 | (w & 0xC) << 2 | (w & 2) << 1 | buttons, ((y >> 4) & 0xF0) as u8 | ((x >> 8) & 0xF) as u8, z, 0xC0 | ((x >> 8) & 0x10) as u8 | ((y >> 7) & 0x20) as u8 | (w & 1) << 2, x as u8, y as u8]);
                }
            }
            for p in row {
                packets += 1;
                let was = flat_double(&old.packet(&p, ms));
                let now = changing("ps2_packet", vec![pad.clone(), bytes(&p), Value::Whole(ms as i64)], &mut pad);
                told += was.len() / 6;
                if now.as_ref() != Ok(&was) {
                    wrong.push(format!("a PS/2 touchpad ({}), packet {} ({:02x?}): Rust {:?}, Bravo {:?}", if rushmore { "ALPS Rushmore" } else if alps { "ALPS" } else { "Synaptics" }, n, p, was, now));
                    break;
                }
            }
        }
    }
    // Xbox-style controllers, and plain keyboards.
    let mut plain = 0usize;
    for _ in 0..30 {
        let mut old = double::hid::XInput::default();
        let mut held = Value::of_items(Vec::new());
        let mut last = vec![0u8; 20];
        last[1] = 0x14;
        for n in 0..200 {
            let at = 2 + d.below(12) as usize;
            last[at] = if d.below(2) == 0 { last[at] ^ (1 << d.below(8)) } else { d.next() as u8 };
            let mut r = last.clone();
            match d.below(20) {
                0 => r[0] = 1,
                1 => r[1] = 3,
                2 => r.truncate(d.below(20) as usize),
                _ => {}
            }
            let was = flat_double(&old.report(&r));
            let now = changing("xbox_reported", vec![held.clone(), bytes(&r)], &mut held);
            plain += 1;
            if now.as_ref() != Ok(&was) {
                wrong.push(format!("an Xbox-style controller, report {} ({:02x?}): Rust {:?}, Bravo {:?}", n, r, was, now));
                break;
            }
        }
        let mut before = [0u8; 8];
        for _ in 0..200 {
            let mut now = before;
            for _ in 0..1 + d.below(2) {
                let at = d.below(8) as usize;
                now[at] = if at == 0 { now[0] ^ (1 << d.below(8)) } else { [0u8, 0, 4, 5, 0x1E, 0x28, 0xE6, 0x31, 1, 3, 0x65][d.below(11) as usize] };
            }
            let was = plain_was(&before, &now);
            let said = ask_values("hid", "plain_keys", vec![bytes(&before), bytes(&now)]).map(|v| v.items().iter().map(Value::whole).collect::<Vec<_>>());
            plain += 1;
            if said.as_ref() != Some(&was) {
                wrong.push(format!("a plain keyboard, {:02x?} then {:02x?}: Rust {:?}, Bravo {:?}", before, now, was, said));
                break;
            }
            before = now;
        }
    }
    std::panic::set_hook(quiet);
    println!("      a touchpad's pointer in the Rust, whose sums had 32 bits, and in Bravo, whose have 64: the same in {} of {} reports, and never more than {} points apart after a row of 500", hands - apart, hands, farthest);
    score.check(
        &format!(
            "parts: keyboards, mice, pads, touch screens and controllers say in Bravo what they did in Rust ({} report descriptors of real devices, made-up ones and broken ones, {} fields; {} reports to them; {} of hands on touchpads; {} packets of laptops' PS/2 touchpads; {} of Xbox-style controllers and plain keyboards; {} keys, movements, places and touches told; the Rust stopped on {})",
            devices, fields, reports, hands, packets, plain, told, stopped
        ),
        wrong.is_empty(),
        || wrong.iter().take(5).map(|w| w.chars().take(1500).collect::<String>()).collect::<Vec<_>>().join("\n"),
    );
    let at_edges = edges();
    score.check(
        &format!("parts: and at the edges ({} of them: a tap a thousandth too long, a stick at just what counts as pushed, more fingers than are told of)", at_edges.as_ref().unwrap_or(&0)),
        at_edges.is_ok(),
        || at_edges.clone().err().unwrap_or_default(),
    );
    let again = pressed_again();
    score.check(
        "parts: a media key pressed again is told again (in the Rust one said as a choice never was let go of: louder worked once)",
        again.is_ok(),
        || again.clone().err().unwrap_or_default(),
    );
    let past = no_such_key();
    score.check(
        "parts: a key past those there are is none (the Rust took it for the one 256 before it)",
        past.is_ok(),
        || past.clone().err().unwrap_or_default(),
    );
    let kept = too_many();
    score.check(
        "parts: a keyboard that says too many keys are held for it to tell which keeps those it had (the Rust let them all go, and pressed them again after)",
        kept.is_ok(),
        || kept.clone().err().unwrap_or_default(),
    );
    speed();
}

/// A keyboard whose keys are held six at most says 1 for each of them when there are more: what
/// was held stays held.
fn too_many() -> Result<(), String> {
    let known = known();
    let (_, desc) = known.iter().find(|k| k.0 == "a keyboard of six keys at once").ok_or("there's no such keyboard")?;
    let (_, about, mut held) = opened(desc).ok_or("the part didn't open it")?;
    let mut say = |r: &[u8]| changing("reported", vec![about.clone(), held.clone(), bytes(r)], &mut held);
    let rows: [(&[u8], &[i64]); 4] = [
        (&[1, 0, 0, 4, 5, 0, 0, 0, 0], &[0, 30, 0, 0, 0, 0, 0, 48, 0, 0, 0, 0]),
        (&[1, 0, 0, 1, 1, 1, 1, 1, 1], &[]),
        (&[1, 0, 0, 4, 5, 0, 0, 0, 0], &[]),
        (&[1, 0, 0, 5, 0, 0, 0, 0, 0], &[0, 158, 0, 0, 0, 0]),
    ];
    for (r, want) in rows {
        let got = say(r)?;
        if got != want {
            return Err(format!("the report {:02x?} said {:?}, not {:?}", r, got, want));
        }
    }
    Ok(())
}

/// What chance seldom comes upon, held to the Rust.
fn edges() -> Result<usize, String> {
    use double::pstouch::{alps_position, Decoder, Kind};
    let mut tried = 0;
    // A finger down for so many thousandths of a second, at so many times.
    for long in 240..260u32 {
        for begins in [0u32, 7, 123_456, u32::MAX - 100] {
            let mut old = Decoder::new(Kind::Alps);
            let mut pad = ask_values("hid", "ps2_pad", vec![Value::Truth(true), Value::Truth(false)]).ok_or("no pad")?;
            for (p, at) in [(alps_position(800, 500, 30, 0, false), begins), (alps_position(0, 0, 0, 0, false), begins.wrapping_add(long)), (alps_position(0, 0, 0, 0, false), begins.wrapping_add(long + 20))] {
                let was = flat_double(&old.packet(&p, at));
                let now = changing("ps2_packet", vec![pad.clone(), bytes(&p), Value::Whole(at as i64)], &mut pad);
                tried += 1;
                if now.as_ref() != Ok(&was) {
                    return Err(format!("a touch of {} thousandths of a second from {}: Rust {:?}, Bravo {:?}", long, begins, was, now));
                }
            }
        }
    }
    // An Xbox-style controller's sticks and triggers about where they count.
    let mut old = double::hid::XInput::default();
    let mut held = Value::of_items(Vec::new());
    for x in [0i16, 19_999, 20_000, 20_001, -19_999, -20_000, -20_001] {
        for y in [0i16, 19_999, 20_000, 20_001, -19_999, -20_000, -20_001] {
            for t in [0u8, 127, 128, 129] {
                let mut r = vec![0u8; 20];
                (r[1], r[4], r[5]) = (0x14, t, 129 - t);
                r[6..8].copy_from_slice(&x.to_le_bytes());
                r[8..10].copy_from_slice(&y.to_le_bytes());
                let was = flat_double(&old.report(&r));
                let now = changing("xbox_reported", vec![held.clone(), bytes(&r)], &mut held);
                tried += 1;
                if now.as_ref() != Ok(&was) {
                    return Err(format!("a controller's sticks at {}, {} and its trigger at {}: Rust {:?}, Bravo {:?}", x, y, t, was, now));
                }
            }
        }
    }
    // A touch screen that says twelve fingers.
    let mut desc = vec![0x05, 0x0D, 0x09, 0x04, 0xA1, 0x01, 0x85, 0x04];
    (0..12).for_each(|_| desc.extend(finger(4095, 4095, false)));
    desc.extend([0x05, 0x0D, 0x09, 0x54, 0x25, 0x0F, 0x75, 0x08, 0x95, 0x01, 0x81, 0x02, 0xC0]);
    let (said, about, mut held) = opened(&desc).ok_or("the part didn't open a screen of twelve fingers")?;
    let mut dev = double::hid::Device::new(double::hid::parse(&desc));
    let long = said.field(1).map_or(0, Value::whole) as usize;
    let each = (long - 2) / 12;
    let mut d = Dice(12);
    for n in (0..=12usize).chain((0..=12).rev()) {
        let mut r = vec![0u8; long];
        r[0] = 4;
        for k in 0..n {
            let f = &mut r[1 + k * each..][..each];
            (f[0], f[1]) = (1, d.below(200) as u8);
            f[2..].iter_mut().for_each(|b| *b = d.below(16) as u8);
        }
        r[long - 1] = n as u8;
        let was = flat_double(&dev.report(&r));
        let now = changing("reported", vec![about.clone(), held.clone(), bytes(&r)], &mut held);
        tried += 1;
        if now.as_ref() != Ok(&was) || was.get(1) != Some(&(n.min(10) as i64)) {
            return Err(format!("{} fingers on a screen ({:02x?}): Rust {:?}, Bravo {:?}", n, r, was, now));
        }
    }
    Ok(tried)
}

/// A media key pressed, let go of (nothing chosen) and pressed again, on the keyboards' usual
/// interface for them and on a mouse's.
fn pressed_again() -> Result<(), String> {
    let known = known();
    for (name, number, louder) in [("media keys", 2u8, [0xE9u8, 0]), ("a gaming mouse", 3, [0xE9, 0])] {
        let (_, desc) = known.iter().find(|k| k.0 == name).ok_or("there's no such device")?;
        let (_, about, mut held) = opened(desc).ok_or("the part didn't open it")?;
        let long = if number == 2 { 3 } else { 5 };
        for (keys, want) in [(louder, &[5i64, 0, 0, 0, 0, 0][..]), (louder, &[]), ([0, 0], &[]), (louder, &[5, 0, 0, 0, 0, 0]), ([0xEA, 0], &[5, 1, 0, 0, 0, 0]), ([0, 0], &[])] {
            let mut r = vec![0u8; long];
            r[0] = number;
            r[1..3].copy_from_slice(&keys);
            let got = changing("reported", vec![about.clone(), held.clone(), bytes(&r)], &mut held)?;
            if got != want {
                return Err(format!("{}: {:02x?} said {:?}, not {:?}", name, r, got, want));
            }
        }
    }
    Ok(())
}

/// A keyboard that says a key with a number of more than a byte: there's none.
fn no_such_key() -> Result<(), String> {
    // (Four choices of 16 bits, of the usages 0 to 0x1FF.)
    let desc = [0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x05, 0x07, 0x15, 0x00, 0x26, 0xFF, 0x01, 0x19, 0x00, 0x2A, 0xFF, 0x01, 0x75, 0x10, 0x95, 0x04, 0x81, 0x00, 0xC0];
    let (_, about, mut held) = opened(&desc).ok_or("the part didn't open it")?;
    let mut say = |keys: [u16; 4]| changing("reported", vec![about.clone(), held.clone(), bytes(&keys.iter().flat_map(|k| k.to_le_bytes()).collect::<Vec<u8>>())], &mut held);
    for (keys, want) in [([0x104u16, 0, 0, 0], &[][..]), ([0x104, 5, 0, 0], &[0, 48, 0, 0, 0, 0]), ([0, 0, 0, 0], &[0, 176, 0, 0, 0, 0])] {
        let got = say(keys)?;
        if got != want {
            return Err(format!("the keys {:02x?} said {:?}, not {:?}", keys, got, want));
        }
    }
    Ok(())
}

/// The plain keyboards' report as `src/usb.rs` had it.
fn plain_was(prev: &[u8; 8], now: &[u8; 8]) -> Vec<i64> {
    const MODS: [u8; 8] = [0x1D, 0x2A, 0x38, 0x5B, 0x1D, 0x36, 0x38, 0x5C];
    let mut out: Vec<i64> = Vec::new();
    let mut key = |sc: u8| out.extend([0, sc as i64, 0, 0, 0, 0]);
    for (bit, &sc) in MODS.iter().enumerate() {
        let (was, is) = (prev[0] >> bit & 1, now[0] >> bit & 1);
        if was != is {
            if bit == 6 {
                key(0xE0);
            }
            key(if is == 1 { sc } else { sc | 0x80 });
        }
    }
    if now[2] == 1 {
        return out;
    }
    let mut change = |a: &[u8; 8], b: &[u8; 8], up: u8| {
        for &u in &a[2..8] {
            if u > 3 && !b[2..8].contains(&u) {
                if let Some(sc) = single::hid::key_scancode(u) {
                    if u == 0xE6 {
                        key(0xE0);
                    }
                    key(sc | up);
                }
            }
        }
    };
    change(prev, now, 0x80);
    change(now, prev, 0);
    out
}

/// How long a report takes, each way: a mouse's, a keyboard's, a touchpad's, a controller's.
pub fn speed() {
    let counted = crate::COUNTED.swap(false, std::sync::atomic::Ordering::Relaxed);
    let known = known();
    let mut d = Dice(7);
    for (which, what) in [(2usize, "a gaming mouse"), (6, "a keyboard with a bit for each key"), (7, "a keyboard of six keys at once"), (4, "a gamepad"), (11, "a touchpad, two fingers"), (13, "a touchpad, five fingers")] {
        let desc = &known[which].1;
        let Some((said, about, held)) = opened(desc) else { continue };
        let long = said.field(1).map_or(0, Value::whole) as usize;
        let mut hand = Hand::new();
        let mut last = vec![0u8; long];
        let rows: Vec<Vec<u8>> = (0..500)
            .map(|_| match which {
                11 | 13 => {
                    let n = if which == 11 { 2 } else { 5 };
                    hand.next(&mut d, 1200, 700, 3);
                    hand.report(n, false)
                }
                _ => next_report(&mut d, &mut last, long, if which == 4 { &[] } else { &[1] }),
            })
            .collect();
        let (mut was, mut now) = (f64::MAX, f64::MAX);
        for _ in 0..5 {
            let mut dev = single::hid::Device::new(single::hid::parse(desc));
            let t = std::time::Instant::now();
            for r in &rows {
                std::hint::black_box(dev.report(r));
            }
            was = was.min(t.elapsed().as_secs_f64() / rows.len() as f64 * 1e6);
            let mut state = held.clone();
            state.own(0);
            let t = std::time::Instant::now();
            for r in &rows {
                let mine = std::mem::replace(&mut state, Value::Nothing);
                let (outs, after) = change_with("hid", "reported", vec![about.clone(), mine, bytes(r)], &mut Nobody);
                std::hint::black_box(&outs);
                state = after.unwrap_or(Value::Nothing);
            }
            now = now.min(t.elapsed().as_secs_f64() / rows.len() as f64 * 1e6);
        }
        let mut state = held.clone();
        state.own(0);
        let took = crate::taken(|| {
            let mine = std::mem::replace(&mut state, Value::Nothing);
            let _ = std::hint::black_box(change_with("hid", "reported", vec![about.clone(), mine, bytes(&rows[3])], &mut Nobody));
        })
        .1;
        println!("      {}: a report takes the Rust {:.2} millionths of a second, the part {:.2} (memory taken {} times)", what, was, now, took);
    }
    crate::COUNTED.store(counted, std::sync::atomic::Ordering::Relaxed);
}
