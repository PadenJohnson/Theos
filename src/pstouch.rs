//! Laptops' PS/2 touchpads in their own (absolute) mode, where the pad says where each finger
//! is and how many there are: two fingers scroll, a tap clicks, as on USB and I2C touchpads.
//! In plain mouse mode, which every touchpad starts in, none of that is possible.
//!
//! Two kinds are understood:
//! - ALPS, protocol version 3 ("Pinnacle"): Dell Latitude E6x30 and E5x30 laptops and
//!   alike, with a pointing stick in the keyboard (DualPoint), whose movement comes in the
//!   same stream of packets.
//! - Synaptics, in absolute mode with W (finger count) reports: most other laptops of the
//!   2000s and early 2010s.
//!
//! `ps2.rs` finds out which kind is there and switches it on; the interrupt handler only
//! gathers the packets' bytes, by what's here. What whole packets say is worked out in the main
//! loop by the kernel's part `parts/hid.bravo`, whose gestures all touchpads share.

use alloc::vec;
use alloc::vec::Vec;

use crate::hid::{told, Out};
use crate::parts::{self, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// ALPS v3 Pinnacle: 6-byte packets, plus 3-byte plain mouse packets from an external
    /// mouse or the stick passed through.
    Alps,
    /// Synaptics absolute mode with W reports: 6-byte packets.
    Synaptics,
}

pub struct Decoder {
    kind: Kind,
    rushmore: bool,
    /// The pad as the part keeps it (made at its first packet: a pad is found with interrupts
    /// off, when a part isn't asked).
    pad: Option<Value>,
}

impl Decoder {
    /// `rushmore`: an ALPS pad (Dell Latitude E6230/E6430/E6530) that marks its finger-count
    /// packets in byte 5, which also holds the count.
    pub fn new(kind: Kind, rushmore: bool) -> Decoder {
        Decoder { kind, rushmore, pad: None }
    }

    /// Whether byte `b` can begin a packet of this kind, and how long the packet will be. Called
    /// by the interrupt handler on each first byte.
    pub fn starts(kind: Kind, b: u8) -> Option<usize> {
        match kind {
            Kind::Alps if b & 0x8f == 0x8f => Some(6),
            // A plain 3-byte mouse packet (bit 3 set, bit 7 clear: ALPS packets have bit 7 set).
            Kind::Alps if b & 0xc8 == 0x08 => Some(3),
            Kind::Synaptics if b & 0xc8 == 0x80 => Some(6),
            _ => None,
        }
    }

    /// Whether byte `i` (1..) of a packet that began with `first` fits; if not, the stream
    /// is out of step and the packet is dropped.
    pub fn fits(kind: Kind, first: u8, i: usize, b: u8) -> bool {
        match kind {
            Kind::Alps if first & 0x8f == 0x8f => b & 0x80 == 0,
            Kind::Alps => true,
            Kind::Synaptics => i != 3 || b & 0xc8 == 0xc0,
        }
    }

    /// One whole packet, which came at `ms` milliseconds: the pointer movement, buttons and
    /// scrolling it makes.
    pub fn packet(&mut self, p: &[u8], ms: u32) -> Vec<Out> {
        let (alps, rushmore) = (self.kind == Kind::Alps, self.rushmore);
        let pad = self.pad.get_or_insert_with(|| parts::ask_values("hid", "ps2_pad", vec![Value::Truth(alps), Value::Truth(rushmore)]).unwrap_or(Value::Nothing));
        told("ps2_packet", Vec::new(), pad, vec![Value::of_bytes(p.to_vec()), Value::Whole(ms as i64)])
    }
}

/// ALPS packets for tests (`tools/hidtest`, and the boot option "testtouchpad"): a position
/// packet, x 0..2047, y 0..1023 (down), z pressure, with `more` saying a finger-count packet
/// follows; and that packet.
pub fn alps_position(x: i32, y: i32, z: i32, buttons: u8, more: bool) -> [u8; 6] {
    [
        0x8f | ((x & 3) << 4) as u8,
        ((x >> 4) & 0x7f) as u8,
        ((y >> 4) & 0x7f) as u8,
        buttons & 7,
        (((x >> 2) & 3) << 4) as u8 | (y & 0x0f) as u8 | if more { 0x40 } else { 0 },
        (z & 0x7f) as u8,
    ]
}

pub fn alps_count(fingers: u8) -> [u8; 6] {
    [0xcf, 0, 0, 0, 0, (fingers.clamp(1, 4) - 1) & 3]
}

/// An ALPS stick packet: dx, dy (up) -128..127 before the eighth.
pub fn alps_stick(dx: i32, dy: i32, buttons: u8) -> [u8; 6] {
    let (x, y) = (dx as i8 as u8, dy as i8 as u8);
    [0xcf | (x & 0x80) >> 2 | (y & 0x80) >> 3, x & 0x7f, y & 0x7f, buttons & 7, 0x10, 0x3f]
}
