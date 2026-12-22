//! The FAT and exFAT readers in Rust as they were until 21 December 2026
//! (`src/reference/fat.rs`, `exfat.rs`), over bravotest's stand-in for `src/fs/mod.rs`.

pub use crate::fsshim::*;
#[path = "../reference/fat.rs"]
pub mod fat;
#[path = "../reference/exfat.rs"]
pub mod exfat;
/// (And the NTFS reader in Rust as it was until 22 December 2026, `src/reference/ntfs.rs`.)
#[path = "../reference/ntfs.rs"]
pub mod ntfs;
