//! Bravo as Theos has it (src/bravo), built here without the standard library, as the
//! kernel and the apps build it: anything it used from `std` wouldn't get past this file.

#![no_std]

extern crate alloc;

#[path = "../../../src/bravo/mod.rs"]
pub mod bravo;
