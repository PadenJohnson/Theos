//! ext2/3/4's reading in Bravo (`src/parts/ext.bravo`, asked by `src/fs/ext4.rs`) held
//! against the Rust it replaced on 22 December 2026 (`src/reference/ext4.rs`), three ways.
//! The part's own functions asked one at a time with made-up bytes, each held to the
//! Rust's own for the same (times, superblocks, which groups keep a superblock, where a
//! group's table of inodes is, inodes, block numbers joined into runs, extent nodes, data
//! inside an inode, a folder's names). Small volumes made here by hand, every field of
//! them every way (block sizes, inode sizes, descriptors of 32 and 64 bytes, folders and
//! files kept by block maps of one, two and three levels, by extent trees, and inside the
//! inode), each read whole both ways, as it is and damaged. And the ext volumes among the
//! disk images on this computer (made by `mke2fs`), the same.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::fatcheck::Mem;
use crate::fsshim::{BlockDev, FsError};
use crate::host_parts::{ask, Val};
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

fn r16(d: &[u8], at: usize) -> usize {
    d.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize)
}

fn r32(d: &[u8], at: usize) -> u64 {
    d.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as u64)
}

fn w16(d: &mut [u8], at: usize, v: u16) {
    if at + 2 <= d.len() {
        d[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }
}

fn w32(d: &mut [u8], at: usize, v: u32) {
    if at + 4 <= d.len() {
        d[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
}

/// Where a reader stopped last (a panic's place), if it did.
static STOPPED_AT: Mutex<String> = Mutex::new(String::new());

fn stopped_at() -> String {
    STOPPED_AT.lock().map(|s| s.clone()).unwrap_or_default()
}

/// The Rust's lines run, or none if they stopped (a sum past what a number holds, a list
/// read past its end: the kernel checks both, so Theos would have stopped there).
fn rust<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

// ---- made-up bytes -----------------------------------------------------------------------------

/// A superblock (the volume's bytes 1024 to 2047), mostly well made, each field of every sort.
fn made_super(d: &mut Dice) -> Vec<u8> {
    let mut sb: Vec<u8> = (0..1024).map(|_| if d.below(12) == 0 { d.next() as u8 } else { 0 }).collect();
    w16(&mut sb, 0x38, if d.below(20) == 0 { d.next() as u16 } else { 0xEF53 });
    w32(&mut sb, 0x18, [0u32, 0, 1, 2, 2, 6, 7, d.next() as u32][d.below(8) as usize]);
    w32(&mut sb, 0x04, [8192u32, 65536, 1 << 20, 0, 1, u32::MAX, d.next() as u32, 40_000][d.below(8) as usize]);
    w32(&mut sb, 0x150, [0u32, 0, 0, 1, 0xFFFF, u32::MAX, 0x7FFF_FFFF][d.below(7) as usize]);
    w32(&mut sb, 0x14, [0u32, 1, 1, 5, d.next() as u32, 70_000][d.below(6) as usize]);
    w32(&mut sb, 0x20, [8192u32, 32768, 16384, 0, 1, u32::MAX, 100][d.below(7) as usize]);
    w32(&mut sb, 0x28, [2048u32, 8192, 0, 16, u32::MAX, 1][d.below(6) as usize]);
    w32(&mut sb, 0x4C, [1u32, 1, 1, 0, 2][d.below(5) as usize]);
    w16(&mut sb, 0x58, [128u16, 256, 256, 1024, 0, 127, 129, 4096, 65535, 512][d.below(10) as usize]);
    let mut incompat = 0u32;
    for (bit, one_in) in [(0x2u32, 2u64), (0x4, 6), (0x8, 25), (0x1, 25), (0x10, 5), (0x40, 2), (0x80, 3), (0x200, 4), (0x400, 9), (0x8000, 9)] {
        if d.below(one_in) == 0 {
            incompat |= bit;
        }
    }
    w32(&mut sb, 0x60, if d.below(30) == 0 { d.next() as u32 } else { incompat });
    w32(&mut sb, 0x64, [0u32, 1, 1, 3, d.next() as u32][d.below(5) as usize]);
    w32(&mut sb, 0x5C, [0u32, 4, 0x38, 0x3C, d.next() as u32][d.below(5) as usize]);
    w16(&mut sb, 0xFE, [0u16, 32, 64, 64, 33, 48, 60, 1024, 65535, 128][d.below(10) as usize]);
    w32(&mut sb, 0x104, [0u32, 0, 1, 3, d.next() as u32][d.below(5) as usize]);
    // (Its name: plain, with a nought part way, sixteen bytes and no nought, bytes that aren't UTF-8.)
    let name: Vec<u8> = match d.below(6) {
        0 => Vec::new(),
        1 => b"sixteen letters!".to_vec(),
        2 => b"with\0nought".to_vec(),
        3 => vec![0xFF, 0xC3, 0x28, b'a', 0xE2, 0x82],
        4 => "Größe 日本".as_bytes().to_vec(),
        _ => b"Linux disk".to_vec(),
    };
    for (k, b) in sb[0x78..0x88].iter_mut().enumerate() {
        *b = name.get(k).copied().unwrap_or(0);
    }
    sb
}

/// An inode's bytes, its fields of every sort.
fn made_inode(d: &mut Dice, size: usize) -> Vec<u8> {
    let mut ino: Vec<u8> = (0..size).map(|_| if d.below(4) == 0 { d.next() as u8 } else { 0 }).collect();
    w16(&mut ino, 0, [0x8000u16 | 0o644, 0x8000 | 0o644, 0x4000 | 0o755, 0x4000 | 0o755, 0xA000 | 0o777, 0x1000, 0x2000, 0x6000, 0xC000, 0, d.next() as u16][d.below(11) as usize]);
    w32(&mut ino, 0x04, [0u32, 1, 60, 61, 4096, 12 * 1024, 12 * 1024 + 1, 300_000, u32::MAX, d.next() as u32][d.below(10) as usize]);
    w32(&mut ino, 0x6C, [0u32, 0, 0, 0, 1, 0xFFFF, u32::MAX][d.below(7) as usize]);
    // (When it was changed: where FAT's years begin, any time, the last second there is.)
    w32(&mut ino, 0x10, [315_532_799u32, 315_532_800, 315_532_801, 0, 1, 951_782_400, 1_766_400_000, u32::MAX, d.next() as u32, 4_102_444_800][d.below(10) as usize]);
    let mut flags = 0u32;
    for (bit, one_in) in [(0x800u32, 8u64), (0x8_0000, 2), (0x1000_0000, 6), (0x1000, 9), (0x10, 9)] {
        if d.below(one_in) == 0 {
            flags |= bit;
        }
    }
    w32(&mut ino, 0x20, if d.below(25) == 0 { d.next() as u32 } else { flags });
    ino
}

/// A node of an extent tree (a leaf's runs, or the blocks of nodes below), `room` bytes.
fn made_node(d: &mut Dice, room: usize, depth: u16, below: &[u64]) -> Vec<u8> {
    let mut node = vec![0u8; room];
    let most = (room - 12) / 12;
    let n = match d.below(12) {
        0 => most + 1 + d.below(3) as usize,
        1 => 0,
        _ => 1 + d.below(most.min(6) as u64) as usize,
    };
    w16(&mut node, 0, if d.below(25) == 0 { d.next() as u16 } else { 0xF30A });
    w16(&mut node, 2, n as u16);
    w16(&mut node, 4, most as u16);
    w16(&mut node, 6, if d.below(30) == 0 { d.below(4) as u16 } else { depth });
    let mut at = 0u32;
    for i in 0..n.min(most) {
        let e = 12 + 12 * i;
        if depth == 0 {
            let len = [1u16, 2, 5, 1, 32768, 32769, 32770, 40000, 0, 65535][d.below(10) as usize];
            w32(&mut node, e, if d.below(9) == 0 { d.below(50) as u32 } else { at });
            w16(&mut node, e + 4, len);
            w16(&mut node, e + 6, if d.below(12) == 0 { d.next() as u16 } else { 0 });
            w32(&mut node, e + 8, if below.is_empty() { d.below(500) as u32 } else { below[d.below(below.len() as u64) as usize] as u32 });
            at += (len as u32 & 0x7FFF).max(1) + d.below(3) as u32;
        } else {
            w32(&mut node, e, at);
            w32(&mut node, e + 4, if below.is_empty() { d.below(500) as u32 } else { below[d.below(below.len() as u64) as usize] as u32 });
            w16(&mut node, e + 8, if d.below(15) == 0 { d.next() as u16 } else { 0 });
            at += 1 + d.below(40) as u32;
        }
    }
    node
}

/// A folder's block of names: entries one after another, the last one's room reaching the
/// block's end, with names and lengths of every sort.
fn made_dir_block(d: &mut Dice, room: usize, typed: bool, children: &[u32]) -> Vec<u8> {
    let mut b = vec![0u8; room];
    let mut p = 0;
    while p + 12 <= room {
        let name: Vec<u8> = match d.below(14) {
            0 => b".".to_vec(),
            1 => b"..".to_vec(),
            2 => b".hidden".to_vec(),
            3 => b"lost+found".to_vec(),
            4 => vec![b'x'; 1 + d.below(250) as usize],
            5 => vec![0xFF, b'a', 0xC3, 0x28],
            6 => "Größe 日本 😀.txt".as_bytes().to_vec(),
            7 => Vec::new(),
            _ => format!("file {}.txt", d.below(1000)).into_bytes(),
        };
        let need = (8 + name.len() + 3) & !3;
        if p + need > room {
            break;
        }
        let last = d.below(7) == 0 || p + need + 12 > room;
        let rec = if last { room - p } else { need + 4 * d.below(3) as usize };
        let child = match d.below(12) {
            0 => 0,
            1 => d.next() as u32,
            2 => 1 + d.below(11) as u32,
            _ => children[d.below(children.len() as u64) as usize],
        };
        w32(&mut b, p, child);
        w16(&mut b, p + 4, match d.below(25) {
            0 => d.below(8) as u16,
            1 => (rec + 4 + d.below(4000) as usize) as u16,
            _ => rec as u16,
        });
        if typed {
            b[p + 6] = if d.below(20) == 0 { d.next() as u8 } else { name.len() as u8 };
            b[p + 7] = [1u8, 2, 7, 0][d.below(4) as usize];
        } else {
            w16(&mut b, p + 6, if d.below(20) == 0 { d.next() as u16 } else { name.len() as u16 });
        }
        b[p + 8..p + 8 + name.len()].copy_from_slice(&name);
        p += rec;
    }
    b
}

/// A small ext volume made by hand, one group: its superblock and descriptor, a table of 64
/// inodes, a root folder and its files and folders, their data kept every way there is.
/// (Also: where its blocks of meaning end, for damaging them.)
fn made_volume(d: &mut Dice) -> (Vec<u8>, usize) {
    let log = [0u32, 0, 1, 2][d.below(4) as usize];
    let b = 1024usize << log;
    let first = if b == 1024 { 1u64 } else { 0 };
    let isize = [128usize, 256, 256, 512][d.below(4) as usize];
    let ipg = 64u32;
    let blocks = 700u64;
    let wide = d.below(4) == 0;
    let typed = d.below(4) != 0;
    let mut v = vec![0u8; blocks as usize * b];
    {
        let sb = &mut v[1024..2048];
        w32(sb, 0x00, ipg);
        w32(sb, 0x04, blocks as u32);
        w32(sb, 0x14, first as u32);
        w32(sb, 0x18, log);
        w32(sb, 0x20, (8 * b) as u32);
        w32(sb, 0x28, ipg);
        w16(sb, 0x38, 0xEF53);
        w32(sb, 0x4C, 1);
        w16(sb, 0x58, isize as u16);
        w32(sb, 0x5C, if d.below(3) == 0 { 4 } else { 0 });
        w32(sb, 0x60, (typed as u32) * 2 | 0x40 | (wide as u32) * 0x80);
        w32(sb, 0x64, 1);
        w16(sb, 0xFE, if wide { 64 } else { 0 });
        sb[0x78..0x7C].copy_from_slice(b"made");
    }
    let table = first + 3;
    let table_blocks = (ipg as usize * isize).div_ceil(b) as u64;
    w32(&mut v, (first as usize + 1) * b + 8, table as u32);
    let mut free = table + table_blocks;
    // (A block taken for something, and where it is in the volume.)
    let take = |free: &mut u64| -> u64 {
        *free += 1;
        *free - 1
    };
    let inode_at = |n: u32| table as usize * b + (n as usize - 1) * isize;
    // What's put in a file, and the file's inode told where it is, one of the ways.
    let keep = |v: &mut Vec<u8>, d: &mut Dice, free: &mut u64, n: u32, mode: u16, content: &[u8]| {
        let at = inode_at(n);
        let mut ino = vec![0u8; isize];
        w16(&mut ino, 0, mode);
        w32(&mut ino, 0x04, content.len() as u32);
        w32(&mut ino, 0x10, [1_766_400_000u32, 315_532_800, 100, 951_782_400 + d.below(100_000) as u32][d.below(4) as usize]);
        if isize > 128 {
            w16(&mut ino, 0x80, 32);
        }
        let chunks: Vec<&[u8]> = content.chunks(b).collect();
        let way = d.below(if isize > 128 && content.len() <= 60 + isize - 200 { 5 } else { 4 });
        // (A block for each piece of the content; now and then a hole where the piece is all noughts.)
        let place = |v: &mut Vec<u8>, free: &mut u64, piece: &[u8]| -> u64 {
            if piece.iter().all(|x| *x == 0) {
                return 0;
            }
            let blk = take(free);
            if (blk as usize + 1) * b <= v.len() {
                v[blk as usize * b..blk as usize * b + piece.len()].copy_from_slice(piece);
            }
            blk
        };
        match way {
            // Inside the inode: the first sixty bytes, the rest in its "data" attribute.
            4 => {
                w32(&mut ino, 0x20, 0x1000_0000);
                let head = content.len().min(60);
                ino[0x28..0x28 + head].copy_from_slice(&content[..head]);
                if content.len() > 60 || d.below(2) == 0 {
                    let rest = &content[head..];
                    let start = 128 + 32;
                    w32(&mut ino, start, 0xEA02_0000);
                    let base = start + 4;
                    // (Another attribute first, now and then.)
                    let mut p = base;
                    if d.below(3) == 0 {
                        ino[p] = 5;
                        ino[p + 1] = 1;
                        w16(&mut ino, p + 2, 60);
                        w32(&mut ino, p + 8, 3);
                        ino[p + 16..p + 21].copy_from_slice(b"other");
                        p += (16 + 5 + 3) & !3;
                    }
                    ino[p] = 4;
                    ino[p + 1] = 7;
                    let off = isize - base - rest.len();
                    w16(&mut ino, p + 2, off as u16);
                    w32(&mut ino, p + 8, rest.len() as u32);
                    ino[p + 16..p + 20].copy_from_slice(b"data");
                    ino[base + off..base + off + rest.len()].copy_from_slice(rest);
                }
            }
            // An extent tree: its runs in the inode, or in a node of their own (or two levels of them).
            2 | 3 => {
                w32(&mut ino, 0x20, 0x8_0000);
                let placed: Vec<u64> = chunks.iter().map(|c| place(v, free, c)).collect();
                // (Runs of blocks that follow on, a hole where a block is 0.)
                let mut runs: Vec<(u32, u16, u64)> = Vec::new();
                for (k, &blk) in placed.iter().enumerate() {
                    if blk == 0 {
                        continue;
                    }
                    match runs.last_mut() {
                        Some(r) if r.0 + r.1 as u32 == k as u32 && r.2 + r.1 as u64 == blk && d.below(5) != 0 => r.1 += 1,
                        _ => runs.push((k as u32, 1, blk)),
                    }
                }
                let leaf = |runs: &[(u32, u16, u64)], room: usize| -> Vec<u8> {
                    let mut node = vec![0u8; room];
                    w16(&mut node, 0, 0xF30A);
                    w16(&mut node, 2, runs.len() as u16);
                    w16(&mut node, 4, ((room - 12) / 12) as u16);
                    for (i, r) in runs.iter().enumerate() {
                        let e = 12 + 12 * i;
                        w32(&mut node, e, r.0);
                        w16(&mut node, e + 4, r.1);
                        w32(&mut node, e + 8, r.2 as u32);
                    }
                    node
                };
                if runs.len() <= 4 && way == 2 {
                    ino[0x28..0x28 + 60].copy_from_slice(&leaf(&runs, 60));
                } else {
                    // (Leaves of a few runs each, named by the node in the inode: by one
                    // more node between, now and then.)
                    let per = 1 + d.below(((b - 12) / 12).min(9) as u64) as usize;
                    let mut leaves: Vec<(u32, u64)> = Vec::new();
                    for group in runs.chunks(per) {
                        let blk = take(free);
                        if (blk as usize + 1) * b <= v.len() {
                            v[blk as usize * b..(blk as usize + 1) * b].copy_from_slice(&leaf(group, b));
                        }
                        leaves.push((group[0].0, blk));
                    }
                    let index = |below: &[(u32, u64)], room: usize, depth: u16| -> Vec<u8> {
                        let mut node = vec![0u8; room];
                        w16(&mut node, 0, 0xF30A);
                        w16(&mut node, 2, below.len() as u16);
                        w16(&mut node, 4, ((room - 12) / 12) as u16);
                        w16(&mut node, 6, depth);
                        for (i, x) in below.iter().enumerate() {
                            let e = 12 + 12 * i;
                            w32(&mut node, e, x.0);
                            w32(&mut node, e + 4, x.1 as u32);
                        }
                        node
                    };
                    if leaves.len() > 4 {
                        let mut mids: Vec<(u32, u64)> = Vec::new();
                        for group in leaves.chunks(leaves.len().div_ceil(4)) {
                            let blk = take(free);
                            if (blk as usize + 1) * b <= v.len() {
                                v[blk as usize * b..(blk as usize + 1) * b].copy_from_slice(&index(group, b, 1));
                            }
                            mids.push((group[0].0, blk));
                        }
                        ino[0x28..0x28 + 60].copy_from_slice(&index(&mids, 60, 2));
                    } else {
                        ino[0x28..0x28 + 60].copy_from_slice(&index(&leaves, 60, 1));
                    }
                }
            }
            // Block maps: twelve numbers in the inode, then lists, lists of lists, and lists of those.
            _ => {
                let placed: Vec<u64> = chunks.iter().map(|c| place(v, free, c)).collect();
                let per = b / 4;
                for (k, &blk) in placed.iter().take(12).enumerate() {
                    w32(&mut ino, 0x28 + 4 * k, blk as u32);
                }
                // (A list of block numbers in a block of its own; 0 if they're all holes, now and then.)
                let list = |v: &mut Vec<u8>, free: &mut u64, numbers: &[u64], d: &mut Dice| -> u64 {
                    if numbers.iter().all(|x| *x == 0) && d.below(2) == 0 {
                        return 0;
                    }
                    let blk = take(free);
                    if (blk as usize + 1) * b <= v.len() {
                        for (k, &x) in numbers.iter().enumerate() {
                            w32(v, blk as usize * b + 4 * k, x as u32);
                        }
                    }
                    blk
                };
                let rest: Vec<u64> = placed.iter().skip(12).copied().collect();
                if !rest.is_empty() {
                    let one = list(v, free, &rest[..rest.len().min(per)], d);
                    w32(&mut ino, 0x28 + 48, one as u32);
                }
                if rest.len() > per {
                    let below: Vec<u64> = rest[per..].chunks(per).take(per).map(|c| list(v, free, c, d)).collect();
                    let two = list(v, free, &below, d);
                    w32(&mut ino, 0x28 + 52, two as u32);
                }
                if rest.len() > per + per * per {
                    let lists: Vec<u64> = rest[per + per * per..].chunks(per).map(|c| list(v, free, c, d)).collect();
                    let mids: Vec<u64> = lists.chunks(per).map(|c| list(v, free, c, d)).collect();
                    let three = list(v, free, &mids, d);
                    w32(&mut ino, 0x28 + 56, three as u32);
                }
            }
        }
        v[at..at + isize].copy_from_slice(&ino);
    };
    // The files: of every length the ways of keeping them differ at, some with holes.
    let per = b / 4;
    let mut children: Vec<u32> = Vec::new();
    let mut folders: Vec<u32> = Vec::new();
    for n in 11..=ipg {
        if free + 40 > blocks {
            break;
        }
        match d.below(9) {
            0 => {
                folders.push(n);
            }
            1 => {
                // (Not a file or a folder: a link, a device.)
                let at = inode_at(n);
                let ino = made_inode(d, isize);
                v[at..at + isize].copy_from_slice(&ino);
            }
            _ => {
                let length = match d.below(12) {
                    0 => 0,
                    1 => 1 + d.below(60) as usize,
                    2 => 61 + d.below(100) as usize,
                    3 => 12 * b,
                    4 => 12 * b + 1 + d.below(b as u64) as usize,
                    5 => (12 + per) * b + 1 + d.below(3 * b as u64) as usize,
                    6 if b == 1024 && free + 330 < blocks => (12 + per + per * per) * b / 220 + (12 + per) * b,
                    _ => d.below(9 * b as u64) as usize,
                };
                let length = length.min((blocks.saturating_sub(free + 30)) as usize * b / 2);
                let mut content: Vec<u8> = (0..length).map(|k| (k as u64 * 31 + n as u64 * 7 + (k as u64 >> 9)) as u8).collect();
                // (Stretches of noughts, to be holes.)
                if d.below(3) == 0 && length > 2 * b {
                    let from = d.below((length / b) as u64) as usize * b;
                    let to = (from + (1 + d.below(4) as usize) * b).min(length);
                    content[from..to].fill(0);
                }
                keep(&mut v, d, &mut free, n, 0x8000 | 0o644, &content);
            }
        }
        children.push(n);
    }
    if children.is_empty() {
        children.push(11);
    }
    // The folders: the root (2), and those among the files.
    let mut all = vec![2u32];
    all.extend(&folders);
    for &n in &all {
        let rooms = 1 + d.below(3) as usize;
        let mut content = Vec::new();
        for _ in 0..rooms {
            content.extend(made_dir_block(d, b, typed, &children));
        }
        // (Kept inside the inode now and then: the parent's number, then one row of names.)
        if isize > 128 && d.below(5) == 0 {
            let mut inside = 2u32.to_le_bytes().to_vec();
            let room = 56 + d.below(isize as u64 - 230) as usize;
            inside.extend(made_dir_block(d, room, typed, &children));
            let at = inode_at(n);
            let mut ino = vec![0u8; isize];
            w16(&mut ino, 0, 0x4000 | 0o755);
            w32(&mut ino, 0x04, inside.len() as u32);
            w32(&mut ino, 0x20, 0x1000_0000);
            w16(&mut ino, 0x80, 32);
            let head = inside.len().min(60);
            ino[0x28..0x28 + head].copy_from_slice(&inside[..head]);
            let rest = &inside[head..];
            let start = 128 + 32;
            w32(&mut ino, start, 0xEA02_0000);
            let base = start + 4;
            ino[base] = 4;
            ino[base + 1] = 7;
            let off = isize - base - rest.len();
            w16(&mut ino, base + 2, off as u16);
            w32(&mut ino, base + 8, rest.len() as u32);
            ino[base + 16..base + 20].copy_from_slice(b"data");
            ino[base + off..base + off + rest.len()].copy_from_slice(rest);
            v[at..at + isize].copy_from_slice(&ino);
        } else {
            keep(&mut v, d, &mut free, n, 0x4000 | 0o755, &content);
        }
    }
    (v, (free as usize).min(blocks as usize) * b)
}

// ---- the readers on a volume -------------------------------------------------------------------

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

/// A drive some of whose sectors can't be read any more.
struct Worn<'a> {
    drive: &'a mut Mem,
    bad: Vec<u64>,
}

impl BlockDev for Worn<'_> {
    fn block_size(&self) -> usize {
        self.drive.block_size()
    }
    fn read_blocks(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), FsError> {
        let n = (buf.len() / self.drive.block_size()) as u64;
        if self.bad.iter().any(|b| (lba..lba + n).contains(b)) {
            return Err(FsError::Io);
        }
        self.drive.read_blocks(lba, buf)
    }
}

/// Everything a reader makes of a volume, written out: whether it mounts, its name, size
/// and kind, every folder's entries, and files read whole and in four parts.
macro_rules! survey {
    ($name:ident, $m:ident) => {
        fn $name(dev: &mut dyn BlockDev, start: u64, look: Look) -> String {
            use crate::$m::ext4;
            let mut out = String::new();
            let Some((mut fs, mut io, label, size)) = ext4::Ext::mount(dev, start) else { return String::from("doesn't mount\n") };
            out += &format!("label {:?}, {} bytes, ext{}\n", label, size, fs.version());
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
                            } else if read < look.files {
                                read += 1;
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
            out
        }
    };
}

survey!(survey_old, fs_old);
survey!(survey_new, fs_new);

/// What came of the two readers on one volume.
struct Came {
    entries: usize,
    reads: usize,
    rust_stopped: bool,
    both_stopped: bool,
    /// Files whose map says it's in more than a million pieces, which the part won't go
    /// through (a damaged volume's).
    too_long: usize,
}

/// Both readers on one volume: what came of it, or what differed.
fn both(name: &str, m: &mut Mem, start: u64, look: Look, timed: &mut (f64, f64)) -> Result<Came, String> {
    let t = std::time::Instant::now();
    let old = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| survey_old(m, start, look)));
    timed.0 += t.elapsed().as_secs_f64();
    let old_at = stopped_at();
    let t = std::time::Instant::now();
    let new = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| survey_new(m, start, look)));
    timed.1 += t.elapsed().as_secs_f64();
    match (old, new) {
        (Ok(o), Ok(n)) => {
            // What the part refuses that the Rust went through. On a damaged volume, a map of
            // more than a million pieces; and on any, a file that says it's longer than 2^63
            // bytes (the Rust gave noughts, or what came of reading its map; it's damaged).
            let (mut too_long, mut size, mut first) = (0, 0u64, None);
            for (k, (x, y)) in o.lines().zip(n.lines()).enumerate() {
                if let Some(s) = x.strip_prefix("DirEntry").and_then(|x| x.split(" size: ").nth(1)) {
                    size = s.split(',').next().and_then(|s| s.parse().ok()).unwrap_or(0);
                }
                let of_the_same = x.starts_with("  ") && x.split(": ").next() == y.split(": ").next();
                if x == y {
                } else if of_the_same && name.contains("damaged") && y.ends_with(": TooBig") {
                    too_long += 1;
                } else if !(of_the_same && size >= 1 << 63 && y.ends_with(": Corrupt")) {
                    first = Some(k);
                    break;
                }
            }
            if first.is_some() || o.lines().count() != n.lines().count() {
                let line = first.unwrap_or(o.lines().count().min(n.lines().count()));
                return Err(format!("{}: first difference at line {}\nRust:  {}\nBravo: {}", name, line, o.lines().nth(line).unwrap_or("(nothing)"), n.lines().nth(line).unwrap_or("(nothing)")));
            }
            Ok(Came { entries: o.lines().filter(|l| l.starts_with("DirEntry")).count(), reads: o.lines().filter(|l| l.starts_with("  ")).count(), rust_stopped: false, both_stopped: false, too_long })
        }
        (Err(_), new) => {
            if std::env::var_os("EXT_STOPS").is_some() {
                println!("      {}: the Rust stopped at {}{}", name, old_at, if new.is_err() { format!("; the part's reader at {}", stopped_at()) } else { String::new() });
            }
            Ok(Came { entries: 0, reads: 0, rust_stopped: true, both_stopped: new.is_err(), too_long: 0 })
        }
        (Ok(_), Err(_)) => Err(format!("{}: the part's reader stopped where the Rust didn't, at {}", name, stopped_at())),
    }
}

// ---- the part's own functions, one at a time -----------------------------------------------------

/// A drive whose every byte is made from where it lies (but for a superblock), so two
/// readers that look in the same place read the same and those that don't, don't.
struct Anywhere {
    sb: Vec<u8>,
    /// Stretches of bytes that are what's said here instead (where each begins).
    over: Vec<(u64, Vec<u8>)>,
}

impl BlockDev for Anywhere {
    fn block_size(&self) -> usize {
        512
    }
    fn read_blocks(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), FsError> {
        let from = lba.checked_mul(512).ok_or(FsError::Io)?;
        for (k, piece) in buf.chunks_mut(8).enumerate() {
            let at = from.wrapping_add(8 * k as u64);
            let mut x = (at / 8).wrapping_add(0x9E37_79B9_7F4A_7C15);
            x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            x ^= x >> 31;
            // (The top half of a table's place, in a descriptor of 64 bytes: small, so
            // that the place is one that can be reached.)
            if at % 64 == 40 {
                x &= 0x3F;
            }
            piece.copy_from_slice(&x.to_le_bytes()[..piece.len()]);
        }
        if from < 2048 && from + buf.len() as u64 > 1024 {
            for (k, b) in buf.iter_mut().enumerate() {
                let at = from as usize + k;
                if (1024..2048).contains(&at) {
                    *b = self.sb[at - 1024];
                }
            }
        }
        let end = from.saturating_add(buf.len() as u64);
        for (at, bytes) in &self.over {
            let (a, z) = ((*at).max(from), (at + bytes.len() as u64).min(end));
            if a < z {
                buf[(a - from) as usize..(z - from) as usize].copy_from_slice(&bytes[(a - at) as usize..(z - at) as usize]);
            }
        }
        Ok(())
    }
}

/// How many times a one-at-a-time check goes round: none once something has been found
/// different and only the first difference is wanted (`EXT_FIRST`, for trying deliberate
/// mistakes quickly).
fn rounds(n: usize, wrong: &[String]) -> usize {
    if !wrong.is_empty() && std::env::var_os("EXT_FIRST").is_some() {
        0
    } else {
        n
    }
}

fn pieces(score: &mut Score) {
    use crate::fs_new::ext4 as new;
    use crate::fs_new::ext_probe as probe;
    use crate::fs_old::ext4 as old;
    let mut d = Dice(0x0e87_4a11);
    let mut wrong: Vec<String> = Vec::new();
    let mut stopped: Vec<String> = Vec::new();
    let mut counts = [0usize; 9];
    let bytes = |b: &[u8]| Val::Bytes(b.to_vec());
    let said_or_not = |now: bool| if now { "answered" } else { "said it couldn't" };

    // Times: seconds since 1970, around where FAT's years begin, leap days, any, and below nought.
    let mut times: Vec<i64> = vec![0, 1, -1, 315_532_799, 315_532_800, 315_532_801, 951_782_399, 951_782_400, 951_868_800, 4_107_542_400, 4_354_819_199, 4_354_819_200, u32::MAX as i64, i64::MAX / 4, i64::MIN / 4, -86_400, -86_401];
    for day in [3_652i64, 3_653, 11_016, 11_017, 47_540, 47_541, 50_403, 50_404] {
        times.extend([day * 86_400 - 1, day * 86_400, day * 86_400 + 43_199, day * 86_400 + 86_399]);
    }
    for k in 0..rounds(40_000, &wrong) {
        let t = if k < times.len() {
            times[k]
        } else {
            match d.below(4) {
                0 => d.below(1 << 32) as i64,
                1 => d.below(1 << 33) as i64 - (1 << 31),
                2 => 315_532_800 + d.below(4_039_286_400) as i64,
                _ => (d.next() >> 8) as i64 - (1 << 54),
            }
        };
        let was = old::unix_to_fat(t);
        let now = ask("ext", "unix_to_fat", vec![Val::Whole(t)]).map(|v| v.whole() as u32);
        if now != Some(was) {
            wrong.push(format!("the time {}: Rust {:08x}, Bravo {:?}", t, was, now));
            break;
        }
        counts[0] += 1;
    }

    // Superblocks: whether one is ext's, and what mounting makes of it (its sizes and
    // features, its name, which of the three it is); then, for a volume that mounts, which
    // groups keep a superblock, and where groups' tables of inodes and inodes are, on a
    // drive whose bytes say where they lie.
    for _ in 0..rounds(20_000, &wrong) {
        let sb = made_super(&mut d);
        let is = old::is_ext(&sb);
        let now = ask("ext", "is_ext", vec![bytes(&sb)]).map(|v| v.truth());
        if now != Some(is) {
            wrong.push(format!("whether a superblock is ext's: Rust {}, Bravo {:?}", is, now));
            break;
        }
        let mut dev = Anywhere { sb: sb.clone(), over: Vec::new() };
        let was = rust(|| old::Ext::mount(&mut dev, 0));
        let mut dev = Anywhere { sb: sb.clone(), over: Vec::new() };
        let now = new::Ext::mount(&mut dev, 0);
        // (Where the Rust stopped, on a volume that says it's longer than 64 bits count,
        // the part's reader doesn't mount it.)
        let Some(mut was) = was else {
            if now.is_some() {
                wrong.push(format!("a superblock the Rust stopped on ({}) was mounted by the part's reader", stopped_at()));
                break;
            }
            stopped.push(format!("a superblock ({}; the part's reader didn't mount it)", stopped_at()));
            continue;
        };
        // (Descriptors bigger than a block: the Rust mounted the volume and stopped at the
        // first inode it was asked for; the part's reader doesn't mount it.)
        if now.is_none() {
            if let Some((o, oio, _, _)) = was.as_mut() {
                if o.desc_size > o.block {
                    let mut dev = Anywhere { sb: sb.clone(), over: Vec::new() };
                    match rust(|| o.inode_table(oio, &mut dev, 0)) {
                        Some(Ok(_)) => {
                            wrong.push(format!("a volume with descriptors of {} bytes in blocks of {}: the Rust found a table of inodes, the part's reader didn't mount it", o.desc_size, o.block));
                            break;
                        }
                        // (No groups at all: the Rust said so before it came to the division.)
                        Some(Err(_)) => {}
                        None => stopped.push(format!("a volume with descriptors bigger than a block ({}; the part's reader didn't mount it)", stopped_at())),
                    }
                    continue;
                }
            }
        }
        if let (Some((o, _, _, _)), Some(_)) = (&was, &now) {
            if o.desc_size > o.block {
                wrong.push(format!("a volume with descriptors of {} bytes in blocks of {} was mounted by the part's reader (the Rust stopped at its first inode)", o.desc_size, o.block));
                break;
            }
        }
        let same = match (&was, &now) {
            (None, None) => true,
            (Some((o, _, ol, os)), Some((n, _, nl, ns))) => ol == nl && os == ns && o.version() == n.version() && (o.block, o.inode_size, o.inodes_per_group, o.blocks_per_group, o.first_data_block, o.desc_size, o.incompat, o.groups) == probe::sizes(n) && ask("ext", "ext_geometry", vec![bytes(&sb)]).is_some_and(|g| g.field(7).whole() as u32 == o.ro_compat && g.field(8).whole() as u64 == o.first_meta_bg),
            _ => false,
        };
        if !same {
            wrong.push(format!(
                "a superblock mounted (blocks of 1024 << {}, {} + {} << 32 of them, features {:#x}): Rust {:?}, Bravo {:?}",
                r32(&sb, 0x18),
                r32(&sb, 4),
                r32(&sb, 0x150),
                r32(&sb, 0x60),
                was.as_ref().map(|(o, _, l, s)| (l.clone(), *s, o.version(), o.block, o.inode_size, o.desc_size, o.groups)),
                now.as_ref().map(|(n, _, l, s)| (l.clone(), *s, n.version(), probe::sizes(n)))
            ));
            break;
        }
        counts[1] += 1;
        let (Some((o, mut oio, _, _)), Some((n, mut nio, _, _))) = (was, now) else { continue };
        // Which groups keep a superblock.
        for k in 0..24u64 {
            let g = match k {
                0..=9 => k,
                10 => 25,
                11 => 27,
                12 => 49,
                13 => 81,
                14 => 125,
                15 => 243,
                16 => 343,
                17 => 2187,
                18 => 78_125,
                19 => 117_649,
                20 => d.below(100_000),
                21 => d.next() as u32 as u64,
                22 => 1 << 40,
                _ => d.below(600),
            };
            let was = rust(|| o.has_super(g));
            let now = ask("ext", "has_super", vec![Val::Whole(g as i64), Val::Whole(o.ro_compat as i64)]).is_some_and(|v| v.truth());
            match was {
                Some(was) if was != now => {
                    wrong.push(format!("whether group {} keeps a superblock (read-only features {:#x}): Rust {}, Bravo {}", g, o.ro_compat, was, now));
                    break;
                }
                Some(_) => counts[2] += 1,
                None => stopped.push(format!("whether a group keeps a superblock ({}; the part answered)", stopped_at())),
            }
        }
        // Where groups' tables and inodes are.
        for _ in 0..6 {
            let g = match d.below(5) {
                0 => d.below(4),
                1 => d.below(o.groups.max(1)),
                2 => o.groups.saturating_sub(1),
                3 => d.below(1 << 20),
                _ => d.below(3000),
            };
            let mut dev = Anywhere { sb: sb.clone(), over: Vec::new() };
            let was = rust(|| o.inode_table(&mut oio, &mut dev, g));
            let now = rust(|| probe::inode_table(&n, &mut nio, &mut dev, g));
            // (No drive is four exabytes long: what a volume says lies past that is read by
            // the Rust from this one, which has every place, and refused by the kernel now.)
            let far = |g: u64| probe::descriptor_place(&n, g) >= (1 << 62) - (1 << 20);
            if now == Some(Err(FsError::Corrupt)) && far(g) {
                counts[3] += 1;
                continue;
            }
            match (was, now) {
                (Some(was), Some(now)) if was != now => {
                    wrong.push(format!("where group {}'s table of inodes is (of {} groups, descriptors of {} bytes, features {:#x}, first of the later descriptors {}): Rust {:?}, Bravo {:?}", g, o.groups, o.desc_size, o.incompat, o.first_meta_bg, was, now));
                    break;
                }
                (Some(_), Some(_)) => counts[3] += 1,
                (None, now) => stopped.push(format!("where a group's table is ({}; the part's reader {})", stopped_at(), said_or_not(now.is_some()))),
                (Some(_), None) => {
                    wrong.push(format!("where group {}'s table of inodes is: the part's reader stopped where the Rust didn't, at {}", g, stopped_at()));
                    break;
                }
            }
            let number = match d.below(4) {
                0 => d.below(40) as u32,
                1 => d.next() as u32,
                _ => (g.min(u32::MAX as u64 / o.inodes_per_group.max(1) as u64) as u32).wrapping_mul(o.inodes_per_group).wrapping_add(1 + d.below(o.inodes_per_group.max(1) as u64) as u32),
            };
            let was = rust(|| o.inode(&mut oio, &mut dev, number));
            let now = rust(|| probe::inode(&n, &mut nio, &mut dev, number));
            if now == Some(Err(FsError::Corrupt)) && number > 0 {
                let g = (number - 1) as u64 / o.inodes_per_group.max(1) as u64;
                let table = rust(|| o.inode_table(&mut oio, &mut dev, g)).and_then(Result::ok).unwrap_or(0);
                if far(g) || table >= ((1 << 62) - (1 << 20)) / o.block as u64 {
                    counts[3] += 1;
                    continue;
                }
            }
            match (was, now) {
                (Some(was), Some(now)) if was != now => {
                    wrong.push(format!("inode {} (groups of {} inodes of {} bytes): Rust {:?}, Bravo {:?}", number, o.inodes_per_group, o.inode_size, was.map(|v| hash(&v)), now.map(|v| hash(&v))));
                    break;
                }
                (Some(_), Some(_)) => counts[3] += 1,
                (None, now) => stopped.push(format!("an inode read ({}; the part's reader {})", stopped_at(), said_or_not(now.is_some()))),
                (Some(_), None) => {
                    wrong.push(format!("inode {}: the part's reader stopped where the Rust didn't, at {}", number, stopped_at()));
                    break;
                }
            }
        }
        if !wrong.is_empty() {
            break;
        }
    }

    // Inodes: a file's length, what an inode says of its file, and what's shown of a
    // folder's names' inodes, as the Rust's listing decided it.
    for _ in 0..rounds(20_000, &wrong) {
        let size = [128usize, 256, 1024][d.below(3) as usize];
        let inodes: Vec<Vec<u8>> = (0..1 + d.below(4)).map(|_| made_inode(&mut d, size)).collect();
        let mut all: Vec<u8> = inodes.concat();
        // (A stretch too short to be an inode after them, now and then.)
        all.extend((0..[0usize, 0, 0, 5, size - 1][d.below(5) as usize]).map(|_| 0xAAu8));
        for ino in &inodes {
            let length = old::Ext::size_of(ino);
            let now = ask("ext", "size_of", vec![bytes(ino)]).map(|v| v.whole() as u64);
            if now != Some(length) {
                wrong.push(format!("a file's length: Rust {}, Bravo {:?}", length, now));
                break;
            }
            if probe::size_of(ino) != length {
                wrong.push(format!("a file's length as the reader asks it: Rust {}, Bravo {}", length, probe::size_of(ino)));
                break;
            }
            let (kind, flags) = (r16(ino, 0) & 0xF000, r32(ino, 0x20));
            let mtime = old::unix_to_fat(r32(ino, 0x10) as i64);
            let facts = ask("ext", "inode_facts", vec![bytes(ino)]).map(|f| (f.field(0).whole() as usize, f.field(1).whole() as u64, f.field(2).whole() as u32, f.field(3).truth(), f.field(4).truth()));
            if facts != Some((kind >> 12, length, mtime, flags & 0x800 != 0, flags & 0x1000_0000 != 0)) {
                wrong.push(format!("what an inode says of its file (mode {:#x}, flags {:#x}): Rust {:?}, Bravo {:?}", r16(ino, 0), flags, (kind >> 12, length, mtime, flags & 0x800 != 0, flags & 0x1000_0000 != 0), facts));
                break;
            }
            let is = if (kind != 0x4000 && kind != 0x8000) || flags & 0x800 != 0 { 0 } else if kind == 0x4000 { 2 } else { 1 };
            // (Where it begins among the others: read there, not taken out first.)
            let at = inodes.iter().position(|i| std::ptr::eq(i, ino)).unwrap_or(0) * size;
            let shown = ask("ext", "shown", vec![bytes(&all), Val::Whole(at as i64)]).map(|v| v.whole());
            if shown != Some(is) {
                wrong.push(format!("what's shown of inode {} of {} (mode {:#x}, flags {:#x}): Rust {}, Bravo {:?}", at / size + 1, inodes.len(), r16(ino, 0), flags, is, shown));
                break;
            }
        }
        if !wrong.is_empty() {
            break;
        }
        counts[4] += 1;
    }

    // Block numbers joined into runs, as the Rust joined each as it came to it (the part
    // is handed them a list's worth at a time, with the run before them); and the numbers
    // in a block of them.
    for _ in 0..rounds(20_000, &wrong) {
        let mut numbers: Vec<u8> = Vec::new();
        let mut was: Vec<old::Run> = Vec::new();
        let mut now: Vec<old::Run> = Vec::new();
        let mut next = 0u64;
        let mut phys = 100 + d.below(1000);
        let mut fine = true;
        for _ in 0..d.below(5) {
            // (A stretch that follows on from the last, or after a gap.)
            if d.below(3) == 0 {
                next += [1u64, 256, 65_536, 1 << 33][d.below(4) as usize];
            }
            let first = next;
            let mut stretch: Vec<u8> = Vec::new();
            for _ in 0..d.below(40) {
                phys = match d.below(9) {
                    0 => 0,
                    1 => d.below(1 << 32),
                    2 => phys,
                    3 => (phys + 2) & 0xFFFF_FFFF,
                    _ => (phys + 1) & 0xFFFF_FFFF,
                };
                stretch.extend((phys as u32).to_le_bytes());
                old::push(&mut was, next, phys);
                next += 1;
            }
            numbers.extend(&stretch);
            fine &= probe::joined(&mut now, stretch, first).is_ok();
        }
        if !fine || now != was {
            wrong.push(format!("{} block numbers joined into runs: Rust {:?}, Bravo {:?}{}", numbers.len() / 4, was, now, if fine { "" } else { " (the part didn't answer)" }));
            break;
        }
        // (The part asked by itself: no run before, one that the numbers follow on from,
        // and ones they don't: elsewhere in the file, elsewhere on the volume, a hole.)
        let first = d.below(1 << 20);
        let many = 1 + d.below(50);
        let lead = numbers.get(..4).map_or(0, |c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as u64);
        let before: Vec<(u64, u64, Option<u64>)> = match d.below(6) {
            0 => Vec::new(),
            1 => vec![(first.saturating_sub(many), many, Some(lead.wrapping_sub(many) & 0xFFFF_FFFF))],
            2 => vec![(first.saturating_sub(many), many, None)],
            3 => vec![(first.saturating_sub(many + 1), many, Some(lead.wrapping_sub(many) & 0xFFFF_FFFF))],
            4 => vec![(first.saturating_sub(many), many, Some(d.below(1 << 32)))],
            _ => vec![(first.saturating_sub(many), many, Some(lead.wrapping_sub(many + 1) & 0xFFFF_FFFF))],
        };
        let mut was = before.clone();
        for (k, c) in numbers.chunks_exact(4).enumerate() {
            old::push(&mut was, first + k as u64, u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as u64);
        }
        let mut now = before.clone();
        if probe::joined(&mut now, numbers.clone(), first).is_err() || now != was {
            wrong.push(format!("{} block numbers joined onto {:?} from block {}: Rust {:?}, Bravo {:?}", numbers.len() / 4, before, first, was, now));
            break;
        }
        let was: Vec<i64> = numbers.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as i64).collect();
        numbers.extend((0..d.below(4)).map(|_| 7u8));
        let now = ask("ext", "block_numbers", vec![Val::Bytes(numbers)]).map(|v| v.wholes());
        if now.as_ref() != Some(&was) {
            wrong.push(format!("the numbers in a block of them: Rust {:?}, Bravo {:?}", was, now));
            break;
        }
        counts[5] += 1;
    }

    // A leaf of an extent tree, as the Rust read one (nodes with others below them are
    // read through whole volumes, below).
    {
        let sb = {
            let (v, _) = made_volume(&mut Dice(7));
            v[1024..2048].to_vec()
        };
        let mut dev = Anywhere { sb, over: Vec::new() };
        let Some((o, mut oio, _, _)) = old::Ext::mount(&mut dev, 0) else {
            score.check("parts: ext's own functions (a volume made by hand mounts)", false, || String::from("the Rust doesn't mount the volume made here"));
            return;
        };
        for _ in 0..rounds(20_000, &wrong) {
            let room = [60usize, 60, 1024, 12, 24, 50, 0][d.below(7) as usize];
            let node = if room >= 24 { made_node(&mut d, room, 0, &[]) } else { (0..room).map(|_| d.next() as u8).collect() };
            let mut runs: Vec<old::Run> = Vec::new();
            let was = rust(|| o.extents(&mut oio, &mut dev, &node, &mut runs, 0));
            let now = ask("ext", "extent_node", vec![bytes(&node)]).map(|n| (n.field(0).truth(), n.field(1).truth(), n.field(2).wholes(), n.field(4).truth()));
            let Some(was) = was else {
                stopped.push(format!("a leaf of an extent tree ({}; the part {})", stopped_at(), said_or_not(now.is_some())));
                continue;
            };
            // (One that says it isn't a leaf: the Rust went on to read the nodes below it.
            // Those are held together through whole volumes.)
            if matches!(&now, Some((true, false, _, _))) {
                continue;
            }
            let same = match (&was, &now) {
                // (Damaged: it isn't a node, or says it has more entries than there's room for.)
                (Err(_), Some((ok, _, _, short))) => !*ok || *short,
                (Ok(()), Some((true, true, got, false))) => *got == runs.iter().flat_map(|&(a, n, p)| [a as i64, n as i64, p.map_or(-1, |p| p as i64)]).collect::<Vec<i64>>(),
                _ => false,
            };
            // (The same runs before the damage is come to, too: the reader goes through
            // those before it gives up.)
            let before = now.as_ref().is_none_or(|n| !n.0 || !n.1 || n.2 == runs.iter().flat_map(|&(a, n, p)| [a as i64, n as i64, p.map_or(-1, |p| p as i64)]).collect::<Vec<i64>>());
            if !same || !before {
                wrong.push(format!("a leaf of an extent tree ({} bytes, {} entries): Rust {:?} with {} runs, Bravo {:?}", node.len(), r16(&node, 2), was, runs.len(), now));
                break;
            }
            counts[6] += 1;
        }
        // Data inside an inode, for inodes of each size (the oldest, of 128 bytes, have no
        // attributes to keep the rest in).
        let sized: Vec<old::Ext> = [128usize, 256, 512, 1024]
            .into_iter()
            .filter_map(|size| {
                let mut sb = dev.sb.clone();
                w16(&mut sb, 0x58, size as u16);
                w32(&mut sb, 0x18, 2);
                old::Ext::mount(&mut Anywhere { sb, over: Vec::new() }, 0).map(|m| m.0)
            })
            .collect();
        for k in 0..rounds(20_000, &wrong) {
            let o = &sized[k % sized.len()];
            let size = o.inode_size;
            let mut ino = made_inode(&mut d, size);
            if size > 128 {
                let extra = [32u16, 32, 4, 0, 28, 200][d.below(6) as usize];
                w16(&mut ino, 0x80, extra);
                let start = 128 + extra as usize;
                if d.below(6) != 0 {
                    w32(&mut ino, start, 0xEA02_0000);
                }
                let base = start + 4;
                let mut p = base;
                for _ in 0..d.below(4) {
                    if p + 24 > size {
                        break;
                    }
                    let name: &[u8] = [&b"data"[..], b"data", b"date", b"dat", b"other", b"datas"][d.below(6) as usize];
                    ino[p] = if d.below(15) == 0 { d.below(9) as u8 } else { name.len() as u8 };
                    ino[p + 1] = [7u8, 7, 7, 1, 6][d.below(5) as usize];
                    w16(&mut ino, p + 2, d.below(size as u64) as u16);
                    w32(&mut ino, p + 8, [d.below(100) as u32, d.below(size as u64) as u32, u32::MAX, 0][d.below(4) as usize]);
                    if p + 16 + name.len() <= size {
                        ino[p + 16..p + 16 + name.len()].copy_from_slice(name);
                    }
                    p += (16 + name.len() + 3) & !3;
                }
                if p + 4 <= size && d.below(4) != 0 {
                    w32(&mut ino, p, 0);
                }
            }
            let was = rust(|| o.inline(&ino));
            let now = ask("ext", "inline_data", vec![bytes(&ino)]).map(|v| v.byte_list());
            match was {
                Some(was) if now.as_ref() != Some(&was) => {
                    wrong.push(format!("the data inside an inode of {} bytes: Rust {} bytes, Bravo {:?}", size, was.len(), now.map(|v| v.len())));
                    break;
                }
                Some(_) => counts[7] += 1,
                None => stopped.push(format!("the data inside an inode ({}; the part {})", stopped_at(), said_or_not(now.is_some()))),
            }
        }
    }

    // A file's blocks found both ways, from inodes made up: by block maps (the lists read
    // from a drive whose bytes say where they lie, with some of them made of small numbers
    // and holes) and by extent trees of nodes made here, two and three deep.
    let mut maps = 0;
    for _ in 0..rounds(6_000, &wrong) {
        let (volume, _) = made_volume(&mut Dice(d.below(40) + 1));
        let sb = volume[1024..2048].to_vec();
        let mut dev = Anywhere { sb: sb.clone(), over: Vec::new() };
        let (Some((o, mut oio, _, _)), Some((n, mut nio, _, _))) = (old::Ext::mount(&mut dev, 0), new::Ext::mount(&mut Anywhere { sb, over: Vec::new() }, 0)) else { continue };
        let b = o.block as u64;
        let mut ino = made_inode(&mut d, o.inode_size);
        let tree = d.below(2) == 0;
        w32(&mut ino, 0x20, if tree { 0x8_0000 } else { 0 });
        w32(&mut ino, 0x6C, 0);
        if tree {
            // (Nodes in blocks 100 and up, each naming those after it or holding runs.)
            let depth = d.below(4) as u16;
            let mut level: Vec<u64> = Vec::new();
            let mut next_block = 100u64;
            for at in 0..depth {
                let many = 1 + d.below(3);
                let blocks: Vec<u64> = (0..many).map(|k| next_block + k).collect();
                next_block += many;
                for &blk in &blocks {
                    dev.over.push((blk * b, made_node(&mut d, b as usize, at, &level)));
                }
                level = blocks;
            }
            let root = made_node(&mut d, 60, depth, &level);
            ino[0x28..0x28 + 60].copy_from_slice(&root);
        } else {
            let per = b / 4;
            let reach = [14, 12 + per + 3, 12 + per + 3 * per, 12 + per + per * per + 2 * per][d.below(4) as usize];
            let odd = d.below(2);
            w32(&mut ino, 0x04, (d.below(reach * b) + odd) as u32);
            for k in 0..15 {
                w32(&mut ino, 0x28 + 4 * k, [0u32, 50 + d.below(40) as u32, 200, d.next() as u32][d.below(4) as usize]);
            }
            // (Some of the lists made of small numbers and holes, so runs join.)
            for blk in [200u64, 50, 60, 70, 80] {
                let mut list = vec![0u8; b as usize];
                let mut at = 1000 + d.below(5000) as u32;
                for k in 0..per as usize {
                    at = match d.below(6) {
                        0 => 0,
                        1 => 50 + d.below(40) as u32,
                        _ => at + 1,
                    };
                    w32(&mut list, 4 * k, at);
                }
                dev.over.push((blk * b, list));
            }
        }
        let was = rust(|| o.runs(&mut oio, &mut dev, &ino));
        let now = rust(|| probe::runs(&n, &mut nio, &mut dev, &ino));
        match (was, now) {
            (Some(was), Some(now)) if was != now => {
                wrong.push(format!("a file's blocks ({}, {} bytes, blocks of {}): Rust {:?}, Bravo {:?}", if tree { "an extent tree" } else { "block maps" }, r32(&ino, 4), b, was.map(|r| (r.len(), hash(&r.iter().flat_map(|x| [x.0, x.1, x.2.unwrap_or(u64::MAX)]).flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()))), now.map(|r| (r.len(), hash(&r.iter().flat_map(|x| [x.0, x.1, x.2.unwrap_or(u64::MAX)]).flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())))));
                break;
            }
            (Some(_), Some(_)) => maps += 1,
            (None, now) => stopped.push(format!("a file's blocks ({}; the part's reader {})", stopped_at(), said_or_not(now.is_some()))),
            (Some(_), None) => {
                wrong.push(format!("a file's blocks: the part's reader stopped where the Rust didn't, at {}", stopped_at()));
                break;
            }
        }
    }

    // A folder's names, as the Rust's listing read them from its blocks.
    for _ in 0..rounds(20_000, &wrong) {
        let typed = d.below(3) != 0;
        let step = [1024usize, 1024, 4096, 60, 200][d.below(5) as usize];
        let mut data = Vec::new();
        for _ in 0..1 + d.below(3) {
            data.extend(made_dir_block(&mut d, step, typed, &[11, 12, 13, 40, 2_000_000]));
        }
        // (A last block that's short, and bytes changed, now and then.)
        if d.below(6) == 0 {
            data.truncate(data.len() - 1 - d.below(step as u64 - 1) as usize);
        }
        for _ in 0..d.below(3) {
            let at = d.below(data.len() as u64) as usize;
            data[at] = d.next() as u8;
        }
        let mut was: Vec<(u32, String)> = Vec::new();
        for chunk in data.chunks(step) {
            let mut p = 0usize;
            while p + 8 <= chunk.len() {
                let (child, rec) = (r32(chunk, p) as u32, r16(chunk, p + 4));
                let name_len = if typed { chunk[p + 6] as usize } else { r16(chunk, p + 6) };
                if rec < 8 || p + rec > chunk.len() {
                    break;
                }
                if child != 0 && name_len > 0 && p + 8 + name_len <= chunk.len() {
                    let name = String::from_utf8_lossy(&chunk[p + 8..p + 8 + name_len]).into_owned();
                    if !name.starts_with('.') && name != "lost+found" {
                        was.push((child, name));
                    }
                }
                p += rec;
            }
        }
        let now: Option<Vec<(u32, String)>> = ask("ext", "dir_names", vec![bytes(&data), Val::Whole(step as i64), Val::Truth(typed)]).map(|v| v.items().iter().map(|e| (e.field(0).whole() as u32, e.field(1).text())).collect());
        if now.as_ref() != Some(&was) {
            wrong.push(format!("a folder's names ({} bytes, blocks of {}, {}): Rust {:?}, Bravo {:?}", data.len(), step, if typed { "with kinds" } else { "without kinds" }, was, now));
            break;
        }
        counts[8] += 1;
    }

    score.check(
        &format!(
            "parts: ext's own functions asked one at a time answer as the Rust's did ({} times, {} superblocks mounted, {} groups asked whether they keep one, {} tables of inodes and inodes found, {} folders' inodes, {} lists of block numbers joined, {} leaves of extent trees, {} inodes' own data, {} files' blocks found through maps and trees, {} folders' names; the Rust stopped on {})",
            counts[0],
            counts[1],
            counts[2],
            counts[3],
            counts[4],
            counts[5],
            counts[6],
            counts[7],
            maps,
            counts[8],
            stopped.len()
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

// ---- volumes -------------------------------------------------------------------------------------

/// The ext volumes in the disk images on this computer: where each starts in its image.
fn found() -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let Some(home) = std::env::var_os("HOME") else { return out };
    let home = Path::new(&home);
    let mut images: Vec<PathBuf> = Vec::new();
    for folder in [".cache/theos-storage/img", ".cache/theos-test/ext"] {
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
        let mut starts = vec![0usize];
        starts.extend((1..=160).map(|mb| mb << 20));
        for at in starts {
            if data.get(at + 1024 + 0x38..at + 1024 + 0x3A) == Some(&[0x53, 0xEF]) {
                out.push((p.clone(), (at / 512) as u64));
            }
        }
    }
    out
}

/// ext2/3/4's reading in Bravo held against the Rust it replaced.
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
        if std::env::var_os("EXT_STOPS").is_some() {
            eprintln!("      (stopped: {})", info);
        }
    }));
    let bad = score.bad;
    pieces(score);
    // (EXT_FIRST: stop at the first difference, for trying deliberate mistakes quickly.)
    let first_only = std::env::var_os("EXT_FIRST").is_some();
    if first_only && score.bad > bad {
        std::panic::set_hook(quiet);
        return;
    }
    let mut d = Dice(0x3c1e_9b07);
    let mut wrong: Vec<String> = Vec::new();
    let (mut tried, mut rust_stopped, mut both_stopped, mut entries, mut reads, mut too_long) = (0, 0, 0, 0, 0, 0);
    let mut count = |came: Result<Came, String>, wrong: &mut Vec<String>| match came {
        Ok(c) => {
            entries += c.entries;
            reads += c.reads;
            rust_stopped += c.rust_stopped as usize;
            both_stopped += c.both_stopped as usize;
            too_long += c.too_long;
        }
        Err(w) => {
            if wrong.len() < 4 {
                wrong.push(w);
            }
        }
    };
    // Volumes made here by hand: each as it is, and damaged twelve times where its
    // superblock, descriptor, inodes, folders and maps lie.
    let (mut made, mut made_time) = (0, (0.0f64, 0.0f64));
    for k in 0..400 {
        if first_only && !wrong.is_empty() {
            break;
        }
        let (data, meaning) = made_volume(&mut d);
        let mut m = Mem { data, bs: 512 };
        made += 1;
        tried += 1;
        count(both(&format!("made volume {}", k), &mut m, 0, EVERYTHING, &mut made_time), &mut wrong);
        for round in 0..12 {
            let mut undo: Vec<(usize, u8)> = Vec::new();
            for _ in 0..1 + d.below(4) {
                // (Mostly the superblock, the descriptor and the inodes: the first blocks.)
                let at = if d.below(3) == 0 { 1024 + d.below(meaning as u64 - 1024) as usize } else { 1024 + d.below((meaning as u64 - 1024).min(40_000)) as usize };
                undo.push((at, m.data[at]));
                m.data[at] = match d.below(5) {
                    0 => m.data[at] ^ (1 << d.below(8)),
                    1 => 0,
                    2 => 0xFF,
                    _ => d.next() as u8,
                };
            }
            tried += 1;
            count(both(&format!("made volume {} damaged ({})", k, round), &mut m, 0, EVERYTHING, &mut made_time), &mut wrong);
            for (at, was) in undo.into_iter().rev() {
                m.data[at] = was;
            }
        }
    }
    // The volumes on this computer: each as it is, and damaged in its first blocks.
    let (mut volumes, mut whole, mut timed) = (0, (0.0f64, 0.0f64), (0.0f64, 0.0f64));
    for (path, start) in found() {
        if first_only && !wrong.is_empty() {
            break;
        }
        let Ok(data) = std::fs::read(&path) else { continue };
        let mut m = Mem { data, bs: 512 };
        let name = format!("{} (from block {})", path.display(), start);
        volumes += 1;
        tried += 1;
        let before = whole;
        count(both(&name, &mut m, start, EVERYTHING, &mut whole), &mut wrong);
        if std::env::var_os("EXT_STOPS").is_some() {
            println!("      {}: Rust {:.0} ms, with the part {:.0} ms", name, (whole.0 - before.0) * 1000.0, (whole.1 - before.1) * 1000.0);
        }
        let origin = start as usize * 512;
        for round in 0..40 {
            if first_only && !wrong.is_empty() {
                break;
            }
            let mut undo: Vec<(usize, u8)> = Vec::new();
            for _ in 0..1 + d.below(4) {
                // (The superblock and the first descriptors, or anywhere in the first megabytes.)
                let at = origin + if d.below(3) == 0 { 1024 + d.below(5120) as usize } else { d.below((m.data.len() - origin).min(6 << 20) as u64) as usize };
                if at >= m.data.len() {
                    continue;
                }
                undo.push((at, m.data[at]));
                m.data[at] = match d.below(5) {
                    0 => m.data[at] ^ (1 << d.below(8)),
                    1 => 0,
                    2 => 0xFF,
                    _ => d.next() as u8,
                };
            }
            tried += 1;
            count(both(&format!("{} damaged ({})", name, round), &mut m, start, SOME, &mut timed), &mut wrong);
            for (at, was) in undo.into_iter().rev() {
                m.data[at] = was;
            }
        }
    }
    std::panic::set_hook(quiet);
    println!(
        "      the volumes made here, as they are and damaged: Rust {:.0} ms, with the part {:.0} ms; this computer's as they are: Rust {:.0} ms, with the part {:.0} ms; damaged: Rust {:.0} ms, with the part {:.0} ms",
        made_time.0 * 1000.0,
        made_time.1 * 1000.0,
        whole.0 * 1000.0,
        whole.1 * 1000.0,
        timed.0 * 1000.0,
        timed.1 * 1000.0
    );
    score.check(
        &format!(
            "parts: ext2/3/4's reading in Bravo reads as the Rust did ({} volumes made by hand, each as it is and damaged 12 times, and {} on this computer (the volumes in its disk images, and each copy of a superblock in them read as a volume that begins there), each as it is and damaged 40 times: {} readings, {} entries listed, {} reads, {} of them of a damaged map of more than a million pieces, which the part won't go through; the Rust stopped on {}, the part's reader on {} of those)",
            made, volumes, tried, entries, reads, too_long, rust_stopped, both_stopped
        ),
        wrong.is_empty(),
        || wrong.join("\n"),
    );
    let (drives, whole, left_out, worn) = worn_drives();
    score.check(
        &format!("parts: ext2/3/4 volumes on drives with sectors that can't be read any more read as with the Rust ({} drives, {} names listed on them as they were and {} fewer with sectors gone)", drives, whole, left_out),
        worn.is_empty() && left_out > 0,
        || worn.join("\n"),
    );
    let (said, pieces) = endless();
    score.check(
        &format!("parts: a file whose lists of blocks name one another, over a thousand million blocks in as many pieces, is refused before it takes the memory ({} pieces gone through)", pieces),
        said == Some(FsError::TooBig),
        || format!("the part said {:?}", said),
    );
    if !first_only {
        speed();
    }
}

/// The test volumes with a few sectors that can't be read, most of them where the inodes
/// lie, both readers on each: how many drives, how many names were listed of the volumes as
/// they were and how many fewer so, and what differed.
fn worn_drives() -> (usize, usize, usize, Vec<String>) {
    let mut d = Dice(0x0bad_5ec7);
    let (mut drives, mut whole, mut left_out, mut wrong) = (0, 0, 0, Vec::new());
    let names = |s: &str| s.lines().filter(|l| l.starts_with("DirEntry")).count();
    for (path, start) in found() {
        // (The volume an image begins with, and small ones: twenty times over.)
        if start != 0 || path.metadata().map_or(true, |m| m.len() > 80 << 20) {
            continue;
        }
        let Ok(data) = std::fs::read(&path) else { continue };
        let mut m = Mem { data, bs: 512 };
        let as_it_was = names(&survey_old(&mut m, 0, SOME));
        let table = {
            use crate::fs_old::ext4;
            let Some((fs, mut io, _, _)) = ext4::Ext::mount(&mut m, 0) else { continue };
            fs.inode_table(&mut io, &mut m, 0).unwrap_or(0) * fs.block as u64 / 512
        };
        for _ in 0..20 {
            let bad = (0..1 + d.below(6)).map(|_| if d.below(4) == 0 { 4 + d.below(8000) } else { table + d.below(1200) }).collect::<Vec<u64>>();
            let was = survey_old(&mut Worn { drive: &mut m, bad: bad.clone() }, 0, SOME);
            let now = survey_new(&mut Worn { drive: &mut m, bad: bad.clone() }, 0, SOME);
            drives += 1;
            whole += as_it_was;
            left_out += as_it_was.saturating_sub(names(&was));
            if was != now && wrong.len() < 3 {
                let line = was.lines().zip(now.lines()).position(|(x, y)| x != y).unwrap_or(was.lines().count().min(now.lines().count()));
                wrong.push(format!("{} with sectors {:?} gone: first difference at line {}\nRust:  {}\nBravo: {}", path.display(), bad, line, was.lines().nth(line).unwrap_or("(nothing)"), now.lines().nth(line).unwrap_or("(nothing)")));
            }
        }
    }
    (drives, whole, left_out, wrong)
}

/// A damaged volume's file whose map would never end: every number in its list of lists of
/// lists is the same list's, every one of that the same list of blocks's, and no two of those
/// follow on. What the part says of it (the Rust would have taken 32 bytes for each of the
/// 2^30 pieces), and how many block numbers the last list has.
fn endless() -> (Option<FsError>, usize) {
    use crate::fs_new::ext4 as new;
    use crate::fs_new::ext_probe as probe;
    const B: usize = 4096;
    let mut sb = vec![0u8; 1024];
    for (at, v) in [(0x00, 8192u32), (0x04, 32768), (0x18, 2), (0x20, 32768), (0x28, 8192), (0x4C, 1)] {
        w32(&mut sb, at, v);
    }
    w16(&mut sb, 0x38, 0xEF53);
    w16(&mut sb, 0x58, 256);
    let list = |f: &dyn Fn(u32) -> u32| (0..B as u32 / 4).flat_map(|k| f(k).to_le_bytes()).collect::<Vec<u8>>();
    let mut dev = Anywhere { sb, over: vec![(100 * B as u64, list(&|_| 101)), (101 * B as u64, list(&|_| 102)), (102 * B as u64, list(&|k| 1000 + 2 * k))] };
    let Some((n, mut io, _, _)) = new::Ext::mount(&mut dev, 0) else { return (None, 0) };
    let mut ino = vec![0u8; 256];
    w16(&mut ino, 0, 0x81A4);
    w32(&mut ino, 0x6C, 1024);
    w32(&mut ino, 0x28 + 4 * 14, 100);
    (probe::runs(&n, &mut io, &mut dev, &ino).err(), 1_000_000)
}

// ---- how long it takes ---------------------------------------------------------------------------

/// One reader on one volume, the best of so many goes each: mounting it, listing a folder of
/// its root, and reading a file of its root whole (seconds; how many entries and bytes).
macro_rules! timed {
    ($name:ident, $m:ident) => {
        fn $name(dev: &mut Mem, folder: &str, file: &str, goes: usize) -> Option<(f64, f64, f64, usize, usize, usize)> {
            use crate::$m::ext4;
            let (mut mount, mut list, mut read) = (f64::MAX, f64::MAX, f64::MAX);
            let (mut entries, mut bytes, mut took) = (0, 0, 0);
            for _ in 0..goes {
                let t = std::time::Instant::now();
                let (mut fs, mut io, _, _) = ext4::Ext::mount(dev, 0)?;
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
    let folder = Path::new(&home).join(".cache/theos-test/ext");
    // (Timed as the kernel runs it, which counts no memory.)
    let counted = crate::COUNTED.swap(false, std::sync::atomic::Ordering::Relaxed);
    for (image, file, what) in [
        ("e1.img", "far apart.bin", "ext2, block maps: a file of holes, its blocks found through lists three deep"),
        ("e3.img", "five megabytes.bin", "ext4: a file in one run"),
        ("e4.img", "every other.bin", "ext4, 1024-byte blocks: a file in 3,000 runs, its tree two nodes deep"),
    ] {
        let Ok(data) = std::fs::read(folder.join(image)) else { continue };
        let mut m = Mem { data, bs: 512 };
        let (Some(old), Some(new)) = (timed_old(&mut m, "Many", file, 5), timed_new(&mut m, "Many", file, 5)) else { continue };
        if old.3 != new.3 || old.4 != new.4 {
            println!("      {}: the two readers differ ({} and {} entries, {} and {} bytes)", image, old.3, new.3, old.4, new.4);
            continue;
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
    big_mapped(&folder);
    crate::COUNTED.store(counted, std::sync::atomic::Ordering::Relaxed);
}

/// The biggest work block maps ask for: a file of over 4 GB on ext3 (4 KB blocks), laid
/// as Linux lays one (each list of 1,024 numbers just before the blocks it names), its
/// runs found by both readers. (The volume is e2.img's superblock with lists made here;
/// finding the runs reads no data.)
fn big_mapped(folder: &Path) {
    use crate::fs_new::ext4 as new;
    use crate::fs_new::ext_probe as probe;
    use crate::fs_old::ext4 as old;
    let Ok(mut data) = std::fs::read(folder.join("e2.img")) else { return };
    const B: usize = 4096;
    const PER: usize = B / 4;
    let lists_at = 300usize;
    data.resize((lists_at + PER + 2) * B, 0);
    let mut ino = vec![0u8; 256];
    w16(&mut ino, 0, 0x81A4);
    let blocks = 12 + PER + PER * PER;
    let size = blocks as u64 * B as u64;
    w32(&mut ino, 0x04, size as u32);
    w32(&mut ino, 0x6C, (size >> 32) as u32);
    let mut next = 50_000u32;
    for k in 0..12 {
        w32(&mut ino, 0x28 + 4 * k, next);
        next += 1;
    }
    // (A list's own block, then the blocks it names.)
    let fill = |data: &mut Vec<u8>, list: usize, next: &mut u32| {
        *next += 1;
        for k in 0..PER {
            w32(&mut data[list * B..(list + 1) * B], 4 * k, *next);
            *next += 1;
        }
    };
    w32(&mut ino, 0x28 + 4 * 12, lists_at as u32);
    fill(&mut data, lists_at, &mut next);
    w32(&mut ino, 0x28 + 4 * 13, lists_at as u32 + 1);
    for k in 0..PER {
        w32(&mut data[(lists_at + 1) * B..(lists_at + 2) * B], 4 * k, (lists_at + 2 + k) as u32);
        fill(&mut data, lists_at + 2 + k, &mut next);
    }
    let mut m = Mem { data, bs: 512 };
    let (Some((o, mut oio, _, _)), Some((n, mut nio, _, _))) = (old::Ext::mount(&mut m, 0), new::Ext::mount(&mut m, 0)) else { return };
    if o.block != B {
        return;
    }
    let (mut was, mut now) = (f64::MAX, f64::MAX);
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for _ in 0..5 {
        let t = std::time::Instant::now();
        a = o.runs(&mut oio, &mut m, &ino).unwrap_or_default();
        was = was.min(t.elapsed().as_secs_f64());
        let t = std::time::Instant::now();
        b = probe::runs(&n, &mut nio, &mut m, &ino).unwrap_or_default();
        now = now.min(t.elapsed().as_secs_f64());
    }
    if a != b || a.is_empty() {
        println!("      a big file's runs through block maps: the two readers differ ({} and {} runs)", a.len(), b.len());
        return;
    }
    println!(
        "      ext3, 4 KB blocks: a file of {:.1} GB's runs found through its block maps ({} block numbers in {} lists, {} runs): Rust {:.2} ms, with the part {:.2} ms",
        size as f64 / (1u64 << 30) as f64,
        blocks,
        PER + 2,
        a.len(),
        was * 1000.0,
        now * 1000.0
    );
}

/// Only the part's reader listing a big folder, a hundred times: for a profiler
/// (`bravotest ext profile`, with `BRAVO_MAP` and `perfmap.py`).
pub fn profile() {
    if std::env::var_os("EXT_MAPS").is_some() {
        crate::host_parts::with_machine_code(|code| {
            bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
        });
        crate::COUNTED.store(false, std::sync::atomic::Ordering::Relaxed);
        let Some(home) = std::env::var_os("HOME") else { return };
        for _ in 0..10 {
            big_mapped(&Path::new(&home).join(".cache/theos-test/ext"));
        }
        return;
    }
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let Some(home) = std::env::var_os("HOME") else { return };
    let Ok(data) = std::fs::read(Path::new(&home).join(".cache/theos-test/ext/e3.img")) else { return };
    let mut m = Mem { data, bs: 512 };
    crate::COUNTED.store(false, std::sync::atomic::Ordering::Relaxed);
    let t = std::time::Instant::now();
    let mut listed = 0;
    for _ in 0..20 {
        if let Some((_, _, _, entries, _, _)) = timed_new(&mut m, "Many", "", 5) {
            listed += entries;
        }
    }
    println!("      a folder of {} listed a hundred times in {:.0} ms", listed / 20, t.elapsed().as_secs_f64() * 1000.0);
}

// ---- for the kernel's own reading in the test machine ---------------------------------------------

/// Every file of an ext volume (at an image's start) as the Rust that was replaced reads
/// it: a line for each, its path, length and CRC-32, as the kernel's `selftest=files` logs
/// them after "selftest: raid file <drive>|" (folders by name, as the kernel lists them).
pub fn files(image: &Path) -> i32 {
    use crate::fs_old::ext4;
    let Ok(data) = std::fs::read(image) else {
        println!("can't read {}", image.display());
        return 2;
    };
    let mut m = Mem { data, bs: 512 };
    let Some((mut fs, mut io, _, _)) = ext4::Ext::mount(&mut m, 0) else {
        println!("{} doesn't begin with an ext volume that mounts", image.display());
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
