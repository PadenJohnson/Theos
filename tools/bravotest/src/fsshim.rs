//! A stand-in, on the host, for what `src/fs/mod.rs` gives the FAT and exFAT readers (the
//! block device, a folder's entry, the errors, the byte helpers and a volume's cached
//! sectors), so the reading in Rust as it was (`src/reference/fat.rs`, `exfat.rs`) and as it
//! is now (`src/fs/fat.rs`, `exfat.rs`, asking `parts/fat.bravo`) can run side by side.
//! Copied from `src/fs/mod.rs` (the volume cache without BitLocker).

#![allow(dead_code)]

use std::collections::VecDeque;

/// (The most of a file read whole, as `src/fs/mod.rs` has it.)
pub const MAX_FILE: u64 = 128 * 1024 * 1024;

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
    /// A name the drive can't keep.
    Name,
    /// Kids mode: family files can't be changed or removed.
    Locked,
    /// Locked with BitLocker: its recovery key or password is needed.
    NeedsKey,
}

/// Result of a storage health check (as `src/fs/mod.rs` has it).
#[derive(Debug, Default, Clone)]
pub struct CheckReport {
    pub files: usize,
    pub folders: usize,
    pub leaked_bytes: u64,
    pub unmarked: usize,
    pub problems: Vec<String>,
    pub repaired: bool,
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
    /// Linux's (read-only here).
    Ext2,
    Ext3,
    Ext4,
    /// The Mac's "Mac OS Extended" (read-only here).
    HfsPlus,
    /// Locked with BitLocker (until it's unlocked: then it's what's inside).
    BitLocker,
}

#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub first_cluster: u32,
    /// exFAT "NoFatChain": data is in consecutive clusters, the FAT isn't used.
    pub contiguous: bool,
    /// Volume byte offsets of this entry's directory records (exFAT; used to update/delete it).
    pub loc: Vec<u64>,
    /// Last-modified time, packed like FAT timestamps (0 if unknown). Theos never rewrites a
    /// file in place, so a changed file always has a new time.
    pub mtime: u32,
}

impl DirEntry {
    pub fn dir(name: String, first_cluster: u32) -> DirEntry {
        DirEntry { name, is_dir: true, size: 0, first_cluster, contiguous: false, loc: Vec::new(), mtime: 0 }
    }
}

pub fn le16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
pub fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
pub fn le64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// Decode UTF-16LE code units, stopping at NUL / 0xFFFF padding.
pub fn utf16_name(units: &[u16]) -> String {
    let end = units.iter().position(|&u| u == 0 || u == 0xFFFF).unwrap_or(units.len());
    char::decode_utf16(units[..end].iter().copied()).map(|r| r.unwrap_or('?')).collect()
}


/// Sector-addressed access to one volume with a small cache (as `src/fs/mod.rs`'s).
pub struct VolumeIo {
    pub start: u64,
    pub sector: usize,
    cache: VecDeque<(u64, Vec<u8>)>,
}

const CACHE_SECTORS: usize = 64;

impl VolumeIo {
    pub fn new(start: u64, sector: usize) -> Self {
        VolumeIo { start, sector, cache: VecDeque::new() }
    }

    fn raw(&self, dev: &mut dyn BlockDev, first: u64, buf: &mut [u8]) -> Result<(), FsError> {
        dev.read_blocks(self.dev_lba(dev, first), buf)
    }

    fn dev_lba(&self, dev: &dyn BlockDev, sector: u64) -> u64 {
        self.start + sector * (self.sector / dev.block_size()) as u64
    }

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

    pub fn read_at(&mut self, dev: &mut dyn BlockDev, offset: u64, out: &mut [u8]) -> Result<(), FsError> {
        let ss = self.sector as u64;
        let mut done = 0;
        while done < out.len() {
            let pos = offset + done as u64;
            let sec = self.sector(dev, pos / ss)?;
            let within = (pos % ss) as usize;
            let n = (sec.len() - within).min(out.len() - done);
            out[done..done + n].copy_from_slice(&sec[within..within + n]);
            done += n;
        }
        Ok(())
    }

    pub fn read_sectors(&mut self, dev: &mut dyn BlockDev, first: u64, out: &mut [u8]) -> Result<(), FsError> {
        self.raw(dev, first, out)
    }

    pub fn write_sectors(&mut self, dev: &mut dyn BlockDev, first: u64, data: &[u8]) -> Result<(), FsError> {
        let n = (data.len() / self.sector) as u64;
        self.cache.retain(|(s, _)| *s < first || *s >= first + n);
        let lba = self.dev_lba(dev, first);
        dev.write_blocks(lba, data)
    }

    pub fn write_at(&mut self, dev: &mut dyn BlockDev, offset: u64, data: &[u8]) -> Result<(), FsError> {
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

/// The first 2 KiB of a volume (where ext2/3/4 and HFS+ describe themselves).
pub fn head_2k(dev: &mut dyn BlockDev, start: u64) -> Option<Vec<u8>> {
    let bs = dev.block_size();
    let mut head = vec![0u8; 2048usize.div_ceil(bs) * bs];
    dev.read_blocks(start, &mut head).ok()?;
    Some(head)
}
