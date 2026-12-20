//! Bravo as Theos has it (src/bravo), built here without the standard library, as the
//! kernel and the apps build it: anything it used from `std` wouldn't get past this file.
//! With it, what its `game` sub-languages stand on: the game layer (src/game) and the
//! mathematics core (src/math).

#![no_std]

extern crate alloc;

#[allow(dead_code)]
#[path = "../../../src/math/mod.rs"]
pub mod math;
#[path = "../../../src/game/mod.rs"]
pub mod game;
#[path = "../../../src/bravo/mod.rs"]
pub mod bravo;
/// Theos's deflate packer and unpacker in Rust: what the first part of the kernel written in
/// Bravo (`tests/engine/inflate.bravo`) is held against.
#[allow(dead_code)]
#[path = "../../../src/flate.rs"]
pub mod flate;
/// Theos's EDID reader in Rust: what the kernel's EDID reader written in Bravo
/// (`src/parts/edid.bravo`) is held against.
#[allow(dead_code)]
#[path = "../../../src/edid.rs"]
pub mod edid;
