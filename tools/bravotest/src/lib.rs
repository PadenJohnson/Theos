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
