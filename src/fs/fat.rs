//! FAT12 / FAT16 / FAT32 with long file names. Reading, plus adding new files and folders
//! ("Copy to USB"); existing files are never changed or deleted.
//!
//! What the bytes say when reading (whether a boot sector is FAT, the volume's geometry and
//! label, a folder's entries, where a chain of clusters goes) is worked out by the kernel's
//! part in Bravo, `parts/fat.bravo`, which exFAT shares; here the sectors are read and handed
//! over, and the writing is done. (Until 21 December 2026 the reading was this file's Rust;
//! `tools/bravotest fat` holds the Bravo against that.)

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::{le16, BlockDev, DirEntry, FsError, FsKind, VolumeIo};
use crate::parts::{Val, Value};

/// One of the FAT part's functions (None: it couldn't answer).
pub(super) fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask("fat", function, args)
}

/// The same asked with Bravo's own values and answering with them, for a folder's entries:
/// what's handed over and what comes back aren't made again on the way (the names stay
/// the texts the part made).
pub(super) fn ask_values(function: &str, args: Vec<Value>) -> Option<Value> {
    crate::parts::ask_values("fat", function, args)
}

/// The kernel's part that works out what's written (`src/parts/fatwrite.bravo`): records,
/// names, the FAT's entries, a fresh exFAT volume.
pub(super) fn write_ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask("fatwrite", function, args)
}

/// A folder's entries as the part gives them (`loc`: where an entry's records are, by the
/// first and last of them, for exFAT).
pub(super) fn entries(v: Value, loc: &dyn Fn(usize, usize) -> Vec<u64>) -> Vec<DirEntry> {
    v.into_items()
        .into_iter()
        .filter_map(|e| {
            let mut f = e.into_items();
            if f.len() < 8 {
                return None;
            }
            Some(DirEntry {
                name: core::mem::replace(&mut f[0], Value::Nothing).into_text(),
                is_dir: f[1].truth(),
                size: f[2].whole() as u64,
                first_cluster: f[3].whole() as u32,
                contiguous: f[5].truth(),
                loc: loc(f[6].whole() as usize, f[7].whole() as usize),
                mtime: f[4].whole() as u32,
            })
        })
        .collect()
}

/// Bytes of a volume's FAT from where cluster `c`'s entry is (`entry`: its place in the FAT,
/// `width` its bytes) to the end of that sector: what the part walks a chain through.
pub(super) fn fat_window(io: &mut VolumeIo, dev: &mut dyn BlockDev, base: u64, entry: u64, width: usize) -> Result<Vec<u8>, FsError> {
    let ss = io.sector as u64;
    let len = ((ss - (base + entry) % ss) as usize).max(width);
    let mut w = vec![0u8; len];
    if io.read_at(dev, base + entry, &mut w).is_err() {
        // (Just the entry, as it was read before, where the rest of its sector can't be.)
        w.truncate(width);
        io.read_at(dev, base + entry, &mut w)?;
    }
    Ok(w)
}

pub struct Fat {
    kind: FsKind,
    bps: u64,
    spc: u64,
    fat_start: u64,     // sector
    root_start: u64,    // sector (FAT12/16 fixed root directory)
    root_sectors: u64,  // FAT12/16
    data_start: u64,    // sector of cluster 2
    clusters: u32,
    root_cluster: u32,  // FAT32
    num_fats: u64,
    fat_size: u64,      // sectors per FAT copy
    /// Where to start looking for free clusters.
    hint: u32,
    /// FSInfo free count has been invalidated (FAT32) since mounting.
    fsinfo_cleared: bool,
    fsinfo_sector: u64,
    /// The cluster chain of the file last read in parts (videos), so each part doesn't
    /// walk the FAT from the start.
    chain_cache: Option<(u32, Vec<u32>)>,
}

/// Does this boot sector look like FAT (any variant)?
pub fn is_fat(b: &[u8]) -> bool {
    ask("is_fat", vec![Val::Bytes(b.to_vec())]).is_some_and(|v| v.truth())
}

impl Fat {
    pub fn mount(dev: &mut dyn BlockDev, start: u64, b: &[u8]) -> Option<(Fat, VolumeIo, String, u64)> {
        let g = ask("fat_geometry", vec![Val::Bytes(b.to_vec()), Val::Whole(dev.block_size() as i64)])?;
        if g == Val::Nothing {
            return None;
        }
        let w = |k: usize| g.field(k).whole() as u64;
        let kind = match w(0) {
            12 => FsKind::Fat12,
            16 => FsKind::Fat16,
            _ => FsKind::Fat32,
        };
        let fs = Fat {
            kind,
            bps: w(1),
            spc: w(2),
            fat_start: w(3),
            root_start: w(4),
            root_sectors: w(5),
            data_start: w(6),
            clusters: w(7) as u32,
            root_cluster: w(8) as u32,
            num_fats: w(9),
            fat_size: w(10),
            hint: 2,
            fsinfo_cleared: false,
            fsinfo_sector: w(11),
            chain_cache: None,
        };
        let mut io = VolumeIo::new(start, fs.bps as usize);
        // The label in the root directory wins over the (often stale) boot sector copy.
        let mut label = g.field(13).text();
        let root = DirEntry::dir(String::new(), fs.root_cluster());
        if let Ok(raw) = fs.dir_bytes(&mut io, dev, &root) {
            label = ask("fat_label", vec![Val::Text(label.clone()), Val::Bytes(raw)]).map_or(label, |l| l.text());
        }
        Some((fs, io, label, w(12)))
    }

    pub fn kind(&self) -> FsKind {
        self.kind
    }

    pub fn root_cluster(&self) -> u32 {
        self.root_cluster
    }

    fn cluster_bytes(&self) -> usize {
        (self.bps * self.spc) as usize
    }

    fn cluster_sector(&self, c: u32) -> u64 {
        self.data_start + (c as u64 - 2) * self.spc
    }

    /// The clusters of a chain, capped so a corrupt (looping) FAT can't hang us: walked by
    /// the part a sector of the FAT at a time.
    fn chain(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, first: u32, max: usize) -> Result<Vec<u32>, FsError> {
        let mut v = Vec::new();
        if first < 2 || first >= self.clusters + 2 {
            return Ok(v);
        }
        v.push(first);
        if v.len() > max {
            return Err(FsError::Corrupt);
        }
        let (kind, width) = match self.kind {
            FsKind::Fat32 => (32, 4),
            FsKind::Fat16 => (16, 2),
            _ => (12, 2),
        };
        let mut c = first;
        loop {
            let entry = match kind {
                32 => c as u64 * 4,
                16 => c as u64 * 2,
                _ => c as u64 + c as u64 / 2,
            };
            let window = fat_window(io, dev, self.fat_start * self.bps, entry, width)?;
            let room = max + 1 - v.len();
            let walk = ask("fat_walk", vec![Val::Bytes(window), Val::Whole(entry as i64), Val::Whole(kind), Val::Whole(self.clusters as i64), Val::Whole(c as i64), Val::Whole(room as i64)]).ok_or(FsError::Corrupt)?;
            let next = walk.field(0).wholes();
            v.extend(next.iter().map(|&n| n as u32));
            if v.len() > max {
                return Err(FsError::Corrupt);
            }
            if walk.field(1).truth() {
                return Ok(v);
            }
            match next.last() {
                Some(&n) => c = n as u32,
                None => return Err(FsError::Corrupt),
            }
        }
    }

    /// Read the given clusters, merging runs of consecutive clusters into big reads.
    fn read_clusters(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, chain: &[u32], out: &mut Vec<u8>) -> Result<(), FsError> {
        let cb = self.cluster_bytes();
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

    fn dir_bytes(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<u8>, FsError> {
        let mut out = Vec::new();
        if dir.first_cluster == 0 && self.kind != FsKind::Fat32 {
            out.resize((self.root_sectors * self.bps) as usize, 0);
            io.read_sectors(dev, self.root_start, &mut out)?;
        } else {
            let chain = self.chain(io, dev, dir.first_cluster, 65536 * 32 / self.cluster_bytes() + 1)?;
            self.read_clusters(io, dev, &chain, &mut out)?;
        }
        Ok(out)
    }

    pub fn list(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
        let raw = self.dir_bytes(io, dev, dir)?;
        let found = ask_values("fat_list", vec![Value::of_bytes(raw)]).ok_or(FsError::Corrupt)?;
        Ok(entries(found, &|_, _| Vec::new()))
    }

    pub fn read_file(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, f: &DirEntry) -> Result<Vec<u8>, FsError> {
        if f.size == 0 {
            return Ok(Vec::new());
        }
        let need = ((f.size + self.cluster_bytes() as u64 - 1) / self.cluster_bytes() as u64) as usize;
        let chain = self.chain(io, dev, f.first_cluster, need + 1)?;
        if chain.len() < need {
            return Err(FsError::Corrupt);
        }
        let mut out = Vec::with_capacity(need * self.cluster_bytes());
        self.read_clusters(io, dev, &chain[..need], &mut out)?;
        out.truncate(f.size as usize);
        Ok(out)
    }

    /// Part of a file (videos are read a piece at a time).
    pub fn read_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, f: &DirEntry, offset: u64, len: usize) -> Result<Vec<u8>, FsError> {
        let end = (offset + len as u64).min(f.size);
        if offset >= end {
            return Ok(Vec::new());
        }
        let cb = self.cluster_bytes() as u64;
        if !matches!(&self.chain_cache, Some((first, _)) if *first == f.first_cluster) {
            let need = ((f.size + cb - 1) / cb) as usize;
            let chain = self.chain(io, dev, f.first_cluster, need + 1)?;
            if chain.len() < need {
                return Err(FsError::Corrupt);
            }
            self.chain_cache = Some((f.first_cluster, chain));
        }
        let (c0, c1) = ((offset / cb) as usize, ((end + cb - 1) / cb) as usize);
        let chain = self.chain_cache.as_ref().map(|c| c.1[c0..c1].to_vec()).unwrap_or_default();
        let mut out = Vec::with_capacity(chain.len() * cb as usize);
        self.read_clusters(io, dev, &chain, &mut out)?;
        let s = (offset - c0 as u64 * cb) as usize;
        Ok(out[s..s + (end - offset) as usize].to_vec())
    }
}

// ---- writing (add-only) --------------------------------------------------------------
// (What the records and the FAT's entries say is worked out by the part `fatwrite`; here the
// sectors are read and written.)

/// A new name in a folder (its bytes), in one asking of the part: `Exists` if the folder's
/// list shows it already (small and capital ASCII letters the same); else the 8.3 short name
/// stored next to it, chosen among those the folder uses: (short name, needs long-name
/// entries, lowercase flags).
fn new_name(long: &str, folder: Vec<u8>) -> Result<([u8; 11], bool, u8), FsError> {
    let v = write_ask("fat_new_name", alloc::vec![Val::Bytes(folder), Val::Text(String::from(long))]).ok_or(FsError::Corrupt)?;
    if v.field(0).truth() {
        return Err(FsError::Exists);
    }
    let short = v.field(1);
    let sn: [u8; 11] = short.field(0).byte_list().try_into().map_err(|_| FsError::Corrupt)?;
    Ok((sn, short.field(1).truth(), short.field(2).whole() as u8))
}

/// Long-name entries (last piece first) followed by the short entry.
fn dir_entries(name: &str, sn: [u8; 11], lfn: bool, flags: u8, attr: u8, cluster: u32, size: u32) -> Result<Vec<[u8; 32]>, FsError> {
    let ts = crate::rtc::fat_timestamp();
    let args = alloc::vec![
        Val::Text(String::from(name)),
        Val::Bytes(sn.to_vec()),
        Val::Truth(lfn),
        Val::Whole(flags as i64),
        Val::Whole(attr as i64),
        Val::Whole(cluster as i64),
        Val::Whole(size as i64),
        Val::Whole(ts as i64),
    ];
    let b = write_ask("fat_records", args).ok_or(FsError::Corrupt)?.byte_list();
    if b.is_empty() || b.len() % 32 != 0 {
        return Err(FsError::Corrupt);
    }
    Ok(b.chunks_exact(32).map(|c| c.try_into().unwrap_or([0; 32])).collect())
}

impl Fat {
    fn eoc(&self) -> u32 {
        match self.kind {
            FsKind::Fat32 => 0x0FFF_FFFF,
            FsKind::Fat16 => 0xFFFF,
            _ => 0xFFF,
        }
    }

    /// Raw FAT entry (0 = free).
    fn fat_get(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, c: u32) -> Result<u32, FsError> {
        let base = self.fat_start * self.bps;
        Ok(match self.kind {
            FsKind::Fat32 => {
                let mut b = [0u8; 4];
                io.read_at(dev, base + c as u64 * 4, &mut b)?;
                u32::from_le_bytes(b) & 0x0FFF_FFFF
            }
            FsKind::Fat16 => {
                let mut b = [0u8; 2];
                io.read_at(dev, base + c as u64 * 2, &mut b)?;
                u16::from_le_bytes(b) as u32
            }
            _ => {
                let mut b = [0u8; 2];
                io.read_at(dev, base + c as u64 + c as u64 / 2, &mut b)?;
                let v = u16::from_le_bytes(b) as u32;
                if c & 1 == 1 {
                    v >> 4
                } else {
                    v & 0xFFF
                }
            }
        })
    }

    /// The FAT's kind as the part names it, and where cluster `c`'s entry is in the FAT.
    fn kind_number(&self) -> i64 {
        match self.kind {
            FsKind::Fat32 => 32,
            FsKind::Fat16 => 16,
            _ => 12,
        }
    }
    fn entry_off(&self, c: u32) -> u64 {
        match self.kind {
            FsKind::Fat32 => c as u64 * 4,
            FsKind::Fat16 => c as u64 * 2,
            _ => c as u64 + c as u64 / 2,
        }
    }

    /// A stretch of the FAT read from `start` with entries set (`sets`: cluster, value), as
    /// the part packs them.
    fn cells(&self, window: Vec<u8>, start: u64, sets: &[(u32, u32)]) -> Result<Vec<u8>, FsError> {
        let mut pairs = Vec::with_capacity(sets.len() * 2);
        for &(c, v) in sets {
            pairs.push(Val::Whole(c as i64));
            pairs.push(Val::Whole(v as i64));
        }
        let len = window.len();
        let out = write_ask("fat_cells", alloc::vec![Val::Bytes(window), Val::Whole(self.kind_number()), Val::Whole(start as i64), Val::List(pairs)]).ok_or(FsError::Corrupt)?.byte_list();
        if out.len() != len {
            return Err(FsError::Corrupt);
        }
        Ok(out)
    }

    /// Set a FAT entry in every copy of the FAT.
    fn fat_set(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, c: u32, v: u32) -> Result<(), FsError> {
        let at = self.entry_off(c);
        for k in 0..self.num_fats {
            let base = (self.fat_start + k * self.fat_size) * self.bps;
            // (A FAT16 entry is the whole two bytes: nothing of it kept.)
            let mut b = alloc::vec![0u8; if self.kind == FsKind::Fat32 { 4 } else { 2 }];
            if self.kind != FsKind::Fat16 {
                io.read_at(dev, base + at, &mut b)?;
            }
            let new = self.cells(b, at, &[(c, v)])?;
            io.write_at(dev, base + at, &new)?;
        }
        Ok(())
    }

    fn find_free(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, n: usize) -> Result<Vec<u32>, FsError> {
        let mut out = Vec::new();
        let end = self.clusters + 2;
        let start = self.hint.clamp(2, end - 1);
        let mut c = start;
        loop {
            if self.fat_get(io, dev, c)? == 0 {
                out.push(c);
                if out.len() == n {
                    self.hint = c + 1;
                    return Ok(out);
                }
            }
            c = if c + 1 >= end { 2 } else { c + 1 };
            if c == start {
                return Err(FsError::Full);
            }
        }
    }

    fn link(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, chain: &[u32]) -> Result<(), FsError> {
        let sets: Vec<(u32, u32)> = chain.iter().enumerate().map(|(i, &c)| (c, chain.get(i + 1).copied().unwrap_or(self.eoc()))).collect();
        self.fat_set_many(io, dev, sets)
    }

    /// Set many table entries: each window of the table is read, changed and written once
    /// (per FAT copy) instead of once per cluster.
    fn fat_set_many(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, mut sets: Vec<(u32, u32)>) -> Result<(), FsError> {
        sets.sort_by_key(|s| s.0);
        let entry_off = |c: u32| self.entry_off(c);
        const WINDOW: u64 = 128 * 1024;
        let mut i = 0;
        while i < sets.len() {
            let start = entry_off(sets[i].0) / self.bps * self.bps;
            let mut j = i;
            while j < sets.len() && entry_off(sets[j].0) + 4 <= start + WINDOW {
                j += 1;
            }
            let end = ((entry_off(sets[j - 1].0) + 4 + self.bps - 1) / self.bps * self.bps).min(self.fat_size * self.bps);
            for k in 0..self.num_fats {
                let base = (self.fat_start + k * self.fat_size) * self.bps;
                let mut buf = vec![0u8; (end - start) as usize];
                io.read_at(dev, base + start, &mut buf)?;
                let buf = self.cells(buf, start, &sets[i..j])?;
                io.write_at(dev, base + start, &buf)?;
            }
            i = j;
        }
        Ok(())
    }

    fn write_clusters(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, chain: &[u32], data: &[u8]) -> Result<(), FsError> {
        let cb = self.cluster_bytes();
        let mut i = 0;
        while i < chain.len() {
            // A run of consecutive clusters goes in one write (up to 1 MiB).
            let mut n = 1;
            while i + n < chain.len() && chain[i + n] == chain[i] + n as u32 && (n + 1) * cb <= 1024 * 1024 {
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

    /// The FSInfo free-space hint would be wrong after we allocate; mark it unknown.
    fn clear_fsinfo(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Result<(), FsError> {
        if self.kind == FsKind::Fat32 && !self.fsinfo_cleared && self.fsinfo_sector > 0 {
            let off = self.fsinfo_sector * self.bps;
            let mut sig = [0u8; 4];
            io.read_at(dev, off, &mut sig)?;
            if u32::from_le_bytes(sig) == 0x4161_5252 {
                io.write_at(dev, off + 488, &[0xFF; 8])?;
            }
            self.fsinfo_cleared = true;
        }
        Ok(())
    }

    /// Byte offset of directory record `i`, or None if past the end of a fixed root.
    fn record_offset(&self, dir: &DirEntry, chain: &[u32], i: usize) -> Option<u64> {
        if dir.first_cluster == 0 && self.kind != FsKind::Fat32 {
            let o = i as u64 * 32;
            return (o < self.root_sectors * self.bps).then(|| self.root_start * self.bps + o);
        }
        let cb = self.cluster_bytes();
        let byte = i * 32;
        chain.get(byte / cb).map(|&c| self.cluster_sector(c) * self.bps + (byte % cb) as u64)
    }

    fn dir_clusters(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<u32>, FsError> {
        if dir.first_cluster == 0 && self.kind != FsKind::Fat32 {
            return Ok(Vec::new());
        }
        self.chain(io, dev, dir.first_cluster, 65536 * 32 / self.cluster_bytes() + 1)
    }

    fn add_entries(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, ents: &[[u8; 32]]) -> Result<(), FsError> {
        for _ in 0..2 {
            let raw = self.dir_bytes(io, dev, dir)?;
            let chain = self.dir_clusters(io, dev, dir)?;
            let first = write_ask("free_run", alloc::vec![Val::Bytes(raw), Val::Whole(ents.len() as i64), Val::Truth(false)]).ok_or(FsError::Corrupt)?.whole();
            if first >= 0 {
                for (k, e) in ents.iter().enumerate() {
                    let off = self.record_offset(dir, &chain, first as usize + k).ok_or(FsError::Corrupt)?;
                    io.write_at(dev, off, e)?;
                }
                return Ok(());
            }
            // Full: add a cluster (impossible for the fixed FAT12/16 root folder).
            let last = *chain.last().ok_or(FsError::Full)?;
            let c = self.find_free(io, dev, 1)?[0];
            self.write_clusters(io, dev, &[c], &[])?;
            self.fat_set(io, dev, c, self.eoc())?;
            self.fat_set(io, dev, last, c)?;
        }
        Err(FsError::Full)
    }

    /// Add a new file (`data` = Some) or folder (None) to `dir`. Nothing existing is changed
    /// except that `dir` may grow.
    pub fn create(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, data: Option<&[u8]>) -> Result<DirEntry, FsError> {
        self.chain_cache = None; // the drive is changing
        if name.is_empty() || name.len() > 255 || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
            return Err(FsError::Exists);
        }
        let raw = self.dir_bytes(io, dev, dir)?;
        let (sn, lfn, flags) = new_name(name, raw)?;
        if data.map_or(false, |d| d.len() as u64 > u32::MAX as u64) {
            return Err(FsError::TooBig);
        }
        self.clear_fsinfo(io, dev)?;
        let cb = self.cluster_bytes();
        let (chain, size, attr) = match data {
            Some(d) => {
                let n = (d.len() + cb - 1) / cb;
                let chain = if n > 0 { self.find_free(io, dev, n)? } else { Vec::new() };
                // Data first, then the FAT chain, then the directory entry.
                self.write_clusters(io, dev, &chain, d)?;
                dev.flush()?;
                if !chain.is_empty() {
                    self.link(io, dev, &chain)?;
                }
                (chain, d.len() as u32, 0x20)
            }
            None => {
                let c = self.find_free(io, dev, 1)?[0];
                let parent = if dir.first_cluster == self.root_cluster && self.kind == FsKind::Fat32 { 0 } else { dir.first_cluster };
                let mut dot = [b' '; 11];
                dot[0] = b'.';
                let mut body = dir_entries(".", dot, false, 0, 0x10, c, 0)?;
                dot[1] = b'.';
                body.extend(dir_entries("..", dot, false, 0, 0x10, parent, 0)?);
                let bytes: Vec<u8> = body.concat();
                self.write_clusters(io, dev, &[c], &bytes)?;
                dev.flush()?;
                self.link(io, dev, &[c])?;
                (alloc::vec![c], 0, 0x10)
            }
        };
        dev.flush()?;
        let first = chain.first().copied().unwrap_or(0);
        self.add_entries(io, dev, dir, &dir_entries(name, sn, lfn, flags, attr, first, size)?)?;
        dev.flush()?;
        Ok(DirEntry { name: String::from(name), is_dir: data.is_none(), size: size as u64, first_cluster: first, contiguous: false, loc: Vec::new(), mtime: crate::rtc::fat_timestamp() })
    }

    /// Free space in bytes (scans the FAT).
    pub fn count_free(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Result<u64, FsError> {
        let mut free = 0u64;
        for c in 2..self.clusters + 2 {
            if self.fat_get(io, dev, c)? == 0 {
                free += 1;
            }
        }
        Ok(free * self.cluster_bytes() as u64)
    }
}

/// Replacing files in place (for updating Theos's boot files).
impl Fat {
    /// Byte offsets of a file's directory records: (long-name records, short record) and
    /// the short record itself.
    fn records(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, want: &str) -> Result<Option<(Vec<u64>, u64, [u8; 32])>, FsError> {
        let raw = self.dir_bytes(io, dev, dir)?;
        let chain = self.dir_clusters(io, dev, dir)?;
        let found = write_ask("fat_find", alloc::vec![Val::Bytes(raw), Val::Text(String::from(want))]).ok_or(FsError::Corrupt)?;
        let short = found.field(1).whole();
        if short < 0 {
            return Ok(None);
        }
        let mut offs = Vec::new();
        for k in found.field(0).wholes() {
            offs.push(self.record_offset(dir, &chain, k as usize).ok_or(FsError::Corrupt)?);
        }
        let at = self.record_offset(dir, &chain, short as usize).ok_or(FsError::Corrupt)?;
        let e: [u8; 32] = found.field(2).byte_list().try_into().map_err(|_| FsError::Corrupt)?;
        Ok(Some((offs, at, e)))
    }

    fn free_chain(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, first: u32) -> Result<(), FsError> {
        let chain = self.chain(io, dev, first, self.clusters as usize)?;
        if !chain.is_empty() {
            self.fat_set_many(io, dev, chain.into_iter().map(|c| (c, 0)).collect())?;
        }
        Ok(())
    }

    /// Delete a file (not a folder). Ok(false) if there's no such file.
    pub fn delete_file(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str) -> Result<bool, FsError> {
        self.chain_cache = None; // the drive is changing
        let Some((lfn, short, e)) = self.records(io, dev, dir, name)? else { return Ok(false) };
        if e[11] & 0x10 != 0 {
            return Err(FsError::Exists);
        }
        self.clear_fsinfo(io, dev)?;
        for o in lfn.iter().chain(core::iter::once(&short)) {
            io.write_at(dev, *o, &[0xE5])?;
        }
        dev.flush()?;
        let first = (le16(&e, 20) as u32) << 16 | le16(&e, 26) as u32;
        self.free_chain(io, dev, first)?;
        dev.flush()?;
        Ok(true)
    }

    /// Make file `target` use the data of file `source` (written beforehand), then remove
    /// `source`'s entry and `target`'s old data. The switch is one 32-byte record in one
    /// sector, so after a power cut either the old or the new data is there, never neither.
    pub fn swap_in(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, target: &str, source: &str) -> Result<(), FsError> {
        self.chain_cache = None; // the drive is changing
        let (_, t_short, t) = self.records(io, dev, dir, target)?.ok_or(FsError::Io)?;
        let (s_lfn, s_short, s) = self.records(io, dev, dir, source)?.ok_or(FsError::Io)?;
        self.clear_fsinfo(io, dev)?;
        let old_first = (le16(&t, 20) as u32) << 16 | le16(&t, 26) as u32;
        let mut new = t;
        new[20..22].copy_from_slice(&s[20..22]);
        new[26..28].copy_from_slice(&s[26..28]);
        new[28..32].copy_from_slice(&s[28..32]);
        io.write_at(dev, t_short, &new)?;
        dev.flush()?;
        for o in s_lfn.iter().chain(core::iter::once(&s_short)) {
            io.write_at(dev, *o, &[0xE5])?;
        }
        dev.flush()?;
        self.free_chain(io, dev, old_first)?;
        dev.flush()?;
        Ok(())
    }
}
