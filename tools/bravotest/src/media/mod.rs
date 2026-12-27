//! The films' and songs' readers, both ways, on the same kinds of thing (`src/media/kinds.rs`):
//! what stands for the Rust now (`told`, `src/media/told.rs`, asking the program in Bravo),
//! and the Rust that read each kind of file until 26 December 2026 (`reference/media`).

#![allow(dead_code)]

#[path = "../../../../src/media/kinds.rs"]
mod kinds;
pub use kinds::*;
#[path = "../../../../src/media/told.rs"]
pub mod told;
#[path = "../reference/media/mp4.rs"]
pub mod mp4;
#[path = "../reference/media/mkv.rs"]
pub mod mkv;
// (The AVI reader, Rust still: what a film's pictures are by their Windows header is its to say,
// for both ways.)
#[path = "../../../../src/media/avi.rs"]
pub mod avi;
