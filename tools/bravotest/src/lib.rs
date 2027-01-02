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
/// What Theos and its apps agree on (`src/appabi.rs`), for the values handed to the kernel's
/// parts in Bravo (`appabi::bravo_values`), which the host tools' stand-in for the kernel's parts
/// (`src/host_parts.rs`) takes as the kernel does.
#[allow(dead_code)]
#[path = "../../../src/appabi.rs"]
pub mod appabi;
/// How Theos goes into its parts that stand alone (`src/alone.rs`), and the one the kernel's
/// memory rests on (`src/parts/heap.bravo`, by `src/bigheap.rs`), which `bravotest heap` holds to
/// the Rust it was.
#[path = "../../../src/alone.rs"]
pub mod alone;
#[path = "../../../src/bigheap.rs"]
pub mod bigheap;
/// What a part is asked to see that it still does what it did (`src/questions.rs`), as the
/// kernel asks it of a part changed on the computer it runs on.
#[allow(dead_code)]
#[path = "../../../src/questions.rs"]
pub mod questions;
/// The made-up world a program is tried in (`src/pretend.rs`): the language's own tests and the
/// programs Theos ships, here as on the computer Theos runs on.
#[allow(dead_code)]
#[path = "../../../src/pretend.rs"]
pub mod pretend;
