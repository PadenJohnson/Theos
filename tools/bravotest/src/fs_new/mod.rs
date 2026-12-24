//! The FAT and exFAT readers as they are now (`src/fs/fat.rs`, `exfat.rs`, asking the kernel's
//! part `parts/fat.bravo`), over bravotest's stand-in for `src/fs/mod.rs`.

pub use crate::fsshim::*;
#[path = "../../../../src/fs/fat.rs"]
pub mod fat;
#[path = "../../../../src/fs/exfat.rs"]
pub mod exfat;
/// (And the NTFS reader as it is now, asking `parts/ntfs.bravo`.)
/// (`parts/ntfs.bravo` from end to end since 24 December 2026, through `told`: here with the
/// face it had, which the checks speak to.)
pub mod ntfs {
    use super::{told::Told, BlockDev, DirEntry, FsError, VolumeIo};
    pub struct Ntfs(Told);

    pub fn is_ntfs(b: &[u8]) -> bool {
        crate::parts::ask_values("ntfs", "is_ntfs", vec![crate::parts::Value::of_bytes(b.to_vec())]).is_some_and(|v| v.truth())
    }

    impl Ntfs {
        pub fn mount(dev: &mut dyn BlockDev, start: u64, _boot: &[u8]) -> Option<(Ntfs, VolumeIo, String, u64)> {
            Told::mount("ntfs", false, dev, start, 0).map(|(f, i, l, s)| (Ntfs(f), i, l, s))
        }
        pub fn root(&self) -> DirEntry {
            self.0.root()
        }
        pub fn list(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
            self.0.list(io, dev, dir)
        }
        pub fn read_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
            self.0.read_part(io, dev, file, at, len)
        }
        pub fn read_file(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry) -> Result<Vec<u8>, FsError> {
            self.0.read_file(io, dev, file)
        }
        pub fn free_bytes(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Result<u64, FsError> {
            self.0.free_bytes(io, dev)
        }
    }
}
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
