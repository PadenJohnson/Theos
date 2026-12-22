//! The FAT and exFAT readers as they are now (`src/fs/fat.rs`, `exfat.rs`, asking the kernel's
//! part `parts/fat.bravo`), over bravotest's stand-in for `src/fs/mod.rs`.

pub use crate::fsshim::*;
#[path = "../../../../src/fs/fat.rs"]
pub mod fat;
#[path = "../../../../src/fs/exfat.rs"]
pub mod exfat;
/// (And the NTFS reader as it is now, asking `parts/ntfs.bravo`.)
#[path = "../../../../src/fs/ntfs.rs"]
pub mod ntfs;
