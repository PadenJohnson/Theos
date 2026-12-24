//! Keyboards, mice, touchpads, touch screens, drawing tablets and game controllers beyond the
//! simplest: what their reports say is worked out by the kernel's part in Bravo,
//! `parts/hid.bravo` (USB and I2C devices by the report descriptors they give, Xbox 360-style
//! controllers and plain USB keyboards by their fixed reports, laptops' PS/2 touchpads for
//! `pstouch.rs`). Here: each device as the part gives it, its reports handed over as they come,
//! and what the part makes of them as the rest of Theos takes it.
//!
//! `usb.rs`, `i2chid.rs` and `ps2.rs` talk to the devices. `tools/hidtest` holds this to the
//! reports of known devices, and `tools/bravotest` to the Rust that did it until 24 December
//! 2026.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::parts::{self, Value};

/// What a report asks Theos to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// A set 1 scancode (bit 7: released), as a PS/2 keyboard sends.
    Key(u8),
    /// Relative movement (y down), buttons (bit 0 left, 1 right, 2 middle), wheel (down).
    Move { dx: i32, dy: i32, buttons: u8, wheel: i8 },
    /// The same from a touchpad's fingers (Settings > Mouse gives touchpads their own speed).
    Pad { dx: i32, dy: i32, buttons: u8, wheel: i8 },
    /// An absolute position, 0..=65535 across the whole desktop each way.
    Point { x: u32, y: u32, buttons: u8 },
    /// A touch screen's fingers: how many touch it, and where the first two are (0..=65535
    /// across the screen each way). touch.rs turns them into taps, scrolling and drags.
    Touch { n: u8, pts: [(u16, u16); 2] },
    Media(Media),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    VolumeUp,
    VolumeDown,
    Mute,
    PlayPause,
    Next,
    Previous,
    Stop,
    /// A laptop's brightness keys, and a Sleep key.
    BrightnessUp,
    BrightnessDown,
    Sleep,
}

/// The media keys as the part numbers them.
const MEDIA: [Media; 10] = [
    Media::VolumeUp,
    Media::VolumeDown,
    Media::Mute,
    Media::PlayPause,
    Media::Next,
    Media::Previous,
    Media::Stop,
    Media::BrightnessUp,
    Media::BrightnessDown,
    Media::Sleep,
];

/// What the part made of a report: six numbers for each thing.
pub(crate) fn outs(v: &Value) -> Vec<Out> {
    v.items()
        .chunks_exact(6)
        .filter_map(|c| {
            let n = |k: usize| c[k].whole();
            Some(match n(0) {
                0 => Out::Key(n(1) as u8),
                1 => Out::Move { dx: n(1) as i32, dy: n(2) as i32, buttons: n(3) as u8, wheel: n(4) as i8 },
                2 => Out::Pad { dx: n(1) as i32, dy: n(2) as i32, buttons: n(3) as u8, wheel: n(4) as i8 },
                3 => Out::Point { x: n(1) as u32, y: n(2) as u32, buttons: n(3) as u8 },
                4 => Out::Touch { n: n(1) as u8, pts: [(n(2) as u16, n(3) as u16), (n(4) as u16, n(5) as u16)] },
                _ => Out::Media(*MEDIA.get(n(1) as usize)?),
            })
        })
        .collect()
}

/// One of the part's functions told of a report, with what's held between reports for it to
/// change: what the report asks for.
pub(crate) fn told(function: &str, before: Vec<Value>, held: &mut Value, after: Vec<Value>) -> Vec<Out> {
    // (The part couldn't be asked, once: there's nothing to go on from.)
    if matches!(held, Value::Nothing) {
        return Vec::new();
    }
    let mut args = before;
    args.push(core::mem::replace(held, Value::Nothing));
    args.extend(after);
    let (said, now) = parts::change("hid", function, args);
    if let Some(now) = now {
        *held = now;
    }
    said.map_or(Vec::new(), |v| outs(&v))
}

/// A device that describes its reports.
pub struct Device {
    /// What it is ("mouse", "touch screen"), for the log.
    pub name: String,
    /// The bytes one input report can take at most (with its number).
    pub report_len: usize,
    /// A touchpad that starts as a mouse: the report that has it send its fingers.
    pub finger_mode: Option<Vec<u8>>,
    /// Its reports begin with their number.
    pub numbered: bool,
    /// How many fields its descriptor has.
    pub fields: usize,
    about: Value,
    held: Value,
}

impl Device {
    /// A device by its report descriptor. (A broken one gives what was understood before the
    /// break.)
    pub fn open(descriptor: &[u8]) -> Option<Device> {
        let v = parts::ask_values("hid", "opened", vec![Value::of_bytes(descriptor.to_vec())])?;
        let about = v.field(4)?.clone();
        Some(Device {
            name: String::from(v.field(0)?.text()),
            report_len: v.field(1)?.whole() as usize,
            finger_mode: v.field(2).map(|b| b.bytes().to_vec()).filter(|b| !b.is_empty()),
            numbered: about.field(2).is_some_and(Value::truth),
            fields: v.field(3)?.whole() as usize,
            about,
            held: v.field(5)?.clone(),
        })
    }

    /// Whether Theos can use anything it says.
    pub fn useful(&self) -> bool {
        self.name != "unknown"
    }

    /// Turn one input report into input for Theos.
    pub fn report(&mut self, rep: &[u8]) -> Vec<Out> {
        told("reported", vec![self.about.clone()], &mut self.held, vec![Value::of_bytes(rep.to_vec())])
    }
}

/// An Xbox 360 controller (and the many made like it), which isn't HID: a fixed 20-byte
/// report on its interrupt endpoint.
pub struct XInput {
    held: Value,
}

impl Default for XInput {
    fn default() -> XInput {
        XInput { held: Value::of_items(Vec::new()) }
    }
}

impl XInput {
    pub fn report(&mut self, r: &[u8]) -> Vec<Out> {
        told("xbox_reported", Vec::new(), &mut self.held, vec![Value::of_bytes(r.to_vec())])
    }
}

/// A plain keyboard's report ("boot keyboard": eight bytes, which every USB one can send), after
/// the one before it.
pub fn plain_keys(before: &[u8; 8], now: &[u8; 8]) -> Vec<Out> {
    parts::ask_values("hid", "plain_keys", vec![Value::of_bytes(before.to_vec()), Value::of_bytes(now.to_vec())]).map_or(Vec::new(), |v| outs(&v))
}
