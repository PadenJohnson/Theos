//! NTFS's reading in Bravo (`src/parts/ntfs.bravo`, asked by `src/fs/ntfs.rs`) held against
//! the Rust it replaced on 22 December 2026 (`src/reference/ntfs.rs`): the NTFS volumes among
//! the disk images on this computer (made by `mkntfs`, filled through Linux's own NTFS, with
//! big folders, compressed files, files with holes, a file in thousands of pieces, deleted
//! files, other sizes of sector and cluster, and Windows-like disks among them), each as it
//! is, damaged many times where its records and index blocks lie, and with one mistake at a
//! time aimed at one thing a record or a folder's entry says. For each: whether its boot
//! sector is one, mounting it (label, size), every folder listed, files read whole and in
//! parts, the free space: the two ways the same.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::fatcheck::Mem;
use crate::fsshim::{BlockDev, FsError};
use crate::six::Dice;
use crate::Score;

fn hash(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01b3))
}

fn said(r: &Result<Vec<u8>, FsError>) -> String {
    match r {
        Ok(b) => format!("{} bytes {:016x}", b.len(), hash(b)),
        Err(e) => format!("{:?}", e),
    }
}

/// How much of a volume is looked at: so many folders down, so many entries of a folder, so
/// many files read, and the longest file read whole.
#[derive(Clone, Copy)]
struct Look {
    deep: usize,
    wide: usize,
    files: usize,
    whole: u64,
}

const EVERYTHING: Look = Look { deep: 12, wide: 100_000, files: 400, whole: 16 << 20 };
const SOME: Look = Look { deep: 4, wide: 300, files: 40, whole: 4 << 20 };
/// Every folder to its end, and fewer files read (with those a mistake may be aimed at).
const FOLDERS: Look = Look { deep: 12, wide: 100_000, files: 60, whole: 16 << 20 };

/// Everything a reader makes of a volume, written out: whether it's NTFS, what mounting it
/// says, every folder's entries, files read whole and in four parts (so many of them, and
/// whichever of `must` come by), and the free space. `seen`: the records of the files read.
macro_rules! survey {
    ($name:ident, $m:ident) => {
        fn $name(dev: &mut Mem, start: u64, look: Look, must: &[u64], seen: &mut Vec<u64>) -> String {
            use crate::$m::ntfs;
            let mut out = String::new();
            let mut boot = vec![0u8; dev.bs.max(512)];
            if dev.read_blocks(start, &mut boot).is_err() {
                return String::from("unreadable");
            }
            if !ntfs::is_ntfs(&boot) {
                return String::from("not NTFS\n");
            }
            let Some((mut fs, mut io, label, size)) = ntfs::Ntfs::mount(dev, start, &boot) else { return String::from("NTFS that doesn't mount\n") };
            out += &format!("label {:?}, {} bytes\n", label, size);
            let mut stack = vec![(fs.root(), 0usize)];
            let mut read = 0;
            while let Some((d, depth)) = stack.pop() {
                match fs.list(&mut io, dev, &d) {
                    Err(e) => out += &format!("listing {:?}: {:?}\n", d.name, e),
                    Ok(list) => {
                        out += &format!("{:?} has {}\n", d.name, list.len());
                        for e in list.iter().take(look.wide) {
                            out += &format!("{:?}\n", e);
                            if e.is_dir {
                                if depth < look.deep && e.loc != d.loc {
                                    stack.push((e.clone(), depth + 1));
                                }
                            } else if read < look.files || e.loc.first().is_some_and(|n| must.contains(n)) {
                                read += 1;
                                seen.extend(e.loc.first());
                                if e.size <= look.whole {
                                    out += &format!("  whole: {}\n", said(&fs.read_file(&mut io, dev, e)));
                                }
                                for (k, len) in [(3u64, 1usize), (10, 4096), (17, 70_000), (5, 70_000)] {
                                    let off = (e.size.wrapping_mul(k) / 11).min(e.size.wrapping_add(10));
                                    out += &format!("  {} at {}: {}\n", len, off, said(&fs.read_part(&mut io, dev, e, off, len)));
                                }
                            }
                        }
                    }
                }
            }
            out += &format!("free: {:?}\n", fs.free_bytes(&mut io, dev));
            out
        }
    };
}

survey!(survey_old, fs_old);
survey!(survey_new, fs_new);

/// The NTFS volumes in the disk images on this computer: where each starts in its image.
fn found() -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let Some(home) = std::env::var_os("HOME") else { return out };
    let home = Path::new(&home);
    let mut images: Vec<PathBuf> = Vec::new();
    for folder in [".cache/theos-test/ntfs", ".cache/theos-storage/ntfsdel"] {
        if let Ok(read) = std::fs::read_dir(home.join(folder)) {
            images.extend(read.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().and_then(|e| e.to_str()) == Some("img")));
        }
    }
    images.sort();
    for p in images {
        if p.metadata().map_or(true, |m| m.len() > 320 << 20) {
            continue;
        }
        let Ok(data) = std::fs::read(&p) else { continue };
        // (A volume at the image's start, or at one of a partition table's megabytes.)
        let mut starts = vec![0usize];
        starts.extend((1..=160).map(|mb| mb << 20));
        for at in starts {
            if data.get(at + 3..at + 11) == Some(b"NTFS    ") && data.get(at + 510..at + 512) == Some(&[0x55, 0xAA]) {
                out.push((p.clone(), (at / 512) as u64));
            }
        }
    }
    out
}

// ---- what a volume's own bytes say, for aiming at ----------------------------------------------

fn r16(d: &[u8], at: usize) -> usize {
    d.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize)
}

fn r32(d: &[u8], at: usize) -> usize {
    d.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

fn r64(d: &[u8], at: usize) -> u64 {
    d.get(at..at + 8).map_or(0, |b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
}

fn byte(d: &[u8], at: usize) -> u8 {
    d.get(at).copied().unwrap_or(0)
}

/// Bytes changed in an image, what was there remembered so it can be put back.
fn put(data: &mut [u8], undo: &mut Vec<(usize, u8)>, at: usize, bytes: &[u8]) {
    for (k, &b) in bytes.iter().enumerate() {
        if at + k < data.len() {
            undo.push((at + k, data[at + k]));
            data[at + k] = b;
        }
    }
}

/// Where a record's attributes lie in the image (each: its place and its length), read as
/// the record is on the disk.
fn attributes_at(data: &[u8], r: usize) -> Vec<(usize, usize)> {
    let end = (r + r32(data, r + 0x1C).clamp(512, 65536)).min(data.len());
    let mut p = r + r16(data, r + 0x14);
    let mut out = Vec::new();
    while p + 16 <= end && r32(data, p) != 0xFFFF_FFFF {
        let len = r32(data, p + 4);
        if len < 16 || p + len > end {
            break;
        }
        out.push((p, len));
        p += len;
    }
    out
}

/// Where the entries with a file's name lie in an index node (its header at `node`, its
/// room ending at `limit`).
fn entries_at(data: &[u8], node: usize, limit: usize) -> Vec<usize> {
    let mut p = node + r32(data, node);
    let stop = (node + r32(data, node + 4)).min(limit).min(data.len());
    let mut out = Vec::new();
    while p + 16 <= stop {
        let len = r16(data, p + 8);
        if r16(data, p + 12) & 2 != 0 || len < 16 || p + len > stop {
            break;
        }
        if r16(data, p + 10) >= 66 {
            out.push(p);
        }
        p += len;
    }
    out
}

/// Where a record's attribute list's entries lie in the image and how many bytes of them
/// there are: inside the record, or in the first run of the clusters it's kept in.
fn list_at(data: &[u8], attrs: &[(usize, usize)], origin: usize, cluster: usize) -> Option<(usize, usize)> {
    let &(p, len) = attrs.iter().find(|&&(p, _)| r32(data, p) == 0x20)?;
    if byte(data, p + 8) == 0 {
        return Some((p + r16(data, p + 0x14), r32(data, p + 0x10)));
    }
    let q = p + r16(data, p + 0x20);
    let head = byte(data, q) as usize;
    let (ls, os) = (head & 15, head >> 4);
    if ls == 0 || ls > 8 || os == 0 || os > 8 || q + 1 + ls + os > p + len {
        return None;
    }
    let (mut clusters, mut lcn) = (0u64, 0u64);
    for k in (0..ls).rev() {
        clusters = clusters << 8 | byte(data, q + 1 + k) as u64;
    }
    for k in (0..os).rev() {
        lcn = lcn << 8 | byte(data, q + 1 + ls + k) as u64;
    }
    let place = origin.checked_add((lcn as usize).checked_mul(cluster)?)?;
    let length = (r64(data, p + 0x30) as usize).min((clusters as usize).saturating_mul(cluster));
    (place.checked_add(length)? <= data.len()).then_some((place, length))
}

/// What a volume's own bytes say of where things are, for aiming a mistake at one of them.
struct Places {
    /// The records in use: where each lies in the image.
    records: Vec<usize>,
    /// Those of the first files the reading reads, and of files kept in some unusual way
    /// (in pieces over several records, packed, with holes, longer than what was written).
    chosen: Vec<usize>,
    /// The numbers of those kept in an unusual way (to be read whatever else is).
    must: Vec<u64>,
    /// Those with an attribute list.
    listed: Vec<usize>,
    /// The index nodes: where each one's header lies and where its room ends.
    nodes: Vec<(usize, usize)>,
    /// The records in use and the index blocks together, in the order they lie.
    blocks: Vec<usize>,
    /// Where the volume begins in the image, and a cluster's bytes.
    origin: usize,
    cluster: usize,
}

fn places(data: &[u8], start: u64, seen: &[u64]) -> Places {
    let origin = start as usize * 512;
    let sector = r16(data, origin + 0x0B);
    let per = byte(data, origin + 0x0D);
    let cluster = if per > 128 { sector.checked_shl(256 - per as u32).unwrap_or(0) } else { sector * per as usize };
    // (The copy of the first records, which isn't read: mistakes there show nothing.)
    let mirror = origin.saturating_add((r64(data, origin + 0x38) as usize).saturating_mul(cluster));
    let mut at = Places { records: Vec::new(), chosen: Vec::new(), must: Vec::new(), listed: Vec::new(), nodes: Vec::new(), blocks: Vec::new(), origin, cluster };
    let mut p = origin;
    while p + 0x30 <= data.len() {
        if &data[p..p + 4] == b"INDX" {
            at.blocks.push(p);
            let node = p + 0x18;
            at.nodes.push((node, (node + r32(data, node + 8)).min(p + 65536).min(data.len())));
        } else if &data[p..p + 4] == b"FILE" && r16(data, p + 0x16) & 1 != 0 && !(p >= mirror && p < mirror + 4 * 1024) {
            at.records.push(p);
            at.blocks.push(p);
            let attrs = attributes_at(data, p);
            // (Its number is in a record that keeps its fix-ups where NTFS 3.1 does.)
            let number = (r16(data, p + 4) == 0x30).then(|| r32(data, p + 0x2C) as u64);
            let read = number.is_some_and(|n| seen.iter().take(FOLDERS.files).any(|&s| s == n));
            let mut unusual = false;
            for &(a, _) in &attrs {
                let kind = r32(data, a);
                let outside = byte(data, a + 8) != 0;
                if kind == 0x90 && !outside {
                    let content = a + r16(data, a + 0x14);
                    at.nodes.push((content + 16, content + r32(data, a + 0x10)));
                }
                if kind == 0x20 {
                    at.listed.push(p);
                    unusual = true;
                }
                if kind == 0x80 && outside && (r16(data, a + 12) != 0 || r64(data, a + 0x38) != r64(data, a + 0x30)) {
                    unusual = true;
                }
            }
            if unusual && at.must.len() < 48 {
                at.must.extend(number);
            }
            if read || unusual {
                at.chosen.push(p);
            }
        }
        p += 512;
    }
    at
}

/// A Windows time worth trying: where FAT's years begin and end, a leap day and a day that
/// isn't one, any second of twenty centuries, any 64 bits.
fn time(d: &mut Dice) -> u64 {
    const DAY: u64 = 86_400;
    // (Days from 1601: to 1980, to 2108, to 29 February 2000, to 28 February 2100.)
    let secs = match d.below(8) {
        0 => 138_426 * DAY - 1 - d.below(3),
        1 => 138_426 * DAY + d.below(3),
        2 => 185_177 * DAY - 1 - d.below(3),
        3 => 185_177 * DAY + d.below(3),
        4 => (138_426 + 7_364) * DAY + d.below(2 * DAY) - DAY,
        5 => (138_426 + 43_888) * DAY + d.below(3 * DAY),
        6 => d.below(1 << 36),
        _ => return d.next(),
    };
    secs * 10_000_000 + d.below(10_000_000)
}

/// One thing a folder's entry says, changed (the entry at `p` of an index node).
fn aim_entry(data: &mut [u8], undo: &mut Vec<(usize, u8)>, d: &mut Dice, p: usize) {
    let key = p + 16;
    let letters = byte(data, key + 64) as usize;
    match d.below(15) {
        // A short 8.3 name, which isn't shown; or another kind of name.
        0 => put(data, undo, key + 65, &[2]),
        1 => put(data, undo, key + 65, &[d.below(5) as u8]),
        // Hidden and system (not shown), or one of the two (shown).
        2 => put(data, undo, key + 56, &[byte(data, key + 56) | 6]),
        3 => put(data, undo, key + 56, &[byte(data, key + 56) | [2u8, 4][d.below(2) as usize]]),
        // A link to somewhere else (not shown if it's a folder), encrypted (not shown),
        // a folder or not.
        4 => put(data, undo, key + 57, &[byte(data, key + 57) | 4]),
        5 => put(data, undo, key + 57, &[byte(data, key + 57) | 0x40]),
        6 => put(data, undo, key + 59, &[byte(data, key + 59) ^ 0x10]),
        // Its record's number: one of NTFS's own (not shown), or any, with the other bits
        // kept with it.
        7 => put(data, undo, p, &[d.below(40) as u8, 0, 0, 0, 0, 0]),
        8 => put(data, undo, p, &d.next().to_le_bytes()),
        // How many letters its name has.
        9 => put(data, undo, key + 64, &[d.next() as u8]),
        // Letters that are halves of a pair: a pair, a first half alone, a second half
        // alone; anywhere in the name, or at its end.
        10 => {
            let i = if d.below(3) == 0 { letters.saturating_sub(1) } else { d.below(letters.max(1) as u64) as usize };
            let halves: &[u8] = [&[0x3Du8, 0xD8, 0x00, 0xDE][..], &[0x00, 0xD8], &[0x00, 0xDC], &[0xFF, 0xDB, 0xFF, 0xDF], &[0xFF, 0xDB, 0x41, 0x00]][d.below(5) as usize];
            // (Mostly kept within the name; now and then its second half lies just past it.)
            let within = if d.below(5) == 0 { halves.len() } else { halves.len().min(2 * letters.saturating_sub(i)) };
            put(data, undo, key + 66 + 2 * i, &halves[..within]);
        }
        // The first half of a pair as the name's last letter, and a second half just past
        // the name (which is no part of it).
        13 if letters > 0 => put(data, undo, key + 66 + 2 * (letters - 1), &[0x3D, 0xD8, 0x00, 0xDE]),
        // When it was changed.
        11 => put(data, undo, key + 16, &time(d).to_le_bytes()),
        // Its length.
        12 => {
            let size = [d.next(), d.below(1 << 24), 0, (1 << 32) + d.below(9000), u64::MAX, r64(data, key + 48).wrapping_add(d.below(3000))][d.below(6) as usize];
            put(data, undo, key + 48, &size.to_le_bytes());
        }
        // The entry's own lengths and marks.
        _ => match d.below(3) {
            0 => put(data, undo, p + 8, &[d.below(200) as u8]),
            1 => put(data, undo, p + 10, &[d.below(200) as u8]),
            _ => put(data, undo, p + 12, &[byte(data, p + 12) ^ [1u8, 2][d.below(2) as usize]]),
        },
    }
}

/// One thing an index node says of itself, changed (its header at `node`): where its
/// entries begin and end, whether there are more nodes below; for a folder's root node, how
/// big the folder's index blocks are; for an index block, its fix-ups.
fn aim_node(data: &mut [u8], undo: &mut Vec<(usize, u8)>, d: &mut Dice, node: usize) {
    let block = node >= 0x18 && data.get(node - 0x18..node - 0x14) == Some(b"INDX");
    match d.below(6) {
        0 => put(data, undo, node, &(d.below(96) as u32).to_le_bytes()),
        1 => {
            let length = [d.below(5000) as u32, r32(data, node + 4) as u32 / 2, 0, u32::MAX][d.below(4) as usize];
            put(data, undo, node + 4, &length.to_le_bytes());
        }
        2 => put(data, undo, node + 12, &[byte(data, node + 12) ^ [1u8, 2, 3][d.below(3) as usize]]),
        _ if block => {
            if d.below(2) == 0 {
                put(data, undo, node - 0x18 + 4, &(d.below(64) as u16).to_le_bytes());
            } else {
                put(data, undo, node - 0x18 + 6, &(d.below(12) as u16).to_le_bytes());
            }
        }
        _ => {
            let size = [0u32, 1, 511, 512, 1024, 4096, 8192, 1 << 20, (1 << 20) + 512, u32::MAX, 4095, 2048][d.below(12) as usize];
            put(data, undo, node - 16 + 8, &size.to_le_bytes());
        }
    }
}

/// A record's or an index block's fix-ups, changed: the last two bytes of one of its
/// sectors (where the check value lies while it's on the disk), the check value itself, or
/// what's kept to be put back at a sector's end.
fn aim_fixups(data: &mut [u8], undo: &mut Vec<(usize, u8)>, d: &mut Dice, block: usize) {
    let kept = block + r16(data, block + 4);
    let n = r16(data, block + 6);
    if n < 2 {
        return;
    }
    let sector = 1 + d.below(n as u64 - 1) as usize;
    match d.below(5) {
        0 => put(data, undo, block + 512 * sector - 1, &[byte(data, block + 512 * sector - 1) ^ (1 << d.below(8))]),
        1 => put(data, undo, block + 512 * sector - 2, &[byte(data, block + 512 * sector - 2) ^ (1 << d.below(8))]),
        2 => put(data, undo, kept + d.below(2) as usize, &[d.next() as u8]),
        3 => put(data, undo, kept + 2 * sector + d.below(2) as usize, &[d.next() as u8]),
        // (How many there are, and where they're kept.)
        _ => {
            if d.below(2) == 0 {
                put(data, undo, block + 6, &(d.below(12) as u16).to_le_bytes());
            } else {
                put(data, undo, block + 4, &(d.below(1100) as u16).to_le_bytes());
            }
        }
    }
}

/// One thing one of a record's attributes says, changed.
fn aim_attribute(data: &mut [u8], undo: &mut Vec<(usize, u8)>, d: &mut Dice, attrs: &[(usize, usize)]) {
    let (p, len) = attrs[d.below(attrs.len() as u64) as usize];
    let outside = byte(data, p + 8) != 0;
    match (d.below(12), outside) {
        // How much of it has been written: less than its length.
        (0 | 1, true) => {
            let size = r64(data, p + 0x30);
            let valid = if size > 0 { d.next() % size } else { 0 };
            put(data, undo, p + 0x38, &valid.to_le_bytes());
        }
        // Its length: a little less or more, or anything.
        (2, true) => {
            let size = r64(data, p + 0x30);
            let size = [size.saturating_sub(d.below(5000)), size.wrapping_add(d.below(5000)), d.below(1 << 24), d.next()][d.below(4) as usize];
            put(data, undo, p + 0x30, &size.to_le_bytes());
        }
        // Packed or not, so many clusters at a time; encrypted; with holes.
        (3, true) => match d.below(4) {
            0 => {
                put(data, undo, p + 12, &[byte(data, p + 12) ^ 1]);
                put(data, undo, p + 0x22, &[[0u8, 4, 1, 9, 8][d.below(5) as usize]]);
            }
            1 => put(data, undo, p + 0x22, &[d.below(10) as u8]),
            2 => put(data, undo, p + 13, &[byte(data, p + 13) | 0x40]),
            _ => put(data, undo, p + 13, &[byte(data, p + 13) ^ 0x80]),
        },
        // A byte of its run list.
        (4 | 5, true) => {
            let from = r16(data, p + 0x20);
            if from < len {
                let q = p + from + d.below((len - from) as u64) as usize;
                let v = match d.below(4) {
                    0 => byte(data, q) ^ (1 << d.below(8)),
                    1 => byte(data, q) | 0x80,
                    2 => 0,
                    _ => d.next() as u8,
                };
                put(data, undo, q, &[v]);
            }
        }
        // The cluster of the file its runs begin at.
        (6, true) => put(data, undo, p + 0x10, &[0u64, 1, 7, 1 << 40, u64::MAX][d.below(5) as usize].to_le_bytes()),
        // Inside its record: how long its content is, and where.
        (0..=2, false) => {
            if d.below(2) == 0 {
                put(data, undo, p + 0x10, &(d.below(len as u64 + 60) as u32).to_le_bytes());
            } else {
                put(data, undo, p + 0x14, &(d.below(len as u64 + 20) as u16).to_le_bytes());
            }
        }
        // A letter of its content made half of a pair (the volume's name is such content).
        (3, false) => {
            let n = r32(data, p + 0x10);
            if n >= 2 {
                let q = p + r16(data, p + 0x14) + 2 * d.below(n as u64 / 2) as usize;
                put(data, undo, q, [&[0x00u8, 0xD8][..], &[0x00, 0xDC], &[0x3D, 0xD8]][d.below(3) as usize]);
            }
        }
        // Its name: how many letters, and where they are.
        (7, _) | (4, false) => {
            if d.below(2) == 0 {
                put(data, undo, p + 9, &[d.below(6) as u8]);
            } else {
                put(data, undo, p + 10, &(d.below(len as u64 + 10) as u16).to_le_bytes());
            }
        }
        // Whether it's inside its record.
        (8, _) | (5, false) => put(data, undo, p + 8, &[byte(data, p + 8) ^ 1]),
        // Its own length.
        (9, _) | (6, false) => put(data, undo, p + 4, &((d.below(len as u64 + 64) as u32) & !7).to_le_bytes()),
        // Its kind: another attribute's of the same record.
        (10, _) => {
            let (q, _) = attrs[d.below(attrs.len() as u64) as usize];
            put(data, undo, p, &[byte(data, q), byte(data, q + 1), byte(data, q + 2), byte(data, q + 3)]);
        }
        // Anything in its first bytes.
        _ => put(data, undo, p + d.below(len.min(0x48) as u64) as usize, &[d.next() as u8]),
    }
}

/// A second attribute of a kind and name in one record, after one kept in runs: a later
/// attribute given the kind and name of an earlier one that's outside the record.
fn aim_twice(data: &mut [u8], undo: &mut Vec<(usize, u8)>, d: &mut Dice, attrs: &[(usize, usize)]) {
    let outside: Vec<usize> = (0..attrs.len().saturating_sub(1)).filter(|&k| byte(data, attrs[k].0 + 8) != 0).collect();
    if outside.is_empty() {
        return;
    }
    let first = outside[d.below(outside.len() as u64) as usize];
    let (q, _) = attrs[first];
    let (p, _) = attrs[first + 1 + d.below((attrs.len() - first - 1) as u64) as usize];
    put(data, undo, p, &[byte(data, q), byte(data, q + 1), byte(data, q + 2), byte(data, q + 3)]);
    put(data, undo, p + 9, &[byte(data, q + 9)]);
}

/// One thing an entry of a record's attribute list says, changed (`own`: the record's own
/// number).
fn aim_listed(data: &mut [u8], undo: &mut Vec<(usize, u8)>, d: &mut Dice, place: usize, length: usize, own: u64) {
    let mut entries = Vec::new();
    let mut e = place;
    while e + 26 <= place + length {
        let len = r16(data, e + 4);
        if len < 26 || e + len > place + length {
            break;
        }
        entries.push(e);
        e += len;
    }
    if entries.is_empty() {
        return;
    }
    let e = entries[d.below(entries.len() as u64) as usize];
    match d.below(9) {
        // The record it names: the file's own, the one another entry names, any low one.
        0 => put(data, undo, e + 16, &own.to_le_bytes()[..6]),
        1 => {
            let other = entries[d.below(entries.len() as u64) as usize];
            let number = r64(data, other + 16).to_le_bytes();
            put(data, undo, e + 16, &number[..6]);
        }
        2 => put(data, undo, e + 16, &[d.below(64) as u8, 0, 0, 0, 0, 0]),
        // The bits kept with that number, which aren't part of it.
        3 | 4 => put(data, undo, e + 22, &[d.next() as u8, d.next() as u8]),
        // Its kind.
        5 => put(data, undo, e, &[[0x80u8, 0x30, 0x10, 0xA0, 0x90, 0xB0][d.below(6) as usize], 0, 0, 0]),
        // Its name: how many letters, and where.
        6 => {
            if d.below(2) == 0 {
                put(data, undo, e + 6, &[d.below(4) as u8]);
            } else {
                put(data, undo, e + 7, &[d.next() as u8]);
            }
        }
        // Its own length.
        7 => put(data, undo, e + 4, &(d.below(80) as u16).to_le_bytes()),
        // The cluster of the file its piece begins at (which isn't gone by).
        _ => put(data, undo, e + 8, &d.next().to_le_bytes()),
    }
}

/// One mistake aimed at one thing the volume says.
fn aim(data: &mut [u8], undo: &mut Vec<(usize, u8)>, d: &mut Dice, at: &Places) {
    let any = |d: &mut Dice, of: &[usize]| of[d.below(of.len() as u64) as usize];
    if at.records.is_empty() {
        return;
    }
    match d.below(14) {
        13 => {
            // (Mostly among the first: the volume's own files and the first folders.)
            let block = if d.below(2) == 0 { any(d, &at.blocks) } else { any(d, &at.blocks[..at.blocks.len().min(48)]) };
            aim_fixups(data, undo, d, block);
        }
        0..=3 if !at.nodes.is_empty() => {
            let (node, limit) = at.nodes[d.below(at.nodes.len() as u64) as usize];
            let entries = entries_at(data, node, limit);
            if d.below(8) == 0 {
                aim_node(data, undo, d, node);
            } else if !entries.is_empty() {
                let entry = any(d, &entries);
                aim_entry(data, undo, d, entry);
            }
        }
        4..=6 if !at.chosen.is_empty() => {
            let attrs = attributes_at(data, any(d, &at.chosen));
            if !attrs.is_empty() {
                aim_attribute(data, undo, d, &attrs);
            }
        }
        7 | 8 if !at.chosen.is_empty() => {
            let attrs = attributes_at(data, any(d, &at.chosen));
            aim_twice(data, undo, d, &attrs);
        }
        // (The volume's own files: the table of records itself, the volume's name, the map
        // of clusters in use, the root folder.)
        11 => {
            let attrs = attributes_at(data, any(d, &at.records[..at.records.len().min(12)]));
            if !attrs.is_empty() {
                aim_attribute(data, undo, d, &attrs);
            }
        }
        9 | 10 if !at.listed.is_empty() => {
            let r = any(d, &at.listed);
            let attrs = attributes_at(data, r);
            if let Some((place, length)) = list_at(data, &attrs, at.origin, at.cluster) {
                aim_listed(data, undo, d, place, length, r32(data, r + 0x2C) as u64);
            }
        }
        _ => {
            let attrs = attributes_at(data, any(d, &at.records));
            if !attrs.is_empty() {
                if d.below(4) == 0 {
                    aim_twice(data, undo, d, &attrs);
                } else {
                    aim_attribute(data, undo, d, &attrs);
                }
            }
        }
    }
}

// ---- the two readers held together ---------------------------------------------------------------

/// Where a reader stopped last (a panic's place), if it did.
static STOPPED_AT: Mutex<String> = Mutex::new(String::new());

/// What came of the two readers on one volume.
struct Came {
    entries: usize,
    reads: usize,
    /// The Rust stopped (nothing to hold the part's reader to then), and whether the part's
    /// reader stopped there too.
    rust_stopped: bool,
    both_stopped: bool,
}

/// Both readers on one volume: what came of it, or what differed.
fn both(name: &str, m: &mut Mem, start: u64, look: Look, must: &[u64], timed: &mut (f64, f64), seen: &mut Vec<u64>) -> Result<Came, String> {
    let t = std::time::Instant::now();
    let old = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| survey_old(m, start, look, must, &mut Vec::new())));
    timed.0 += t.elapsed().as_secs_f64();
    let old_at = STOPPED_AT.lock().map(|s| s.clone()).unwrap_or_default();
    let t = std::time::Instant::now();
    let new = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| survey_new(m, start, look, must, seen)));
    timed.1 += t.elapsed().as_secs_f64();
    match (old, new) {
        (Ok(o), Ok(n)) => {
            if o != n {
                let line = o.lines().zip(n.lines()).position(|(x, y)| x != y).unwrap_or(o.lines().count().min(n.lines().count()));
                return Err(format!("{}: first difference at line {}\nRust:  {}\nBravo: {}", name, line, o.lines().nth(line).unwrap_or("(nothing)"), n.lines().nth(line).unwrap_or("(nothing)")));
            }
            Ok(Came { entries: o.lines().filter(|l| l.starts_with("DirEntry")).count(), reads: o.lines().filter(|l| l.starts_with("  ")).count(), rust_stopped: false, both_stopped: false })
        }
        (Err(_), new) => {
            if std::env::var_os("NTFS_STOPS").is_some() {
                println!("      {}: the Rust stopped at {}{}", name, old_at, if new.is_err() { format!("; the part's reader at {}", STOPPED_AT.lock().map(|s| s.clone()).unwrap_or_default()) } else { String::new() });
            }
            Ok(Came { entries: 0, reads: 0, rust_stopped: true, both_stopped: new.is_err() })
        }
        (Ok(_), Err(_)) => Err(format!("{}: the part's reader stopped where the Rust didn't, at {}", name, STOPPED_AT.lock().map(|s| s.clone()).unwrap_or_default())),
    }
}

/// NTFS's reading in Bravo held against the Rust it replaced.
pub fn exact(score: &mut Score) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    // (Where the Rust stops, it says where instead of printing.)
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|info| {
        if let Ok(mut s) = STOPPED_AT.lock() {
            *s = info.location().map_or(String::from("somewhere"), |l| format!("{}:{}", l.file().rsplit('/').next().unwrap_or(""), l.line()));
        }
        if std::env::var_os("NTFS_STOPS").is_some() {
            eprintln!("      (stopped: {})", info);
        }
    }));
    let bad = score.bad;
    pieces(score);
    // (NTFS_FIRST: stop at the first difference, for trying deliberate mistakes quickly.)
    let first_only = std::env::var_os("NTFS_FIRST").is_some();
    if first_only && score.bad > bad {
        std::panic::set_hook(quiet);
        return;
    }
    let mut d = Dice(0x0a7f_5c0d);
    let mut wrong: Vec<String> = Vec::new();
    let (mut volumes, mut tried, mut rust_stopped, mut both_stopped, mut entries, mut reads) = (0, 0, 0, 0, 0, 0);
    let (mut whole, mut timed, mut aimed) = ((0.0f64, 0.0f64), (0.0f64, 0.0f64), (0.0f64, 0.0f64));
    for (path, start) in found() {
        if first_only && !wrong.is_empty() {
            break;
        }
        let Ok(data) = std::fs::read(&path) else { continue };
        let mut m = Mem { data, bs: 512 };
        let name = format!("{} (from block {})", path.display(), start);
        volumes += 1;
        let mut count = |came: Result<Came, String>, wrong: &mut Vec<String>| match came {
            Ok(c) => {
                entries += c.entries;
                reads += c.reads;
                rust_stopped += c.rust_stopped as usize;
                both_stopped += c.both_stopped as usize;
            }
            Err(w) => {
                if wrong.len() < 4 {
                    wrong.push(w);
                }
            }
        };
        // The volume as it is: everything, every folder to its end.
        tried += 1;
        let mut seen = Vec::new();
        let before = whole;
        count(both(&name, &mut m, start, EVERYTHING, &[], &mut whole, &mut seen), &mut wrong);
        if std::env::var_os("NTFS_STOPS").is_some() {
            println!("      {}: Rust {:.0} ms, with the part {:.0} ms", name, (whole.0 - before.0) * 1000.0, (whole.1 - before.1) * 1000.0);
        }
        let at = places(&m.data, start, &seen);
        if at.records.is_empty() {
            continue;
        }
        // Damaged where its records and index blocks lie (a few bytes of a few of them, put
        // back after), less of it looked at each time.
        let blocks = &at.blocks;
        for round in 0..60 {
            if first_only && !wrong.is_empty() {
                break;
            }
            let mut undo: Vec<(usize, u8)> = Vec::new();
            for _ in 0..1 + d.below(5) {
                // (Mostly among the first records: the volume's own files and the first folders.)
                let block = if d.below(3) == 0 { blocks[d.below(blocks.len() as u64) as usize] } else { blocks[d.below(blocks.len().min(64) as u64) as usize] };
                let within = if d.below(4) == 0 { 1024 } else { 400 };
                let at = block + d.below(within) as usize;
                if at >= m.data.len() {
                    continue;
                }
                let v = match d.below(5) {
                    0 => m.data[at] ^ (1 << d.below(8)),
                    1 => 0,
                    2 => 0xFF,
                    _ => d.next() as u8,
                };
                put(&mut m.data, &mut undo, at, &[v]);
            }
            // (Now and then the boot sector too.)
            if round % 15 == 14 {
                let at = start as usize * 512 + [0x0B, 0x0D, 0x28, 0x30, 0x31, 0x40][d.below(6) as usize];
                put(&mut m.data, &mut undo, at, &[d.next() as u8]);
            }
            // (And its long numbers whole: how many sectors the volume has, where the table is.)
            if round % 20 == 9 {
                let at = start as usize * 512 + [0x28, 0x30][d.below(2) as usize];
                put(&mut m.data, &mut undo, at, &d.next().to_le_bytes());
            }
            tried += 1;
            count(both(&format!("{} damaged ({})", name, round), &mut m, start, SOME, &[], &mut timed, &mut Vec::new()), &mut wrong);
            for (at, was) in undo.into_iter().rev() {
                m.data[at] = was;
            }
        }
        // And with one mistake (now and then two) aimed at one thing a record or a folder's
        // entry says: every folder listed again, and the files a mistake may be in read.
        for round in 0..60 {
            if first_only && !wrong.is_empty() {
                break;
            }
            let mut undo: Vec<(usize, u8)> = Vec::new();
            aim(&mut m.data, &mut undo, &mut d, &at);
            if round % 6 == 5 {
                aim(&mut m.data, &mut undo, &mut d, &at);
            }
            tried += 1;
            count(both(&format!("{} with a mistake ({})", name, round), &mut m, start, FOLDERS, &at.must, &mut aimed, &mut Vec::new()), &mut wrong);
            for (at, was) in undo.into_iter().rev() {
                m.data[at] = was;
            }
        }
    }
    std::panic::set_hook(quiet);
    println!(
        "      the volumes as they are, everything listed and read: Rust {:.0} ms, with the part {:.0} ms; damaged: Rust {:.0} ms, with the part {:.0} ms; with a mistake: Rust {:.0} ms, with the part {:.0} ms",
        whole.0 * 1000.0,
        whole.1 * 1000.0,
        timed.0 * 1000.0,
        timed.1 * 1000.0,
        aimed.0 * 1000.0,
        aimed.1 * 1000.0
    );
    score.check(
        &format!(
            "parts: NTFS's reading in Bravo reads as the Rust did ({} volumes on this computer, each as it is, damaged 60 times in its records and index blocks, and 60 times with a mistake aimed at one thing a record or a folder's entry says: {} readings, {} entries listed, {} reads; the Rust stopped on {}, the part's reader on {} of those)",
            volumes, tried, entries, reads, rust_stopped, both_stopped
        ),
        volumes > 0 && wrong.is_empty(),
        || if volumes == 0 { String::from("no NTFS volume found to read (~/.cache/theos-test/ntfs)") } else { wrong.join("\n") },
    );
    if !first_only {
        speed();
    }
}

// ---- how long it takes ---------------------------------------------------------------------------

/// One reader on one volume, the best of so many goes each: mounting it, listing a folder of
/// its root, and reading a file of its root whole (seconds; how many entries and bytes).
macro_rules! timed {
    ($name:ident, $m:ident) => {
        fn $name(dev: &mut Mem, folder: &str, file: &str, goes: usize) -> Option<(f64, f64, f64, usize, usize, usize)> {
            use crate::$m::ntfs;
            let mut boot = vec![0u8; 512];
            dev.read_blocks(0, &mut boot).ok()?;
            let (mut mount, mut list, mut read) = (f64::MAX, f64::MAX, f64::MAX);
            let (mut entries, mut bytes, mut took) = (0, 0, 0);
            for _ in 0..goes {
                let t = std::time::Instant::now();
                let (mut fs, mut io, _, _) = ntfs::Ntfs::mount(dev, 0, &boot)?;
                mount = mount.min(t.elapsed().as_secs_f64());
                let top = fs.root();
                let root = fs.list(&mut io, dev, &top).ok()?;
                if let Some(d) = root.iter().find(|e| e.name == folder) {
                    let t = std::time::Instant::now();
                    entries = fs.list(&mut io, dev, d).ok()?.len();
                    list = list.min(t.elapsed().as_secs_f64());
                    // (And once more, counting how many times it takes memory.)
                    took = crate::taken(|| fs.list(&mut io, dev, d).map(|l| l.len())).1;
                }
                if let Some(f) = root.iter().find(|e| e.name == file) {
                    let t = std::time::Instant::now();
                    bytes = fs.read_file(&mut io, dev, f).ok()?.len();
                    read = read.min(t.elapsed().as_secs_f64());
                }
            }
            Some((mount, list, read, entries, bytes, took))
        }
    };
}

timed!(timed_old, fs_old);
timed!(timed_new, fs_new);

/// How long the part's reader takes beside the Rust it replaced, on the test volumes made
/// for it (if they're on this computer): a volume mounted, a big folder listed, a file read.
pub fn speed() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let Some(home) = std::env::var_os("HOME") else { return };
    let folder = Path::new(&home).join(".cache/theos-test/ntfs");
    // (Timed as the kernel runs it, which counts no memory: the tool's own count of every
    // piece taken and given back is off meanwhile.)
    let counted = crate::COUNTED.swap(false, std::sync::atomic::Ordering::Relaxed);
    for (image, dir, file, what) in [
        ("n4.img", "Pieces", "in the holes.bin", "a file in thousands of pieces, its runs in many records"),
        ("n3.img", "Many", "big fragmented.bin", "a file in a few pieces"),
        ("n1.img", "Many", "sparse.bin", "a file that's mostly holes"),
        ("n5.img", "Many", "packed.txt", "a packed file"),
    ] {
        let Ok(data) = std::fs::read(folder.join(image)) else { continue };
        let mut m = Mem { data, bs: 512 };
        let (Some(old), Some(new)) = (timed_old(&mut m, dir, file, 5), timed_new(&mut m, dir, file, 5)) else { continue };
        if old.3 != new.3 || old.4 != new.4 {
            println!("      {}: the two readers differ ({} and {} entries, {} and {} bytes)", image, old.3, new.3, old.4, new.4);
        }
        println!(
            "      {}: mounted, Rust {:.2} ms, with the part {:.2} ms; a folder of {} listed, Rust {:.2} ms (memory taken {} times), with the part {:.2} ms ({} times); {} ({} bytes) read, Rust {:.2} ms, with the part {:.2} ms",
            image,
            old.0 * 1000.0,
            new.0 * 1000.0,
            old.3,
            old.1 * 1000.0,
            old.5,
            new.1 * 1000.0,
            new.5,
            what,
            old.4,
            old.2 * 1000.0,
            new.2 * 1000.0
        );
    }
    crate::COUNTED.store(counted, std::sync::atomic::Ordering::Relaxed);
}

// ---- for the kernel's own reading in the test machine ---------------------------------------------

/// Every file of an NTFS volume (at an image's start) as the Rust that was replaced reads
/// it: a line for each, its path, length and CRC-32, as the kernel's `selftest=files` logs
/// them after "selftest: raid file <drive>|". For holding the kernel in the test machine,
/// with the part and its machine code as they are there, to the old reader (`bravotest ntfs
/// files IMAGE`, the lines sorted on both sides).
pub fn files(image: &Path) -> i32 {
    use crate::fs_old::ntfs;
    let Ok(data) = std::fs::read(image) else {
        println!("can't read {}", image.display());
        return 2;
    };
    let mut m = Mem { data, bs: 512 };
    let mut boot = vec![0u8; 512];
    if m.read_blocks(0, &mut boot).is_err() || !ntfs::is_ntfs(&boot) {
        println!("{} doesn't begin with an NTFS volume", image.display());
        return 2;
    }
    let Some((mut fs, mut io, _, _)) = ntfs::Ntfs::mount(&mut m, 0, &boot) else {
        println!("the volume doesn't mount");
        return 2;
    };
    let mut lines = Vec::new();
    let mut todo = vec![(String::new(), fs.root())];
    while let Some((path, dir)) = todo.pop() {
        let Ok(list) = fs.list(&mut io, &mut m, &dir) else {
            lines.push(format!("can't list {}", path));
            continue;
        };
        for e in list {
            let p = format!("{}/{}", path, e.name);
            if e.is_dir {
                todo.push((p, e));
            } else if e.size <= crate::fsshim::MAX_FILE {
                match fs.read_file(&mut io, &mut m, &e) {
                    Ok(data) => lines.push(format!("{}|{}|{:08x}", p, data.len(), bravotest::math::check::crc32(&data))),
                    Err(err) => lines.push(format!("{}|error {:?}", p, err)),
                }
            }
        }
    }
    lines.sort();
    for l in lines {
        println!("{}", l);
    }
    0
}

// ---- the part's own functions, one at a time ------------------------------------------------------

/// Letters of UTF-16 of every sort: plain, of two and three bytes of UTF-8, noughts, and
/// the halves of pairs, alone and together.
fn letters_of(d: &mut Dice, n: usize) -> Vec<u16> {
    (0..n)
        .map(|_| match d.below(10) {
            0 => 0xD800 + d.below(0x400) as u16,
            1 => 0xDC00 + d.below(0x400) as u16,
            2 => d.next() as u16,
            3 => 0,
            4 => 0x80 + d.below(0x780) as u16,
            5 => 0x800 + d.below(0xD000) as u16,
            _ => 0x20 + d.below(0x5F) as u16,
        })
        .collect()
}

fn odd_byte(d: &mut Dice) -> u8 {
    match d.below(4) {
        0 => 0xFF,
        1 => 0x80,
        2 => 0,
        _ => d.next() as u8,
    }
}

/// A run list as an attribute stores one, mostly well made, with whatever comes after it.
fn run_list(d: &mut Dice) -> Vec<u8> {
    let mut b = Vec::new();
    for _ in 0..d.below(12) {
        let (ls, os) = match d.below(10) {
            0 => (d.below(16), d.below(16)),
            1 => (1 + d.below(8), 0),
            2 => (1 + d.below(8), 1 + d.below(8)),
            _ => (1 + d.below(3), 1 + d.below(4)),
        };
        b.push((os << 4 | ls) as u8);
        for _ in 0..ls + os {
            b.push(odd_byte(d));
        }
    }
    if d.below(3) != 0 {
        b.push(0);
    }
    for _ in 0..d.below(6) {
        b.push(d.next() as u8);
    }
    b
}

/// A record or an index block as it lies on a disk, its fix-ups mostly right.
fn fixed_block(d: &mut Dice) -> Vec<u8> {
    let size = [1024usize, 1024, 4096, 4096, 512, 2048, 1000, 16, 3, 0][d.below(10) as usize];
    let mut b: Vec<u8> = (0..size).map(|_| d.next() as u8).collect();
    if size < 64 {
        return b;
    }
    let n = size / 512 + 1;
    let at = [0x30usize, 0x28, 0x2A, 0x30][d.below(4) as usize];
    b[..4].copy_from_slice(if d.below(8) == 0 { b"BAAD" } else { b"FILE" });
    b[4..6].copy_from_slice(&(at as u16).to_le_bytes());
    b[6..8].copy_from_slice(&(n as u16).to_le_bytes());
    let check = [d.next() as u8, d.next() as u8];
    b[at..at + 2].copy_from_slice(&check);
    for i in 1..n {
        if i * 512 <= size {
            b[i * 512 - 2..i * 512].copy_from_slice(&check);
        }
    }
    match d.below(9) {
        0 => b[6] = d.below(12) as u8,
        1 => b[4..6].copy_from_slice(&(d.below(size as u64 + 40) as u16).to_le_bytes()),
        2 | 3 if n > 1 => {
            let i = 1 + d.below(n as u64 - 1) as usize;
            if i * 512 <= size {
                b[i * 512 - 1 - d.below(2) as usize] ^= 1 << d.below(8);
            }
        }
        4 => b[at + d.below(2) as usize] ^= 1 << d.below(8),
        5 => b[7] = d.below(3) as u8,
        _ => {}
    }
    b
}

/// A record's bytes with attributes one after another, mostly well made.
fn made_record(d: &mut Dice) -> Vec<u8> {
    let size = [1024usize, 4096, 512][d.below(3) as usize];
    let mut r: Vec<u8> = (0..size).map(|_| if d.below(3) == 0 { d.next() as u8 } else { 0 }).collect();
    let first = if d.below(8) == 0 { d.below(size as u64 + 20) as usize } else { [0x38usize, 0x30, 0x40][d.below(3) as usize] };
    r[0x14..0x16].copy_from_slice(&(first as u16).to_le_bytes());
    let mut p = first;
    for _ in 0..d.below(9) {
        if p + 24 > size {
            break;
        }
        let len = match d.below(12) {
            0 => d.below(24) as usize,
            1 => size,
            _ => 24 + 8 * d.below(20) as usize,
        };
        let kind = [0x10u32, 0x30, 0x80, 0x80, 0x90, 0xA0, 0xB0, 0x20, 0x60][d.below(9) as usize];
        r[p..p + 4].copy_from_slice(&kind.to_le_bytes());
        r[p + 4..p + 8].copy_from_slice(&(len as u32).to_le_bytes());
        r[p + 8] = d.below(2) as u8;
        r[p + 9] = [0u8, 0, 4, 1, 9][d.below(5) as usize];
        r[p + 10..p + 12].copy_from_slice(&(if d.below(6) == 0 { d.below(len as u64 + 30) as u16 } else { 0x18 }).to_le_bytes());
        // (A content inside the record: so long, from here.)
        r[p + 16..p + 20].copy_from_slice(&(if d.below(6) == 0 { d.below(len as u64 + 40) as u32 } else { d.below(len as u64 / 2 + 1) as u32 }).to_le_bytes());
        let after_name = 0x18 + 2 * r[p + 9] as u16;
        r[p + 20..p + 22].copy_from_slice(&(if d.below(6) == 0 { d.below(len as u64 + 40) as u16 } else { after_name }).to_le_bytes());
        // (Now and then its name is "$I30".)
        if r[p + 9] == 4 && p + 0x20 <= size && d.below(2) == 0 {
            r[p + 0x18..p + 0x20].copy_from_slice(&[0x24, 0, 0x49, 0, 0x33, 0, 0x30, 0]);
        }
        p += len;
    }
    if p + 4 <= size && d.below(5) != 0 {
        r[p..p + 4].copy_from_slice(&[0xFF; 4]);
    }
    r
}

/// An index node (from its header) with a few entries, each field of them of every sort.
fn made_node(d: &mut Dice) -> Vec<u8> {
    let mut b = vec![0u8; 16];
    for _ in 0..d.below(7) {
        let letters = [0usize, 1, 3, 8, 12, 40][d.below(6) as usize];
        let mut key = vec![0u8; 66 + 2 * letters];
        for k in key.iter_mut().take(16) {
            *k = d.next() as u8;
        }
        key[16..24].copy_from_slice(&time(d).to_le_bytes());
        let size = [d.next(), d.below(1 << 24), 0, (1 << 32) + d.below(9000), u64::MAX][d.below(5) as usize];
        key[48..56].copy_from_slice(&size.to_le_bytes());
        let mut attrs = 0u32;
        for bit in [1u32, 2, 4, 0x10, 0x20, 0x400, 0x800, 0x4000, 0x1000_0000, 0x2000_0000] {
            if d.below(6) == 0 {
                attrs |= bit;
            }
        }
        key[56..60].copy_from_slice(&attrs.to_le_bytes());
        key[64] = match d.below(10) {
            0 => letters as u8 + 1,
            1 => d.next() as u8,
            _ => letters as u8,
        };
        key[65] = [0u8, 1, 2, 3, 9, 1, 3][d.below(7) as usize];
        for (i, u) in letters_of(d, letters).into_iter().enumerate() {
            key[66 + 2 * i..68 + 2 * i].copy_from_slice(&u.to_le_bytes());
        }
        let key_len = match d.below(12) {
            0 => key.len().saturating_sub(1 + d.below(8) as usize),
            1 => key.len() + d.below(40) as usize,
            2 => d.below(70) as usize,
            _ => key.len(),
        };
        let flags = [0u16, 0, 0, 0, 0, 1, 2, 3][d.below(8) as usize];
        let mut len = (16 + key.len() + 7) & !7;
        if flags & 1 != 0 {
            len += 8;
        }
        let said = match d.below(14) {
            0 => d.below(24) as usize,
            1 => len + 8 * d.below(100) as usize,
            _ => len,
        };
        let number = match d.below(8) {
            0 => d.below(16),
            1 => d.next(),
            _ => 16 + d.below(200_000) | d.below(65536) << 48,
        };
        let at = b.len();
        b.extend_from_slice(&number.to_le_bytes());
        b.extend_from_slice(&(said as u16).to_le_bytes());
        b.extend_from_slice(&(key_len as u16).to_le_bytes());
        b.extend_from_slice(&flags.to_le_bytes());
        b.extend_from_slice(&[0, 0]);
        b.extend_from_slice(&key);
        b.resize(at + len, 0);
    }
    if d.below(6) != 0 {
        b.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 16, 0, 0, 0, 2, 0, 0, 0]);
    }
    for _ in 0..d.below(20) {
        b.push(d.next() as u8);
    }
    let used = match d.below(10) {
        0 => d.below(b.len() as u64 + 60) as u32,
        1 => u32::MAX,
        _ => b.len() as u32,
    };
    let first = if d.below(12) == 0 { d.below(40) as u32 } else { 16 };
    b[0..4].copy_from_slice(&first.to_le_bytes());
    b[4..8].copy_from_slice(&used.to_le_bytes());
    b[12] = [0u8, 1, 1, 3, 2][d.below(5) as usize];
    b
}

/// A folder's index root (the content of its attribute): its header, saying how big the
/// folder's index blocks are, and a node.
fn made_root(d: &mut Dice) -> Vec<u8> {
    if d.below(30) == 0 {
        return (0..d.below(40)).map(|_| d.next() as u8).collect();
    }
    let mut b = vec![0u8; 16];
    b[0] = 0x30;
    b[4] = 1;
    let size = [4096u32, 4096, 4096, 1024, 512, 0, 1, 511, 2048, 8192, 1 << 20, (1 << 20) + 512, u32::MAX, 4095, 513][d.below(15) as usize];
    b[8..12].copy_from_slice(&size.to_le_bytes());
    b.extend(made_node(d));
    b
}

/// An index block as it lies on a disk: "INDX", its fix-ups (mostly right), and a node.
fn made_block(d: &mut Dice) -> (Vec<u8>, usize) {
    let size = [4096usize, 4096, 4096, 1024, 512, 8192][d.below(6) as usize];
    let n = size / 512 + 1;
    let node = made_node(d);
    // (The fix-ups are kept between the node's header and its entries.)
    let pad = (2 * n + 7) & !7;
    let mut b = vec![0u8; 0x18];
    b[..4].copy_from_slice(if d.below(12) == 0 { b"INDY" } else { b"INDX" });
    b[4..6].copy_from_slice(&0x28u16.to_le_bytes());
    b[6..8].copy_from_slice(&(n as u16).to_le_bytes());
    b.extend_from_slice(&node[..16]);
    b.extend(std::iter::repeat(0).take(pad));
    b.extend_from_slice(&node[16..]);
    for at in [0x18usize, 0x1C] {
        let v = (r32(&b, at) as u32).wrapping_add(pad as u32);
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    b.resize(size, 0);
    let check = [d.next() as u8, d.next() as u8];
    b[0x28..0x2A].copy_from_slice(&check);
    for i in 1..n {
        let end = i * 512;
        let was = [b[end - 2], b[end - 1]];
        b[0x28 + 2 * i..0x2A + 2 * i].copy_from_slice(&was);
        b[end - 2..end].copy_from_slice(&check);
    }
    match d.below(12) {
        0 => b[6] = d.below(12) as u8,
        1 => b[4..6].copy_from_slice(&(d.below(size as u64 + 40) as u16).to_le_bytes()),
        2 => {
            let i = 1 + d.below(n as u64 - 1) as usize;
            b[i * 512 - 1 - d.below(2) as usize] ^= 1 << d.below(8);
        }
        3 => b[0x28 + d.below(2) as usize] ^= 1 << d.below(8),
        4 => b.truncate(size.saturating_sub(1 + d.below(600) as usize)),
        _ => {}
    }
    // (Asked as a block of its own size, or now and then of another.)
    let said = if d.below(15) == 0 { [512usize, 1024, 4096, 8192][d.below(4) as usize] } else { size };
    (b, said)
}

/// The part's own functions asked one at a time with made-up bytes, and held to the Rust's
/// own functions for the same: a Windows time, a name's letters, a run list, a block's
/// fix-ups, a record's attributes with their names and contents, an index node's entries.
fn pieces(score: &mut Score) {
    use crate::fs_old::ntfs as old;
    use crate::host_parts::{ask, Val};
    let mut d = Dice(0x51ce_0f17);
    let mut wrong: Vec<String> = Vec::new();
    // (What the Rust stops on, where a sum goes past what a number holds, is counted and
    // said: the kernel checks its sums, so Theos would have stopped there. The part is
    // still asked, and has to answer or say it can't.)
    let mut stopped: Vec<String> = Vec::new();
    fn rust<T>(f: impl FnOnce() -> T) -> Option<T> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
    }
    let stopped_at = || STOPPED_AT.lock().map(|s| s.clone()).unwrap_or_default();
    let mut counts = [0usize; 8];
    let bytes = |b: &[u8]| Val::Bytes(b.to_vec());
    // Times: where FAT's years begin and end and the days around them, then any.
    const DAY: u64 = 864_000_000_000;
    let mut times: Vec<u64> = vec![0, 1, u64::MAX, 1 << 63, (1 << 63) - 1];
    for day in [138_426u64, 185_177, 138_426 + 7_364, 138_426 + 43_888, 134_774, 138_426 + 366, 138_426 + 365] {
        for back in 0..3u64 {
            times.extend([(day - back) * DAY - 1, (day - back) * DAY, (day + back) * DAY + 19_999_999, (day + back) * DAY + DAY - 1]);
        }
    }
    for k in 0..40_000 {
        let t = if k < times.len() { times[k] } else { time(&mut d) };
        let was = old::fat_time(t);
        let now = ask("ntfs", "fat_time", vec![Val::Whole(t as i64)]).map(|v| v.whole() as u32);
        if now != Some(was) {
            wrong.push(format!("the time {}: Rust {:08x}, Bravo {:?}", t, was, now));
            break;
        }
        counts[0] += 1;
    }
    // Names.
    for _ in 0..20_000 {
        let n = [0usize, 1, 2, 5, 13, 40][d.below(6) as usize];
        let units = letters_of(&mut d, n);
        let before = d.below(5) as usize;
        let mut b: Vec<u8> = (0..before).map(|_| d.next() as u8).collect();
        b.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        // (After the name: nothing, anything, or the second half of a pair.)
        match d.below(4) {
            0 => {}
            1 => b.extend_from_slice(&[0x00, 0xDE, 0x41, 0x00]),
            _ => b.extend((0..d.below(6)).map(|_| d.next() as u8)),
        }
        let was = String::from_utf16_lossy(&units);
        let now = ask("ntfs", "utf16_text", vec![bytes(&b), Val::Whole(before as i64), Val::Whole(n as i64)]).map(|v| v.text());
        if now.as_deref() != Some(&was) {
            wrong.push(format!("the name {:04x?}: Rust {:?}, Bravo {:?}", units, was, now));
            break;
        }
        counts[1] += 1;
    }
    // Run lists.
    for _ in 0..20_000 {
        let from = d.below(30) as usize;
        let mut a: Vec<u8> = (0..from).map(|_| d.next() as u8).collect();
        a.extend(run_list(&mut d));
        let from = if d.below(40) == 0 { a.len() + d.below(4) as usize } else { from };
        let first = [0u64, 1, 1000, u64::MAX - 5, 1 << 62, d.next()][d.below(6) as usize];
        let was = rust(|| old::decode_runs(a.get(from..).unwrap_or(&[]), first));
        let now = ask("ntfs", "decode_runs", vec![bytes(&a), Val::Whole(from as i64), Val::Whole(first as i64)]).map(|v| v.wholes());
        let Some(was) = was else {
            stopped.push(format!("a run list ({}; the part {})", stopped_at(), if now.is_some() { "answered" } else { "said it couldn't" }));
            continue;
        };
        let was: Vec<i64> = was.into_iter().flat_map(|(v, n, l)| [v as i64, n as i64, l.map_or(-1, |l| l as i64)]).collect();
        if now.as_ref() != Some(&was) {
            wrong.push(format!("the run list {:02x?} from {} at cluster {}: Rust {:?}, Bravo {:?}", a, from, first, was, now));
            break;
        }
        counts[2] += 1;
    }
    // Fix-ups, of any block and of a record.
    for _ in 0..20_000 {
        let b = fixed_block(&mut d);
        let mut put_right = b.clone();
        let ok = old::fixup(&mut put_right);
        for (function, was) in [("fixed", ok), ("record_fixed", b.len() >= 4 && &b[..4] == b"FILE" && ok)] {
            if function == "record_fixed" && b.len() < 4 {
                continue;
            }
            let now = ask("ntfs", function, vec![bytes(&b)]);
            let same = now.as_ref().is_some_and(|f| f.field(0).truth() == was && (!was || f.field(1).byte_list() == put_right));
            if !same {
                wrong.push(format!("{} of a block of {} bytes (fix-ups at {}, {} of them): Rust {}, Bravo {:?}", function, b.len(), r16(&b, 4), r16(&b, 6), was, now.map(|f| f.field(0).truth())));
                break;
            }
        }
        if !wrong.is_empty() {
            break;
        }
        counts[3] += 1;
    }
    // A record's attributes, and each one's name and content.
    'records: for _ in 0..10_000 {
        let r = made_record(&mut d);
        let was = old::attributes(&r);
        let now = ask("ntfs", "attributes", vec![bytes(&r)]).map(|v| v.wholes());
        if now != Some(was.iter().flat_map(|&(p, len)| [p as i64, len as i64]).collect()) {
            wrong.push(format!("a record's attributes (the first at {}): Rust {:?}, Bravo {:?}", r16(&r, 0x14), was, now));
            break;
        }
        // (The table's own runs, as the Rust's mounting gathered them from its record: those of
        // its data that has no name and is kept in runs.)
        let table = rust(|| {
            let mut table: Vec<i64> = Vec::new();
            for &(p, len) in &was {
                let a = &r[p..p + len];
                if r32(a, 0) == 0x80 && a[9] == 0 && a[8] != 0 {
                    table.extend(old::decode_runs(a.get(r16(a, 32)..).unwrap_or(&[]), r64(a, 16)).into_iter().flat_map(|(v, n, l)| [v as i64, n as i64, l.map_or(-1, |l| l as i64)]));
                }
            }
            table
        });
        let now = ask("ntfs", "mft_runs", vec![bytes(&r)]).map(|v| v.wholes());
        match table {
            Some(table) if now.as_ref() != Some(&table) => {
                wrong.push(format!("the table's runs from its record: Rust {:?}, Bravo {:?}", table, now));
                break;
            }
            Some(_) => {}
            None => stopped.push(format!("the table's runs ({}; the part {})", stopped_at(), if now.is_some() { "answered" } else { "said it couldn't" })),
        }
        for (p, len) in was {
            let a = &r[p..p + len];
            let own: Vec<u16> = (0..a[9] as usize).map(|i| r16(a, r16(a, 10) + 2 * i) as u16).collect();
            for name in [Vec::new(), vec![0x24, 0x49, 0x33, 0x30], own] {
                let was = old::named(a, &name);
                let now = ask("ntfs", "named", vec![bytes(a), Val::List(name.iter().map(|&u| Val::Whole(u as i64)).collect())]).map(|v| v.truth());
                if now != Some(was) {
                    wrong.push(format!("whether the attribute {:02x?} is named {:04x?}: Rust {}, Bravo {:?}", &a[..24.min(a.len())], name, was, now));
                    break 'records;
                }
            }
            let was = old::resident(a).map(|v| v.to_vec());
            let now = ask("ntfs", "resident", vec![bytes(a)]).map(|v| if matches!(v, Val::Nothing) { None } else { Some(v.byte_list()) });
            if now != Some(was.clone()) {
                wrong.push(format!("the content inside the attribute {:02x?}: Rust {:?}, Bravo {:?}", &a[..24.min(a.len())], was.map(|v| v.len()), now.map(|v| v.map(|v| v.len()))));
                break 'records;
            }
        }
        // What the record holds of an attribute of a kind and name, as the Rust's finding
        // gathered it from one record: its content if that's inside the record, that it's
        // encrypted, or its runs with the lengths its first piece gives.
        for (kind, name) in [(0x80u32, Vec::new()), (0x80, vec![0x24u16, 0x49, 0x33, 0x30]), (0xA0, vec![0x24, 0x49, 0x33, 0x30]), (0xB0, vec![0x24, 0x49, 0x33, 0x30]), (0x90, vec![0x24, 0x49, 0x33, 0x30]), (0x60, Vec::new()), (0x20, Vec::new())] {
            // (state, content, runs, the first piece's length, written and packing)
            type Held = (i64, Vec<u8>, Vec<i64>, Option<(u64, u64, u64)>);
            let was: Option<Held> = rust(|| {
                let mut runs: Vec<i64> = Vec::new();
                let mut head = None;
                for (p, len) in old::attributes(&r) {
                    let a = &r[p..p + len];
                    if r32(a, 0) as u32 != kind || !old::named(a, &name) {
                        continue;
                    }
                    let flags = r16(a, 12);
                    if flags & 0x4000 != 0 {
                        return (2, Vec::new(), Vec::new(), None);
                    }
                    if a[8] == 0 {
                        return match old::resident(a) {
                            Some(v) => (1, v.to_vec(), Vec::new(), None),
                            None => (0, Vec::new(), runs, head),
                        };
                    }
                    let first = r64(a, 16);
                    if first == 0 {
                        let unit = if flags & 1 != 0 && (1..=8).contains(&a[34]) { 1u64 << a[34] } else { 0 };
                        head = Some((r64(a, 48), r64(a, 56), unit));
                    }
                    runs.extend(old::decode_runs(a.get(r16(a, 32)..).unwrap_or(&[]), first).into_iter().flat_map(|(v, n, l)| [v as i64, n as i64, l.map_or(-1, |l| l as i64)]));
                }
                (0, Vec::new(), runs, head)
            });
            let now = ask("ntfs", "attribute_pieces", vec![bytes(&r), Val::Whole(kind as i64), Val::List(name.iter().map(|&u| Val::Whole(u as i64)).collect())]).map(|v| {
                let head = v.field(3).truth().then(|| (v.field(4).whole() as u64, v.field(5).whole() as u64, v.field(6).whole() as u64));
                (v.field(0).whole(), v.field(1).byte_list(), v.field(2).wholes(), head)
            });
            match was {
                Some(was) if now.as_ref() != Some(&was) => {
                    wrong.push(format!("what a record holds of the attribute {:#x} named {:04x?}: Rust {:?}, Bravo {:?}", kind, name, (was.0, was.1.len(), was.2.len(), was.3), now.map(|n| (n.0, n.1.len(), n.2.len(), n.3))));
                    break 'records;
                }
                Some(_) => {}
                None => stopped.push(format!("an attribute's pieces ({}; the part {})", stopped_at(), if now.is_some() { "answered" } else { "said it couldn't" })),
            }
        }
        // The record's attribute list: inside the record, or in runs (so many bytes of them).
        let was = rust(|| match old::attributes(&r).into_iter().find(|&(p, _)| r32(&r, p) == 0x20) {
            None => (false, false, Vec::new(), Vec::new(), 0u64),
            Some((p, len)) => {
                let a = &r[p..p + len];
                if a[8] == 0 {
                    (true, true, old::resident(a).map(|v| v.to_vec()).unwrap_or_default(), Vec::new(), 0)
                } else {
                    let runs = old::decode_runs(a.get(r16(a, 32)..).unwrap_or(&[]), r64(a, 16)).into_iter().flat_map(|(v, n, l)| [v as i64, n as i64, l.map_or(-1, |l| l as i64)]).collect();
                    (true, false, Vec::new(), runs, r64(a, 48).min(1 << 20))
                }
            }
        });
        let now = ask("ntfs", "attribute_list", vec![bytes(&r)]).map(|v| (v.field(0).truth(), v.field(1).truth(), v.field(2).byte_list(), v.field(3).wholes(), v.field(4).whole() as u64));
        match was {
            Some(was) if now.as_ref() != Some(&was) => {
                wrong.push(format!("a record's attribute list: Rust {:?}, Bravo {:?}", (was.0, was.1, was.2.len(), was.3.len(), was.4), now.map(|n| (n.0, n.1, n.2.len(), n.3.len(), n.4))));
                break;
            }
            Some(_) => {}
            None => stopped.push(format!("an attribute list ({}; the part {})", stopped_at(), if now.is_some() { "answered" } else { "said it couldn't" })),
        }
        counts[4] += 1;
    }
    // The other records an attribute list names for an attribute of a kind and name, each
    // once, as the Rust's finding picked them out.
    let mut lists = 0;
    for _ in 0..20_000 {
        let own = [5u64, 40, 1 << 20][d.below(3) as usize];
        let numbers = [own, 41, 42, 99, 1 << 33, 16];
        let mut list: Vec<u8> = Vec::new();
        for _ in 0..d.below(9) {
            let letters = [0usize, 0, 4, 4, 1][d.below(5) as usize];
            let at = list.len();
            let mut e = vec![0u8; (26 + 2 * letters + 7) & !7];
            e[0..4].copy_from_slice(&[0x80u32, 0x80, 0xA0, 0x30, 0x10][d.below(5) as usize].to_le_bytes());
            let said = match d.below(14) {
                0 => d.below(40) as usize,
                1 => e.len() + 8 * d.below(6) as usize,
                _ => e.len(),
            };
            e[4..6].copy_from_slice(&(said as u16).to_le_bytes());
            e[6] = if d.below(12) == 0 { d.below(6) as u8 } else { letters as u8 };
            e[7] = if d.below(12) == 0 { d.next() as u8 } else { 26 };
            e[8..16].copy_from_slice(&d.below(4000).to_le_bytes());
            let number = numbers[d.below(6) as usize] | d.below(65536) << 48;
            e[16..24].copy_from_slice(&number.to_le_bytes());
            // (Its name: "$I30", or one letter out, or anything.)
            for (i, u) in [0x24u16, 0x49, 0x33, 0x30].into_iter().take(letters).enumerate() {
                let u = if d.below(9) == 0 { u + 1 } else { u };
                e[26 + 2 * i..28 + 2 * i].copy_from_slice(&u.to_le_bytes());
            }
            list.extend(e);
            let _ = at;
        }
        for _ in 0..d.below(4) {
            list.push(d.next() as u8);
        }
        for (kind, name) in [(0x80u32, Vec::new()), (0x80, vec![0x24u16, 0x49, 0x33, 0x30]), (0xA0, vec![0x24, 0x49, 0x33, 0x30]), (0x30, Vec::new()), (0xA0, vec![0x24])] {
            let mut was: Vec<i64> = Vec::new();
            let mut p = 0;
            while p + 26 <= list.len() {
                let len = r16(&list, p + 4);
                if len < 26 || p + len > list.len() {
                    break;
                }
                let e = &list[p..p + len];
                let (letters, at) = (e[6] as usize, e[7] as usize);
                let same = r32(e, 0) as u32 == kind && letters == name.len() && (0..letters).all(|i| r16(e, at + 2 * i) as u16 == name[i]);
                let number = (r64(e, 16) & 0xFFFF_FFFF_FFFF) as i64;
                if same && number != own as i64 && !was.contains(&number) {
                    was.push(number);
                }
                p += len;
            }
            let now = ask("ntfs", "listed_records", vec![bytes(&list), Val::Whole(kind as i64), Val::List(name.iter().map(|&u| Val::Whole(u as i64)).collect()), Val::Whole(own as i64)]).map(|v| v.wholes());
            if now.as_ref() != Some(&was) {
                wrong.push(format!("the records an attribute list of {} bytes names for the attribute {:#x} named {:04x?} of file {}: Rust {:?}, Bravo {:?}", list.len(), kind, name, own, was, now));
                break;
            }
        }
        if !wrong.is_empty() {
            break;
        }
        lists += 1;
    }
    // An index node's entries (the node somewhere in the bytes the part is handed, as a
    // folder's root node and an index block have it).
    for _ in 0..20_000 {
        let from = [0usize, 0, 16, 24, 1 + d.below(40) as usize][d.below(5) as usize];
        let mut b: Vec<u8> = (0..from).map(|_| d.next() as u8).collect();
        b.extend(made_node(&mut d));
        // (Now and then the node is said to begin past the bytes' end.)
        let from = if d.below(60) == 0 { b.len() + d.below(3) as usize } else { from };
        let mut was = Vec::new();
        old::Ntfs::entries(b.get(from..).unwrap_or(&[]), &mut was);
        let was: Vec<(String, bool, u64, u64, u32)> = was.into_iter().map(|e| (e.name, e.is_dir, e.size, e.loc[0], e.mtime)).collect();
        let now: Option<Vec<(String, bool, u64, u64, u32)>> = ask("ntfs", "entries_in", vec![bytes(&b), Val::Whole(from as i64)]).map(|v| v.items().iter().map(|e| (e.field(0).text(), e.field(1).truth(), e.field(2).whole() as u64, e.field(3).whole() as u64, e.field(5).whole() as u32)).collect());
        if now.as_ref() != Some(&was) {
            wrong.push(format!("an index node's entries ({} bytes, the node from {}, used {}): Rust {:?}, Bravo {:?}", b.len(), from, r32(&b, from + 4), was, now));
            break;
        }
        counts[5] += 1;
    }
    // Boot sectors: whether one is NTFS's, and the volume's sizes as the Rust's mounting
    // worked them out before reading anything else.
    let mut boots = 0;
    for _ in 0..20_000 {
        let mut b: Vec<u8> = (0..[512usize, 512, 512, 4096, 100, 511][d.below(6) as usize]).map(|_| d.next() as u8).collect();
        if b.len() >= 512 {
            if d.below(10) != 0 {
                b[3..11].copy_from_slice(b"NTFS    ");
            }
            if d.below(12) == 0 {
                b[3 + d.below(8) as usize] ^= 1 << d.below(8);
            }
            b[0x0B..0x0D].copy_from_slice(&[512u16, 512, 512, 1024, 2048, 4096, 0, 256, 8192, 513, 4095][d.below(11) as usize].to_le_bytes());
            b[0x0D] = [1u8, 2, 8, 8, 16, 64, 128, 0, 129, 0xF6, 0xF4, 0xF0, 0xF8, 0xF7, 0xEC, 0xEB, 0xC1, 0xC0, 0x81, 0xFF][d.below(20) as usize];
            b[0x40] = [0xF6u8, 0xF6, 0xF4, 1, 2, 0, 0x80, 0x7F, 0xE0, 0xF0, 0xF7, 0xF8, 0xFF, 16, 0xC0, 0xC1][d.below(16) as usize];
            let sectors = [d.below(1 << 30), 1 << 40, (1 << 55) + d.below(9), d.next(), 0][d.below(5) as usize];
            b[0x28..0x30].copy_from_slice(&sectors.to_le_bytes());
            b[0x30..0x38].copy_from_slice(&[d.below(1 << 20), d.next()][d.below(2) as usize].to_le_bytes());
            let mark = match d.below(12) {
                0 => [0x55, 0xAB],
                1 => [0x54, 0xAA],
                2 => [0, 0],
                _ => [0x55, 0xAA],
            };
            b[510..512].copy_from_slice(&mark);
        }
        let is = old::is_ntfs(&b);
        let now = ask("ntfs", "is_ntfs", vec![bytes(&b)]).map(|v| v.truth());
        if now != Some(is) {
            wrong.push(format!("whether a boot sector of {} bytes is NTFS's: Rust {}, Bravo {:?}", b.len(), is, now));
            break;
        }
        let block = [512usize, 512, 4096, 1024][d.below(4) as usize];
        // (sector, cluster, record, the volume's bytes, the table's cluster)
        let was: Option<Option<(usize, usize, usize, u64, u64)>> = rust(|| {
            if !is {
                return None;
            }
            let sector = r16(&b, 0x0B);
            if !(512..=4096).contains(&sector) || !sector.is_power_of_two() || sector % block != 0 {
                return None;
            }
            let spc = b[0x0D];
            let per = if spc <= 0x80 { spc as usize } else { 1usize.checked_shl(256 - spc as u32)? };
            let cluster = sector * per;
            let v = b[0x40] as i8;
            let rec = if v > 0 { v as usize * cluster } else { 1usize.checked_shl((-(v as i32)) as u32).unwrap_or(0) };
            if cluster == 0 || cluster > 2 << 20 || !(512..=65536).contains(&rec) || rec % 512 != 0 {
                return None;
            }
            Some((sector, cluster, rec, r64(&b, 0x28) * sector as u64, r64(&b, 0x30)))
        });
        let now = ask("ntfs", "ntfs_geometry", vec![bytes(&b), Val::Whole(block as i64)]).map(|v| if matches!(v, Val::Nothing) { None } else { Some((v.field(0).whole() as usize, v.field(1).whole() as usize, v.field(2).whole() as usize, v.field(3).whole() as u64, v.field(4).whole() as u64)) });
        match was {
            Some(was) if now != Some(was) => {
                wrong.push(format!("a boot sector's sizes (sector {}, clusters by {:#x}, records by {:#x}, on a drive of {}-byte blocks): Rust {:?}, Bravo {:?}", r16(&b, 0x0B), b.get(0x0D).copied().unwrap_or(0), b.get(0x40).copied().unwrap_or(0), block, was, now));
                break;
            }
            Some(_) => {}
            None => stopped.push(format!("a boot sector's sizes ({}; the part {})", stopped_at(), if now.is_some() { "answered" } else { "said it couldn't" })),
        }
        boots += 1;
    }
    // A folder's root node, and an index block: as the Rust's listing read them.
    type Listed = Vec<(String, bool, u64, u64, u32)>;
    let entries_of = |v: &Val| -> Listed { v.items().iter().map(|e| (e.field(0).text(), e.field(1).truth(), e.field(2).whole() as u64, e.field(3).whole() as u64, e.field(5).whole() as u32)).collect() };
    let listed = |node: &[u8]| -> Listed {
        let mut was = Vec::new();
        old::Ntfs::entries(node, &mut was);
        was.into_iter().map(|e| (e.name, e.is_dir, e.size, e.loc[0], e.mtime)).collect()
    };
    for _ in 0..20_000 {
        let root = made_root(&mut d);
        let (was, big, block) = if root.len() < 32 {
            (Vec::new(), false, 0)
        } else {
            let block = r32(&root, 8);
            (listed(&root[16..]), root[28] & 1 != 0 && (512..=1 << 20).contains(&block) && block % 512 == 0, block)
        };
        let now = ask("ntfs", "index_root", vec![bytes(&root)]);
        let same = now.as_ref().is_some_and(|r| entries_of(r.field(0)) == was && r.field(1).truth() == big && (!big || r.field(2).whole() as usize == block));
        if !same {
            wrong.push(format!("a folder's root node ({} bytes, blocks of {}): Rust {} entries, big {}; Bravo {:?}", root.len(), block, was.len(), big, now.map(|r| (r.field(0).items().len(), r.field(1).truth(), r.field(2).whole()))));
            break;
        }
        counts[6] += 1;
    }
    for _ in 0..20_000 {
        let (b, said) = made_block(&mut d);
        let mut put_right = b.clone();
        let was = if b.len() == said && b.len() >= 4 && &b[..4] == b"INDX" && old::fixup(&mut put_right) { listed(&put_right[0x18..]) } else { Vec::new() };
        let now = ask("ntfs", "index_block", vec![bytes(&b), Val::Whole(said as i64)]).map(|v| entries_of(&v));
        if now.as_ref() != Some(&was) {
            wrong.push(format!("an index block ({} bytes, asked as {}): Rust {} entries, Bravo {:?}", b.len(), said, was.len(), now.map(|v| v.len())));
            break;
        }
        counts[7] += 1;
    }
    score.check(
        &format!(
            "parts: NTFS's own functions asked one at a time answer as the Rust's did ({} times, {} names, {} run lists, {} blocks' fix-ups, {} records' attributes (each one's name and content, the table's runs, what the record holds of seven attributes, its attribute list), {} attribute lists' records, {} boot sectors, {} index nodes, {} folders' root nodes, {} index blocks; the Rust stopped on {})",
            counts[0], counts[1], counts[2], counts[3], counts[4], lists, boots, counts[5], counts[6], counts[7], stopped.len()
        ),
        wrong.is_empty(),
        || wrong.iter().map(|w| if w.len() > 900 { format!("{}...", &w[..w.char_indices().nth(900).map_or(w.len(), |c| c.0)]) } else { w.clone() }).collect::<Vec<_>>().join("\n"),
    );
    if !stopped.is_empty() {
        let mut kinds: Vec<(String, usize)> = Vec::new();
        for s in &stopped {
            match kinds.iter_mut().find(|(k, _)| k == s) {
                Some((_, n)) => *n += 1,
                None => kinds.push((s.clone(), 1)),
            }
        }
        println!("      where the Rust stopped: {}", kinds.iter().map(|(k, n)| format!("{} times on {}", n, k)).collect::<Vec<_>>().join("; "));
    }
}

/// Only the part's reader listing a big folder, a hundred times: for a profiler
/// (`bravotest ntfs profile`, with `BRAVO_MAP` and `perfmap.py`).
pub fn profile() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let Some(home) = std::env::var_os("HOME") else { return };
    let Ok(data) = std::fs::read(Path::new(&home).join(".cache/theos-test/ntfs/n4.img")) else { return };
    let mut m = Mem { data, bs: 512 };
    crate::COUNTED.store(false, std::sync::atomic::Ordering::Relaxed);
    let t = std::time::Instant::now();
    let mut listed = 0;
    for _ in 0..20 {
        if let Some((_, _, _, entries, _, _)) = timed_new(&mut m, "Pieces", "", 5) {
            listed += entries;
        }
    }
    println!("      a folder of {} listed a hundred times in {:.0} ms", listed / 20, t.elapsed().as_secs_f64() * 1000.0);
}
