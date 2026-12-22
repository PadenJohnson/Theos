//! Writing to ext2/3/4, add-only: new files and folders are added to a Linux drive (Files'
//! "Copy to"); nothing that's there is changed or deleted, as with every drive Theos writes
//! to that isn't its own.
//!
//! Only on a volume that was put away properly (its journal empty, nothing to recover) and
//! uses nothing Theos doesn't keep right (quotas, bigalloc, snapshots...). While adding, the
//! volume is marked "not clean" and marked clean again at the end, so if the power goes in
//! between, Linux checks it before using it. Everything Linux checks is kept: the bitmaps and
//! the counts of free blocks and inodes, and with "metadata_csum" every checksum (inodes,
//! bitmaps, group descriptors, folder blocks, extent blocks, the superblock). Groups never
//! used yet ("uninit") get their bitmaps made as the kernel makes them.
//!
//! A file's blocks are taken in as few runs as there are, as extents (ext4: four in the inode,
//! or a leaf block of up to 340) or block maps (ext2/3). A name goes into the folder's first
//! block with room, or a new block at its end; in a big folder with an index (an "htree"),
//! into the block the index says, split in two by hash when it's full as Linux does (the
//! index gets a second level when its root fills). Where the name will go is worked out
//! before anything is taken, so a folder Theos can't add to is refused with nothing changed.
//! Owner and group are the folder's, so the files belong to whoever owns the drive's folders.
//!
//! What's written is worked out by the kernel's part in Bravo, `parts/extwrite.bravo`
//! (since 22 December 2026): the superblock's counts, marks and checksum, the groups'
//! descriptors, the bitmaps searched and marked, a new inode with its extents or block
//! maps, a folder's blocks with a name put in or split by hash, the index's blocks and its
//! hashes. Here: the blocks read and written, in the order they were, and what's asked of
//! the part between.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::ext4::Ext;
use super::{BlockDev, DirEntry, FsError, VolumeIo};
use crate::parts::Value;

const EXTENTS: u32 = 0x40;
const FILETYPE: u32 = 0x2;

/// The kernel's part that works out what's written to an ext2/3/4 volume
/// (`src/parts/extwrite.bravo`), asked with Bravo's own values. Where it can't answer (it
/// was handed something that makes no sense), the volume is taken as damaged.
fn said(function: &str, args: Vec<Value>) -> Result<Value, FsError> {
    crate::parts::ask_values("extwrite", function, args).ok_or(FsError::Corrupt)
}

fn bytes(b: &[u8]) -> Value {
    Value::of_bytes(b.to_vec())
}

fn whole(n: u64) -> Value {
    Value::Whole(n as i64)
}

/// The `n`th field of a record the part gave, as a number or a truth; and a field's bytes
/// taken out of a record's fields.
fn number(v: &Value, n: usize) -> u64 {
    v.field(n).map_or(0, Value::whole) as u64
}
fn truth(v: &Value, n: usize) -> bool {
    v.field(n).is_some_and(Value::truth)
}
fn take(fields: &mut [Value], n: usize) -> Vec<u8> {
    fields.get_mut(n).map_or(Vec::new(), |v| core::mem::replace(v, Value::Nothing).into_bytes())
}

/// Runs of blocks (the first, how many) as the part takes and gives them: two numbers each.
fn runs_value(runs: &[(u64, u64)]) -> Value {
    Value::of_items(runs.iter().flat_map(|&(at, len)| [whole(at), whole(len)]).collect())
}

/// What's needed while adding: the superblock as it is now, the number the volume's
/// checksums start from, and the volume's sizes as the part keeps them.
struct Sb {
    raw: Vec<u8>,
    seed: u64,
    geo: Value,
}

impl Sb {
    fn raw(&self) -> Value {
        bytes(&self.raw)
    }
    fn seed(&self) -> Value {
        whole(self.seed)
    }
    fn geo(&self) -> Value {
        self.geo.clone()
    }
}

impl Ext {
    /// Whether Theos may add files here (None), or why not.
    pub fn write_refusal(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Option<&'static str> {
        let mut sb = vec![0u8; 1024];
        if io.read_at(dev, 1024, &mut sb).is_err() {
            return Some("can't be read");
        }
        match said("refusal", vec![Value::of_bytes(sb), whole(self.staging as u64), whole(self.block as u64), whole(dev.block_size() as u64)]).map(|v| v.whole()) {
            Ok(0) => None,
            Ok(1) => Some("Linux didn't put it away properly (it needs checking on Linux first)"),
            Ok(2) => Some("it uses something Theos can't keep right when writing (quotas or the like)"),
            _ => Some("it's an old or unusual kind Theos only reads"),
        }
    }

    /// Free space for new files (what's free less the part kept back for Linux's own use).
    pub fn free_bytes(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Result<u64, FsError> {
        let sb = self.load_sb(io, dev)?;
        Ok(said("room_for_files", vec![sb.raw(), whole(self.block as u64)])?.whole() as u64)
    }

    fn load_sb(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Result<Sb, FsError> {
        let mut raw = vec![0u8; 1024];
        io.read_at(dev, 1024, &mut raw)?;
        let geo = said("ext_geometry", vec![bytes(&raw)])?;
        if matches!(geo, Value::Nothing) {
            return Err(FsError::Corrupt);
        }
        let seed = said("seed_of", vec![bytes(&raw)])?.whole() as u64;
        Ok(Sb { raw, seed, geo })
    }

    /// Where group `g`'s descriptor is (bytes into the volume).
    fn desc_at(&self, sb: &Sb, g: u64) -> Result<u64, FsError> {
        Ok(said("descriptor_place", vec![sb.geo(), whole(g)])?.whole() as u64)
    }

    fn read_desc(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &Sb, g: u64) -> Result<Vec<u8>, FsError> {
        let mut d = vec![0u8; self.desc_size];
        io.read_at(dev, self.desc_at(sb, g)?, &mut d)?;
        Ok(d)
    }

    /// Take a free inode (in the parent folder's group if it has one).
    fn alloc_inode(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &mut Sb, near: u64, dir: bool) -> Result<u32, FsError> {
        for k in 0..self.groups {
            let g = (near + k) % self.groups;
            let d = self.read_desc(io, dev, sb, g)?;
            let w = said("inodes_where", vec![sb.geo(), sb.raw(), bytes(&d)])?;
            if number(&w, 0) == 0 {
                continue;
            }
            let at = number(&w, 2);
            // (A group whose inodes were never used has no bitmap to read: the part makes it.)
            let mut bm = Vec::new();
            if !truth(&w, 1) {
                bm = vec![0u8; self.block];
                io.read_at(dev, at, &mut bm)?;
            }
            let mut t = said("inode_taken", vec![sb.geo(), sb.raw(), sb.seed(), Value::of_bytes(d), Value::of_bytes(bm), whole(g), Value::Truth(dir)])?.into_items();
            if t.len() < 5 || !t[0].truth() {
                continue;
            }
            let ino = t[1].whole() as u32;
            io.write_at(dev, at, &take(&mut t, 2))?;
            io.write_at(dev, self.desc_at(sb, g)?, &take(&mut t, 3))?;
            sb.raw = take(&mut t, 4);
            return Ok(ino);
        }
        Err(FsError::Full)
    }

    /// Take `n` free blocks, in as few runs as there are, starting from group `near`.
    fn alloc_blocks(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &mut Sb, near: u64, n: u64) -> Result<Vec<(u64, u64)>, FsError> {
        self.alloc_near(io, dev, sb, near, 0, n)
    }

    /// Take `n` free blocks starting from block `goal` (the first free ones at or after it in
    /// its group, then other groups').
    fn alloc_from(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &mut Sb, goal: u64, n: u64) -> Result<Vec<(u64, u64)>, FsError> {
        let rel = goal.saturating_sub(self.first_data_block);
        let g = (rel / self.blocks_per_group as u64).min(self.groups - 1);
        self.alloc_near(io, dev, sb, g, rel % self.blocks_per_group as u64, n)
    }

    fn alloc_near(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &mut Sb, near: u64, skip: u64, n: u64) -> Result<Vec<(u64, u64)>, FsError> {
        if !said("enough_free", vec![sb.raw(), whole(n)])?.truth() {
            return Err(FsError::Full);
        }
        let mut runs: Vec<(u64, u64)> = Vec::new();
        let mut left = n;
        for k in 0..self.groups + (skip > 0) as u64 {
            if left == 0 {
                break;
            }
            let g = (near + k) % self.groups;
            let d = self.read_desc(io, dev, sb, g)?;
            let w = said("blocks_where", vec![sb.geo(), sb.raw(), bytes(&d)])?;
            if number(&w, 0) == 0 {
                continue;
            }
            let at = number(&w, 2);
            let bm = if truth(&w, 1) {
                said("fresh_block_bitmap", vec![sb.geo(), sb.raw(), whole(g), bytes(&d)])?.into_bytes()
            } else {
                let mut b = vec![0u8; self.block];
                io.read_at(dev, at, &mut b)?;
                b
            };
            // (The run the blocks so far ended with goes too: these join it when they follow on.)
            let before = runs.pop().map_or(Vec::new(), |(a, l)| vec![whole(a), whole(l)]);
            let from = if k == 0 { skip } else { 0 };
            let mut t = said("blocks_taken", vec![sb.geo(), sb.raw(), sb.seed(), Value::of_bytes(d), Value::of_bytes(bm), whole(g), whole(from), whole(left), Value::of_items(before)])?.into_items();
            if t.len() < 5 {
                return Err(FsError::Corrupt);
            }
            runs.extend(t[1].items().chunks_exact(2).map(|r| (r[0].whole() as u64, r[1].whole() as u64)));
            let taken = t[0].whole() as u64;
            if taken == 0 {
                continue;
            }
            left = left.saturating_sub(taken);
            io.write_at(dev, at, &take(&mut t, 2))?;
            io.write_at(dev, self.desc_at(sb, g)?, &take(&mut t, 3))?;
            sb.raw = take(&mut t, 4);
        }
        if left > 0 {
            return Err(FsError::Full);
        }
        Ok(runs)
    }

    fn write_inode(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &Sb, ino: u32, raw: &mut [u8]) -> Result<(), FsError> {
        let sealed = said("sealed_inode", vec![sb.raw(), sb.seed(), whole(ino as u64), bytes(raw)])?.into_bytes();
        if sealed.len() != raw.len() {
            return Err(FsError::Corrupt);
        }
        raw.copy_from_slice(&sealed);
        let (g, k) = (((ino - 1) / self.inodes_per_group) as u64, ((ino - 1) % self.inodes_per_group) as u64);
        let table = self.inode_table(io, dev, g)?;
        io.write_at(dev, table * self.block as u64 + k * self.inode_size as u64, raw)
    }

    /// Add a file (`data`) or, with None, a folder called `name` to folder `dir`.
    pub fn create(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, data: Option<&[u8]>, now: u32) -> Result<DirEntry, FsError> {
        let is_dir = data.is_none();
        let size = data.map_or(self.block as u64, |d| d.len() as u64);
        let (parent, mut pino, mut sb, slot) = self.check_new(io, dev, dir, name, size)?;
        let state = self.mark_busy(io, dev, &mut sb, now)?;
        let result = self.add(io, dev, &mut sb, parent, &mut pino, name, data, size, is_dir, now, slot, None);
        self.mark_done(io, dev, &mut sb, state)?;
        let ino = result?;
        Ok(self.entry(name, is_dir, if is_dir { 0 } else { size }, ino, now))
    }

    fn entry(&self, name: &str, is_dir: bool, size: u64, ino: u32, now: u32) -> DirEntry {
        DirEntry { name: String::from(name), is_dir, size, first_cluster: ino, contiguous: false, loc: vec![ino as u64], mtime: super::ext4::unix_to_fat(now as i64) }
    }

    /// Everything about a new name checked before anything is taken: the folder can be added
    /// to, the name is new, where it will go, and that the blocks it needs are free (data,
    /// blocks of pointers, and up to three for the folder).
    fn check_new(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, size: u64) -> Result<(u32, Vec<u8>, Sb, Slot), FsError> {
        if let Some(why) = self.write_refusal(io, dev) {
            kprintln!("ext4: not writing: {}", why);
            return Err(FsError::ReadOnly);
        }
        if !said("name_fine", vec![bytes(name.as_bytes())])?.truth() {
            return Err(FsError::Corrupt);
        }
        let parent = Self::number(dir);
        let pino = self.inode(io, dev, parent)?;
        if !said("folder_takes", vec![bytes(&pino)])?.truth() {
            kprintln!("ext4: Theos can't add to this folder (inline, encrypted or case-folded)");
            return Err(FsError::ReadOnly);
        }
        if self.name_taken(io, dev, &pino, name)? {
            return Err(FsError::Exists);
        }
        let sb = self.load_sb(io, dev)?;
        if said("too_long", vec![sb.raw(), whole(size)])?.truth() {
            return Err(FsError::TooBig);
        }
        let slot = self.plan_link(io, dev, &sb, &pino, name)?;
        if !said("has_room", vec![sb.geo(), sb.raw(), whole(size)])?.truth() {
            return Err(FsError::Full);
        }
        Ok((parent, pino, sb, slot))
    }

    /// Marked "not clean" while adding (the state before, for `mark_done`).
    fn mark_busy(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &mut Sb, now: u32) -> Result<u16, FsError> {
        let mut m = said("marked_busy", vec![sb.raw(), whole(now as u64)])?.into_items();
        if m.len() < 2 {
            return Err(FsError::Corrupt);
        }
        sb.raw = take(&mut m, 1);
        io.write_at(dev, 1024, &sb.raw)?;
        Ok(m[0].whole() as u16)
    }

    /// Marked clean again, unless a file is still being added a piece at a time.
    fn mark_done(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &mut Sb, state: u16) -> Result<(), FsError> {
        sb.raw = said("marked_done", vec![sb.raw(), whole(state as u64), whole(self.staging as u64)])?.into_bytes();
        io.write_at(dev, 1024, &sb.raw)?;
        dev.flush()?;
        self.last = None;
        Ok(())
    }

    /// The volume's state as the superblock in hand has it.
    fn state(sb: &Sb) -> Result<u16, FsError> {
        Ok(said("state_of", vec![sb.raw()])?.whole() as u16)
    }

    /// Start adding a file of `len` bytes a piece at a time (Backup's big files): its blocks
    /// are taken now, its name goes into the folder at `finish`.
    pub fn begin(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, len: u64, now: u32) -> Result<Pending, FsError> {
        let (parent, _, mut sb, _) = self.check_new(io, dev, dir, name, len)?;
        self.mark_busy(io, dev, &mut sb, now)?;
        let n = len.div_ceil(self.block as u64).max(1);
        let group = ((parent - 1) / self.inodes_per_group) as u64;
        let r = self.alloc_blocks(io, dev, &mut sb, group, n);
        if r.is_ok() {
            self.staging += 1;
        }
        let state = Self::state(&sb)?;
        self.mark_done(io, dev, &mut sb, state)?;
        Ok(Pending { dir: dir.clone(), name: String::from(name), len, runs: r? })
    }

    /// Write `data` at `offset` (whole blocks) of a file started with `begin`.
    pub fn write_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: &Pending, offset: u64, data: &[u8]) -> Result<(), FsError> {
        let bs = self.block as u64;
        if offset % bs != 0 || offset + data.len() as u64 > p.runs.iter().map(|r| r.1).sum::<u64>() * bs {
            return Err(FsError::Io);
        }
        let mut buf = data.to_vec();
        buf.resize((data.len() as u64).div_ceil(bs) as usize * bs as usize, 0);
        let mut at = 0u64; // the file's block where each run starts
        let first = offset / bs;
        let last = first + buf.len() as u64 / bs;
        for &(start, count) in &p.runs {
            let (a, z) = (first.max(at), last.min(at + count));
            if a < z {
                let piece = &buf[((a - first) * bs) as usize..((z - first) * bs) as usize];
                io.write_sectors(dev, (start + (a - at)) * bs / io.sector as u64, piece)?;
            }
            at += count;
        }
        Ok(())
    }

    /// Put a file started with `begin` into its folder.
    pub fn finish(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: Pending, now: u32) -> Result<DirEntry, FsError> {
        dev.flush()?;
        let checked = self.check_new(io, dev, &p.dir, &p.name, 0);
        let (parent, mut pino, mut sb, slot) = match checked {
            Ok(c) => c,
            Err(e) => {
                self.abort(io, dev, p)?;
                return Err(e);
            }
        };
        let state = self.mark_busy(io, dev, &mut sb, now)?;
        self.staging = self.staging.saturating_sub(1);
        let result = self.add(io, dev, &mut sb, parent, &mut pino, &p.name, None, p.len, false, now, slot, Some(p.runs.clone()));
        if result.is_err() {
            self.free_runs(io, dev, &mut sb, &p.runs)?;
        }
        self.mark_done(io, dev, &mut sb, state | 1)?;
        let ino = result?;
        Ok(self.entry(&p.name, false, p.len, ino, now))
    }

    /// Give back the blocks of a file started with `begin` that won't be finished.
    pub fn abort(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: Pending) -> Result<(), FsError> {
        let mut sb = self.load_sb(io, dev)?;
        self.staging = self.staging.saturating_sub(1);
        self.free_runs(io, dev, &mut sb, &p.runs)?;
        let state = Self::state(&sb)?;
        self.mark_done(io, dev, &mut sb, state | 1)
    }

    /// Blocks marked free again (in their groups' bitmaps and counts).
    fn free_runs(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &mut Sb, runs: &[(u64, u64)]) -> Result<(), FsError> {
        for &(start, len) in runs {
            let mut b = start;
            while b < start + len {
                let g = said("group_of", vec![sb.geo(), whole(b)])?.whole() as u64;
                let d = self.read_desc(io, dev, sb, g)?;
                let at = number(&said("blocks_where", vec![sb.geo(), sb.raw(), bytes(&d)])?, 2);
                let mut bm = vec![0u8; self.block];
                io.read_at(dev, at, &mut bm)?;
                let mut f = said("blocks_freed", vec![sb.geo(), sb.raw(), sb.seed(), Value::of_bytes(d), Value::of_bytes(bm), whole(b), whole(start + len)])?.into_items();
                if f.len() < 4 || f[0].whole() as u64 <= b {
                    return Err(FsError::Corrupt);
                }
                io.write_at(dev, at, &take(&mut f, 1))?;
                io.write_at(dev, self.desc_at(sb, g)?, &take(&mut f, 2))?;
                sb.raw = take(&mut f, 3);
                b = f[0].whole() as u64;
            }
        }
        Ok(())
    }

    /// Whether a folder has `name` already, among every name in its blocks. Those Theos
    /// doesn't show are taken too (a link's, a device's, an encrypted file's, hidden ones,
    /// "lost+found"): a second entry of a name is what Linux's checker calls damage. (Until
    /// 22 December 2026 only the names shown and the hidden ones were looked through, by
    /// listing the folder, which reads every name's inode.)
    fn name_taken(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, pino: &[u8], name: &str) -> Result<bool, FsError> {
        let blocks = Self::size_of(pino).div_ceil(self.block as u64);
        for (first, count, phys) in self.runs(io, dev, pino)? {
            let Some(phys) = phys else { continue };
            for k in 0..count {
                if first + k >= blocks {
                    break;
                }
                let at = phys.checked_add(k).and_then(|b| b.checked_mul(self.block as u64)).ok_or(FsError::Corrupt)?;
                let blk = self.read_volume(io, dev, at, self.block)?;
                if said("name_in", vec![Value::of_bytes(blk), bytes(name.as_bytes())])?.truth() {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &mut Sb, parent: u32, pino: &mut Vec<u8>, name: &str, data: Option<&[u8]>, size: u64, is_dir: bool, now: u32, slot: Slot, pre: Option<Vec<(u64, u64)>>) -> Result<u32, FsError> {
        let near = ((parent - 1) / self.inodes_per_group) as u64;
        let ext = self.incompat & EXTENTS != 0;
        let n = size.div_ceil(self.block as u64).max(1);
        // The data's blocks (already taken and written for a file added a piece at a time).
        let written = pre.is_some();
        let mut runs = match pre {
            Some(r) => r,
            None => self.alloc_blocks(io, dev, sb, near, n)?,
        };
        // How they'll be kept: as extents (four fit in the inode, more need a leaf block),
        // or by block maps.
        let mut plan = said("file_plan", vec![sb.geo(), sb.raw(), runs_value(&runs)])?.into_items();
        if plan.len() < 3 {
            return Err(FsError::Corrupt);
        }
        let extents = core::mem::replace(&mut plan[0], Value::Nothing);
        let pieces = extents.items().len() / 3;
        if !plan[2].truth() {
            if !written {
                self.free_runs(io, dev, sb, &runs)?;
            }
            kprintln!("ext4: the free space is in too many pieces for one file");
            return Err(FsError::Full);
        }
        let ino = match self.alloc_inode(io, dev, sb, near, is_dir) {
            Ok(i) => i,
            Err(e) => {
                if !written {
                    self.free_runs(io, dev, sb, &runs)?;
                }
                return Err(e);
            }
        };
        // ext2/3: block maps need blocks of pointers.
        let mut map_runs: Vec<(u64, u64)> = Vec::new();
        let mut leaf = None;
        if ext && pieces > 4 {
            let r = self.alloc_blocks(io, dev, sb, near, 1)?;
            leaf = Some(r[0].0);
        } else if !ext && n > 12 {
            let need = said("map_blocks_needed", vec![sb.geo(), whole(n)])?.whole() as u64;
            map_runs = self.alloc_blocks(io, dev, sb, near, need)?;
        }
        let gen = said("generation", vec![whole(now as u64), whole(ino as u64)])?.whole() as u64;
        // The data.
        if let Some(bytes) = data {
            // A megabyte at a time (the last block padded with zeros).
            let chunk = (1usize << 20).max(self.block) as u64 / self.block as u64;
            let mut off = 0u64;
            for &(at, len) in &runs {
                let mut k = 0;
                while k < len {
                    let n = chunk.min(len - k);
                    let mut buf = vec![0u8; (n * self.block as u64) as usize];
                    let have = (bytes.len() as u64).saturating_sub(off).min(buf.len() as u64) as usize;
                    buf[..have].copy_from_slice(&bytes[off as usize..off as usize + have]);
                    io.write_sectors(dev, (at + k) * self.block as u64 / io.sector as u64, &buf)?;
                    off += buf.len() as u64;
                    k += n;
                }
            }
        } else if is_dir {
            // A folder's first block: "." and "..".
            let blk = said("first_folder_block", vec![sb.geo(), sb.raw(), sb.seed(), whole(ino as u64), whole(parent as u64), whole(gen)])?.into_bytes();
            let first = runs.first().ok_or(FsError::Corrupt)?.0;
            io.write_sectors(dev, first * self.block as u64 / io.sector as u64, &blk)?;
        }
        // The inode (and the leaf block its extents go in, when there are more than four).
        let used = n + leaf.is_some() as u64 + map_runs.iter().map(|r| r.1).sum::<u64>();
        let made = said(
            "new_inode",
            vec![sb.geo(), sb.raw(), sb.seed(), bytes(pino), whole(ino as u64), whole(size), whole(now as u64), Value::Truth(is_dir), whole(gen), whole(used), extents, Value::Whole(leaf.map_or(-1, |l| l as i64))],
        )?;
        let mut made = made.into_items();
        let mut raw = take(&mut made, 0);
        if let Some(lb) = leaf {
            io.write_sectors(dev, lb * self.block as u64 / io.sector as u64, &take(&mut made, 1))?;
        }
        if !ext {
            let mut pointed = said("block_map", vec![sb.geo(), Value::of_bytes(raw), runs_value(&runs), runs_value(&map_runs)])?.into_items();
            if pointed.len() < 3 || !pointed[0].truth() {
                return Err(FsError::Full);
            }
            raw = take(&mut pointed, 1);
            for w in core::mem::replace(&mut pointed[2], Value::Nothing).into_items() {
                let mut w = w.into_items();
                if w.len() < 2 {
                    return Err(FsError::Corrupt);
                }
                io.write_sectors(dev, w[0].whole() as u64 * self.block as u64 / io.sector as u64, &take(&mut w, 1))?;
            }
        }
        if raw.len() != self.inode_size {
            return Err(FsError::Corrupt);
        }
        self.write_inode(io, dev, sb, ino, &mut raw)?;
        runs.clear();
        // The name in the parent folder.
        self.link(io, dev, sb, parent, pino, ino, name, is_dir, slot)?;
        // The parent: changed now, and a link more for a new folder (".." points to it).
        let touched = said("folder_touched", vec![sb.raw(), bytes(pino), whole(now as u64), Value::Truth(is_dir)])?.into_bytes();
        if touched.len() != pino.len() {
            return Err(FsError::Corrupt);
        }
        *pino = touched;
        self.write_inode(io, dev, sb, parent, pino)?;
        kprintln!("ext4: added \"{}\" (inode {}, {} bytes in {} run(s))", name, ino, size, pieces.max(1));
        Ok(ino)
    }

    /// Where a new name will go in folder `pino`, worked out before anything is taken, so
    /// that a folder Theos can't add to is refused with nothing changed.
    fn plan_link(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &Sb, pino: &[u8], name: &str) -> Result<Slot, FsError> {
        let runs = self.runs(io, dev, pino)?;
        let nblocks = Self::size_of(pino) / self.block as u64;
        let phys_of = |lb: u64| runs.iter().find(|r| lb >= r.0 && lb < r.0 + r.1).and_then(|r| r.2.map(|p| p + (lb - r.0)));
        if said("indexed", vec![bytes(pino)])?.truth() {
            let path = self.dx_leaf(io, dev, sb, &phys_of, name)?;
            let pb = phys_of(path.leaf).ok_or(FsError::Corrupt)?;
            let blk = self.read_volume(io, dev, pb * self.block as u64, self.block)?;
            if said("name_fits", vec![sb.raw(), Value::of_bytes(blk), whole(name.len() as u64)])?.truth() {
                return Ok(Slot::Leaf(path, false));
            }
            // A full index block: a level added under the root, or (one level down) split
            // in two with the root taking the new one. Folders deeper than that need
            // Linux's "large folder" feature, which Theos leaves alone.
            if path.count >= path.limit && path.levels > 0 && path.root_count >= path.root_limit {
                kprintln!("ext4: the folder's index is full; Theos doesn't add a third level");
                return Err(FsError::Full);
            }
            if !self.can_grow(io, dev, sb, pino, nblocks)? {
                return Err(FsError::Full);
            }
            return Ok(Slot::Leaf(path, true));
        }
        for lb in 0..nblocks {
            let Some(pb) = phys_of(lb) else { continue };
            let blk = self.read_volume(io, dev, pb * self.block as u64, self.block)?;
            if said("name_fits", vec![sb.raw(), Value::of_bytes(blk), whole(name.len() as u64)])?.truth() {
                return Ok(Slot::Block(lb));
            }
        }
        if !self.can_grow(io, dev, sb, pino, nblocks)? {
            return Err(FsError::Full);
        }
        Ok(Slot::Append)
    }

    /// Whether a folder can be given block `lb` at its end (see map_new_block).
    fn can_grow(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &Sb, pino: &[u8], lb: u64) -> Result<bool, FsError> {
        let g = said("growable", vec![sb.geo(), bytes(pino), whole(lb)])?;
        let ok = match number(&g, 0) {
            1 => true,
            2 => {
                let blk = self.read_volume(io, dev, number(&g, 2) * self.block as u64, self.block)?;
                said("leaf_has_room", vec![Value::of_bytes(blk)])?.truth()
            }
            _ => false,
        };
        if !ok {
            kprintln!("ext4: the folder can't be made bigger by Theos (its block map is full)");
        }
        Ok(ok)
    }

    #[allow(clippy::too_many_arguments)]
    fn link(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &mut Sb, parent: u32, pino: &mut Vec<u8>, ino: u32, name: &str, is_dir: bool, slot: Slot) -> Result<(), FsError> {
        let typ: u64 = if self.incompat & FILETYPE != 0 { if is_dir { 2 } else { 1 } } else { 0 };
        let pgen = said("generation_of", vec![bytes(pino)])?;
        let runs = self.runs(io, dev, pino)?;
        let nblocks = Self::size_of(pino) / self.block as u64;
        let phys_of = |lb: u64| runs.iter().find(|r| lb >= r.0 && lb < r.0 + r.1).and_then(|r| r.2.map(|p| p + (lb - r.0)));
        let bs = self.block as u64;
        let sector = io.sector as u64;
        let (parent_v, ino_v, name_v) = (whole(parent as u64), whole(ino as u64), bytes(name.as_bytes()));
        match slot {
            Slot::Block(lb) | Slot::Leaf(DxPath { leaf: lb, .. }, false) => {
                let pb = phys_of(lb).ok_or(FsError::Corrupt)?;
                let blk = self.read_volume(io, dev, pb * bs, self.block)?;
                let put = said("name_added", vec![sb.raw(), sb.seed(), parent_v, pgen, Value::of_bytes(blk), ino_v, name_v, whole(typ)])?.into_bytes();
                if put.is_empty() {
                    return Err(FsError::Corrupt);
                }
                io.write_sectors(dev, pb * bs / sector, &put)
            }
            Slot::Append => {
                let blk = said("one_name_block", vec![sb.geo(), sb.raw(), sb.seed(), parent_v, pgen, ino_v, whole(typ), name_v])?.into_bytes();
                let goal = nblocks.checked_sub(1).and_then(phys_of).map(|p| p + 1);
                let pb = self.grow_folder(io, dev, sb, parent, pino, nblocks, goal)?;
                io.write_sectors(dev, pb * bs / sector, &blk)
            }
            Slot::Leaf(path, true) => {
                // Linux's do_split: the block's names sorted by hash, the upper ones (up to
                // half the block) moved to a new block, which the index then points to.
                let pb = phys_of(path.leaf).ok_or(FsError::Corrupt)?;
                let blk = self.read_volume(io, dev, pb * bs, self.block)?;
                let mut split = said(
                    "split_block",
                    vec![sb.geo(), sb.raw(), sb.seed(), parent_v.clone(), pgen.clone(), Value::of_bytes(blk), whole(path.version), path.seed.clone(), whole(path.hash), ino_v, whole(typ), name_v],
                )?
                .into_items();
                if split.len() < 5 || !split[0].truth() {
                    kprintln!("ext4: the folder's names can't be split evenly (same hash)");
                    return Err(FsError::Corrupt);
                }
                let (a, b) = (take(&mut split, 1), take(&mut split, 2));
                let (hash2, moved) = (split[3].whole() as u64, split[4].whole());
                let goal = nblocks.checked_sub(1).and_then(phys_of).map(|p| p + 1);
                let npb = self.grow_folder(io, dev, sb, parent, pino, nblocks, goal)?;
                io.write_sectors(dev, npb * bs / sector, &b)?;
                io.write_sectors(dev, pb * bs / sector, &a)?;
                // The index: (hash2, new block) after the entry that led here.
                let mut node_pb = phys_of(path.node).ok_or(FsError::Corrupt)?;
                let mut node = self.read_volume(io, dev, node_pb * bs, self.block)?;
                let (mut at, mut k) = (path.at, path.k);
                let step = said("index_step", vec![bytes(&node), whole(at), whole(path.hash), whole(bs)])?;
                if !truth(&step, 0) || number(&step, 2) != path.count {
                    return Err(FsError::Corrupt);
                }
                if path.count >= path.limit {
                    let root_pb = phys_of(0).ok_or(FsError::Corrupt)?;
                    let root = if path.node == 0 { node.clone() } else { self.read_volume(io, dev, root_pb * bs, self.block)? };
                    let mlb = nblocks + 1;
                    let mpb = self.grow_folder(io, dev, sb, parent, pino, mlb, Some(npb + 1))?;
                    let mut grown = said(
                        "index_grown",
                        vec![sb.geo(), sb.raw(), sb.seed(), parent_v.clone(), pgen.clone(), Value::of_bytes(root), Value::of_bytes(node), whole(at), whole(k), whole(path.levels), whole(path.root_k), whole(mlb)],
                    )?
                    .into_items();
                    if grown.len() < 8 || !grown[0].truth() {
                        return Err(FsError::Corrupt);
                    }
                    let other = take(&mut grown, 2);
                    if !other.is_empty() {
                        io.write_sectors(dev, if grown[3].truth() { mpb } else { node_pb } * bs / sector, &other)?;
                    }
                    node = take(&mut grown, 4);
                    if grown[5].truth() {
                        node_pb = mpb;
                    }
                    (at, k) = (grown[6].whole() as u64, grown[7].whole() as u64);
                    io.write_sectors(dev, root_pb * bs / sector, &take(&mut grown, 1))?;
                    kprintln!("ext4: the folder's index got a new block");
                }
                let added = said("index_added", vec![Value::of_bytes(node), whole(at), whole(k), whole(hash2), whole(nblocks)])?;
                let sealed = said("index_sealed", vec![sb.raw(), sb.seed(), parent_v, pgen, added, whole(at)])?.into_bytes();
                io.write_sectors(dev, node_pb * bs / sector, &sealed)?;
                kprintln!("ext4: split an indexed folder block ({} names moved)", moved);
                Ok(())
            }
        }
    }

    /// A new block at the end of a folder: taken, mapped, and counted in its size.
    #[allow(clippy::too_many_arguments)]
    fn grow_folder(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &mut Sb, parent: u32, pino: &mut Vec<u8>, lb: u64, goal: Option<u64>) -> Result<u64, FsError> {
        let near = ((parent - 1) / self.inodes_per_group) as u64;
        let pb = match goal {
            Some(g) => self.alloc_from(io, dev, sb, g, 1)?[0].0,
            None => self.alloc_blocks(io, dev, sb, near, 1)?[0].0,
        };
        self.map_new_block(io, dev, sb, pino, parent, lb, pb)?;
        let grown = said("folder_grown", vec![sb.geo(), bytes(pino), whole(lb)])?.into_bytes();
        if grown.len() != pino.len() {
            return Err(FsError::Corrupt);
        }
        *pino = grown;
        Ok(pb)
    }

    /// A folder's new block `pb` as its block `lb`: the last extent grown, a new extent in
    /// the inode, or (ext2/3) a direct pointer.
    #[allow(clippy::too_many_arguments)]
    fn map_new_block(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &mut Sb, pino: &mut Vec<u8>, ino: u32, lb: u64, pb: u64) -> Result<(), FsError> {
        let near = (pb - self.first_data_block) / self.blocks_per_group as u64;
        let bs = self.block as u64;
        let sector = io.sector as u64;
        let mut m = said("folder_mapping", vec![sb.geo(), bytes(pino), whole(lb), whole(pb)])?.into_items();
        if m.len() < 3 {
            return Err(FsError::Corrupt);
        }
        // (Each of these puts the inode after in place of the one before, when the part
        // gives one of the same length.)
        let put = |pino: &mut Vec<u8>, after: Vec<u8>| if after.len() == pino.len() { *pino = after; Ok(()) } else { Err(FsError::Corrupt) };
        match m[0].whole() {
            0 => put(pino, take(&mut m, 1)),
            1 => {
                // Four pieces already: they move into a leaf block, and the inode points to it.
                let lbk = self.alloc_blocks(io, dev, sb, near, 1)?[0].0;
                let mut l = said("leaf_from_inode", vec![sb.geo(), sb.raw(), sb.seed(), bytes(pino), whole(ino as u64), whole(lbk), whole(lb), whole(pb)])?.into_items();
                let leaf = take(&mut l, 0);
                if leaf.is_empty() {
                    return Err(FsError::Full);
                }
                io.write_sectors(dev, lbk * bs / sector, &leaf)?;
                put(pino, take(&mut l, 1))
            }
            2 => {
                // The last leaf, or (up to four) a new leaf the inode points to.
                let lbk = m[2].whole() as u64;
                let blk = self.read_volume(io, dev, lbk * bs, self.block)?;
                let grown = said("leaf_grown", vec![sb.raw(), sb.seed(), bytes(pino), whole(ino as u64), Value::of_bytes(blk), whole(lb), whole(pb)])?.into_bytes();
                if !grown.is_empty() {
                    return io.write_sectors(dev, lbk * bs / sector, &grown);
                }
                if said("leaf_wanted", vec![bytes(pino)])?.truth() {
                    let nbk = self.alloc_blocks(io, dev, sb, near, 1)?[0].0;
                    let mut l = said("leaf_new", vec![sb.geo(), sb.raw(), sb.seed(), bytes(pino), whole(ino as u64), whole(nbk), whole(lb), whole(pb)])?.into_items();
                    io.write_sectors(dev, nbk * bs / sector, &take(&mut l, 0))?;
                    return put(pino, take(&mut l, 1));
                }
                kprintln!("ext4: the folder's extent tree is full; Theos doesn't grow it further");
                Err(FsError::Full)
            }
            5 => {
                // The single indirect block (made when first needed).
                let mut ind = m[2].whole() as u64;
                let blk = if ind == 0 {
                    ind = self.alloc_blocks(io, dev, sb, near, 1)?[0].0;
                    Vec::new()
                } else {
                    self.read_volume(io, dev, ind * bs, self.block)?
                };
                let mut l = said("pointer_set", vec![sb.geo(), bytes(pino), Value::of_bytes(blk), whole(ind), whole(lb), whole(pb)])?.into_items();
                let pointers = take(&mut l, 0);
                put(pino, take(&mut l, 1))?;
                io.write_sectors(dev, ind * bs / sector, &pointers)
            }
            _ => {
                kprintln!("ext4: the folder can't be given another block by Theos (its tree or its block map is full)");
                Err(FsError::Full)
            }
        }
    }

    /// An indexed folder: the block whose hash range takes `name`, and the index entry that
    /// says so.
    fn dx_leaf(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, sb: &Sb, phys_of: &dyn Fn(u64) -> Option<u64>, name: &str) -> Result<DxPath, FsError> {
        let bs = self.block as u64;
        let root = self.read_volume(io, dev, phys_of(0).ok_or(FsError::Corrupt)? * bs, self.block)?;
        let mut r = said("index_root", vec![bytes(&root), sb.raw(), bytes(name.as_bytes())])?.into_items();
        if r.len() < 6 {
            return Err(FsError::Corrupt);
        }
        if r[0].whole() != 0 {
            return Err(FsError::ReadOnly);
        }
        let (version, levels, hash) = (r[1].whole() as u64, r[2].whole() as u64, r[4].whole() as u64);
        let mut at = r[3].whole() as u64;
        let seed = core::mem::replace(&mut r[5], Value::Nothing);
        let mut node = root;
        let mut node_lb = 0u64;
        let (mut root_k, mut root_count, mut root_limit) = (0, 0, 0);
        for level in 0..=levels {
            let s = said("index_step", vec![bytes(&node), whole(at), whole(hash), whole(bs)])?;
            if !truth(&s, 0) {
                return Err(FsError::Corrupt);
            }
            let (k, count, limit, block) = (number(&s, 1), number(&s, 2), number(&s, 3), number(&s, 4));
            if level == 0 {
                (root_k, root_count, root_limit) = (k, count, limit);
            }
            if level == levels {
                return Ok(DxPath { leaf: block, node: node_lb, at, k, count, limit, hash, version, seed, levels, root_k, root_count, root_limit });
            }
            node = self.read_volume(io, dev, phys_of(block).ok_or(FsError::Corrupt)? * bs, self.block)?;
            node_lb = block;
            at = 8;
        }
        Err(FsError::Corrupt)
    }
}

/// Where a new name goes (Ext::plan_link).
enum Slot {
    /// A block of a plain folder with room.
    Block(u64),
    /// A new block at the end of a plain folder.
    Append,
    /// The block an index chose; split first when true.
    Leaf(DxPath, bool),
}

/// The way down an indexed folder: the leaf block, and the index block (`node`, its entries
/// at `at`, `count` of `limit` used) whose entry `k` points to it; the name's hash, which
/// hash it is, and the volume's numbers for it, as the part gave them.
struct DxPath {
    leaf: u64,
    node: u64,
    at: u64,
    k: u64,
    count: u64,
    limit: u64,
    hash: u64,
    version: u64,
    seed: Value,
    /// Index levels below the root (0 or 1), and the root's chosen entry and fullness.
    levels: u64,
    root_k: u64,
    root_count: u64,
    root_limit: u64,
}

/// A file being added a piece at a time (Ext::begin): its blocks taken, its name not yet in
/// its folder.
pub struct Pending {
    dir: DirEntry,
    name: String,
    pub len: u64,
    runs: Vec<(u64, u64)>,
}
