//! File systems on block devices: partition tables; FAT12/16/32 and exFAT, read and written
//! (Theos's own library partition is exFAT); ext2/3/4 (Linux), read and added to; NTFS
//! (Windows drives) and HFS+ (Macs), read only; ISO 9660 and UDF for discs.

pub mod part;
pub mod told;
pub mod bitlocker;
pub mod audiocd;

use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// Anything that can read whole blocks (a USB drive, an internal disk...).
/// Writing is opt-in: devices that don't implement it (USB drives) can never be written.
pub trait BlockDev {
    fn block_size(&self) -> usize;
    /// Read `buf.len() / block_size` blocks starting at `lba`.
    fn read_blocks(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), FsError>;
    /// Write `buf.len() / block_size` blocks starting at `lba`.
    fn write_blocks(&mut self, _lba: u64, _buf: &[u8]) -> Result<(), FsError> {
        Err(FsError::ReadOnly)
    }
    /// Make sure everything written so far is on stable storage.
    fn flush(&mut self) -> Result<(), FsError> {
        Ok(())
    }
    /// CD audio: `count` raw 2352-byte sectors from `lba` (CD drives only).
    fn read_audio(&mut self, _lba: u64, _count: usize, _buf: &mut [u8]) -> Result<(), FsError> {
        Err(FsError::Io)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsError {
    Io,
    Corrupt,
    TooBig,
    ReadOnly,
    Full,
    Exists,
    /// A name the drive can't keep: too long, or with a letter its file system doesn't have.
    Name,
    /// Kids mode: family files can't be changed or removed.
    Locked,
    /// Locked with BitLocker: its recovery key or password is needed.
    NeedsKey,
}

impl FsError {
    pub fn message(self) -> &'static str {
        match self {
            FsError::Io => "Couldn't read the drive",
            FsError::Corrupt => "The drive's file system looks damaged",
            FsError::TooBig => "File is too large",
            FsError::ReadOnly => "This drive is read-only",
            FsError::Full => "Theos storage is full",
            FsError::Exists => "A file with that name already exists",
            FsError::Name => "This drive can't keep that name (it's too long, or has one of \\ / : * ? \" < > | in it)",
            FsError::Locked => "Kids mode keeps the family's files as they are",
            FsError::NeedsKey => "This drive is locked with BitLocker",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsKind {
    Fat12,
    Fat16,
    Fat32,
    ExFat,
    /// CDs and DVDs (and .iso files).
    Iso9660,
    /// Discs with UDF only (no ISO 9660).
    Udf,
    /// An audio CD's tracks.
    AudioCd,
    /// Windows' own file system (read-only here).
    Ntfs,
    /// Linux's (read, and added to).
    Ext2,
    Ext3,
    Ext4,
    /// The Mac's "Mac OS Extended" (read-only here).
    HfsPlus,
    /// Locked with BitLocker (until it's unlocked: then it's what's inside).
    BitLocker,
}

impl FsKind {
    pub fn name(self) -> &'static str {
        match self {
            FsKind::Fat12 => "FAT12",
            FsKind::Fat16 => "FAT16",
            FsKind::Fat32 => "FAT32",
            FsKind::ExFat => "exFAT",
            FsKind::Iso9660 => "ISO 9660",
            FsKind::Udf => "UDF",
            FsKind::AudioCd => "Audio CD",
            FsKind::Ntfs => "NTFS",
            FsKind::Ext2 => "ext2",
            FsKind::Ext3 => "ext3",
            FsKind::Ext4 => "ext4",
            FsKind::HfsPlus => "HFS+",
            FsKind::BitLocker => "BitLocker (locked)",
        }
    }
}

/// A file or folder: its number on the volume (its first cluster, its inode...), and where it is
/// in the numbers of the part that reads the volume (nobody else reads them).
#[derive(Clone, Debug)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub first_cluster: u32,
    /// Volume byte offsets of this entry's directory records (exFAT; used to update/delete it).
    pub loc: Vec<u64>,
    /// Last-modified time, packed like FAT timestamps (0 if unknown). Theos never rewrites a
    /// file in place, so a changed file always has a new time.
    pub mtime: u32,
}

impl DirEntry {
    pub fn dir(name: String, first_cluster: u32) -> DirEntry {
        DirEntry { name, is_dir: true, size: 0, first_cluster, loc: Vec::new(), mtime: 0 }
    }
}

/// Largest file we'll load into memory.
pub const MAX_FILE: u64 = 128 * 1024 * 1024;

/// Sector-addressed access to one volume (partition) with a small cache.
pub struct VolumeIo {
    /// First device block of the volume.
    pub start: u64,
    /// File system sector size in bytes.
    pub sector: usize,
    cache: VecDeque<(u64, Vec<u8>)>,
    /// An unlocked BitLocker volume: read through its key (and never written).
    pub crypt: Option<alloc::sync::Arc<bitlocker::Key>>,
}

const CACHE_SECTORS: usize = 64;

impl VolumeIo {
    pub fn new(start: u64, sector: usize) -> Self {
        VolumeIo { start, sector, cache: VecDeque::new(), crypt: None }
    }

    /// Sectors from `first` into `buf`, decrypted if the volume is BitLocker's.
    fn raw(&self, dev: &mut dyn BlockDev, first: u64, buf: &mut [u8]) -> Result<(), FsError> {
        match &self.crypt {
            Some(k) => k.read(dev, self.start, first * self.sector as u64, buf),
            None => dev.read_blocks(self.dev_lba(dev, first), buf),
        }
    }

    fn dev_lba(&self, dev: &dyn BlockDev, sector: u64) -> u64 {
        self.start + sector * (self.sector / dev.block_size()) as u64
    }

    /// One sector through the cache (for FAT tables and directories).
    pub fn sector(&mut self, dev: &mut dyn BlockDev, n: u64) -> Result<&[u8], FsError> {
        if let Some(i) = self.cache.iter().position(|(s, _)| *s == n) {
            return Ok(&self.cache[i].1);
        }
        let mut buf = vec![0u8; self.sector];
        self.raw(dev, n, &mut buf)?;
        if self.cache.len() == CACHE_SECTORS {
            self.cache.pop_front();
        }
        self.cache.push_back((n, buf));
        Ok(&self.cache.back().unwrap().1)
    }

    /// Many consecutive sectors straight into `out`, bypassing the cache (file data).
    pub fn read_sectors(&mut self, dev: &mut dyn BlockDev, first: u64, out: &mut [u8]) -> Result<(), FsError> {
        self.raw(dev, first, out)
    }

    /// Write whole sectors (bypassing the cache, but dropping stale cached copies).
    pub fn write_sectors(&mut self, dev: &mut dyn BlockDev, first: u64, data: &[u8]) -> Result<(), FsError> {
        if self.crypt.is_some() {
            return Err(FsError::ReadOnly);
        }
        let n = (data.len() / self.sector) as u64;
        self.cache.retain(|(s, _)| *s < first || *s >= first + n);
        let lba = self.dev_lba(dev, first);
        dev.write_blocks(lba, data)
    }

    /// Write bytes at any offset (read-modify-write of the sectors involved).
    pub fn write_at(&mut self, dev: &mut dyn BlockDev, offset: u64, data: &[u8]) -> Result<(), FsError> {
        if self.crypt.is_some() {
            return Err(FsError::ReadOnly);
        }
        let ss = self.sector as u64;
        let mut done = 0;
        while done < data.len() {
            let pos = offset + done as u64;
            let n_sec = pos / ss;
            let within = (pos % ss) as usize;
            let mut sec = self.sector(dev, n_sec)?.to_vec();
            let n = (sec.len() - within).min(data.len() - done);
            sec[within..within + n].copy_from_slice(&data[done..done + n]);
            let lba = self.dev_lba(dev, n_sec);
            dev.write_blocks(lba, &sec)?;
            if let Some(i) = self.cache.iter().position(|(s, _)| *s == n_sec) {
                self.cache[i].1 = sec;
            }
            done += n;
        }
        Ok(())
    }
}

/// Result of a storage health check.
#[derive(Debug, Default, Clone)]
pub struct CheckReport {
    pub files: usize,
    pub folders: usize,
    /// Space marked in use that no file or folder owns (freed by a repair).
    pub leaked_bytes: u64,
    /// Clusters files use that weren't marked in use (marked by a repair).
    pub unmarked: usize,
    /// Things a repair can't safely fix automatically.
    pub problems: Vec<String>,
    pub repaired: bool,
}

impl CheckReport {
    pub fn healthy(&self) -> bool {
        self.leaked_bytes == 0 && self.unmarked == 0 && self.problems.is_empty()
    }
}

/// A file being added a piece at a time (Volume::begin_file): `len` bytes.
pub struct Pending {
    pub len: u64,
    inner: told::Pending,
}

pub enum FsImpl {
    /// One that's a part in Bravo from end to end: every one there is but audio CDs, and
    /// BitLocker's until it's unlocked.
    Told(told::Told),
    Audio(audiocd::AudioCd),
    /// A BitLocker volume not unlocked yet (and how many blocks it has).
    Locked(alloc::boxed::Box<bitlocker::Locked>, u64),
}

/// A mounted volume. Read-only unless `enable_writes` succeeded (Theos's exFAT library only).
pub struct Volume {
    pub kind: FsKind,
    pub label: String,
    pub size: u64,
    /// `enable_writes` has run (exFAT bitmap loaded).
    pub writes_ready: bool,
    io: VolumeIo,
    fs: FsImpl,
}

impl Volume {
    pub fn root(&self) -> DirEntry {
        match &self.fs {
            FsImpl::Told(t) => t.root(),
            FsImpl::Audio(_) | FsImpl::Locked(..) => DirEntry::dir(String::new(), 0),
        }
    }

    /// Why files can't be added to this volume, or None if they can (FAT, exFAT, and Linux
    /// drives put away properly). Whether the device itself can be written is the caller's
    /// matter.
    pub fn read_only_reason(&self) -> Option<&str> {
        if self.io.crypt.is_some() {
            return Some("Theos only reads BitLocker drives");
        }
        match &self.fs {
            FsImpl::Told(t) if self.is_linux() || self.is_fat() || self.kind == FsKind::ExFat => t.refusal(),
            FsImpl::Told(_) if self.kind == FsKind::Ntfs => Some("Theos only reads Windows (NTFS) drives"),
            FsImpl::Told(_) if self.kind == FsKind::HfsPlus => Some("Theos only reads Mac (HFS+) drives"),
            FsImpl::Told(_) | FsImpl::Audio(_) => Some("discs can't be written"),
            FsImpl::Locked(..) => Some("it's locked"),
        }
    }

    fn is_linux(&self) -> bool {
        matches!(self.kind, FsKind::Ext2 | FsKind::Ext3 | FsKind::Ext4)
    }
    fn is_fat(&self) -> bool {
        matches!(self.kind, FsKind::Fat12 | FsKind::Fat16 | FsKind::Fat32)
    }

    /// The volume, if it's one that may be written to now, and the time as it writes times.
    /// (exFAT's part says itself whether it's been made ready.)
    fn to_add(&mut self) -> Result<(&mut told::Told, &mut VolumeIo, u32), FsError> {
        let (linux, fat) = (self.is_linux(), self.is_fat() || self.kind == FsKind::ExFat);
        match &mut self.fs {
            FsImpl::Told(t) if fat || linux && self.writes_ready => Ok((t, &mut self.io, if linux { crate::rtc::unix_seconds() } else { crate::rtc::fat_timestamp() })),
            _ => Err(FsError::ReadOnly),
        }
    }

    /// The same, but only one of this kind.
    fn only(&mut self, kind: bool) -> Result<(&mut told::Told, &mut VolumeIo, u32), FsError> {
        if kind { self.to_add() } else { Err(FsError::ReadOnly) }
    }

    /// Prepare for writing (exFAT loads its allocation bitmap; the others need nothing).
    /// The device passed to write calls decides whether writing is actually possible.
    pub fn enable_writes(&mut self, dev: &mut dyn BlockDev) -> Result<(), FsError> {
        if let Some(why) = self.read_only_reason() {
            kprintln!("fs: not writing to \"{}\": {}", self.label, why);
            return Err(FsError::ReadOnly);
        }
        if let (FsImpl::Told(t), FsKind::ExFat) = (&mut self.fs, self.kind) {
            t.make_ready(&mut self.io, dev)?;
        }
        self.writes_ready = true;
        Ok(())
    }

    pub fn free_bytes(&self) -> u64 {
        match &self.fs {
            FsImpl::Told(t) if self.kind == FsKind::ExFat => t.free_known(),
            _ => 0,
        }
    }

    /// Free space, reading the allocation data if needed (may take a moment on big drives).
    pub fn count_free(&mut self, dev: &mut dyn BlockDev) -> Result<u64, FsError> {
        match &mut self.fs {
            FsImpl::Told(t) if self.kind == FsKind::ExFat => {
                if t.free_known() == 0 {
                    t.make_ready(&mut self.io, dev)?;
                }
                Ok(t.free_known())
            }
            FsImpl::Told(t) => t.free_bytes(&mut self.io, dev),
            _ => Ok(0),
        }
    }

    /// First device block of the volume.
    pub fn start(&self) -> u64 {
        self.io.start
    }

    /// Rename and/or move an entry (exFAT: Theos storage).
    pub fn relink(&mut self, dev: &mut dyn BlockDev, entry: &DirEntry, dest: &DirEntry, name: &str) -> Result<DirEntry, FsError> {
        let (t, io, now) = self.only(self.kind == FsKind::ExFat)?;
        t.relink(io, dev, entry, dest, name, now)
    }

    /// Delete a file or a whole folder (exFAT: Theos storage).
    pub fn delete_tree(&mut self, dev: &mut dyn BlockDev, entry: &DirEntry) -> Result<(), FsError> {
        let (t, io, _) = self.only(self.kind == FsKind::ExFat)?;
        t.delete(io, dev, entry, true)
    }

    /// Health check (exFAT); `repair` fixes what's safe to fix.
    pub fn check(&mut self, dev: &mut dyn BlockDev, repair: bool) -> Result<CheckReport, FsError> {
        let (t, io, _) = self.only(self.kind == FsKind::ExFat)?;
        t.check(io, dev, repair)
    }

    /// Find an entry by name (case-insensitive) in a directory.
    pub fn find(&mut self, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str) -> Result<Option<DirEntry>, FsError> {
        Ok(self.list(dev, dir)?.into_iter().find(|e| e.name.eq_ignore_ascii_case(name)))
    }

    pub fn create_file(&mut self, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, data: &[u8]) -> Result<DirEntry, FsError> {
        let (t, io, now) = self.to_add()?;
        t.create(io, dev, dir, name, Some(data), now)
    }

    pub fn mkdir(&mut self, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str) -> Result<DirEntry, FsError> {
        let (t, io, now) = self.to_add()?;
        t.create(io, dev, dir, name, None, now)
    }

    pub fn delete(&mut self, dev: &mut dyn BlockDev, entry: &DirEntry) -> Result<(), FsError> {
        let (t, io, _) = self.only(self.kind == FsKind::ExFat)?;
        t.delete(io, dev, entry, false)
    }

    pub fn list(&mut self, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
        let mut v = match &mut self.fs {
            FsImpl::Told(t) => t.list(&mut self.io, dev, dir)?,
            FsImpl::Locked(..) => return Err(FsError::NeedsKey),
            // Tracks in their order on the disc.
            FsImpl::Audio(a) => return Ok(a.list()),
        };
        // Folders first, then by name (case-insensitive, numbers in natural order).
        v.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| natural_cmp(&a.name, &b.name)));
        Ok(v)
    }

    pub fn read_file(&mut self, dev: &mut dyn BlockDev, file: &DirEntry) -> Result<Vec<u8>, FsError> {
        if file.size > MAX_FILE {
            return Err(FsError::TooBig);
        }
        match &mut self.fs {
            FsImpl::Told(t) => t.read_file(&mut self.io, dev, file),
            FsImpl::Locked(..) => Err(FsError::NeedsKey),
            FsImpl::Audio(a) => a.read_part(dev, file, 0, file.size as usize),
        }
    }
}

/// Open the volume that starts at device block `start` (`size_hint` blocks long), whatever it is.
pub fn mount(dev: &mut dyn BlockDev, start: u64, size_hint: u64) -> Option<Volume> {
    // Those that are a part in Bravo from end to end. (UDF last: a disc with ISO 9660 beside
    // it is read as that.)
    for (kind, name, disc) in [(FsKind::ExFat, "exfat", false), (FsKind::Fat32, "fatdrive", false), (FsKind::Ext4, "linux", false), (FsKind::Ntfs, "ntfs", false), (FsKind::HfsPlus, "mac", false), (FsKind::Iso9660, "iso", true), (FsKind::Udf, "udf", true)] {
        if told::is_its(name, disc, dev, start) {
            let (mut fs, mut io, label, size) = told::Told::mount(name, disc, dev, start, size_hint)?;
            // (Linux's three and FAT's three, and whether files can be added to this one.)
            if name == "linux" {
                if let Some(why) = fs.look_at_writing(&mut io, dev) {
                    kprintln!("ext4: \"{}\" is read only: {}", label, why);
                }
            }
            let kind = match (name, if matches!(name, "linux" | "fatdrive") { fs.kind(&mut io, dev) } else { 0 }) {
                ("linux", 2) => FsKind::Ext2,
                ("linux", 3) => FsKind::Ext3,
                (_, 12) => FsKind::Fat12,
                (_, 16) => FsKind::Fat16,
                _ => kind,
            };
            return Some(Volume { kind, label, size, writes_ready: false, io, fs: FsImpl::Told(fs) });
        }
    }
    None
}

/// An audio CD's tracks as a volume.
pub fn audio_volume(cd: audiocd::AudioCd) -> Volume {
    let label = if cd.album.is_empty() { String::from("Audio CD") } else { cd.album.clone() };
    let size = cd.tracks.iter().map(|t| t.sectors as u64 * audiocd::RAW as u64).sum();
    Volume { kind: FsKind::AudioCd, label, size, writes_ready: false, io: VolumeIo::new(0, 2048), fs: FsImpl::Audio(cd) }
}

/// Find and mount every readable volume on a device (a BitLocker one as locked, unless it
/// opens by itself).
pub fn probe(dev: &mut dyn BlockDev, total_blocks: u64) -> Vec<Volume> {
    let mut vols = Vec::new();
    for (start, len) in part::partitions(dev, total_blocks) {
        if let Some(v) = mount_any(dev, start, len) {
            vols.push(v);
        }
    }
    vols
}

/// `mount`, or a BitLocker volume: unlocked straight away when its protection is suspended
/// (a clear key), otherwise as a locked volume waiting for its key.
pub fn mount_any(dev: &mut dyn BlockDev, start: u64, len: u64) -> Option<Volume> {
    // (First: a BitLocker To Go drive looks like a small FAT volume to anything else.)
    let Some(locked) = bitlocker::detect(dev, start) else { return mount(dev, start, len) };
    if locked.has_clear_key() {
        if let Some(key) = locked.unlock(bitlocker::Secret::None) {
            if let Some(v) = mount_unlocked(dev, start, len, key) {
                return Some(v);
            }
        }
    }
    let size = locked.unusual.map_or(len * dev.block_size() as u64, |_| len * dev.block_size() as u64);
    Some(Volume { kind: FsKind::BitLocker, label: String::from("Locked drive"), size, writes_ready: false, io: VolumeIo::new(start, dev.block_size()), fs: FsImpl::Locked(alloc::boxed::Box::new(locked), len) })
}

/// Mount what's inside an unlocked BitLocker volume.
pub fn mount_unlocked(dev: &mut dyn BlockDev, start: u64, len: u64, key: bitlocker::Key) -> Option<Volume> {
    let key = alloc::sync::Arc::new(key);
    let mut d = bitlocker::Decrypting { dev, start, key: &key };
    let mut v = mount(&mut d, 0, len)?;
    v.io.start = start;
    v.io.crypt = Some(key.clone());
    kprintln!("bitlocker: inside, {} \"{}\" ({} bytes)", v.kind.name(), v.label, v.size);
    Some(v)
}

impl Volume {
    /// A BitLocker volume that's still locked.
    pub fn locked(&self) -> Option<&bitlocker::Locked> {
        match &self.fs {
            FsImpl::Locked(l, _) => Some(l),
            _ => None,
        }
    }

    /// Unlock a BitLocker volume (in place: it then reads as what's inside).
    pub fn unlock(&mut self, dev: &mut dyn BlockDev, secret: bitlocker::Secret) -> Result<(), FsError> {
        let FsImpl::Locked(l, len) = &self.fs else { return Ok(()) };
        if let Some(why) = l.unusual {
            kprintln!("bitlocker: not opened: {}", why);
            return Err(FsError::Corrupt);
        }
        let key = l.unlock(secret).ok_or(FsError::NeedsKey)?;
        let v = mount_unlocked(dev, self.io.start, *len, key).ok_or(FsError::Corrupt)?;
        *self = v;
        Ok(())
    }
}

/// "IMG_2.jpg" before "IMG_10.jpg"; case-insensitive.
pub fn natural_cmp(a: &str, b: &str) -> core::cmp::Ordering {
    use core::cmp::Ordering;
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n1: u64 = 0;
                while let Some(c) = x.peek().copied().filter(|c| c.is_ascii_digit()) {
                    n1 = n1.saturating_mul(10).saturating_add(c as u64 - '0' as u64);
                    x.next();
                }
                let mut n2: u64 = 0;
                while let Some(d) = y.peek().copied().filter(|c| c.is_ascii_digit()) {
                    n2 = n2.saturating_mul(10).saturating_add(d as u64 - '0' as u64);
                    y.next();
                }
                if n1 != n2 {
                    return n1.cmp(&n2);
                }
            }
            (Some(c), Some(d)) => {
                let (lc, ld) = (c.to_ascii_lowercase(), d.to_ascii_lowercase());
                if lc != ld {
                    return lc.cmp(&ld);
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Decode UTF-16LE code units, stopping at NUL / 0xFFFF padding.
pub fn utf16_name(units: &[u16]) -> String {
    let end = units.iter().position(|&u| u == 0 || u == 0xFFFF).unwrap_or(units.len());
    char::decode_utf16(units[..end].iter().copied()).map(|r| r.unwrap_or('?')).collect()
}

impl Volume {
    /// Start a big file written in pieces (exFAT only: Theos storage).
    /// Start adding a file of `len` bytes a piece at a time (exFAT and Linux drives):
    /// its space is taken now, its name added by `finish_file`.
    pub fn begin_file(&mut self, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, len: u64) -> Result<Pending, FsError> {
        let (t, io, now) = self.only(!self.is_fat())?;
        Ok(Pending { len, inner: t.begin(io, dev, dir, name, len, now)? })
    }
    /// Write `data` at `offset` (a whole number of pieces) of a file started with `begin_file`.
    pub fn write_part(&mut self, dev: &mut dyn BlockDev, p: &Pending, offset: u64, data: &[u8]) -> Result<(), FsError> {
        let (t, io, _) = self.to_add()?;
        t.write_part(io, dev, &p.inner, offset, data)
    }
    pub fn finish_file(&mut self, dev: &mut dyn BlockDev, p: Pending) -> Result<DirEntry, FsError> {
        let (t, io, now) = self.to_add()?;
        t.finish(io, dev, p.inner, now)
    }
    /// Write over part of a file where it already is on the disk (whole clusters; see
    /// `told::Told::overwrite_part`). Only on exFAT, which Theos storage is.
    #[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))] // (hibernation: PCs only so far)
    pub fn overwrite_part(&mut self, dev: &mut dyn BlockDev, file: &DirEntry, offset: u64, data: &[u8]) -> Result<(), FsError> {
        let (t, io, _) = self.only(self.kind == FsKind::ExFat)?;
        t.overwrite_part(io, dev, file, offset, data)
    }
    /// How big a cluster is on an exFAT volume (0: another kind).
    #[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))] // (hibernation: PCs only so far)
    pub fn cluster_bytes(&self) -> u64 {
        match &self.fs {
            FsImpl::Told(t) if self.kind == FsKind::ExFat => t.cluster_bytes(),
            _ => 0,
        }
    }
    /// Give back the space of a file started with `begin_file` that won't be finished.
    pub fn abort_file(&mut self, dev: &mut dyn BlockDev, p: Pending) -> Result<(), FsError> {
        let (t, io, _) = self.to_add()?;
        t.abort(io, dev, p.inner)
    }
}

impl Volume {
    /// A copy-protected DVD: don't offer its films as whole files (they'd only be noise).
    pub fn hide_dvd_titles(&mut self) {
        if let FsImpl::Told(t) = &mut self.fs {
            t.hide_titles();
        }
    }

    /// Part of a file.
    pub fn read_part(&mut self, dev: &mut dyn BlockDev, file: &DirEntry, offset: u64, len: usize) -> Result<Vec<u8>, FsError> {
        match &mut self.fs {
            FsImpl::Told(t) => t.read_part(&mut self.io, dev, file, offset, len),
            FsImpl::Locked(..) => Err(FsError::NeedsKey),
            FsImpl::Audio(a) => a.read_part(dev, file, offset, len),
        }
    }
}

impl Volume {
    /// FAT only: delete a file. Ok(false) if it isn't there.
    pub fn fat_delete(&mut self, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str) -> Result<bool, FsError> {
        let (t, io, _) = self.only(self.is_fat())?;
        t.delete_named(io, dev, dir, name)
    }
    /// FAT only: give `target` the contents of `source` and remove `source` (the switch is one
    /// record in one sector, so a power cut leaves the old or the new, never neither).
    pub fn fat_swap_in(&mut self, dev: &mut dyn BlockDev, dir: &DirEntry, target: &str, source: &str) -> Result<(), FsError> {
        let (t, io, _) = self.only(self.is_fat())?;
        t.swap_in(io, dev, dir, target, source)
    }
}
