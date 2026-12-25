//! The file systems as they are now, each one of the kernel's parts from end to end through
//! `src/fs/told.rs`, over bravotest's stand-in for `src/fs/mod.rs`: here with the faces their
//! Rust had, which the checks speak to.

pub use crate::fsshim::*;

/// FAT12, FAT16 and FAT32 (`parts/fatdrive.bravo`).
pub mod fat {
    use super::told::Told;
    use super::{BlockDev, DirEntry, FsError, FsKind, VolumeIo};

    pub struct Fat(Told, FsKind);

    pub fn is_fat(b: &[u8]) -> bool {
        crate::parts::ask_values("fatdrive", "is_fat", vec![crate::parts::Value::of_bytes(b.to_vec())]).is_some_and(|v| v.truth())
    }

    /// (An entry as it was: a FAT folder's have no places of their own.)
    fn as_was(e: DirEntry) -> DirEntry {
        DirEntry { loc: Vec::new(), ..e }
    }

    impl Fat {
        pub fn mount(dev: &mut dyn BlockDev, start: u64, _boot: &[u8]) -> Option<(Fat, VolumeIo, String, u64)> {
            Told::mount("fatdrive", false, dev, start, 0).map(|(mut f, mut i, l, s)| {
                let kind = match f.kind(&mut i, dev) {
                    12 => FsKind::Fat12,
                    16 => FsKind::Fat16,
                    _ => FsKind::Fat32,
                };
                (Fat(f, kind), i, l, s)
            })
        }
        pub fn kind(&self) -> FsKind {
            self.1
        }
        pub fn root_cluster(&self) -> u32 {
            self.0.root().first_cluster
        }
        pub fn list(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
            Ok(self.0.list(io, dev, dir)?.into_iter().map(as_was).collect())
        }
        pub fn read_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
            self.0.read_part(io, dev, file, at, len)
        }
        pub fn read_file(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry) -> Result<Vec<u8>, FsError> {
            self.0.read_file(io, dev, file)
        }
        pub fn count_free(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Result<u64, FsError> {
            self.0.free_bytes(io, dev)
        }
        pub fn create(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, data: Option<&[u8]>) -> Result<DirEntry, FsError> {
            self.0.create(io, dev, dir, name, data, crate::rtc::fat_timestamp()).map(as_was)
        }
        pub fn delete_file(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str) -> Result<bool, FsError> {
            self.0.delete_named(io, dev, dir, name)
        }
        pub fn swap_in(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, target: &str, source: &str) -> Result<(), FsError> {
            self.0.swap_in(io, dev, dir, target, source)
        }
    }
}

/// exFAT (`parts/exfat.bravo`).
pub mod exfat {
    use super::told::{Pending, Told};
    use super::{BlockDev, CheckReport, DirEntry, FsError, VolumeIo};

    pub use super::told::format;

    pub struct ExFat(Told);

    pub fn is_exfat(b: &[u8]) -> bool {
        crate::parts::ask_values("exfat", "is_exfat", vec![crate::parts::Value::of_bytes(b.to_vec())]).is_some_and(|v| v.truth())
    }

    /// (An entry as it was: whether its clusters are in a row by itself, where now it's the last
    /// number of its place. And the other way.)
    fn as_was(mut e: DirEntry) -> DirEntry {
        e.contiguous = e.loc.pop() == Some(1);
        e
    }
    fn as_is(e: &DirEntry) -> DirEntry {
        let mut e = e.clone();
        if !e.loc.is_empty() {
            e.loc.push(e.contiguous as u64);
        }
        e
    }

    impl ExFat {
        pub fn mount(dev: &mut dyn BlockDev, start: u64, _boot: &[u8]) -> Option<(ExFat, VolumeIo, String, u64)> {
            Told::mount("exfat", false, dev, start, 0).map(|(f, i, l, s)| (ExFat(f), i, l, s))
        }
        pub fn root_cluster(&self) -> u32 {
            self.0.root().first_cluster
        }
        pub fn cluster_bytes(&self) -> u64 {
            self.0.cluster_bytes()
        }
        pub fn enable_writes(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Result<(), FsError> {
            self.0.make_ready(io, dev)
        }
        pub fn free_bytes(&self) -> u64 {
            self.0.free_known()
        }
        pub fn list(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
            Ok(self.0.list(io, dev, &as_is(dir))?.into_iter().map(as_was).collect())
        }
        pub fn read_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
            self.0.read_part(io, dev, &as_is(file), at, len)
        }
        pub fn read_file(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry) -> Result<Vec<u8>, FsError> {
            self.0.read_file(io, dev, &as_is(file))
        }
        pub fn create(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, data: Option<&[u8]>) -> Result<DirEntry, FsError> {
            self.0.create(io, dev, &as_is(dir), name, data, crate::rtc::fat_timestamp()).map(as_was)
        }
        pub fn begin(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, len: u64) -> Result<Pending, FsError> {
            self.0.begin(io, dev, &as_is(dir), name, len, crate::rtc::fat_timestamp())
        }
        pub fn write_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: &Pending, offset: u64, data: &[u8]) -> Result<(), FsError> {
            self.0.write_part(io, dev, p, offset, data)
        }
        pub fn finish(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: Pending) -> Result<DirEntry, FsError> {
            self.0.finish(io, dev, p, crate::rtc::fat_timestamp()).map(as_was)
        }
        pub fn abort(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: Pending) -> Result<(), FsError> {
            self.0.abort(io, dev, p)
        }
        pub fn relink(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, e: &DirEntry, dest: &DirEntry, name: &str) -> Result<DirEntry, FsError> {
            self.0.relink(io, dev, &as_is(e), &as_is(dest), name, crate::rtc::fat_timestamp()).map(as_was)
        }
        pub fn delete(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, e: &DirEntry) -> Result<(), FsError> {
            self.0.delete(io, dev, &as_is(e), false)
        }
        pub fn delete_tree(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, e: &DirEntry) -> Result<(), FsError> {
            self.0.delete(io, dev, &as_is(e), true)
        }
        pub fn check(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, repair: bool) -> Result<CheckReport, FsError> {
            self.0.check(io, dev, repair)
        }
        pub fn overwrite_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry, offset: u64, data: &[u8]) -> Result<(), FsError> {
            self.0.overwrite_part(io, dev, &as_is(file), offset, data)
        }
    }
}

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
/// (`parts/linux.bravo`, likewise: reading and adding.)
pub mod ext4 {
    use super::told::{Pending, Told};
    use super::{BlockDev, DirEntry, FsError, VolumeIo};
    use std::cell::RefCell;

    pub struct Ext(pub(super) RefCell<Told>);

    /// A file being added a piece at a time, with its length beside it (as it had).
    pub struct Begun {
        pub len: u64,
        inner: Pending,
    }

    impl Ext {
        pub fn mount(dev: &mut dyn BlockDev, start: u64) -> Option<(Ext, VolumeIo, String, u64)> {
            Told::mount("linux", false, dev, start, 0).map(|(f, i, l, s)| (Ext(RefCell::new(f)), i, l, s))
        }
        pub fn version(&self) -> u8 {
            self.0.borrow().volume.field(0).and_then(|geo| geo.field(14)).map_or(0, |v| v.whole() as u8)
        }
        pub fn root(&self) -> DirEntry {
            self.0.borrow().root()
        }
        pub fn list(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
            self.0.get_mut().list(io, dev, dir)
        }
        pub fn read_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
            self.0.get_mut().read_part(io, dev, file, at, len)
        }
        pub fn read_file(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry) -> Result<Vec<u8>, FsError> {
            self.0.get_mut().read_file(io, dev, file)
        }
        pub fn free_bytes(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Result<u64, FsError> {
            self.0.get_mut().free_bytes(io, dev)
        }
        pub fn write_refusal(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Option<String> {
            self.0.get_mut().look_at_writing(io, dev).map(String::from)
        }
        pub fn create(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, data: Option<&[u8]>, now: u32) -> Result<DirEntry, FsError> {
            self.0.get_mut().create(io, dev, dir, name, data, now)
        }
        pub fn begin(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, len: u64, now: u32) -> Result<Begun, FsError> {
            self.0.get_mut().begin(io, dev, dir, name, len, now).map(|inner| Begun { len, inner })
        }
        pub fn write_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: &Begun, offset: u64, data: &[u8]) -> Result<(), FsError> {
            self.0.get_mut().write_part(io, dev, &p.inner, offset, data)
        }
        pub fn finish(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: Begun, now: u32) -> Result<DirEntry, FsError> {
            self.0.get_mut().finish(io, dev, p.inner, now)
        }
        pub fn abort(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: Begun) -> Result<(), FsError> {
            self.0.get_mut().abort(io, dev, p.inner)
        }
    }
}

/// What's inside `linux.bravo` (where a group's table is, an inode, a file's runs), asked by
/// itself for the tool, which holds each to the old reader's.
pub mod ext_probe {
    use super::ext4::Ext;
    use super::{BlockDev, FsError, VolumeIo};
    use crate::parts::{ask_values, run_changing, Value};

    type Run = (u64, u64, Option<u64>);

    fn geometry(fs: &Ext) -> Value {
        fs.0.borrow().volume.field(0).cloned().unwrap_or(Value::Nothing)
    }

    fn runs_of(v: &Value) -> Vec<Run> {
        v.items().chunks_exact(3).map(|r| (r[0].whole() as u64, r[1].whole() as u64, (r[2].whole() >= 0).then_some(r[2].whole() as u64))).collect()
    }

    /// (block, inode size, inodes and blocks to a group, first data block, descriptor's
    /// size, the features a reader must know, groups)
    #[allow(clippy::type_complexity)]
    pub fn sizes(fs: &Ext) -> (usize, usize, u32, u32, u64, usize, u32, u64) {
        let geo = geometry(fs);
        let n = |k: usize| geo.field(k).map_or(0, Value::whole) as u64;
        (n(0) as usize, n(1) as usize, n(2) as u32, n(3) as u32, n(4), n(5) as usize, n(6) as u32, n(9))
    }
    pub fn descriptor_place(fs: &Ext, g: u64) -> u64 {
        ask_values("linux", "descriptor_place", vec![geometry(fs), Value::Whole(g as i64)]).map_or(0, |v| v.whole() as u64)
    }
    pub fn inode_table(fs: &Ext, io: &mut VolumeIo, dev: &mut dyn BlockDev, g: u64) -> Result<u64, FsError> {
        let args = vec![geometry(fs), Value::Whole(g as i64)];
        fs.0.borrow_mut().said(io, dev, "table_of", args).map(|v| v.whole() as u64)
    }
    pub fn inode(fs: &Ext, io: &mut VolumeIo, dev: &mut dyn BlockDev, n: u32) -> Result<Vec<u8>, FsError> {
        let args = vec![geometry(fs), Value::Whole(n as i64)];
        fs.0.borrow_mut().said(io, dev, "inode_of", args).map(Value::into_bytes)
    }
    pub fn size_of(ino: &[u8]) -> u64 {
        ask_values("linux", "size_of", vec![Value::of_bytes(ino.to_vec())]).map_or(0, |v| v.whole() as u64)
    }
    pub fn runs(fs: &Ext, io: &mut VolumeIo, dev: &mut dyn BlockDev, ino: &[u8]) -> Result<Vec<Run>, FsError> {
        let args = vec![geometry(fs), Value::of_bytes(ino.to_vec())];
        fs.0.borrow_mut().said(io, dev, "runs_in", args).map(|v| runs_of(&v))
    }
    pub fn joined(out: &mut Vec<Run>, numbers: Vec<u8>, first: u64) -> Result<(), FsError> {
        struct NoDrive;
        impl bravotest::bravo::run::Host for NoDrive {
            fn show(&mut self, _: &str) {}
        }
        // (With bytes after them that aren't among those asked for.)
        let many = numbers.len() / 4;
        let numbers = [numbers, vec![0xAB; 9]].concat();
        let had = out.iter().flat_map(|r| [r.0 as i64, r.1 as i64, r.2.map_or(-1, |p| p as i64)]).map(Value::Whole).collect();
        let (said, changed) = run_changing("linux", "joined", vec![Value::of_items(had), Value::of_bytes(numbers), Value::Whole(many as i64), Value::Whole(first as i64)], &mut NoDrive);
        said.map_err(|_| FsError::Corrupt)?;
        *out = changed.first().map_or(Vec::new(), runs_of);
        Ok(())
    }
}

/// (And any file system that's a part in Bravo from end to end: CDs, DVDs, the Mac's.)
#[path = "../../../../src/fs/told.rs"]
pub mod told;
/// (And the partition tables, asking `parts/partitions.bravo`.)
#[path = "../../../../src/fs/part.rs"]
pub mod part;
/// BitLocker (`parts/bitlocker.bravo`).
#[path = "../../../../src/fs/bitlocker.rs"]
pub mod bitlocker;
/// Audio CDs (`parts/audiocd.bravo`).
#[path = "../../../../src/fs/audiocd.rs"]
pub mod audiocd;
