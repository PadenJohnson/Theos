//! The films' and songs' readers, both ways, on the same kinds of thing (`src/media/kinds.rs`):
//! what stands for the Rust now (`told`, `src/media/told.rs`, asking the program in Bravo),
//! and the Rust that read each kind of file until 26 December 2026 (`reference/media`; AVI
//! until the 27th).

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
#[path = "../reference/media/avi.rs"]
pub mod avi;
#[path = "../reference/media/songs.rs"]
pub mod songs;
#[path = "../reference/media/flacfile.rs"]
pub mod flacfile;
#[path = "../reference/media/oggcaf.rs"]
pub mod oggcaf;
#[path = "../reference/media/streams.rs"]
pub mod streams;
