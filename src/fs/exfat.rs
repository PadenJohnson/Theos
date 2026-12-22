//! exFAT: read support for any drive, write support for Theos's own library partition,
//! and a formatter for setting that partition up.
//!
//! What the bytes say when reading (whether a boot sector is exFAT, the volume's geometry and
//! label, a folder's entry sets, where a chain of clusters goes) is worked out by the kernel's
//! part in Bravo, `parts/fat.bravo`; here the sectors are read and handed over. (Until 21
//! December 2026 that was this file's Rust; `tools/bravotest fat` holds the Bravo against it.)
//!
//! Writes are ordered so a power cut can't corrupt existing files: new data goes to free
//! clusters first, then the allocation bitmap / FAT are updated, and only then is the
//! directory entry written. An interrupted write at worst leaves a few clusters marked
//! used with nothing pointing at them.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::fat::{ask, ask_values, entries, fat_window};
use super::{le32, le64, BlockDev, DirEntry, FsError, VolumeIo};
use crate::parts::{Val, Value};

const FLAG_ALLOC: u8 = 0x01;
const FLAG_NOFATCHAIN: u8 = 0x02;

struct WriteState {
    bitmap: Vec<u8>,
    bitmap_chain: Vec<u32>,
    upcase: Vec<u16>,
    /// For every letter, the letters the up-case table turns into it (see `alike_of`).
    alike: Vec<(u16, u16, u8)>,
    /// Clusters of the up-case table (in use, but not reachable from any directory).
    upcase_chain: Vec<u32>,
    free: u64,
    hint: u32,
}

pub struct ExFat {
    sector_shift: u32,
    cluster_shift: u32, // sectors per cluster, as a shift
    fat_start: u64,     // sector
    heap_start: u64,    // sector of cluster 2
    clusters: u32,
    root_cluster: u32,
    rw: Option<WriteState>,
    /// Where the last walk along a fragmented file's cluster chain got to: (its first
    /// cluster, index, cluster there), so reading on from there doesn't start over.
    walked: Option<(u32, usize, u32)>,
}

pub fn is_exfat(b: &[u8]) -> bool {
    ask("is_exfat", vec![Val::Bytes(b.to_vec())]).is_some_and(|v| v.truth())
}

// exFAT checksums: rotate right by one, then add (modulo 2^16 / 2^32).

/// The part that works out what's written (`fat::write_ask`), asked for bytes.
fn write_bytes(function: &str, args: Vec<Val>) -> Result<Vec<u8>, FsError> {
    super::fat::write_ask(function, args).map(|v| v.byte_list()).ok_or(FsError::Corrupt)
}

/// Records of 32 bytes, one after another.
fn records_of(b: &[u8]) -> Result<Vec<[u8; 32]>, FsError> {
    if b.is_empty() || b.len() % 32 != 0 {
        return Err(FsError::Corrupt);
    }
    Ok(b.chunks_exact(32).map(|c| c.try_into().unwrap_or([0; 32])).collect())
}

/// A list of UTF-16 letters (or any whole numbers) as the part takes them.
fn units_val(units: &[u16]) -> Val {
    Val::List(units.iter().map(|&u| Val::Whole(u as i64)).collect())
}

/// An up-case table, from a volume's bytes (`Some`) or Theos's own of old (`None`: a-z to A-Z
/// of the first 128).
fn upcase_from(raw: Option<&[u8]>) -> Vec<u16> {
    let args = alloc::vec![Val::Bytes(raw.unwrap_or(&[]).to_vec()), Val::Truth(raw.is_some())];
    super::fat::write_ask("exfat_upcase", args).map_or_else(Vec::new, |v| v.wholes().iter().map(|&u| u as u16).collect())
}

/// For every letter (a UTF-16 unit), the letters an up-case table turns into it: the first
/// two, and how many there are (3 for more). A new name is looked for among the names whose
/// letters could be up-cased to its own, which this says without up-casing every name.
fn alike_of(upcase: &[u16]) -> Vec<(u16, u16, u8)> {
    let mut out = alloc::vec![(0u16, 0u16, 0u8); 0x1_0000];
    for u in 0..=0xFFFFu16 {
        let e = &mut out[upcase.get(u as usize).copied().unwrap_or(u) as usize];
        match e.2 {
            0 => e.0 = u,
            1 => e.1 = u,
            _ => {}
        }
        e.2 = (e.2 + 1).min(3);
    }
    out
}

impl ExFat {
    pub fn mount(dev: &mut dyn BlockDev, start: u64, b: &[u8]) -> Option<(ExFat, VolumeIo, String, u64)> {
        let g = ask("exfat_geometry", vec![Val::Bytes(b.to_vec()), Val::Whole(dev.block_size() as i64)])?;
        if g == Val::Nothing {
            return None;
        }
        let w = |k: usize| g.field(k).whole();
        let sector_shift = w(0) as u32;
        let fs = ExFat {
            sector_shift,
            cluster_shift: w(1) as u32,
            fat_start: w(2) as u64,
            heap_start: w(3) as u64,
            clusters: w(4) as u32,
            root_cluster: w(5) as u32,
            rw: None,
            walked: None,
        };
        let size = (w(6) as u64) << sector_shift;
        let mut io = VolumeIo::new(start, 1 << sector_shift);
        // Volume label lives in the root directory.
        let mut label = String::new();
        let root = DirEntry::dir(String::new(), fs.root_cluster);
        if let Ok((raw, _)) = fs.dir_bytes(&mut io, dev, &root) {
            label = ask("exfat_label", vec![Val::Bytes(raw)]).map_or(label, |l| l.text());
        }
        Some((fs, io, label, size))
    }

    pub fn root_cluster(&self) -> u32 {
        self.root_cluster
    }

    pub(crate) fn cluster_bytes(&self) -> u64 {
        1u64 << (self.sector_shift + self.cluster_shift)
    }

    fn cluster_sector(&self, c: u32) -> u64 {
        self.heap_start + ((c as u64 - 2) << self.cluster_shift)
    }

    /// Byte offset of a cluster within the volume.
    fn cluster_offset(&self, c: u32) -> u64 {
        self.cluster_sector(c) << self.sector_shift
    }

    fn valid(&self, c: u32) -> bool {
        c >= 2 && c < self.clusters + 2
    }

    fn fat_offset(&self, c: u32) -> u64 {
        (self.fat_start << self.sector_shift) + c as u64 * 4
    }

    /// The clusters after `c` in a chain, at most `room`, and whether it ended: walked by the
    /// part a sector of the FAT at a time.
    fn walk(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, c: u32, room: usize) -> Result<(Vec<u32>, bool), FsError> {
        let window = fat_window(io, dev, self.fat_start << self.sector_shift, c as u64 * 4, 4)?;
        let walk = ask("exfat_walk", vec![Val::Bytes(window), Val::Whole(c as i64 * 4), Val::Whole(self.clusters as i64), Val::Whole(c as i64), Val::Whole(room as i64)]).ok_or(FsError::Corrupt)?;
        let next: Vec<u32> = walk.field(0).wholes().into_iter().map(|n| n as u32).collect();
        let ended = walk.field(1).truth();
        if next.is_empty() && !ended {
            return Err(FsError::Corrupt);
        }
        Ok((next, ended))
    }

    fn chain(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, first: u32, contiguous: bool, count: usize) -> Result<Vec<u32>, FsError> {
        let mut v = Vec::new();
        if !self.valid(first) {
            return Ok(v);
        }
        if contiguous {
            if first as u64 + count as u64 > self.clusters as u64 + 2 {
                return Err(FsError::Corrupt);
            }
            return Ok((0..count as u32).map(|i| first + i).collect());
        }
        v.push(first);
        let mut c = first;
        while v.len() < count {
            let (next, ended) = self.walk(io, dev, c, count - v.len())?;
            v.extend_from_slice(&next);
            if ended {
                break;
            }
            c = *v.last().unwrap_or(&c);
        }
        Ok(v)
    }

    /// Clusters `from..to` of a fragmented file, walking on from the last walk when it was
    /// this file and not past `from`.
    fn chain_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, first: u32, from: usize, to: usize) -> Result<Vec<u32>, FsError> {
        let (mut k, mut c) = match self.walked {
            Some((f, k, c)) if f == first && k <= from => (k, c),
            _ => (0, first),
        };
        if !self.valid(c) {
            return Ok(Vec::new());
        }
        let mut v = Vec::with_capacity(to - from);
        if k >= from {
            if k == from {
                self.walked = Some((first, k, c));
            }
            v.push(c);
            if k + 1 >= to {
                return Ok(v);
            }
        }
        loop {
            let (next, ended) = self.walk(io, dev, c, to - 1 - k)?;
            for n in next {
                c = n;
                k += 1;
                if k >= from {
                    if k == from {
                        self.walked = Some((first, k, c));
                    }
                    v.push(c);
                    if k + 1 >= to {
                        return Ok(v);
                    }
                }
            }
            if ended {
                return Ok(v);
            }
        }
    }

    fn read_clusters(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, chain: &[u32], out: &mut Vec<u8>) -> Result<(), FsError> {
        let cb = self.cluster_bytes() as usize;
        // (Neighbouring clusters read together, up to what one USB command takes: each
        // disk's driver splits a read to its own size.)
        let max_run = (crate::msc::BIG_XFER / cb).max(1);
        let mut i = 0;
        while i < chain.len() {
            let mut n = 1;
            while i + n < chain.len() && chain[i + n] == chain[i] + n as u32 && n < max_run {
                n += 1;
            }
            let at = out.len();
            out.resize(at + n * cb, 0);
            io.read_sectors(dev, self.cluster_sector(chain[i]), &mut out[at..])?;
            i += n;
        }
        Ok(())
    }

    fn dir_chain(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<u32>, FsError> {
        let max = if dir.size > 0 {
            ((dir.size + self.cluster_bytes() - 1) / self.cluster_bytes()) as usize
        } else {
            (64 * 1024 * 1024 / self.cluster_bytes() as usize).max(1) // root: no recorded size
        };
        self.chain(io, dev, dir.first_cluster, dir.contiguous, max)
    }

    fn dir_bytes(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<(Vec<u8>, Vec<u32>), FsError> {
        let chain = self.dir_chain(io, dev, dir)?;
        let mut out = Vec::new();
        self.read_clusters(io, dev, &chain, &mut out)?;
        Ok((out, chain))
    }

    /// Volume byte offset of directory record `i` given the directory's cluster chain.
    fn record_offset(&self, chain: &[u32], i: usize) -> u64 {
        let cb = self.cluster_bytes() as usize;
        let byte = i * 32;
        self.cluster_offset(chain[byte / cb]) + (byte % cb) as u64
    }

    pub fn list(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
        let (raw, chain) = self.dir_bytes(io, dev, dir)?;
        let found = ask_values("exfat_list", vec![Value::of_bytes(raw)]).ok_or(FsError::Corrupt)?;
        Ok(entries(found, &|a, b| (a..=b).map(|k| self.record_offset(&chain, k)).collect()))
    }

    /// The folder's entries whose names might be the one with these up-cased letters: the
    /// part leaves out, from the records where they lie, every name of another length or with
    /// a letter the up-case table doesn't turn into the wanted one. (Which of the rest is the
    /// name, the caller says as it did of the whole list; a folder of thousands isn't listed
    /// for every new file.)
    fn like(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, up: &[u16]) -> Result<Vec<DirEntry>, FsError> {
        let (raw, chain) = self.dir_bytes(io, dev, dir)?;
        let (mut a, mut b) = (Vec::with_capacity(up.len()), Vec::with_capacity(up.len()));
        for &t in up {
            let (x, y) = match self.rw.as_ref().and_then(|w| w.alike.get(t as usize)) {
                Some(&(x, _, 1)) => (x as i64, x as i64),
                Some(&(x, y, 2)) => (x as i64, y as i64),
                _ => (-1, -1),
            };
            a.push(Value::Whole(x));
            b.push(Value::Whole(y));
        }
        let found = ask_values("exfat_like", vec![Value::of_bytes(raw), Value::of_items(a), Value::of_items(b)]).ok_or(FsError::Corrupt)?;
        Ok(entries(found, &|a, b| (a..=b).map(|k| self.record_offset(&chain, k)).collect()))
    }

    pub fn read_file(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, f: &DirEntry) -> Result<Vec<u8>, FsError> {
        if f.size == 0 {
            return Ok(Vec::new());
        }
        let cb = self.cluster_bytes();
        let need = ((f.size + cb - 1) / cb) as usize;
        let chain = self.chain(io, dev, f.first_cluster, f.contiguous, need)?;
        if chain.len() < need {
            return Err(FsError::Corrupt);
        }
        let mut out = Vec::with_capacity(need * cb as usize);
        self.read_clusters(io, dev, &chain, &mut out)?;
        out.truncate(f.size as usize);
        Ok(out)
    }

    /// Up to `len` bytes of a file from `offset` (big files are copied a piece at a time).
    pub fn read_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, f: &DirEntry, offset: u64, len: usize) -> Result<Vec<u8>, FsError> {
        let end = (offset + len as u64).min(f.size);
        if offset >= end {
            return Ok(Vec::new());
        }
        let cb = self.cluster_bytes();
        let first = (offset / cb) as usize;
        let last = ((end + cb - 1) / cb) as usize;
        // Only the clusters this part needs (a big file read near its end would otherwise
        // list every cluster from the start, each time).
        let part: Vec<u32> = if f.contiguous {
            if !self.valid(f.first_cluster) || f.first_cluster as u64 + last as u64 > self.clusters as u64 + 2 {
                return Err(FsError::Corrupt);
            }
            (first as u32..last as u32).map(|k| f.first_cluster + k).collect()
        } else {
            self.chain_part(io, dev, f.first_cluster, first, last)?
        };
        if part.len() < last - first {
            return Err(FsError::Corrupt);
        }
        let mut out = Vec::with_capacity((last - first) * cb as usize);
        self.read_clusters(io, dev, &part, &mut out)?;
        let skip = (offset - first as u64 * cb) as usize;
        Ok(out[skip..skip + (end - offset) as usize].to_vec())
    }

    /// Write `data` over part of a file's contents, where they already are on the disk: the
    /// file keeps its size and its place, and nothing but those sectors is written (no
    /// bookkeeping changes). `offset` and the length must be whole clusters. For a file
    /// that's kept to be written over (hibernation's).
    #[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))] // (hibernation: PCs only so far)
    pub fn overwrite_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, f: &DirEntry, offset: u64, data: &[u8]) -> Result<(), FsError> {
        let cb = self.cluster_bytes();
        let end = offset + data.len() as u64;
        if offset % cb != 0 || data.len() as u64 % cb != 0 || end > f.size.next_multiple_of(cb) {
            return Err(FsError::Io);
        }
        let (first, last) = ((offset / cb) as usize, (end / cb) as usize);
        let part: Vec<u32> = if f.contiguous {
            if !self.valid(f.first_cluster) || f.first_cluster as u64 + last as u64 > self.clusters as u64 + 2 {
                return Err(FsError::Corrupt);
            }
            (first as u32..last as u32).map(|k| f.first_cluster + k).collect()
        } else {
            self.chain_part(io, dev, f.first_cluster, first, last)?
        };
        if part.len() < last - first {
            return Err(FsError::Corrupt);
        }
        self.write_clusters(io, dev, &part, data)
    }

    // ---- writing ----------------------------------------------------------------------

    /// Load the allocation bitmap and up-case table so the volume can be modified.
    pub fn enable_writes(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Result<(), FsError> {
        let root = DirEntry::dir(String::new(), self.root_cluster);
        let (raw_root, root_chain) = self.dir_bytes(io, dev, &root)?;
        let mut bitmap_at = None;
        let mut upcase_at = None;
        for e in raw_root.chunks_exact(32) {
            match e[0] {
                0x00 => break,
                0x81 if e[1] & 1 == 0 => bitmap_at = Some((le32(e, 20), le64(e, 24))),
                0x82 => upcase_at = Some((le32(e, 20), le64(e, 24))),
                _ => {}
            }
        }
        let (bm_first, bm_len) = bitmap_at.ok_or(FsError::Corrupt)?;
        let need = (self.clusters as u64 + 7) / 8;
        if bm_len < need {
            return Err(FsError::Corrupt);
        }
        let cb = self.cluster_bytes();
        let bm_clusters = ((bm_len + cb - 1) / cb) as usize;
        let bitmap_chain = self.chain(io, dev, bm_first, false, bm_clusters)?;
        let mut bitmap = Vec::new();
        self.read_clusters(io, dev, &bitmap_chain, &mut bitmap)?;
        bitmap.truncate(need as usize);

        let mut upcase = upcase_from(None);
        let mut upcase_chain = Vec::new();
        if let Some((uc_first, uc_len)) = upcase_at {
            let n = ((uc_len + cb - 1) / cb) as usize;
            let chain = self.chain(io, dev, uc_first, false, n)?;
            upcase_chain = chain.clone();
            let mut raw = Vec::new();
            self.read_clusters(io, dev, &chain, &mut raw)?;
            raw.truncate(uc_len as usize);
            // Theos's old short table: written again whole (the same mapping, so every name's
            // hash stays right), so other computers accept it.
            let old: Vec<u8> = upcase_from(None).iter().flat_map(|c| c.to_le_bytes()).collect();
            if raw == old {
                let new = write_bytes("upcase_table", Vec::new())?;
                let new_sum = super::fat::write_ask("table_sum", alloc::vec![Val::Bytes(new.clone())]).ok_or(FsError::Corrupt)?.whole() as u32;
                let at = raw_root.chunks_exact(32).position(|e| e[0] == 0x82);
                if let (Some(i), true) = (at, new.len() as u64 <= cb) {
                    self.write_clusters(io, dev, &chain[..1], &new)?;
                    let mut e = [0u8; 32];
                    e.copy_from_slice(&raw_root[i * 32..i * 32 + 32]);
                    e[4..8].copy_from_slice(&new_sum.to_le_bytes());
                    e[24..32].copy_from_slice(&(new.len() as u64).to_le_bytes());
                    io.write_at(dev, self.record_offset(&root_chain, i), &e)?;
                    kprintln!("exfat: the up-case table written whole (it was Theos's old short one)");
                    raw = new;
                }
            }
            // Decoded (possibly compressed: 0xFFFF, n = "n identity entries").
            upcase = upcase_from(Some(&raw));
        }
        let used: u64 = (0..self.clusters as usize).filter(|&c| bitmap[c / 8] & (1 << (c % 8)) != 0).count() as u64;
        let alike = alike_of(&upcase);
        self.rw = Some(WriteState { bitmap, bitmap_chain, upcase, alike, upcase_chain, free: self.clusters as u64 - used, hint: 2 });
        Ok(())
    }

    pub fn free_bytes(&self) -> u64 {
        self.rw.as_ref().map(|w| w.free * self.cluster_bytes()).unwrap_or(0)
    }

    fn up(&self, c: u16) -> u16 {
        let w = self.rw.as_ref();
        w.and_then(|w| w.upcase.get(c as usize).copied()).unwrap_or(c)
    }

    fn is_used(w: &WriteState, c: u32) -> bool {
        let i = (c - 2) as usize;
        w.bitmap[i / 8] & (1 << (i % 8)) != 0
    }

    /// Find `n` free clusters, preferring one contiguous run. Doesn't mark them yet.
    fn find_free(&self, n: usize) -> Result<Vec<u32>, FsError> {
        let w = self.rw.as_ref().ok_or(FsError::ReadOnly)?;
        if (n as u64) > w.free {
            return Err(FsError::Full);
        }
        let end = self.clusters + 2;
        // Contiguous run, starting at the hint and wrapping once.
        let mut run_start = 0u32;
        let mut run = 0usize;
        for pass in 0..2 {
            let (from, to) = if pass == 0 { (w.hint, end) } else { (2, w.hint) };
            run = 0;
            for c in from..to {
                if Self::is_used(w, c) {
                    run = 0;
                } else {
                    if run == 0 {
                        run_start = c;
                    }
                    run += 1;
                    if run == n {
                        return Ok((run_start..run_start + n as u32).collect());
                    }
                }
            }
        }
        let _ = run;
        // Fragmented: any free clusters.
        let v: Vec<u32> = (2..end).filter(|&c| !Self::is_used(w, c)).take(n).collect();
        if v.len() < n {
            return Err(FsError::Full);
        }
        Ok(v)
    }

    /// Mark clusters used/free in memory and on disk.
    fn set_bits(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, clusters: &[u32], used: bool) -> Result<(), FsError> {
        let cb = self.cluster_bytes() as usize;
        let offsets: Vec<(usize, u64)> = {
            let w = self.rw.as_mut().ok_or(FsError::ReadOnly)?;
            let mut touched = Vec::new();
            for &c in clusters {
                let i = (c - 2) as usize;
                let was = w.bitmap[i / 8] & (1 << (i % 8)) != 0;
                if used {
                    w.bitmap[i / 8] |= 1 << (i % 8);
                } else {
                    w.bitmap[i / 8] &= !(1 << (i % 8));
                }
                if was != used {
                    if used {
                        w.free -= 1;
                    } else {
                        w.free += 1;
                    }
                }
                touched.push(i / 8);
                if used {
                    w.hint = c + 1;
                }
            }
            touched.sort_unstable();
            touched.dedup();
            touched.iter().map(|&b| (b, b as u64)).collect()
        };
        // Write each touched byte range (grouped into runs).
        let mut k = 0;
        while k < offsets.len() {
            let mut j = k;
            while j + 1 < offsets.len() && offsets[j + 1].0 == offsets[j].0 + 1 && (offsets[j + 1].0 % cb) != 0 {
                j += 1;
            }
            let (first, last) = (offsets[k].0, offsets[j].0);
            let (data, off) = {
                let w = self.rw.as_ref().unwrap();
                (w.bitmap[first..=last].to_vec(), self.cluster_offset(w.bitmap_chain[first / cb]) + (first % cb) as u64)
            };
            io.write_at(dev, off, &data)?;
            k = j + 1;
        }
        Ok(())
    }

    fn write_fat_chain(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, chain: &[u32]) -> Result<(), FsError> {
        for (i, &c) in chain.iter().enumerate() {
            let next = chain.get(i + 1).copied().unwrap_or(0xFFFF_FFFF);
            io.write_at(dev, self.fat_offset(c), &next.to_le_bytes())?;
        }
        Ok(())
    }

    /// Write data into the given clusters (padding the last one with zeros).
    fn write_clusters(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, chain: &[u32], data: &[u8]) -> Result<(), FsError> {
        let cb = self.cluster_bytes() as usize;
        let max_run = (64 * 1024 / cb).max(1);
        let mut i = 0;
        while i < chain.len() {
            let mut n = 1;
            while i + n < chain.len() && chain[i + n] == chain[i] + n as u32 && n < max_run {
                n += 1;
            }
            let from = (i * cb).min(data.len());
            let to = ((i + n) * cb).min(data.len());
            if to - from == n * cb {
                io.write_sectors(dev, self.cluster_sector(chain[i]), &data[from..to])?;
            } else {
                let mut buf = vec![0u8; n * cb];
                buf[..to - from].copy_from_slice(&data[from..to]);
                io.write_sectors(dev, self.cluster_sector(chain[i]), &buf)?;
            }
            i += n;
        }
        Ok(())
    }

    fn set_dirty(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dirty: bool) -> Result<(), FsError> {
        let mut f = [0u8; 2];
        io.read_at(dev, 106, &mut f)?;
        let v = u16::from_le_bytes(f);
        let v = if dirty { v | 2 } else { v & !2 };
        io.write_at(dev, 106, &v.to_le_bytes())
    }

    /// A new name's File, Stream and Name records, with its hash (by the volume's up-case
    /// table) and the set's checksum.
    fn entry_set(&self, units: &[u16], is_dir: bool, first: u32, len: u64, nofat: bool) -> Result<Vec<[u8; 32]>, FsError> {
        let up: Vec<u16> = units.iter().map(|&u| self.up(u)).collect();
        let ts = crate::rtc::fat_timestamp();
        let args = alloc::vec![units_val(units), units_val(&up), Val::Truth(is_dir), Val::Whole(first as i64), Val::Whole(len as i64), Val::Truth(nofat), Val::Whole(ts as i64)];
        records_of(&write_bytes("exfat_records", args)?)
    }

    /// A set's checksum written into its first record.
    fn fix_checksum(set: &mut [[u8; 32]]) -> Result<(), FsError> {
        let fixed = records_of(&write_bytes("exfat_checksum", alloc::vec![Val::Bytes(set.concat())])?)?;
        if fixed.len() != set.len() {
            return Err(FsError::Corrupt);
        }
        set.copy_from_slice(&fixed);
        Ok(())
    }

    /// Put an entry set into a directory, growing the directory if it's full.
    /// Returns the volume offsets of the written records.
    fn add_to_dir(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, set: &[[u8; 32]]) -> Result<Vec<u64>, FsError> {
        // The caller's copy may be stale (the folder may have grown since it was listed).
        let mut dir = self.refresh(io, dev, dir)?;
        for _attempt in 0..2 {
            let (raw, chain) = self.dir_bytes(io, dev, &dir)?;
            let first = super::fat::write_ask("free_run", alloc::vec![Val::Bytes(raw), Val::Whole(set.len() as i64), Val::Truth(true)]).ok_or(FsError::Corrupt)?.whole();
            if first >= 0 {
                let offs: Vec<u64> = (0..set.len()).map(|k| self.record_offset(&chain, first as usize + k)).collect();
                // Secondary entries first, the primary (0x85) last: the set only
                // becomes visible once it's complete.
                for k in (0..set.len()).rev() {
                    io.write_at(dev, offs[k], &set[k])?;
                }
                return Ok(offs);
            }
            dir = self.grow_dir(io, dev, &dir, &chain)?;
        }
        Err(FsError::Full)
    }

    /// Re-read a sub-directory's size and chain flag from its entry on disk.
    fn refresh(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<DirEntry, FsError> {
        let mut d = dir.clone();
        if let Some(&stream_at) = dir.loc.get(1) {
            let mut s = [0u8; 32];
            io.read_at(dev, stream_at, &mut s)?;
            if s[0] != 0xC0 {
                return Err(FsError::Corrupt);
            }
            d.contiguous = s[1] & FLAG_NOFATCHAIN != 0;
            d.first_cluster = le32(&s, 20);
            d.size = le64(&s, 24);
        }
        Ok(d)
    }

    /// Add one zeroed cluster to a directory. Returns the updated directory entry.
    fn grow_dir(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, chain: &[u32]) -> Result<DirEntry, FsError> {
        let last = *chain.last().ok_or(FsError::Corrupt)?;
        let want_next = last + 1;
        let next = {
            let w = self.rw.as_ref().ok_or(FsError::ReadOnly)?;
            if self.valid(want_next) && !Self::is_used(w, want_next) {
                want_next
            } else {
                self.find_free(1)?[0]
            }
        };
        let cb = self.cluster_bytes() as usize;
        self.write_clusters(io, dev, &[next], &vec![0u8; cb])?;
        self.set_bits(io, dev, &[next], true)?;
        let mut new_chain = chain.to_vec();
        new_chain.push(next);
        let still_contiguous = dir.contiguous && next == last + 1;
        if !still_contiguous {
            self.write_fat_chain(io, dev, &new_chain)?;
        }
        let mut d = dir.clone();
        d.contiguous = still_contiguous;
        if !dir.loc.is_empty() {
            // Sub-directory: update its size (and chain flag) in the parent.
            d.size = (new_chain.len() * cb) as u64;
            let mut set: Vec<[u8; 32]> = Vec::new();
            for &o in &dir.loc {
                let mut e = [0u8; 32];
                io.read_at(dev, o, &mut e)?;
                set.push(e);
            }
            set[1][1] = FLAG_ALLOC | if still_contiguous { FLAG_NOFATCHAIN } else { 0 };
            set[1][8..16].copy_from_slice(&d.size.to_le_bytes());
            set[1][24..32].copy_from_slice(&d.size.to_le_bytes());
            Self::fix_checksum(&mut set)?;
            for (k, &o) in dir.loc.iter().enumerate() {
                io.write_at(dev, o, &set[k])?;
            }
        }
        Ok(d)
    }

    /// Create a file (`data` = Some) or an empty folder (`data` = None) in `dir`.
    pub fn create(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, data: Option<&[u8]>) -> Result<DirEntry, FsError> {
        if self.rw.is_none() {
            return Err(FsError::ReadOnly);
        }
        let units: Vec<u16> = name.encode_utf16().collect();
        if units.is_empty() || units.len() > 255 || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
            return Err(FsError::Exists);
        }
        let up: Vec<u16> = units.iter().map(|&u| self.up(u)).collect();
        for e in self.like(io, dev, dir, &up)? {
            let other: Vec<u16> = e.name.encode_utf16().map(|u| self.up(u)).collect();
            if other == up {
                return Err(FsError::Exists);
            }
        }
        let cb = self.cluster_bytes();
        let is_dir = data.is_none();
        let len = match data {
            Some(d) => d.len() as u64,
            None => cb,
        };
        let n = ((len + cb - 1) / cb) as usize;
        self.set_dirty(io, dev, true)?;
        let chain = if n > 0 { self.find_free(n)? } else { Vec::new() };
        let contiguous = chain.windows(2).all(|w| w[1] == w[0] + 1);
        // 1. Data into free clusters.
        match data {
            Some(d) if n > 0 => self.write_clusters(io, dev, &chain, d)?,
            None => self.write_clusters(io, dev, &chain, &vec![0u8; cb as usize])?,
            _ => {}
        }
        dev.flush()?;
        // 2. Allocation.
        if n > 0 {
            self.set_bits(io, dev, &chain, true)?;
            if !contiguous {
                self.write_fat_chain(io, dev, &chain)?;
            }
        }
        dev.flush()?;
        // 3. Directory entry.
        let first = chain.first().copied().unwrap_or(0);
        let set = self.entry_set(&units, is_dir, first, len, n > 0 && contiguous)?;
        let loc = self.add_to_dir(io, dev, dir, &set)?;
        dev.flush()?;
        self.set_dirty(io, dev, false)?;
        dev.flush()?;
        Ok(DirEntry { name: String::from(name), is_dir, size: len, first_cluster: first, contiguous: n > 0 && contiguous, loc, mtime: crate::rtc::fat_timestamp() })
    }

    /// Start writing a big file in pieces: reserve its space now (marked in use so nothing
    /// else takes it); `write_part` fills it; `finish` adds it to the folder. If Theos stops
    /// part way, the reserved space shows up in the health check, which can free it.
    pub fn begin(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, len: u64) -> Result<Pending, FsError> {
        if self.rw.is_none() {
            return Err(FsError::ReadOnly);
        }
        let units: Vec<u16> = name.encode_utf16().collect();
        if units.is_empty() || units.len() > 255 || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
            return Err(FsError::Exists);
        }
        let up: Vec<u16> = units.iter().map(|&u| self.up(u)).collect();
        for e in self.like(io, dev, dir, &up)? {
            let other: Vec<u16> = e.name.encode_utf16().map(|u| self.up(u)).collect();
            if other == up {
                return Err(FsError::Exists);
            }
        }
        let cb = self.cluster_bytes();
        let n = ((len + cb - 1) / cb) as usize;
        let chain = if n > 0 { self.find_free(n)? } else { Vec::new() };
        self.set_dirty(io, dev, true)?;
        if n > 0 {
            self.set_bits(io, dev, &chain, true)?;
        }
        dev.flush()?;
        Ok(Pending { dir: dir.clone(), name: String::from(name), units, len, chain })
    }

    /// Write `data` at `offset` (a multiple of the piece size used, which must be a whole
    /// number of clusters) of a file started with `begin`.
    pub fn write_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: &Pending, offset: u64, data: &[u8]) -> Result<(), FsError> {
        let cb = self.cluster_bytes();
        if offset % cb != 0 || offset + data.len() as u64 > p.len {
            return Err(FsError::Io);
        }
        let first = (offset / cb) as usize;
        let count = ((data.len() as u64 + cb - 1) / cb) as usize;
        self.write_clusters(io, dev, &p.chain[first..first + count], data)
    }

    /// Add the finished file to its folder.
    pub fn finish(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: Pending) -> Result<DirEntry, FsError> {
        dev.flush()?;
        let contiguous = p.chain.windows(2).all(|w| w[1] == w[0] + 1);
        if !p.chain.is_empty() && !contiguous {
            self.write_fat_chain(io, dev, &p.chain)?;
        }
        dev.flush()?;
        let first = p.chain.first().copied().unwrap_or(0);
        let nofat = !p.chain.is_empty() && contiguous;
        let set = self.entry_set(&p.units, false, first, p.len, nofat)?;
        let loc = self.add_to_dir(io, dev, &p.dir, &set)?;
        dev.flush()?;
        self.set_dirty(io, dev, false)?;
        dev.flush()?;
        Ok(DirEntry { name: p.name, is_dir: false, size: p.len, first_cluster: first, contiguous: nofat, loc, mtime: crate::rtc::fat_timestamp() })
    }

    /// Give back the space of a file that won't be finished.
    pub fn abort(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: Pending) -> Result<(), FsError> {
        if !p.chain.is_empty() {
            self.set_bits(io, dev, &p.chain, false)?;
        }
        dev.flush()?;
        self.set_dirty(io, dev, false)?;
        dev.flush()
    }

    /// Rename and/or move an entry into `dest`, keeping its data where it is: a new
    /// directory entry set is written first, then the old one is hidden. (exFAT folders have
    /// no "." / ".." entries, so folders move the same way as files.)
    pub fn relink(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, e: &DirEntry, dest: &DirEntry, new_name: &str) -> Result<DirEntry, FsError> {
        if self.rw.is_none() {
            return Err(FsError::ReadOnly);
        }
        if e.loc.len() < 2 {
            return Err(FsError::Corrupt);
        }
        let units: Vec<u16> = new_name.encode_utf16().collect();
        if units.is_empty() || units.len() > 255 || new_name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
            return Err(FsError::Exists);
        }
        let up: Vec<u16> = units.iter().map(|&u| self.up(u)).collect();
        for other in self.like(io, dev, dest, &up)? {
            let o: Vec<u16> = other.name.encode_utf16().map(|u| self.up(u)).collect();
            // Renaming to a different case of the same name is fine.
            if o == up && other.loc != e.loc {
                return Err(FsError::Exists);
            }
        }
        // Read the current stream extension to keep the exact lengths.
        let mut s = [0u8; 32];
        io.read_at(dev, e.loc[1], &mut s)?;
        let len = le64(&s, 24);
        let valid = le64(&s, 8);
        self.set_dirty(io, dev, true)?;
        let mut set = self.entry_set(&units, e.is_dir, e.first_cluster, len, e.contiguous)?;
        set[1][1] = s[1]; // same allocation flags
        set[1][8..16].copy_from_slice(&valid.to_le_bytes());
        Self::fix_checksum(&mut set)?;
        let loc = self.add_to_dir(io, dev, dest, &set)?;
        dev.flush()?;
        for &o in &e.loc {
            let mut t = [0u8; 1];
            io.read_at(dev, o, &mut t)?;
            io.write_at(dev, o, &[t[0] & 0x7F])?;
        }
        dev.flush()?;
        self.set_dirty(io, dev, false)?;
        dev.flush()?;
        Ok(DirEntry { name: String::from(new_name), loc, ..e.clone() })
    }

    /// Delete a file, or a folder and everything in it.
    pub fn delete_tree(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, e: &DirEntry) -> Result<(), FsError> {
        if e.is_dir {
            for child in self.list(io, dev, e)? {
                self.delete_tree(io, dev, &child)?;
            }
        }
        self.delete(io, dev, e)
    }

    /// Check the volume: every cluster a file or folder uses must be marked in use, and
    /// clusters marked in use must belong to something. With `repair`, space nothing uses
    /// (left behind by a power cut mid-write) is freed and unmarked used space is marked.
    pub fn check(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, repair: bool) -> Result<CheckReport, FsError> {
        let (bitmap_chain, upcase_chain) = {
            let w = self.rw.as_ref().ok_or(FsError::ReadOnly)?;
            (w.bitmap_chain.clone(), w.upcase_chain.clone())
        };
        let n = self.clusters as usize + 2;
        let mut owner = alloc::vec![false; n];
        let mut rep = CheckReport::default();
        let cb = self.cluster_bytes();
        let mark = |c: u32, what: &str, rep: &mut CheckReport, owner: &mut Vec<bool>| {
            if (c as usize) < n {
                if owner[c as usize] && rep.problems.len() < 20 {
                    rep.problems.push(alloc::format!("{} shares space with another item", what));
                }
                owner[c as usize] = true;
            }
        };
        for &c in bitmap_chain.iter().chain(upcase_chain.iter()) {
            mark(c, "system data", &mut rep, &mut owner);
        }
        let root = DirEntry::dir(String::new(), self.root_cluster);
        for c in self.dir_chain(io, dev, &root)? {
            mark(c, "the top folder", &mut rep, &mut owner);
        }
        let mut stack = alloc::vec![root];
        while let Some(dir) = stack.pop() {
            for e in self.list(io, dev, &dir)? {
                let need = ((e.size + cb - 1) / cb) as usize;
                if need > 0 {
                    let chain = self.chain(io, dev, e.first_cluster, e.contiguous, need)?;
                    if chain.len() < need && rep.problems.len() < 20 {
                        rep.problems.push(alloc::format!("\"{}\" is shorter than it should be", e.name));
                    }
                    for c in chain {
                        mark(c, &e.name, &mut rep, &mut owner);
                    }
                }
                if e.is_dir {
                    rep.folders += 1;
                    stack.push(e);
                } else {
                    rep.files += 1;
                }
            }
        }
        let (mut leaked, mut unmarked) = (Vec::new(), Vec::new());
        {
            let w = self.rw.as_ref().unwrap();
            for c in 2..n as u32 {
                let used = Self::is_used(w, c);
                match (used, owner[c as usize]) {
                    (true, false) => leaked.push(c),
                    (false, true) => unmarked.push(c),
                    _ => {}
                }
            }
        }
        rep.leaked_bytes = leaked.len() as u64 * cb;
        rep.unmarked = unmarked.len();
        if repair && (!leaked.is_empty() || !unmarked.is_empty()) {
            self.set_dirty(io, dev, true)?;
            if !leaked.is_empty() {
                self.set_bits(io, dev, &leaked, false)?;
            }
            if !unmarked.is_empty() {
                self.set_bits(io, dev, &unmarked, true)?;
            }
            dev.flush()?;
            self.set_dirty(io, dev, false)?;
            dev.flush()?;
            rep.repaired = true;
        }
        Ok(rep)
    }

    /// Delete a file or empty folder.
    pub fn delete(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, e: &DirEntry) -> Result<(), FsError> {
        if self.rw.is_none() {
            return Err(FsError::ReadOnly);
        }
        if e.loc.is_empty() {
            return Err(FsError::Corrupt);
        }
        if e.is_dir && !self.list(io, dev, e)?.is_empty() {
            return Err(FsError::Exists);
        }
        self.set_dirty(io, dev, true)?;
        // Hide the entry first (clear the in-use bit of every record), then free its clusters.
        for &o in &e.loc {
            let mut t = [0u8; 1];
            io.read_at(dev, o, &mut t)?;
            io.write_at(dev, o, &[t[0] & 0x7F])?;
        }
        dev.flush()?;
        if e.size > 0 && self.valid(e.first_cluster) {
            let cb = self.cluster_bytes();
            let n = ((e.size + cb - 1) / cb) as usize;
            let chain = self.chain(io, dev, e.first_cluster, e.contiguous, n)?;
            self.set_bits(io, dev, &chain, false)?;
        }
        dev.flush()?;
        self.set_dirty(io, dev, false)?;
        dev.flush()
    }
}

/// Format `blocks` device blocks starting at `start` as an empty exFAT volume.
pub fn format(dev: &mut dyn BlockDev, start: u64, blocks: u64, label: &str, serial: u32) -> Result<(), FsError> {
    let bs = dev.block_size();
    // Where everything goes, and the bytes to write, from the part.
    let lu: Vec<u16> = label.encode_utf16().collect();
    let args = alloc::vec![Val::Whole(start as i64), Val::Whole(blocks as i64), Val::Whole(bs as i64), units_val(&lu), Val::Whole(serial as i64)];
    let l = super::fat::write_ask("exfat_layout", args).ok_or(FsError::Corrupt)?;
    let at = |k: usize| l.field(k).whole() as u64;
    let (fat_offset, fat_length, heap_offset, clusters, cluster_bytes, cluster_shift) = (at(0), at(1), at(2), at(3) as u32, at(4), at(5));
    let (bitmap_clusters, upcase_cluster, root_cluster) = (at(6), at(7) as u32, at(8) as u32);
    if clusters == 0 {
        return Err(FsError::Full);
    }
    let (fat, bitmap_head, root, region) = (l.field(9).byte_list(), l.field(10).byte_list(), l.field(12).byte_list(), l.field(13).byte_list());
    let mut upcase = l.field(11).byte_list();

    let mut io = VolumeIo::new(start, bs);
    let csec = |c: u32| heap_offset + ((c as u64 - 2) << cluster_shift);

    // FAT: zero it all, then chains for the three system structures.
    let zero = vec![0u8; 64 * 1024];
    let mut s = 0u64;
    while s < fat_length {
        let n = ((fat_length - s) as usize * bs).min(zero.len()) / bs;
        io.write_sectors(dev, fat_offset + s, &zero[..n * bs])?;
        s += n as u64;
    }
    io.write_at(dev, fat_offset * bs as u64, &fat)?;

    // Bitmap: zeroed, with the system structures' clusters marked.
    let mut bitmap = vec![0u8; (bitmap_clusters * cluster_bytes) as usize];
    bitmap[..bitmap_head.len()].copy_from_slice(&bitmap_head);
    for (k, chunk) in bitmap.chunks(64 * 1024).enumerate() {
        let sec = csec(2) + (k * 64 * 1024 / bs) as u64;
        io.write_sectors(dev, sec, chunk)?;
    }

    // Up-case table, then the root directory (label, bitmap, up-case entries).
    upcase.resize(cluster_bytes as usize, 0);
    io.write_sectors(dev, csec(upcase_cluster), &upcase)?;
    io.write_sectors(dev, csec(root_cluster), &root)?;

    // Boot regions (main at sector 0, backup at 12), written last.
    io.write_sectors(dev, 12, &region)?;
    io.write_sectors(dev, 0, &region)?;
    dev.flush()?;
    kprintln!("exfat: formatted {} clusters of {} KiB, label \"{}\"", clusters, cluster_bytes / 1024, label);
    Ok(())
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

/// A big file being written in pieces (see `ExFat::begin`).
pub struct Pending {
    dir: DirEntry,
    name: String,
    units: Vec<u16>,
    pub len: u64,
    chain: Vec<u32>,
}
