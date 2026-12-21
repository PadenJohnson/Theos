//! The FAT and exFAT readers in Rust as they were until 21 December 2026
//! (`src/reference/fat.rs`, `exfat.rs`), over bravotest's stand-in for `src/fs/mod.rs`.

pub use crate::fsshim::*;
#[path = "../reference/fat.rs"]
pub mod fat;
#[path = "../reference/exfat.rs"]
pub mod exfat;
