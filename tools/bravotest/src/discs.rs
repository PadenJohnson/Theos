//! The file systems that are the kernel's parts from end to end (`parts/iso.bravo`,
//! `udf.bravo`, `mac.bravo`, all through `src/fs/told.rs`), held to the Rust they were until
//! 23 December 2026 (`src/reference/iso.rs`, `udf.rs`, `hfsplus.rs`): whole volumes gone
//! through side by side (every name, length, place and time; files read here and there and
//! whole), the same volumes damaged where the old reader looks, and drives that can't be
//! read in places. And the discs the old reader couldn't open for a mistake of its own
//! (write-once ones, and UDF 2.50's metadata partitions: it looked for the partitions' names
//! without the star they begin with), made here from one it can, so what's on them is known.
//!
//! `bravotest discs` runs it; `bravotest discs speed` times both. The volumes: every
//! `*.iso` and `*.img` in `~/.cache/theos-test/discs` and `udf`, and `hfs*.img` in
//! `~/.cache/theos-storage/img` and `wr` (tools/README.md says how they were made).

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::time::Instant;

use crate::fs_new::told::{self, Told};
use crate::fs_old::{hfsplus::Hfs, iso::Iso, udf::Udf};
use crate::fsshim::{BlockDev, DirEntry, FsError, VolumeIo};
use crate::six::Dice;
use crate::Score;

/// A drive in memory that remembers where it was read, and can't be read in places.
struct Drive {
    data: Vec<u8>,
    bs: usize,
    looked: Option<Vec<(usize, usize)>>,
    bad: Vec<(usize, usize)>,
}

impl Drive {
    fn new(data: Vec<u8>, bs: usize) -> Drive {
        Drive { data, bs, looked: None, bad: Vec::new() }
    }
    fn blocks(&self) -> u64 {
        (self.data.len() / self.bs) as u64
    }
}

impl BlockDev for Drive {
    fn block_size(&self) -> usize {
        self.bs
    }
    fn read_blocks(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), FsError> {
        let at = usize::try_from(lba).ok().and_then(|l| l.checked_mul(self.bs)).ok_or(FsError::Io)?;
        let end = at.checked_add(buf.len()).filter(|&e| e <= self.data.len()).ok_or(FsError::Io)?;
        if self.bad.iter().any(|&(a, z)| at < z && end > a) {
            return Err(FsError::Io);
        }
        if let Some(l) = &mut self.looked {
            l.push((at, end));
        }
        buf.copy_from_slice(&self.data[at..end]);
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Iso,
    Udf,
    Mac,
}

impl Kind {
    fn part(self) -> (&'static str, bool) {
        match self {
            Kind::Iso => ("iso", true),
            Kind::Udf => ("udf", true),
            Kind::Mac => ("mac", false),
        }
    }
}

/// The old readers behind one face.
enum Old {
    Iso(Iso),
    Udf(Udf),
    Mac(Hfs),
}

trait Reader {
    fn top(&self) -> DirEntry;
    fn names(&mut self, io: &mut VolumeIo, dev: &mut Drive, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError>;
    fn part(&mut self, io: &mut VolumeIo, dev: &mut Drive, file: &DirEntry, at: u64, len: usize) -> Result<Vec<u8>, FsError>;
    fn free(&mut self, io: &mut VolumeIo, dev: &mut Drive) -> Result<u64, FsError>;
}

impl Reader for Old {
    fn top(&self) -> DirEntry {
        match self {
            Old::Iso(f) => f.root(),
            Old::Udf(f) => f.root(),
            Old::Mac(f) => f.root(),
        }
    }
    fn names(&mut self, io: &mut VolumeIo, dev: &mut Drive, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
        match self {
            Old::Iso(f) => f.list(io, dev, dir),
            Old::Udf(f) => f.list(io, dev, dir),
            Old::Mac(f) => f.list(io, dev, dir),
        }
    }
    fn part(&mut self, io: &mut VolumeIo, dev: &mut Drive, file: &DirEntry, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
        match self {
            Old::Iso(f) => f.read_part(io, dev, file, at, len),
            Old::Udf(f) => f.read_part(io, dev, file, at, len),
            Old::Mac(f) => f.read_part(io, dev, file, at, len),
        }
    }
    fn free(&mut self, io: &mut VolumeIo, dev: &mut Drive) -> Result<u64, FsError> {
        match self {
            Old::Mac(f) => f.free_bytes(io, dev),
            _ => Ok(0),
        }
    }
}

impl Reader for Told {
    fn top(&self) -> DirEntry {
        self.root()
    }
    fn names(&mut self, io: &mut VolumeIo, dev: &mut Drive, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
        self.list(io, dev, dir)
    }
    fn part(&mut self, io: &mut VolumeIo, dev: &mut Drive, file: &DirEntry, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
        self.read_part(io, dev, file, at, len)
    }
    fn free(&mut self, io: &mut VolumeIo, dev: &mut Drive) -> Result<u64, FsError> {
        self.free_bytes(io, dev)
    }
}

fn open_old(kind: Kind, dev: &mut Drive) -> Option<(Old, VolumeIo, String, u64)> {
    let (blocks, bs) = (dev.blocks(), dev.bs as u64);
    match kind {
        Kind::Iso => crate::fs_old::iso::is_iso(dev, 0).then(|| Iso::mount(dev, 0)).flatten().map(|(f, i, l, s)| (Old::Iso(f), i, l, s)),
        Kind::Udf => crate::fs_old::udf::is_udf(dev, 0).then(|| Udf::mount(dev, 0, blocks * bs / 2048)).flatten().map(|(f, i, l, s)| (Old::Udf(f), i, l, s)),
        Kind::Mac => {
            let is = dev.data.len() > 1536 && crate::fs_old::hfsplus::is_hfs(&dev.data[1024..1536]) && !dev.bad.iter().any(|b| b.0 < 1536);
            is.then(|| Hfs::mount(dev, 0)).flatten().map(|(f, i, l, s)| (Old::Mac(f), i, l, s))
        }
    }
}

fn open_new(kind: Kind, dev: &mut Drive) -> Option<(Told, VolumeIo, String, u64)> {
    let (part, disc) = kind.part();
    let blocks = dev.blocks();
    told::is_its(part, disc, dev, 0).then(|| Told::mount(part, disc, dev, 0, blocks)).flatten()
}

/// What a volume was gone through for: how many folders at most, how much is read of each
/// file (parts here and there, and whole if it's no longer than this).
#[derive(Clone, Copy)]
struct Look {
    folders: usize,
    files: usize,
    whole: u64,
}

fn hash(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01b3))
}

fn said(r: &Result<Vec<u8>, FsError>) -> String {
    match r {
        Ok(b) => format!("{} bytes {:016x}", b.len(), hash(b)),
        Err(e) => format!("{:?}", e),
    }
}

/// Everything a reader makes of a volume, a line for each thing.
fn gone_through(opened: Option<(impl Reader, VolumeIo, String, u64)>, dev: &mut Drive, look: Look, dice: u64) -> Vec<String> {
    let mut out = Vec::new();
    let Some((mut fs, mut io, label, size)) = opened else { return vec![String::from("not opened")] };
    // (A CD's files had no place but their first sector; that's written out now.)
    let loc = |e: &DirEntry| if e.loc.is_empty() { vec![e.first_cluster as u64] } else { e.loc.clone() };
    let entry = |e: &DirEntry| format!("{:?} folder {} size {} first {} place {:?} changed {}", e.name, e.is_dir, e.size, e.first_cluster, loc(e), e.mtime);
    out.push(format!("{:?}, {} bytes, top {}", label, size, entry(&fs.top())));
    out.push(format!("free {:?}", fs.free(&mut io, dev)));
    let mut d = Dice(dice | 1);
    let mut queue = std::collections::VecDeque::from([(String::from("/"), fs.top())]);
    let (mut folders, mut files) = (0, 0);
    while let Some((path, dir)) = queue.pop_front() {
        folders += 1;
        if folders > look.folders {
            break;
        }
        let list = match fs.names(&mut io, dev, &dir) {
            Ok(l) => l,
            Err(e) => {
                out.push(format!("{}: {:?}", path, e));
                continue;
            }
        };
        for e in list {
            out.push(format!("{}{}", path, entry(&e)));
            if e.is_dir {
                queue.push_back((format!("{}{}/", path, e.name), e));
                continue;
            }
            files += 1;
            if files > look.files {
                continue;
            }
            for _ in 0..3 {
                let at = d.below(e.size + 3);
                let len = 1 + d.below(70_000) as usize;
                out.push(format!("  {} from {}: {}", len, at, said(&fs.part(&mut io, dev, &e, at, len))));
            }
            if e.size <= look.whole {
                out.push(format!("  whole: {}", said(&fs.part(&mut io, dev, &e, 0, e.size as usize))));
            }
        }
    }
    out
}

/// The first line two goings-through differ in.
fn differ(a: &[String], b: &[String]) -> Option<String> {
    if a == b {
        return None;
    }
    let k = a.iter().zip(b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
    Some(format!("line {} of {} and {}\n  Rust:  {}\n  Bravo: {}", k, a.len(), b.len(), a.get(k).map_or("(ends)", |s| s), b.get(k).map_or("(ends)", |s| s)))
}

fn volumes() -> Vec<(PathBuf, Kind)> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut out = Vec::new();
    for folder in ["theos-test/discs", "theos-test/udf", "theos-storage/img", "theos-storage/wr"] {
        let mut here: Vec<PathBuf> = std::fs::read_dir(format!("{home}/.cache/{folder}")).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect()).unwrap_or_default();
        here.sort();
        for p in here {
            let name = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
            if folder.starts_with("theos-storage") {
                // (Of those Theos wrote to when it still did, one: they're alike.)
                if name.starts_with("hfs") && name.ends_with(".img") && (folder.ends_with("img") || name == "hfs.img") {
                    out.push((p, Kind::Mac));
                }
            } else if name.ends_with(".iso") || name.ends_with(".img") {
                out.push((p.clone(), Kind::Iso));
                out.push((p, Kind::Udf));
            }
        }
    }
    out
}

pub fn exact(score: &mut Score) {
    let all = Look { folders: 100_000, files: 100_000, whole: 4 << 20 };
    let some = Look { folders: 40, files: 25, whole: 200_000 };
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut opened = 0;
    for (path, kind) in volumes() {
        let name = format!("{} as {:?}", path.file_name().unwrap().to_string_lossy(), kind);
        // (`DISCS_ONLY=WORDS`: only the volumes whose name and kind have them.)
        if std::env::var("DISCS_ONLY").is_ok_and(|o| !name.contains(&o)) {
            continue;
        }
        let Ok(data) = std::fs::read(&path) else { continue };
        for bs in if kind == Kind::Mac { [512, 4096] } else { [2048, 512] } {
            let mut dev = Drive::new(data.clone(), bs);
            let o = open_old(kind, &mut dev);
            // (The files are read once in each size of blocks for the small volumes; for the
            // Mac's, which have thousands, with small blocks, and some with big ones.)
            let look = if kind == Kind::Mac && bs == 4096 { Look { files: 300, ..all } } else { all };
            let was = gone_through(o, &mut dev, look, 77);
            let n = open_new(kind, &mut dev);
            let is = gone_through(n, &mut dev, look, 77);
            // (A disc the old reader couldn't open, for its mistake.)
            let more = kind == Kind::Udf && was[0] == "not opened" && is[0] != "not opened";
            if was[0] != "not opened" || more {
                opened += 1;
            } else if is[0] == "not opened" {
                continue;
            }
            let bad = if more { None } else { differ(&was, &is) };
            score.check(&format!("discs: {} in blocks of {}: {} things{}", name, bs, is.len(), if more { ", which the Rust didn't open" } else { "" }), bad.is_none(), || bad.unwrap_or_default());
        }
        damaged(score, &name, kind, &data, some);
    }
    std::panic::set_hook(quiet);
    if opened == 0 {
        println!("(no disc or Mac volumes on this computer: discs left out)");
        return;
    }
    made(score);
}

/// A volume damaged where the old reader looks, a few bytes at a time, many times over; and
/// with places that can't be read. The old reader may stop the program on one (it counted on
/// some things being so); the new one never may.
fn damaged(score: &mut Score, name: &str, kind: Kind, data: &[u8], look: Look) {
    let bs = if kind == Kind::Mac { 512 } else { 2048 };
    let mut dev = Drive::new(data.to_vec(), bs);
    dev.looked = Some(Vec::new());
    // (Where it looks for the volume, its folders and its files' places; not the files.)
    let o = open_old(kind, &mut dev);
    if o.is_none() {
        return;
    }
    gone_through(o, &mut dev, Look { files: 0, ..look }, 5);
    let mut places = dev.looked.take().unwrap();
    places.sort_unstable();
    places.dedup();
    let mut d = Dice(0x5eed_0000 + data.len() as u64);
    let rounds: usize = std::env::var("DISCS_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(150);
    let (mut same, mut stopped, mut wrong) = (0, 0, Vec::new());
    for round in 0..rounds {
        let mut undo = Vec::new();
        dev.bad.clear();
        if round % 8 == 7 {
            let &(a, z) = d.pick(&places);
            dev.bad.push((a, z));
        } else {
            for _ in 0..1 + d.below(3) {
                let &(a, z) = d.pick(&places);
                // (Near things that are something as often as not: bytes that aren't nought.)
                let mut at = a + d.below((z - a) as u64) as usize;
                for _ in 0..20 {
                    if dev.data[at] != 0 {
                        break;
                    }
                    at = a + d.below((z - a) as u64) as usize;
                }
                for k in 0..1 + d.below(4) as usize {
                    if at + k < z {
                        undo.push((at + k, dev.data[at + k]));
                        dev.data[at + k] = match d.below(4) {
                            0 => 0,
                            1 => 0xff,
                            2 => dev.data[at + k] ^ (1 << d.below(8)),
                            _ => d.next() as u8,
                        };
                    }
                }
            }
        }
        let was = catch_unwind(AssertUnwindSafe(|| {
            let o = open_old(kind, &mut dev);
            gone_through(o, &mut dev, look, round as u64)
        }));
        let is = catch_unwind(AssertUnwindSafe(|| {
            let n = open_new(kind, &mut dev);
            gone_through(n, &mut dev, look, round as u64)
        }));
        match (was, is) {
            (Ok(was), Ok(is)) => match differ(&was, &is).filter(|_| {
                // (Where a place can't be read, the old DVD reader said the disc is damaged;
                // the new one says it can't be read, which is so.)
                let as_one = |l: &[String]| l.iter().map(|s| s.replace("Corrupt", "Io")).collect::<Vec<_>>();
                kind != Kind::Udf || dev.bad.is_empty() || as_one(&was) != as_one(&is)
            }) {
                None => same += 1,
                Some(w) => wrong.push(format!("round {} (bytes changed: {:x?}): {}", round, undo.iter().map(|&(at, b)| (at, b, dev.data[at])).collect::<Vec<_>>(), w)),
            },
            (Err(_), Ok(_)) => stopped += 1,
            (_, Err(_)) => wrong.push(format!("round {}: the new reader stopped the program", round)),
        }
        for (at, b) in undo.into_iter().rev() {
            dev.data[at] = b;
        }
    }
    score.check(&format!("discs: {} damaged {} times: the same made of {}, and {} the Rust stopped the program on", name, rounds, same, stopped), wrong.is_empty(), || format!("{} times otherwise; {}", wrong.len(), wrong.iter().take(4).cloned().collect::<Vec<_>>().join("\n")));
}

// ---- discs the old reader couldn't open, made from one it can -------------------------------------

fn r16(d: &[u8], at: usize) -> usize {
    u16::from_le_bytes([d[at], d[at + 1]]) as usize
}

fn r32(d: &[u8], at: usize) -> usize {
    u32::from_le_bytes(d[at..at + 4].try_into().unwrap()) as usize
}

fn w16(d: &mut [u8], at: usize, v: usize) {
    d[at..at + 2].copy_from_slice(&(v as u16).to_le_bytes());
}

fn w32(d: &mut [u8], at: usize, v: usize) {
    d[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
}

/// A descriptor's tag number, if its sum is right.
fn tag(d: &[u8]) -> usize {
    let sum = d[..16].iter().enumerate().filter(|(i, _)| *i != 4).fold(0u8, |a, (_, &x)| a.wrapping_add(x));
    if sum == d[4] { r16(d, 0) } else { 0 }
}

/// The tag's sum put right.
fn seal(d: &mut [u8]) {
    d[4] = d[..16].iter().enumerate().filter(|(i, _)| *i != 4).fold(0u8, |a, (_, &x)| a.wrapping_add(x));
}

const S: usize = 2048;

/// A file's entry: its kind of file, its length, and its stretches (short descriptors:
/// bytes, block).
fn file_entry(kind: u8, size: usize, at: &[(usize, usize)]) -> Vec<u8> {
    let mut d = vec![0u8; S];
    w16(&mut d, 0, 261);
    w16(&mut d, 2, 2);
    d[27] = kind;
    w32(&mut d, 56, size);
    w32(&mut d, 172, at.len() * 8);
    for (k, &(bytes, block)) in at.iter().enumerate() {
        w32(&mut d, 176 + 8 * k, bytes);
        w32(&mut d, 180 + 8 * k, block);
    }
    seal(&mut d);
    d
}

/// The disc `data` (one plain partition) with another partition table: these maps, the
/// partition `longer` blocks long now, and the file set in partition `set`. Gives back where
/// the partition starts.
fn mapped(data: &mut [u8], maps: &[Vec<u8>], longer: usize, set: usize) -> usize {
    let mut start = 0;
    for s in 0..data.len() / S {
        let d = &mut data[s * S..(s + 1) * S];
        match tag(d) {
            5 => {
                start = r32(d, 188);
                w32(d, 192, longer);
            }
            6 => {
                w16(d, 256, set);
                w32(d, 268, maps.len());
                w32(d, 264, maps.iter().map(|m| m.len()).sum());
                let mut at = 440;
                for m in maps {
                    d[at..at + m.len()].copy_from_slice(m);
                    at += m.len();
                }
            }
            _ => {}
        }
    }
    start
}

fn plain_map() -> Vec<u8> {
    vec![1, 6, 1, 0, 0, 0]
}

fn named_map(name: &str) -> Vec<u8> {
    let mut m = vec![0u8; 64];
    m[0] = 2;
    m[1] = 64;
    m[5..5 + name.len()].copy_from_slice(name.as_bytes());
    m[36] = 1;
    m
}

/// `data` as a write-once disc: every entry and the file set moved about, and found through
/// the virtual allocation table, written as UDF 2.00 does (a header before it) or as 1.50.
fn write_once(data: &[u8], old_style: bool, d: &mut Dice) -> Vec<u8> {
    let mut disc = data.to_vec();
    let start = (0..disc.len() / S).find(|&s| tag(&disc[s * S..(s + 1) * S]) == 5).map(|s| r32(&disc, s * S + 188)).unwrap();
    let blocks = disc.len() / S - start;
    // (The blocks that are entries or the file set, dealt out among each other's places.)
    let mut moved: Vec<usize> = (0..blocks).filter(|&n| matches!(tag(&disc[(start + n) * S..(start + n + 1) * S]), 256 | 261 | 266)).collect();
    let from = moved.clone();
    for k in (1..moved.len()).rev() {
        moved.swap(k, d.below(k as u64 + 1) as usize);
    }
    let mut table: Vec<usize> = (0..blocks).collect();
    for (&a, &b) in from.iter().zip(&moved) {
        disc[(start + b) * S..(start + b + 1) * S].copy_from_slice(&data[(start + a) * S..(start + a + 1) * S]);
        table[a] = b;
    }
    let mut vat = Vec::new();
    if !old_style {
        vat.resize(152, 0u8);
        w16(&mut vat, 0, 152);
    }
    for &n in &table {
        vat.extend((n as u32).to_le_bytes());
    }
    if old_style {
        vat.push(0);
        let mut name = b"*UDF Virtual Alloc Tbl".to_vec();
        name.resize(31, 0);
        vat.extend(name);
        vat.extend([0xff; 4]);
    }
    let (at, long) = (disc.len() / S - start, vat.len());
    vat.resize(long.div_ceil(S) * S, 0);
    disc.extend(&vat);
    disc.extend(file_entry(if old_style { 0 } else { 248 }, long, &[(long, at)]));
    let longer = disc.len() / S - start;
    mapped(&mut disc, &[named_map("*UDF Virtual Partition"), plain_map()], longer, 0);
    disc
}

/// `data` as UDF 2.50 has it: its partition's blocks in a metadata file, in three stretches
/// that lie elsewhere on the disc in another order.
fn with_metadata(data: &[u8], d: &mut Dice) -> Vec<u8> {
    let mut disc = data.to_vec();
    let start = (0..disc.len() / S).find(|&s| tag(&disc[s * S..(s + 1) * S]) == 5).map(|s| r32(&disc, s * S + 188)).unwrap();
    let blocks = disc.len() / S - start;
    // (What's named in the partition is in the metadata one now, number 1: the folders'
    // names and the file set say so.)
    for n in 0..blocks {
        // (From the block to the disc's end: a long folder's names go across blocks.)
        let b = &mut disc[(start + n) * S..];
        if tag(b) == 256 {
            w16(b, 408, 1);
        }
        let mut p = 0;
        while p + 38 <= b.len() && tag(&b[p..p + 16]) == 257 {
            w16(b, p + 28, 1);
            p += (38 + r16(b, p + 36) + b[p + 19] as usize + 3) & !3;
        }
    }
    // (Cut where an entry begins, which no file's stretch goes across.)
    let entries: Vec<usize> = (1..blocks).filter(|&n| matches!(tag(&disc[(start + n) * S..(start + n + 1) * S]), 261 | 266)).collect();
    let mut cuts = [*d.pick(&entries), *d.pick(&entries)];
    cuts.sort_unstable();
    let pieces = [(0, cuts[0]), (cuts[0], cuts[1]), (cuts[1], blocks)];
    let all = disc[start * S..].to_vec();
    disc[start * S..].fill(0);
    let mut lies = [(0, 0); 3];
    for k in [2, 0, 1] {
        let (a, z) = pieces[k];
        // (A piece may say it's a little short of whole blocks: its last block counts.)
        let short = if z > a { d.below(S as u64) as usize } else { 0 };
        lies[k] = ((z - a) * S - short, disc.len() / S - start);
        disc.extend(&all[a * S..z * S]);
    }
    let lies: Vec<(usize, usize)> = lies.into_iter().filter(|l| l.0 > 0).collect();
    let entry = disc.len() / S - start;
    disc.extend(file_entry(250, blocks * S, &lies));
    let longer = disc.len() / S - start;
    let mut map = named_map("*UDF Metadata Partition");
    w32(&mut map, 40, entry);
    mapped(&mut disc, &[plain_map(), map], longer, 1);
    disc
}

// ---- made up from nothing ----------------------------------------------------------------------------

fn both(v: usize) -> Vec<u8> {
    let mut b = (v as u32).to_le_bytes().to_vec();
    b.extend((v as u32).to_be_bytes());
    b
}

/// A CD with one folder of made-up records: names of every length and sort (Joliet's with
/// halves of pairs, plain ones that aren't UTF-8), Rock Ridge's entries (a real name in
/// pieces, others between, of four bytes and more, some cut short), files in several
/// stretches, any dates and flags.
fn made_cd(d: &mut Dice) -> Vec<u8> {
    let (joliet, rock) = (d.below(2) == 0, d.below(3) > 0);
    let skip = if rock { d.below(5) as usize } else { 0 };
    let mut disc = vec![0u8; 40 * S];
    let mut folder: Vec<u8> = Vec::new();
    let record = |name: &[u8], at: usize, size: usize, flags: u8, more: &[u8], d: &mut Dice| {
        let mut r = vec![0u8, 0];
        r.extend(both(at));
        r.extend(both(size));
        r.extend([d.pick(&[79u8, 80, 119, 124, 255, 0]).to_owned(), d.below(14) as u8, d.below(33) as u8, d.below(25) as u8, d.below(62) as u8, d.below(62) as u8, 0]);
        r.push(flags);
        r.extend([0; 6]);
        r.push(name.len() as u8);
        r.extend(name);
        if name.len() % 2 == 0 {
            r.push(0);
        }
        r.extend(more);
        r.truncate(255);
        r[0] = r.len() as u8;
        r
    };
    let own = [b'S', b'P', 7, 1, 0xBE, 0xEF, skip as u8];
    let mut put = |r: Vec<u8>| {
        if folder.len() % S + r.len() > S {
            folder.resize(folder.len().div_ceil(S) * S, 0);
        }
        folder.extend(r);
    };
    put(record(&[0], 20, 4 * S, 2, if rock { &own } else { &[] }, d));
    put(record(&[1], 20, 4 * S, 2, &[], d));
    let mut last: Vec<u8> = Vec::new();
    for _ in 0..d.below(40) {
        let mut name: Vec<u8> = if joliet {
            (0..d.below(12)).flat_map(|_| (*d.pick(&[0x41u16, 0x2e, 0x3b, 0xe9, 0x3042, 0xd83c, 0xdfb5, 0xd800, 0x31, 0x20])).to_be_bytes()).collect()
        } else {
            (0..d.below(20)).map(|_| *d.pick(&[b'A', b'.', b';', b'1', b' ', 0xc3, 0xa9, 0xff, b'z', 0, 1])).collect()
        };
        if d.below(6) == 0 {
            name = last.clone();
        }
        last = name.clone();
        let mut more = vec![0u8; skip];
        if rock {
            for _ in 0..d.below(6) {
                match d.below(5) {
                    0 => more.extend([b'S', b'T', 4, 1]),
                    1 => more.extend([b'N', b'M', 5, 1, 0]),
                    2 => more.extend([b'P', b'X', 8, 1, 1, 2, 3, 4]),
                    3 => more.extend([b'N', b'M', d.below(9) as u8, 1, 0, b'q', b'q']),
                    _ => {
                        let piece: Vec<u8> = (0..1 + d.below(9)).map(|_| *d.pick(&[b'r', b'.', 0xc3, 0xa9, b';', b'7'])).collect();
                        more.extend([b'N', b'M', 5 + piece.len() as u8, 1, 1]);
                        more.extend(piece);
                    }
                }
            }
        }
        let flags = *d.pick(&[0u8, 0, 0, 1, 2, 0x80, 0x82]);
        put(record(&name, 24 + d.below(10) as usize, d.below(9000) as usize, flags, &more, d));
    }
    folder.resize(4 * S, 0);
    disc[20 * S..24 * S].copy_from_slice(&folder);
    for (k, b) in disc[24 * S..].iter_mut().enumerate() {
        *b = (k * 7 + k / 251) as u8;
    }
    for s in [16, 17] {
        let v = &mut disc[s * S..(s + 1) * S];
        v[0] = if s == 16 { 1 } else if joliet { 2 } else { 3 };
        v[1..6].copy_from_slice(b"CD001");
        v[40..56].copy_from_slice(if s == 16 { b"  A MADE UP CD  " } else { b"\0M\0a\0d\0e\0 \0 \0 \0 " });
        v[80..88].copy_from_slice(&both(40));
        v[88..91].copy_from_slice(b"%/E");
        v[158..166].copy_from_slice(&both(20));
        v[166..174].copy_from_slice(&both(4 * S));
    }
    disc[18 * S] = 255;
    disc[18 * S + 1..18 * S + 6].copy_from_slice(b"CD001");
    disc
}

fn made_cds(score: &mut Score) {
    let look = Look { folders: 60, files: 100, whole: 1 << 20 };
    let mut d = Dice(0xcd_1234);
    let (mut wrong, mut stopped, mut things) = (Vec::new(), 0, 0);
    for round in 0..600 {
        let mut dev = Drive::new(made_cd(&mut d), S);
        let was = catch_unwind(AssertUnwindSafe(|| {
            let o = open_old(Kind::Iso, &mut dev);
            gone_through(o, &mut dev, look, round)
        }));
        let n = open_new(Kind::Iso, &mut dev);
        let is = gone_through(n, &mut dev, look, round);
        things += is.len();
        match was {
            Ok(was) => {
                if let Some(w) = differ(&was, &is) {
                    wrong.push(format!("round {}: {}", round, w));
                }
            }
            Err(_) => stopped += 1,
        }
    }
    score.check(&format!("discs: 600 made-up CDs, {} things: names, dates and stretches as in Rust ({} the Rust stopped the program on)", things, stopped), wrong.is_empty(), || format!("{} otherwise; {}", wrong.len(), wrong[..wrong.len().min(4)].join("\n")));
}

/// The Mac's names, asked one by one: every pair that's put together, Korean syllables from
/// their parts, halves of pairs, signs; and files longer than their pieces, at places made up
/// on a real volume.
fn mac_pieces(score: &mut Score) {
    use crate::parts::{ask_values, Value};
    let mut d = Dice(0x3ac);
    let mut wrong = Vec::new();
    let mut asked = 0;
    let mut hold = |units: Vec<u16>, wrong: &mut Vec<String>| {
        let raw: Vec<u8> = units.iter().flat_map(|u| u.to_be_bytes()).collect();
        let was = crate::fs_old::hfsplus::name_of(&raw);
        let is = ask_values("mac", "shown_name", vec![Value::of_bytes(raw), Value::Whole(0), Value::Whole(units.len() as i64)]);
        asked += 1;
        if is.as_ref().map(Value::text) != Some(was.as_str()) {
            wrong.push(format!("{:04x?}: Rust {:?}, Bravo {:?}", units, was, is.as_ref().map(Value::text)));
        }
    };
    for &(a, b, _) in crate::fs_old::composed() {
        hold(vec![0x41, a, b, 0x301], &mut wrong);
    }
    let some = [0x41u16, 0x65, 0x2f, 0x3a, 0x301, 0x308, 0x300, 0x323, 0x1100, 0x1112, 0x1113, 0x1161, 0x1175, 0x1176, 0x11a7, 0x11a8, 0x11c2, 0x11c3, 0xac00, 0xac01, 0xd7a3, 0xd788, 0xd83c, 0xdfb5, 0xdc00, 0x3099, 0x304b, 0x0, 0xffff];
    for _ in 0..6000 {
        let n = d.below(9) as usize;
        hold((0..n).map(|_| *d.pick(&some)).collect(), &mut wrong);
    }
    for a in 0x1100..0x1113u16 {
        for b in 0x1161..0x1176 {
            hold(vec![a, b, 0x11a7 + d.below(30) as u16, a], &mut wrong);
        }
    }
    score.check(&format!("discs: {} names as a Mac keeps them, put together as in Rust", asked), wrong.is_empty(), || wrong[..wrong.len().min(6)].join("\n"));

    let home = std::env::var("HOME").unwrap_or_default();
    let Ok(data) = std::fs::read(format!("{home}/.cache/theos-storage/img/hfs.img")) else { return };
    let mut dev = Drive::new(data, 512);
    let (Some((mut o, mut io1, ..)), Some((mut n, mut io2, ..))) = (open_old(Kind::Mac, &mut dev), open_new(Kind::Mac, &mut dev)) else { return };
    let mut wrong = Vec::new();
    for round in 0..1500u64 {
        let pieces = d.below(5) as usize;
        let mut place = vec![900_000 + round, 0, 0];
        let mut blocks = 0;
        for _ in 0..pieces {
            let many = 1 + d.below(9);
            place.extend([d.below(15000), many]);
            blocks += many;
        }
        place[2] = blocks + (d.below(8) == 0) as u64;
        place[1] = (blocks * 4096 + d.below(9000)).saturating_sub(d.below(9000));
        if d.below(4) == 0 {
            // (Right at the edge of its pieces.)
            place[1] = (blocks * 4096 + d.below(3)).saturating_sub(1);
        }
        let e = DirEntry { name: String::from("made up"), is_dir: false, size: place[1], first_cluster: place[0] as u32, contiguous: false, loc: place, mtime: 0 };
        for whole in [true, false] {
            let (at, len) = if whole { (0, e.size as usize) } else { (d.below(e.size + 2), 1 + d.below(20_000) as usize) };
            let (was, is) = (said(&o.part(&mut io1, &mut dev, &e, at, len)), said(&n.part(&mut io2, &mut dev, &e, at, len)));
            if was != is {
                wrong.push(format!("round {}, {:?}, {} from {}: Rust {}, Bravo {}", round, e.loc, len, at, was, is));
            }
        }
    }
    score.check("discs: 1,500 files at made-up places on a Mac's volume, some longer than their pieces, read as in Rust", wrong.is_empty(), || format!("{} otherwise; {}", wrong.len(), wrong[..wrong.len().min(4)].join("\n")));
}

/// The write-once and metadata discs: each has to show what the disc it was made from does.
fn made(score: &mut Score) {
    let home = std::env::var("HOME").unwrap_or_default();
    let all = Look { folders: 100_000, files: 100_000, whole: 4 << 20 };
    made_cds(score);
    mac_pieces(score);
    for name in ["theos-test/udf/udfonly.iso", "theos-test/discs/all.iso"] {
        let Ok(data) = std::fs::read(format!("{home}/.cache/{name}")) else { continue };
        let short = name.rsplit('/').next().unwrap();
        let mut dev = Drive::new(data.clone(), S);
        let o = open_old(Kind::Udf, &mut dev);
        let mut want = gone_through(o, &mut dev, all, 9);
        // (The label's line has the volume's length, which is another now.)
        want.remove(0);
        let mut d = Dice(0xd15c);
        let mut wrong = Vec::new();
        let mut rust = 0;
        for round in 0..9 {
            let (how, disc, set) = match round % 3 {
                0 => ("write-once, as UDF 2.00", write_once(&data, false, &mut d), 0),
                1 => ("write-once, as UDF 1.50", write_once(&data, true, &mut d), 0),
                _ => ("with a metadata partition", with_metadata(&data, &mut d), 1),
            };
            let mut dev = Drive::new(disc, S);
            let n = open_new(Kind::Udf, &mut dev);
            let mut got = gone_through(n, &mut dev, all, 9);
            got.remove(0);
            let want: Vec<String> = want.iter().map(|l| if set == 1 { l.replace("place [0, ", "place [1, ") } else { l.clone() }).collect();
            if let Some(w) = differ(&want, &got) {
                wrong.push(format!("{}: {}", how, w));
            }
            let o = catch_unwind(AssertUnwindSafe(|| {
                let o = open_old(Kind::Udf, &mut dev);
                gone_through(o, &mut dev, all, 9)
            }));
            if o.is_ok_and(|mut o| {
                o.remove(0);
                o == want
            }) {
                rust += 1;
            }
        }
        score.check(&format!("discs: {} made a write-once disc and one with a metadata partition, 9 in all: each shows its {} things ({} of the 9 did in Rust)", short, want.len(), rust), wrong.is_empty(), || wrong.join("\n"));
    }
}

pub fn speed() {
    let all = Look { folders: 100_000, files: 0, whole: 0 };
    for (path, kind) in volumes() {
        let Ok(data) = std::fs::read(&path) else { continue };
        let mut dev = Drive::new(data, if kind == Kind::Mac { 512 } else { 2048 });
        if open_old(kind, &mut dev).is_none() {
            continue;
        }
        let mut best = (f64::MAX, f64::MAX);
        let mut things = 0;
        for _ in 0..5 {
            let t = Instant::now();
            let o = open_old(kind, &mut dev);
            things = gone_through(o, &mut dev, all, 1).len();
            best.0 = best.0.min(t.elapsed().as_secs_f64());
            let t = Instant::now();
            let n = open_new(kind, &mut dev);
            gone_through(n, &mut dev, all, 1);
            best.1 = best.1.min(t.elapsed().as_secs_f64());
        }
        println!("{:>8.2} ms Rust  {:>8.2} ms Bravo  {:>5.1} times  {} things  {} as {:?}", best.0 * 1e3, best.1 * 1e3, best.1 / best.0, things, path.file_name().unwrap().to_string_lossy(), kind);
    }
}

/// Every file of a disc or a Mac's volume as the Rust that was replaced reads it (`bravotest
/// discs files IMAGE`), as `ntfscheck::files` writes them: for the kernel's `selftest=files`.
pub fn files(image: &std::path::Path) -> i32 {
    let Ok(data) = std::fs::read(image) else {
        println!("can't read {}", image.display());
        return 2;
    };
    for kind in [Kind::Mac, Kind::Iso, Kind::Udf] {
        let mut dev = Drive::new(data.clone(), if kind == Kind::Mac { 512 } else { 2048 });
        let Some((mut fs, mut io, ..)) = open_old(kind, &mut dev) else { continue };
        let mut lines = Vec::new();
        let mut todo = vec![(String::new(), fs.top())];
        while let Some((path, dir)) = todo.pop() {
            for e in fs.names(&mut io, &mut dev, &dir).unwrap_or_default() {
                let p = format!("{}/{}", path, e.name);
                if e.is_dir {
                    todo.push((p, e));
                } else if let Ok(b) = fs.part(&mut io, &mut dev, &e, 0, e.size as usize) {
                    lines.push(format!("{}|{}|{:08x}", p, b.len(), bravotest::math::check::crc32(&b)));
                }
            }
        }
        lines.sort();
        lines.iter().for_each(|l| println!("{}", l));
        return 0;
    }
    println!("{} isn't a disc or a Mac's volume", image.display());
    2
}
