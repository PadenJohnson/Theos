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
/// (And the ext2/3/4 reader as it is now, asking `parts/ext.bravo`.)
#[path = "../../../../src/fs/ext4.rs"]
pub mod ext4;
/// (And the ext2/3/4 writer as it is now.)
#[path = "../../../../src/fs/ext4w.rs"]
pub mod ext4w;

/// The ext reader's own functions that only the rest of the file systems may call, opened
/// to the tool (which holds each to the old reader's): from here, inside `fs_new`, they can
/// be called.
pub mod ext_probe {
    use super::ext4::Ext;
    use super::{BlockDev, FsError, VolumeIo};

    /// (block, inode size, inodes and blocks to a group, first data block, descriptor's
    /// size, the features a reader must know, groups)
    #[allow(clippy::type_complexity)]
    pub fn sizes(fs: &Ext) -> (usize, usize, u32, u32, u64, usize, u32, u64) {
        (fs.block, fs.inode_size, fs.inodes_per_group, fs.blocks_per_group, fs.first_data_block, fs.desc_size, fs.incompat, fs.groups)
    }
    pub fn inode_table(fs: &Ext, io: &mut VolumeIo, dev: &mut dyn BlockDev, g: u64) -> Result<u64, FsError> {
        fs.inode_table(io, dev, g)
    }
    pub fn inode(fs: &Ext, io: &mut VolumeIo, dev: &mut dyn BlockDev, n: u32) -> Result<Vec<u8>, FsError> {
        fs.inode(io, dev, n)
    }
    pub fn size_of(ino: &[u8]) -> u64 {
        Ext::size_of(ino)
    }
    pub fn runs(fs: &Ext, io: &mut VolumeIo, dev: &mut dyn BlockDev, ino: &[u8]) -> Result<Vec<(u64, u64, Option<u64>)>, FsError> {
        fs.runs(io, dev, ino)
    }
    pub fn joined(out: &mut Vec<(u64, u64, Option<u64>)>, numbers: Vec<u8>, first: u64) -> Result<(), FsError> {
        Ext::joined(out, numbers, first)
    }
}

/// (And any file system that's a part in Bravo from end to end: CDs, DVDs, the Mac's.)
#[path = "../../../../src/fs/told.rs"]
pub mod told;
/// (And the partition tables, asking `parts/partitions.bravo`.)
#[path = "../../../../src/fs/part.rs"]
pub mod part;
