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
/// (And the ext2/3/4 reader in Rust as it was until 22 December 2026, `src/reference/ext4.rs`.)
#[path = "../reference/ext4.rs"]
pub mod ext4;
/// (And the ext2/3/4 writer in Rust as it was on 22 December 2026, `src/reference/ext4w.rs`.)
#[path = "../reference/ext4w.rs"]
pub mod ext4w;
/// (And the CD, DVD and Mac readers in Rust as they were until 23 December 2026.)
#[path = "../reference/iso.rs"]
pub mod iso;
#[path = "../reference/udf.rs"]
pub mod udf;
#[path = "../reference/hfsplus.rs"]
pub mod hfsplus;
#[path = "../reference/hfs_tables.rs"]
mod hfs_tables;
#[path = "../reference/part.rs"]
pub mod part;
/// (And BitLocker's reader in Rust as it was until 25 December 2026.)
#[path = "../reference/bitlocker.rs"]
pub mod bitlocker;
/// (And audio CDs as they were until 25 December 2026.)
#[path = "../reference/audiocd.rs"]
pub mod audiocd;
/// (The pairs of characters the Mac's names have put together.)
pub fn composed() -> &'static [(u16, u16, u16)] {
    &hfs_tables::COMPOSE
}
