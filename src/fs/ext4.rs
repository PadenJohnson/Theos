//! ext2, ext3 and ext4: Linux's own file systems. USB drives formatted on Linux, the disks
//! of a Linux PC, and the disks of a home NAS (a Synology or QNAP box set up with ext4,
//! usually inside a Linux RAID: see `raid.rs`). This is the reading half: folders listed,
//! files read. Adding files to USB drives is in `ext4w.rs`.
//!
//! The volume is split into block groups, each with a table of inodes (one per file or
//! folder: its kind, size, times and where its data is). A file's data is found through an
//! extent tree (ext4: runs of blocks) or, on ext2 and ext3, through block maps (lists of
//! blocks, then lists of lists). A folder's data is a list of names and inode numbers (big
//! folders add an index, which isn't needed to read them all). Small files and folders can
//! live inside the inode itself ("inline data").
//!
//! Not shown: names starting with a dot (Linux's hidden files: settings, caches), the
//! "lost+found" folder, links, devices, and files encrypted with Linux's fscrypt. A volume
//! that wasn't put away properly may have its newest changes still in its journal, which
//! isn't read; everything written before that is.
//!
//! What the bytes say is worked out by the kernel's part in Bravo, `parts/ext.bravo` (since
//! 22 December 2026): the superblock and the volume's sizes, where a group's descriptor is
//! and what it says, what an inode says of its file, block numbers joined into runs, a
//! node of an extent tree, data inside an inode, a folder's names, times. Here: the blocks
//! read, the maps and trees followed from one block to the next, a file's pieces put
//! together, and what's remembered (the last file's runs, where the groups' tables are).

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::{BlockDev, DirEntry, FsError, VolumeIo};
use crate::parts::Value;

const ROOT: u32 = 2;
// Features (incompatible ones: a reader must know them).
const FILETYPE: u32 = 0x2;

/// A run of a file's blocks: its first block within the file, how many, and where they
/// are on the volume (None: not written yet, or a hole: reads as zeros).
type Run = (u64, u64, Option<u64>);

/// The kernel's part that says what an ext2/3/4 volume's bytes mean (`src/parts/ext.bravo`),
/// asked with Bravo's own values and answering with them: what it's handed and what it
/// gives back aren't made again on the way (a folder's names stay the texts it made).
fn ask(function: &str, args: Vec<Value>) -> Option<Value> {
    crate::parts::ask_values("ext", function, args)
}

/// These bytes, for the part.
fn bytes(b: &[u8]) -> Value {
    Value::of_bytes(b.to_vec())
}

/// The `n`th field of a record the part gave, as a whole number or as a truth.
fn number(v: &Value, n: usize) -> i64 {
    v.field(n).map_or(0, Value::whole)
}
fn truth(v: &Value, n: usize) -> bool {
    v.field(n).is_some_and(Value::truth)
}

/// Runs as the part gives them: three numbers each (a hole's place is -1).
fn runs_of(v: &Value) -> impl Iterator<Item = Run> + '_ {
    v.items().chunks_exact(3).map(|r| (r[0].whole() as u64, r[1].whole() as u64, (r[2].whole() >= 0).then_some(r[2].whole() as u64)))
}

/// What an inode says of its file (the part's `Inode`): its kind (4: a folder, 8: a file),
/// its length, and whether its data is inside the inode.
fn facts(ino: &[u8]) -> Option<(i64, u64, bool)> {
    let f = ask("inode_facts", vec![bytes(ino)])?;
    Some((number(&f, 0), number(&f, 1) as u64, truth(&f, 4)))
}

/// Whether these bytes (the volume's bytes 1024 to 2047) are an ext2/3/4 superblock.
pub fn is_ext(sb: &[u8]) -> bool {
    ask("is_ext", vec![bytes(sb)]).is_some_and(|v| v.truth())
}

pub struct Ext {
    // (The writer, `ext4w.rs`, uses these too.)
    pub(super) block: usize,
    pub(super) inode_size: usize,
    pub(super) inodes_per_group: u32,
    pub(super) blocks_per_group: u32,
    pub(super) first_data_block: u64,
    pub(super) desc_size: usize,
    pub(super) incompat: u32,
    pub(super) ro_compat: u32,
    pub(super) first_meta_bg: u64,
    pub(super) groups: u64,
    /// The last file's runs (reading a big file a piece at a time).
    pub(super) last: Option<(u32, Vec<Run>)>,
    /// Why Theos won't add files to it (None: it will), worked out when mounted.
    pub(super) refusal: Option<&'static str>,
    /// Files being added a piece at a time (the volume stays marked "not clean" meanwhile).
    pub(super) staging: u32,
    /// The volume's sizes and features as the part gave them (handed back to it as they
    /// are for where a group's descriptor is), and which of the three it is (2, 3 or 4).
    geo: Value,
    version: u8,
    /// Where the groups' tables of inodes are, as they're found (a group, its table's
    /// first block): they never move.
    tables: core::cell::RefCell<Vec<(u64, u64)>>,
}

/// How many groups' tables are remembered.
const TABLES: usize = 256;

/// Seconds since 1970 as a FAT time (what DirEntry keeps). (Still Rust, for the Mac's
/// reader and the writers; the part has its own for what's listed here.)
pub fn unix_to_fat(secs: i64) -> u32 {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, m, s) = ((rem / 3600) as u32, (rem % 3600 / 60) as u32, (rem % 60) as u32);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, mo) = ((doy - (153 * mp + 2) / 5 + 1) as u32, (if mp < 10 { mp + 3 } else { mp - 9 }) as u32);
    let y = yoe + era * 400 + (mo <= 2) as i64;
    if !(1980..2108).contains(&y) {
        return 0;
    }
    ((y - 1980) as u32) << 25 | mo << 21 | d << 16 | h << 11 | m << 5 | s / 2
}

impl Ext {
    pub fn mount(dev: &mut dyn BlockDev, start: u64) -> Option<(Ext, VolumeIo, String, u64)> {
        let mut io = VolumeIo::new(start, dev.block_size());
        let mut sb = vec![0u8; 1024];
        io.read_at(dev, 1024, &mut sb).ok()?;
        // (Nothing: it isn't one, or it has what can't be read: compression, an old ext2
        // patch, or a journal device.)
        let geo = ask("ext_geometry", vec![Value::of_bytes(sb)]).filter(|g| !matches!(g, Value::Nothing))?;
        let n = |k: usize| number(&geo, k);
        let label = String::from(geo.field(12).map_or("", Value::text));
        if truth(&geo, 13) {
            kprintln!("ext4: \"{}\" wasn't put away properly; its newest changes may still be in its journal", label);
        }
        let size = n(11) as u64;
        let fs = Ext {
            block: n(0) as usize,
            inode_size: n(1) as usize,
            inodes_per_group: n(2) as u32,
            blocks_per_group: n(3) as u32,
            first_data_block: n(4) as u64,
            desc_size: n(5) as usize,
            incompat: n(6) as u32,
            ro_compat: n(7) as u32,
            first_meta_bg: n(8) as u64,
            groups: n(9) as u64,
            last: None,
            refusal: None,
            staging: 0,
            version: n(14) as u8,
            geo,
            tables: core::cell::RefCell::new(Vec::new()),
        };
        Some((fs, io, label, size))
    }

    /// 4 for ext4 (extents, 64-bit or flexible groups), 3 for ext3 (a journal), else 2.
    pub fn version(&self) -> u8 {
        self.version
    }

    pub fn root(&self) -> DirEntry {
        DirEntry { name: String::new(), is_dir: true, size: 0, first_cluster: ROOT, contiguous: false, loc: vec![ROOT as u64], mtime: 0 }
    }

    pub(super) fn number(e: &DirEntry) -> u32 {
        e.loc.first().map_or(e.first_cluster, |&n| n as u32)
    }

    /// Bytes anywhere on the volume.
    pub(super) fn read_volume(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
        let ss = io.sector as u64;
        let first = at / ss;
        let sectors = (at.checked_add(len as u64).ok_or(FsError::Corrupt)?).div_ceil(ss) - first;
        let mut buf = vec![0u8; sectors as usize * io.sector];
        io.read_sectors(dev, first, &mut buf)?;
        let skip = (at - first * ss) as usize;
        if skip == 0 {
            buf.truncate(len);
            return Ok(buf);
        }
        Ok(buf[skip..skip + len].to_vec())
    }

    /// A block of the volume by its number (one past what a volume can have: damaged).
    fn block_at(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, number: u64) -> Result<Vec<u8>, FsError> {
        self.read_volume(io, dev, number.checked_mul(self.block as u64).ok_or(FsError::Corrupt)?, self.block)
    }

    /// Whether group `g` keeps a copy of the superblock (and so of the descriptors).
    pub(super) fn has_super(&self, g: u64) -> bool {
        ask("has_super", vec![Value::Whole(g as i64), Value::Whole(self.ro_compat as i64)]).is_some_and(|v| v.truth())
    }

    /// The first block of group `g`'s inode table.
    pub(super) fn inode_table(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, g: u64) -> Result<u64, FsError> {
        if g >= self.groups {
            return Err(FsError::Corrupt);
        }
        if let Some(&(_, table)) = self.tables.borrow().iter().find(|(group, _)| *group == g) {
            return Ok(table);
        }
        // Where the group's descriptor is, and what it says.
        let at = ask("descriptor_place", vec![self.geo.clone(), Value::Whole(g as i64)]).ok_or(FsError::Corrupt)?.whole() as u64;
        let mut d = vec![0u8; self.desc_size];
        io.read_at(dev, at, &mut d)?;
        let table = ask("inode_table", vec![Value::of_bytes(d)]).ok_or(FsError::Corrupt)?.whole() as u64;
        let mut tables = self.tables.borrow_mut();
        if tables.len() == TABLES {
            tables.remove(0);
        }
        tables.push((g, table));
        Ok(table)
    }

    pub(super) fn inode(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, n: u32) -> Result<Vec<u8>, FsError> {
        let mut ino = vec![0u8; self.inode_size];
        self.inode_into(io, dev, n, &mut ino)?;
        Ok(ino)
    }

    /// Inode `n`'s bytes read into `ino` (an inode's length).
    fn inode_into(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, n: u32, ino: &mut [u8]) -> Result<(), FsError> {
        if n == 0 {
            return Err(FsError::Corrupt);
        }
        let (g, k) = (((n - 1) / self.inodes_per_group) as u64, ((n - 1) % self.inodes_per_group) as u64);
        let table = self.inode_table(io, dev, g)?;
        let at = table.checked_mul(self.block as u64).and_then(|t| t.checked_add(k * self.inode_size as u64)).ok_or(FsError::Corrupt)?;
        io.read_at(dev, at, ino)
    }

    pub(super) fn size_of(ino: &[u8]) -> u64 {
        ask("size_of", vec![bytes(ino)]).map_or(0, |v| v.whole() as u64)
    }

    /// The file's blocks, as runs.
    pub(super) fn runs(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, ino: &[u8]) -> Result<Vec<Run>, FsError> {
        let map = ask("file_map", vec![bytes(ino), Value::Whole(self.block as i64)]).ok_or(FsError::Corrupt)?;
        let node = map.field(1).map_or(Vec::new(), |n| n.bytes().to_vec());
        let mut out = Vec::new();
        if truth(&map, 0) {
            // ext4: an extent tree, its first node in the inode.
            self.extents(io, dev, node, &mut out, 0)?;
        } else {
            // ext2/ext3: block maps. The first twelve blocks' numbers are in the inode,
            // the rest in lists, and lists of lists; the part joins each lot of numbers
            // onto the runs so far, as they're read.
            let blocks = number(&map, 3) as u64;
            let mut next = (node.len() / 4) as u64;
            Self::joined(&mut out, node, 0)?;
            for (k, depth) in [(0usize, 1u32), (1, 2), (2, 3)] {
                if next >= blocks {
                    break;
                }
                let list = map.field(2).map_or(0, |lists| number(lists, k)) as u64;
                self.mapped(io, dev, list, depth, &mut next, blocks, &mut out)?;
            }
        }
        out.sort_by_key(|r| r.0);
        Ok(out)
    }

    /// Block numbers as they lie in an inode or a list (the file's blocks from `first`
    /// on) joined onto the runs so far, by the part: it's told the last of them, and
    /// gives it back grown or as it was, with the runs after it.
    pub(super) fn joined(out: &mut Vec<Run>, numbers: Vec<u8>, first: u64) -> Result<(), FsError> {
        if numbers.is_empty() {
            return Ok(());
        }
        let before = match out.pop() {
            Some((start, many, place)) => vec![Value::Whole(start as i64), Value::Whole(many as i64), Value::Whole(place.map_or(-1, |p| p as i64))],
            None => Vec::new(),
        };
        out.extend(runs_of(&ask("join_blocks", vec![Value::of_bytes(numbers), Value::Whole(first as i64), Value::of_items(before)]).ok_or(FsError::Corrupt)?));
        Ok(())
    }

    /// ext2/ext3: an indirect block (`depth` levels of lists above the data).
    #[allow(clippy::too_many_arguments)]
    fn mapped(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, at: u64, depth: u32, next: &mut u64, blocks: u64, out: &mut Vec<Run>) -> Result<(), FsError> {
        let per = (self.block / 4) as u64;
        if at == 0 {
            // A hole the size of everything below this list.
            *next += per.pow(depth);
            return Ok(());
        }
        let mut list = self.block_at(io, dev, at)?;
        if depth == 1 {
            // (As many of its numbers as the file still has blocks.)
            let n = per.min(blocks.saturating_sub(*next));
            list.truncate(4 * n as usize);
            Self::joined(out, list, *next)?;
            *next += n;
        } else {
            let below = ask("block_numbers", vec![Value::of_bytes(list)]).ok_or(FsError::Corrupt)?;
            for b in below.items() {
                if *next >= blocks {
                    break;
                }
                self.mapped(io, dev, b.whole() as u64, depth - 1, next, blocks, out)?;
            }
        }
        Ok(())
    }

    /// ext4: a node of the extent tree (in the inode, or a block of its own).
    fn extents(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, node: Vec<u8>, out: &mut Vec<Run>, level: u32) -> Result<(), FsError> {
        if level > 8 {
            return Err(FsError::Corrupt);
        }
        let said = ask("extent_node", vec![Value::of_bytes(node)]).ok_or(FsError::Corrupt)?;
        if !truth(&said, 0) {
            return Err(FsError::Corrupt);
        }
        if truth(&said, 1) {
            out.extend(said.field(2).into_iter().flat_map(runs_of));
        } else {
            for child in said.field(3).map_or(&[][..], Value::items) {
                let node = self.block_at(io, dev, child.whole() as u64)?;
                self.extents(io, dev, node, out, level + 1)?;
            }
        }
        // (It said it had more entries than there's room for: damaged, once those before
        // have been gone through.)
        if truth(&said, 4) {
            return Err(FsError::Corrupt);
        }
        Ok(())
    }

    /// Data kept inside the inode: its first 60 bytes, and the rest in its "system.data"
    /// extended attribute (also inside the inode).
    fn inline(&self, ino: &[u8]) -> Vec<u8> {
        ask("inline_data", vec![bytes(ino)]).map_or(Vec::new(), Value::into_bytes)
    }

    /// `len` bytes from `at` of a file (or folder); `inline`: its data is inside the inode.
    #[allow(clippy::too_many_arguments)]
    fn read_data(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, n: u32, ino: &[u8], inline: bool, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
        if inline {
            let data = self.inline(ino);
            let a = (at as usize).min(data.len());
            let mut out = data[a..a.saturating_add(len).min(data.len())].to_vec();
            out.resize(len, 0);
            return Ok(out);
        }
        let runs = match &self.last {
            Some((m, r)) if *m == n => r.clone(),
            _ => {
                let r = self.runs(io, dev, ino)?;
                self.last = Some((n, r.clone()));
                r
            }
        };
        let mut out = vec![0u8; len];
        let bs = self.block as u64;
        let end = at + len as u64;
        for (first, count, phys) in runs {
            let (r0, r1) = (first.saturating_mul(bs), first.saturating_add(count).saturating_mul(bs));
            if r1 <= at || r0 >= end {
                continue;
            }
            let Some(phys) = phys else { continue };
            let (a, z) = (at.max(r0), end.min(r1));
            let from = phys.checked_mul(bs).and_then(|p| p.checked_add(a - r0)).ok_or(FsError::Corrupt)?;
            let piece = self.read_volume(io, dev, from, (z - a) as usize)?;
            out[(a - at) as usize..(z - at) as usize].copy_from_slice(&piece);
        }
        Ok(out)
    }

    pub fn list(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
        let n = Self::number(dir);
        let ino = self.inode(io, dev, n)?;
        let (kind, size, inline) = facts(&ino).ok_or(FsError::Corrupt)?;
        if kind != 4 {
            return Err(FsError::Corrupt);
        }
        let size = size.min(256 << 20);
        let data = if inline { self.inline(&ino) } else { self.read_data(io, dev, n, &ino, false, 0, size as usize)? };
        // Inline folders start with the parent's number; then names, as in a block.
        let (data, step) = if inline { (data.get(4..).unwrap_or(&[]).to_vec(), data.len().max(1)) } else { (data, self.block) };
        // The names in it, and each one's inode's number.
        let named = ask("dir_names", vec![Value::of_bytes(data), Value::Whole(step as i64), Value::Truth(self.incompat & FILETYPE != 0)]).ok_or(FsError::Corrupt)?.into_items();
        // Their inodes, one after another (those that can be read), for the part to say
        // what each is.
        let mut names: Vec<(u32, String)> = Vec::with_capacity(named.len());
        let mut inodes: Vec<u8> = Vec::with_capacity(named.len() * self.inode_size);
        for entry in named {
            // (A name and its inode's number: the text is taken as the part made it.)
            let mut fields = entry.into_items();
            if fields.len() < 2 {
                continue;
            }
            let child = fields[0].whole() as u32;
            // (Read where it goes among the others; taken off again if it can't be read.)
            let had = inodes.len();
            inodes.resize(had + self.inode_size, 0);
            if self.inode_into(io, dev, child, &mut inodes[had..]).is_err() {
                inodes.truncate(had);
                continue;
            }
            names.push((child, core::mem::replace(&mut fields[1], Value::Nothing).into_text()));
        }
        let said = ask("listed", vec![Value::of_bytes(inodes), Value::Whole(self.inode_size as i64)]).ok_or(FsError::Corrupt)?;
        let mut out = Vec::with_capacity(names.len());
        for ((child, name), what) in names.into_iter().zip(said.items().chunks_exact(3)) {
            // (Shown: files and folders; not links, devices, or what's encrypted.)
            let shown = what[0].whole();
            if shown == 0 {
                continue;
            }
            out.push(DirEntry { name, is_dir: shown == 2, size: what[1].whole() as u64, first_cluster: child, contiguous: false, loc: vec![child as u64], mtime: what[2].whole() as u32 });
        }
        Ok(out)
    }

    pub fn read_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry, offset: u64, len: usize) -> Result<Vec<u8>, FsError> {
        let n = Self::number(file);
        let ino = self.inode(io, dev, n)?;
        let (_, size, inline) = facts(&ino).ok_or(FsError::Corrupt)?;
        if offset >= size {
            return Ok(Vec::new());
        }
        let len = len.min((size - offset) as usize);
        self.read_data(io, dev, n, &ino, inline, offset, len)
    }

    pub fn read_file(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry) -> Result<Vec<u8>, FsError> {
        self.read_part(io, dev, file, 0, file.size as usize)
    }
}
