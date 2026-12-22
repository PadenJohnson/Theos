//! NTFS, read-only: the file system of Windows' own disks and of most big external drives
//! made for Windows. Theos lists folders and reads files; it never writes to one.
//!
//! Everything on an NTFS volume is a record in the Master File Table (the MFT, itself a
//! file: record 0). A record holds attributes: the file's names, its times, and its data,
//! either inside the record ("resident", small files) or as runs of clusters elsewhere. A
//! file with many pieces spreads its attributes over more records, named in an attribute
//! list. A folder is an index of its files' names: a root node inside the record and, for
//! big folders, more nodes in blocks of their own.
//!
//! Read here: resident and run data, holes (sparse files), the part not yet written
//! (zeros), attribute lists, big folders, and files compressed by NTFS itself (LZNT1).
//! Not read: encrypted files (they aren't listed). Not shown: Windows' own system files
//! and folders (hidden and system both), links to other folders (they would list the same
//! files twice), and the short "8.3" names.

use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::{BlockDev, DirEntry, FsError, VolumeIo};
use crate::parts::Value;

const VOLUME_NAME: u32 = 0x60;
const DATA: u32 = 0x80;
const INDEX_ROOT: u32 = 0x90;
const INDEX_ALLOCATION: u32 = 0xA0;
const BITMAP: u32 = 0xB0;
/// "$I30": the name of a folder's index of file names.
const I30: [u16; 4] = [0x24, 0x49, 0x33, 0x30];
/// The root folder's record.
const ROOT: u64 = 5;
/// How many records are remembered.
const KEPT: usize = 48;

fn le16(b: &[u8], p: usize) -> u16 {
    b.get(p..p + 2).map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

/// The kernel's part that says what an NTFS volume's bytes mean (`src/parts/ntfs.bravo`):
/// the boot sector, records and their fix-ups, attributes and run lists, attribute lists,
/// folders' index nodes, names and times. What's read, remembered and unpacked is here.
/// It's asked with Bravo's own values and answers with them: what it's handed and what it
/// gives back aren't made again on the way (a folder's names stay the texts it made).
fn ask(function: &str, args: Vec<Value>) -> Option<Value> {
    crate::parts::ask_values("ntfs", function, args)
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

/// A name's letters, as the part takes them.
fn name_val(name: &[u16]) -> Value {
    Value::of_items(name.iter().map(|&u| Value::Whole(u as i64)).collect())
}

/// Runs as the part gives them: three numbers each (a hole's place is -1).
fn runs_of(v: &Value) -> Vec<Run> {
    v.items().chunks_exact(3).map(|r| (r[0].whole() as u64, r[1].whole() as u64, (r[2].whole() >= 0).then_some(r[2].whole() as u64))).collect()
}

/// A folder's entries as the part gives them (each name taken as it is, not copied).
fn entries_of(v: Value, out: &mut Vec<DirEntry>) {
    let items = v.into_items();
    out.reserve(items.len());
    for e in items {
        let mut fields = e.into_items();
        if fields.len() < 5 {
            continue;
        }
        let number = fields[3].whole() as u64;
        let name = core::mem::replace(&mut fields[0], Value::Nothing).into_text();
        out.push(DirEntry { name, is_dir: fields[1].truth(), size: fields[2].whole() as u64, first_cluster: number as u32, contiguous: false, loc: vec![number], mtime: fields[4].whole() as u32 });
    }
}

/// A run of clusters of a file: its first cluster within the file, how many, and where
/// they are on the volume (None: a hole, which reads as zeros).
type Run = (u64, u64, Option<u64>);

/// Where an attribute's content is.
#[derive(Clone)]
enum Content {
    /// Inside the record.
    Resident(Vec<u8>),
    /// In clusters: the runs, the content's length, how much of it has been written (the
    /// rest reads as zeros), and for a compressed file how many clusters are packed
    /// together (0: not compressed).
    Runs { runs: Vec<Run>, size: u64, valid: u64, unit: u64 },
}

impl Content {
    fn size(&self) -> u64 {
        match self {
            Content::Resident(v) => v.len() as u64,
            Content::Runs { size, .. } => *size,
        }
    }
}

pub struct Ntfs {
    sector: usize,
    cluster: usize,
    /// Bytes in an MFT record.
    rec: usize,
    /// Where the MFT is.
    mft: Vec<Run>,
    /// Records read lately.
    recs: VecDeque<(u64, Vec<u8>)>,
    /// The file read last (players read in pieces): its record and where its data is.
    last: Option<(u64, Content)>,
    /// The piece of a compressed file unpacked last: (record, which piece, its bytes).
    unpacked: Option<(u64, u64, Vec<u8>)>,
    /// Free space (bytes), once counted: Theos never writes here, so it stays true.
    free: Option<u64>,
}

pub fn is_ntfs(b: &[u8]) -> bool {
    ask("is_ntfs", vec![bytes(b)]).is_some_and(|v| v.truth())
}

/// Undo the "fixups" of a record or index block: the last two bytes of each 512 bytes were
/// swapped for a check value when it was written (so a half-written block shows). False
/// if a check value is wrong (then the block is as it was).
pub(crate) fn fixup(b: &mut [u8]) -> bool {
    let Some(f) = ask("fixed", vec![bytes(b)]) else { return false };
    if !truth(&f, 0) {
        return false;
    }
    let fixed = f.field(1).map_or(&[][..], Value::bytes);
    if fixed.len() != b.len() {
        return false;
    }
    b.copy_from_slice(fixed);
    true
}

/// A record of the Master File Table as read, checked ("FILE") and with its fixups undone.
fn record_fixed(raw: Vec<u8>) -> Option<Vec<u8>> {
    let mut f = ask("record_fixed", vec![Value::of_bytes(raw)])?.into_items();
    if f.len() < 2 || !f[0].truth() {
        return None;
    }
    Some(core::mem::replace(&mut f[1], Value::Nothing).into_bytes())
}

/// Unpack NTFS's own compression (LZNT1) into `want` bytes. It works in chunks that each
/// make 4096 bytes: a 2-byte header (length, and whether it's packed at all), then groups
/// of eight items behind a byte of flags: a literal byte, or two bytes meaning "copy so
/// many bytes from so far back", split between length and distance by how far into the
/// chunk the output is.
fn lznt1(src: &[u8], want: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(want);
    let mut p = 0;
    'chunks: while p + 2 <= src.len() && out.len() < want {
        let h = le16(src, p) as usize;
        if h == 0 {
            break;
        }
        p += 2;
        let end = (p + (h & 0xFFF) + 1).min(src.len());
        let start = out.len();
        if h & 0x8000 == 0 {
            out.extend_from_slice(&src[p..end]);
        } else {
            let mut q = p;
            while q < end {
                let flags = src[q];
                q += 1;
                for bit in 0..8 {
                    if q >= end || out.len() - start >= 4096 {
                        break;
                    }
                    if flags >> bit & 1 == 0 {
                        out.push(src[q]);
                        q += 1;
                        continue;
                    }
                    if q + 2 > end {
                        break 'chunks;
                    }
                    let token = le16(src, q) as usize;
                    q += 2;
                    let pos = out.len() - start;
                    if pos == 0 {
                        break 'chunks;
                    }
                    let (mut mask, mut shift) = (0xFFFusize, 12);
                    let mut i = pos - 1;
                    while i >= 0x10 {
                        mask >>= 1;
                        shift -= 1;
                        i >>= 1;
                    }
                    let (back, len) = ((token >> shift) + 1, (token & mask) + 3);
                    if back > pos {
                        break 'chunks;
                    }
                    for _ in 0..len.min(4096 - pos) {
                        out.push(out[out.len() - back]);
                    }
                }
            }
        }
        p = end;
        out.resize(start + 4096, 0);
    }
    out.resize(want, 0);
    out
}

impl Ntfs {
    pub fn mount(dev: &mut dyn BlockDev, start: u64, b: &[u8]) -> Option<(Ntfs, VolumeIo, String, u64)> {
        let g = ask("ntfs_geometry", vec![bytes(b), Value::Whole(dev.block_size() as i64)])?;
        if matches!(g, Value::Nothing) {
            return None;
        }
        let w = |k: usize| number(&g, k);
        let (sector, cluster, rec) = (w(0) as usize, w(1) as usize, w(2) as usize);
        let (size, mft_lcn) = (w(3) as u64, w(4) as u64);
        let mut io = VolumeIo::new(start, sector);
        let mut fs = Ntfs { sector, cluster, rec, mft: Vec::new(), recs: VecDeque::new(), last: None, unpacked: None, free: None };
        // The MFT's own record says where the rest of the MFT is.
        let r0 = fs.read_volume(&mut io, dev, mft_lcn.checked_mul(cluster as u64)?, rec).ok()?;
        let r0 = record_fixed(r0)?;
        fs.mft = runs_of(&ask("mft_runs", vec![Value::of_bytes(r0)])?);
        if fs.mft.is_empty() {
            return None;
        }
        // A very scattered MFT lists more of itself in other records (which lie in the
        // part already known).
        if let Ok(Some(Content::Runs { runs, .. })) = fs.find(&mut io, dev, 0, DATA, &[]) {
            fs.mft = runs;
            fs.recs.clear();
        }
        // The volume's name is in record 3.
        let label = match fs.find(&mut io, dev, 3, VOLUME_NAME, &[]) {
            Ok(Some(Content::Resident(v))) => ask("label_of", vec![Value::of_bytes(v)]).map_or_else(String::new, Value::into_text),
            _ => String::new(),
        };
        Some((fs, io, label, size))
    }

    pub fn root(&self) -> DirEntry {
        DirEntry { name: String::new(), is_dir: true, size: 0, first_cluster: ROOT as u32, contiguous: false, loc: vec![ROOT], mtime: 0 }
    }

    fn number(e: &DirEntry) -> u64 {
        e.loc.first().copied().unwrap_or(e.first_cluster as u64)
    }

    /// Bytes anywhere on the volume.
    fn read_volume(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
        let ss = self.sector as u64;
        let first = at / ss;
        let sectors = (at + len as u64).div_ceil(ss) - first;
        let mut buf = vec![0u8; sectors as usize * self.sector];
        io.read_sectors(dev, first, &mut buf)?;
        let skip = (at - first * ss) as usize;
        if skip == 0 {
            buf.truncate(len);
            return Ok(buf);
        }
        Ok(buf[skip..skip + len].to_vec())
    }

    /// `len` bytes from `at` of something stored in runs (holes are zeros).
    fn read_runs(&self, io: &mut VolumeIo, dev: &mut dyn BlockDev, runs: &[Run], at: u64, len: usize) -> Result<Vec<u8>, FsError> {
        let mut out = vec![0u8; len];
        let cs = self.cluster as u64;
        let end = at + len as u64;
        for &(vcn, count, lcn) in runs {
            let (r0, r1) = (vcn.saturating_mul(cs), vcn.saturating_add(count).saturating_mul(cs));
            if r1 <= at || r0 >= end {
                continue;
            }
            let Some(lcn) = lcn else { continue };
            let (a, z) = (at.max(r0), end.min(r1));
            let piece = self.read_volume(io, dev, lcn * cs + (a - r0), (z - a) as usize)?;
            out[(a - at) as usize..(z - at) as usize].copy_from_slice(&piece);
        }
        Ok(out)
    }

    /// One record of the MFT, checked and with its fixups undone.
    fn record(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, n: u64) -> Result<Vec<u8>, FsError> {
        if let Some((_, r)) = self.recs.iter().find(|(k, _)| *k == n) {
            return Ok(r.clone());
        }
        let at = n.checked_mul(self.rec as u64).ok_or(FsError::Corrupt)?;
        let r = record_fixed(self.read_runs(io, dev, &self.mft, at, self.rec)?).ok_or(FsError::Corrupt)?;
        if self.recs.len() == KEPT {
            self.recs.pop_front();
        }
        self.recs.push_back((n, r.clone()));
        Ok(r)
    }

    /// Where the content of record `n`'s attribute of this kind and name is, put together
    /// from every record the file has. None if it has no such attribute.
    fn find(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, n: u64, kind: u32, name: &[u16]) -> Result<Option<Content>, FsError> {
        let base = self.record(io, dev, n)?;
        let mut runs: Vec<Run> = Vec::new();
        // (size, valid, unit) from the attribute's first piece.
        let mut head: Option<(u64, u64, u64)> = None;
        // What one record holds of it (the part says): its content, if that's inside the
        // record; else the record's runs of it added to the rest.
        let take = |rec: &[u8], runs: &mut Vec<Run>, head: &mut Option<(u64, u64, u64)>| -> Result<Option<Vec<u8>>, FsError> {
            let p = ask("attribute_pieces", vec![bytes(rec), Value::Whole(kind as i64), name_val(name)]).ok_or(FsError::Corrupt)?;
            match number(&p, 0) {
                1 => return Ok(Some(p.field(1).map_or(Vec::new(), |c| c.bytes().to_vec()))),
                2 => return Err(FsError::Io), // encrypted
                _ => {}
            }
            if let Some(r) = p.field(2) {
                runs.extend(runs_of(r));
            }
            if truth(&p, 3) {
                *head = Some((number(&p, 4) as u64, number(&p, 5) as u64, number(&p, 6) as u64));
            }
            Ok(None)
        };
        if let Some(v) = take(&base, &mut runs, &mut head)? {
            return Ok(Some(Content::Resident(v)));
        }
        // More pieces in other records, named in the attribute list.
        let list = ask("attribute_list", vec![Value::of_bytes(base)]).ok_or(FsError::Corrupt)?;
        if truth(&list, 0) {
            let entries = if truth(&list, 1) {
                list.field(2).map_or(Vec::new(), |e| e.bytes().to_vec())
            } else {
                self.read_runs(io, dev, &list.field(3).map_or(Vec::new(), runs_of), 0, number(&list, 4) as usize)?
            };
            let others = ask("listed_records", vec![Value::of_bytes(entries), Value::Whole(kind as i64), name_val(name), Value::Whole(n as i64)]).ok_or(FsError::Corrupt)?;
            for o in others.items() {
                let r = self.record(io, dev, o.whole() as u64)?;
                if let Some(v) = take(&r, &mut runs, &mut head)? {
                    return Ok(Some(Content::Resident(v)));
                }
            }
        }
        let Some((size, valid, unit)) = head else { return Ok(None) };
        runs.sort_by_key(|r| r.0);
        Ok(Some(Content::Runs { runs, size, valid: valid.min(size), unit }))
    }

    /// `len` bytes from `at` of some content (of file `n`, for remembering unpacked pieces).
    fn read_content(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, n: u64, c: &Content, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
        let len = (len as u64).min(c.size().saturating_sub(at)) as usize;
        match c {
            Content::Resident(v) => Ok(v[at as usize..at as usize + len].to_vec()),
            Content::Runs { runs, valid, unit: 0, .. } => {
                let mut out = self.read_runs(io, dev, runs, at, len)?;
                // What was never written reads as zeros, whatever lies in those clusters.
                if at + len as u64 > *valid {
                    out[valid.saturating_sub(at).min(len as u64) as usize..].fill(0);
                }
                Ok(out)
            }
            Content::Runs { runs, unit, .. } => {
                // Compressed: so many clusters at a time are packed into fewer; the rest of
                // each such piece is a hole.
                let piece = *unit * self.cluster as u64;
                let mut out = Vec::with_capacity(len);
                while out.len() < len {
                    let pos = at + out.len() as u64;
                    let k = pos / piece;
                    if !matches!(&self.unpacked, Some((f, u, _)) if *f == n && *u == k) {
                        let (v0, v1) = (k * *unit, (k + 1) * *unit);
                        let real: u64 = runs.iter().filter(|r| r.2.is_some()).map(|&(v, c, _)| (v + c).min(v1).saturating_sub(v.max(v0))).sum();
                        let raw = self.read_runs(io, dev, runs, k * piece, piece as usize)?;
                        let bytes = if real == 0 || real >= *unit { raw } else { lznt1(&raw[..(real * self.cluster as u64) as usize], piece as usize) };
                        self.unpacked = Some((n, k, bytes));
                    }
                    let Some((_, _, bytes)) = &self.unpacked else { break };
                    let from = (pos - k * piece) as usize;
                    let take = (bytes.len() - from).min(len - out.len());
                    out.extend_from_slice(&bytes[from..from + take]);
                }
                Ok(out)
            }
        }
    }

    pub fn list(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
        let n = Self::number(dir);
        let Some(Content::Resident(root)) = self.find(io, dev, n, INDEX_ROOT, &I30)? else { return Err(FsError::Corrupt) };
        // The names in the folder's root node, and whether there are more nodes in blocks
        // of their own (a big folder's), of so many bytes each.
        let mut said = ask("index_root", vec![Value::of_bytes(root)]).ok_or(FsError::Corrupt)?.into_items();
        if said.len() < 3 {
            return Err(FsError::Corrupt);
        }
        let mut out = Vec::new();
        entries_of(core::mem::replace(&mut said[0], Value::Nothing), &mut out);
        let block = said[2].whole() as usize;
        if said[1].truth() {
            // (Those in use are marked in a bitmap; the others may hold anything.)
            let used = match self.find(io, dev, n, BITMAP, &I30)? {
                Some(c) => {
                    let len = c.size().min(1 << 20) as usize;
                    Some(self.read_content(io, dev, n, &c, 0, len)?)
                }
                None => None,
            };
            if let Some(c) = self.find(io, dev, n, INDEX_ALLOCATION, &I30)? {
                for k in 0..(c.size() / block as u64).min(1 << 18) {
                    if used.as_ref().is_some_and(|u| u.get(k as usize / 8).is_none_or(|b| b >> (k % 8) & 1 == 0)) {
                        continue;
                    }
                    let b = self.read_content(io, dev, n, &c, k * block as u64, block)?;
                    let found = ask("index_block", vec![Value::of_bytes(b), Value::Whole(block as i64)]).ok_or(FsError::Corrupt)?;
                    entries_of(found, &mut out);
                }
            }
        }
        Ok(out)
    }

    /// Where a file's data is (remembered for the next piece).
    fn data_of(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, n: u64) -> Result<Content, FsError> {
        if let Some((k, c)) = &self.last {
            if *k == n {
                return Ok(c.clone());
            }
        }
        let c = self.find(io, dev, n, DATA, &[])?.unwrap_or(Content::Resident(Vec::new()));
        self.last = Some((n, c.clone()));
        Ok(c)
    }

    /// Free space in bytes: the clear bits of $Bitmap (record 6, a bit for each cluster),
    /// counted a megabyte at a time, once. A bitmap over 32 MB (a drive of more than a
    /// terabyte, with the usual clusters) isn't read through just for this: TooBig.
    pub fn free_bytes(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Result<u64, FsError> {
        if let Some(f) = self.free {
            return Ok(f);
        }
        let c = self.data_of(io, dev, 6)?;
        let size = c.size();
        if size > 32 << 20 {
            return Err(FsError::TooBig);
        }
        let (mut clear, mut at) = (0u64, 0u64);
        while at < size {
            let piece = self.read_content(io, dev, 6, &c, at, (size - at).min(1 << 20) as usize)?;
            if piece.is_empty() {
                break;
            }
            clear += piece.iter().map(|b| b.count_zeros() as u64).sum::<u64>();
            at += piece.len() as u64;
        }
        let free = clear * self.cluster as u64;
        self.free = Some(free);
        Ok(free)
    }

    pub fn read_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry, offset: u64, len: usize) -> Result<Vec<u8>, FsError> {
        let n = Self::number(file);
        let c = self.data_of(io, dev, n)?;
        if offset >= c.size() {
            return Ok(Vec::new());
        }
        self.read_content(io, dev, n, &c, offset, len)
    }

    pub fn read_file(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry) -> Result<Vec<u8>, FsError> {
        let n = Self::number(file);
        let c = self.data_of(io, dev, n)?;
        if c.size() > super::MAX_FILE {
            return Err(FsError::TooBig);
        }
        self.read_content(io, dev, n, &c, 0, c.size() as usize)
    }
}
