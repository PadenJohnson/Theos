//! ext2/3/4's writing held to the Rust that did it before the kernel's part worked out what's
//! written (`reference/ext4w.rs`, on the reader it stood on): volumes written both ways step
//! by step from the same dice, each step's answer and the whole disk the same after it, and
//! what's left at the end clean by Linux's own checker.
//!
//! The volumes are this computer's ext disk images (`~/.cache/theos-storage/img`,
//! `~/.cache/theos-test/ext`, and `~/.cache/theos-test/extw`, made for this with `mke2fs`:
//! every kind of checksum, hash and layout a writer has to keep right).

use std::path::{Path, PathBuf};

use crate::fatcheck::Mem;
use crate::fsshim::{DirEntry, FsError};
use bravotest::bravo::run::Items;
use crate::six::Dice;
use crate::Score;

/// What a step adds.
enum What {
    /// A file, all at once.
    File(Vec<u8>),
    /// A folder.
    Folder,
    /// A file a piece at a time (so many bytes each), given up before the piece of this
    /// number if there's one.
    Stream(Vec<u8>, usize, Option<usize>),
    /// So many small files, numbered.
    Fill(usize),
}

/// One thing done to a volume: in which folder (by the names down to it), under what name.
struct Step {
    folder: Vec<String>,
    name: String,
    what: What,
    now: u32,
}

impl Step {
    fn said(&self) -> String {
        let what = match &self.what {
            What::File(d) => format!("a file of {} bytes", d.len()),
            What::Folder => String::from("a folder"),
            What::Stream(d, piece, stop) => format!("a file of {} bytes in pieces of {}{}", d.len(), piece, stop.map_or(String::new(), |k| format!(", given up before piece {}", k))),
            What::Fill(n) => format!("{} small files", n),
        };
        format!("{} called {:?} in /{}", what, self.name, self.folder.join("/"))
    }
}

fn line(r: Result<DirEntry, FsError>) -> String {
    match r {
        Ok(e) => format!("ok {:?} folder={} size={} inode={} time={:08x}", e.name, e.is_dir, e.size, e.first_cluster, e.mtime),
        Err(e) => format!("{:?}", e),
    }
}

/// A drive whose power goes after so many sectors are written: every write after that fails
/// (reads go on), so a step stopped part way shows what was on the drive at that moment.
/// (Sectors, not writes: the Rust wrote a bitmap a sector at a time, and the part writes it
/// in one go. What may not differ is their order.)
struct Cut<'a> {
    drive: &'a mut Mem,
    left: usize,
    /// How many times it was written to.
    asked: usize,
    /// Every sector written, in order (where, and what: one number for both), and each time
    /// the drive was told to finish what it has.
    log: Vec<u64>,
}

impl Cut<'_> {
    fn on(drive: &mut Mem, left: usize) -> Cut<'_> {
        Cut { drive, left, asked: 0, log: Vec::new() }
    }
}

impl crate::fsshim::BlockDev for Cut<'_> {
    fn block_size(&self) -> usize {
        self.drive.block_size()
    }
    fn read_blocks(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), FsError> {
        self.drive.read_blocks(lba, buf)
    }
    fn write_blocks(&mut self, lba: u64, buf: &[u8]) -> Result<(), FsError> {
        self.asked += 1;
        let bs = self.drive.block_size();
        let whole = (buf.len() / bs).min(self.left);
        if whole > 0 {
            self.drive.write_blocks(lba, &buf[..whole * bs])?;
        }
        for (k, sector) in buf[..whole * bs].chunks(bs).enumerate() {
            self.log.push(sector.chunks(8).fold(lba + k as u64, |h, b| (h ^ b.iter().fold(0u64, |x, &b| x << 8 | b as u64)).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23)));
        }
        self.left -= whole;
        if whole * bs < buf.len() {
            return Err(FsError::Io);
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<(), FsError> {
        self.log.push(0);
        Ok(())
    }
}

macro_rules! taker {
    ($name:ident, $m:ident) => {
        /// The step taken by this writer on this drive, mounted afresh: what it said at
        /// each turn.
        fn $name(dev: &mut dyn crate::fsshim::BlockDev, step: &Step) -> Vec<String> {
            use crate::$m::ext4::Ext;
            let mut said = Vec::new();
            let Some((mut fs, mut io, _, _)) = Ext::mount(dev, 0) else { return vec![String::from("doesn't mount")] };
            if let Some(why) = fs.write_refusal(&mut io, dev) {
                said.push(format!("not written to: {}", why));
            }
            let mut dir = fs.root();
            for part in &step.folder {
                match fs.list(&mut io, dev, &dir).ok().and_then(|l| l.into_iter().find(|e| e.is_dir && e.name == *part)) {
                    Some(e) => dir = e,
                    None => {
                        said.push(format!("no folder {:?}", part));
                        return said;
                    }
                }
            }
            match &step.what {
                What::File(data) => said.push(line(fs.create(&mut io, dev, &dir, &step.name, Some(data), step.now))),
                What::Folder => said.push(line(fs.create(&mut io, dev, &dir, &step.name, None, step.now))),
                What::Stream(data, piece, stop) => match fs.begin(&mut io, dev, &dir, &step.name, data.len() as u64, step.now) {
                    Ok(p) => {
                        said.push(format!("begun, {} bytes", p.len));
                        let (mut off, mut k, mut gave_up) = (0usize, 0usize, false);
                        while off < data.len() {
                            if Some(k) == *stop {
                                gave_up = true;
                                break;
                            }
                            let n = (*piece).min(data.len() - off);
                            said.push(format!("piece {:?}", fs.write_part(&mut io, dev, &p, off as u64, &data[off..off + n]).err()));
                            off += n;
                            k += 1;
                        }
                        if gave_up {
                            said.push(format!("given up {:?}", fs.abort(&mut io, dev, p).err()));
                        } else {
                            said.push(line(fs.finish(&mut io, dev, p, step.now)));
                        }
                    }
                    Err(e) => said.push(format!("not begun: {:?}", e)),
                },
                What::Fill(count) => {
                    for k in 0..*count {
                        said.push(line(fs.create(&mut io, dev, &dir, &format!("{} {:04}", step.name, k), Some(format!("file {}", k).as_bytes()), step.now)));
                    }
                }
            }
            said.push(format!("room left {:?}", fs.free_bytes(&mut io, dev).ok()));
            said
        }
    };
}

taker!(take_old, fs_old);
taker!(take_new, fs_new);

/// The ext volumes that begin this computer's disk images (not the copies of superblocks
/// further in), of up to 320 MB.
fn volumes() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Some(home) = std::env::var_os("HOME") else { return out };
    let home = Path::new(&home);
    for folder in [".cache/theos-storage/img", ".cache/theos-test/ext", ".cache/theos-test/extw"] {
        if let Ok(read) = std::fs::read_dir(home.join(folder)) {
            out.extend(read.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().and_then(|e| e.to_str()) == Some("img")));
        }
    }
    out.sort();
    out.retain(|p| {
        p.metadata().is_ok_and(|m| m.len() <= 320 << 20) && {
            use std::io::{Read, Seek, SeekFrom};
            let mut mark = [0u8; 2];
            std::fs::File::open(p).and_then(|mut f| f.seek(SeekFrom::Start(1024 + 0x38)).and_then(|_| f.read_exact(&mut mark))).is_ok() && mark == [0x53, 0xEF]
        }
    });
    out
}

/// A name of one of the kinds a writer has to get right (and now and then one that's
/// there already, or can't be).
fn name(d: &mut Dice, k: usize, taken: &[String]) -> String {
    let n = d.below(1000);
    match d.below(16) {
        0 if !taken.is_empty() => d.pick(taken).clone(),
        1 => format!("{} {}", "a name as long as a name may be".repeat(8), n).chars().take(255).collect(),
        2 => format!("Ünïcödé Ñame {} é.txt", n),
        3 => format!("日本語のファイル {}.txt", n),
        4 => format!("😀 smile {} 😁", n),
        5 => format!(".hidden {}", n),
        6 => String::from("lost+found"),
        7 => format!("x{}", n % 7),
        8 => format!("{}", "é".repeat(100 + (n % 28) as usize)),
        9 => String::new(),
        10 => format!("with/slash {}", n),
        _ => format!("step {} file {}.bin", k, n),
    }
}

/// Bytes of a size that matters to a volume with blocks of `block` bytes.
fn content(d: &mut Dice, block: usize) -> Vec<u8> {
    let size = match d.below(12) {
        0 => 0,
        1 => 1,
        2 => block - 1,
        3 => block,
        4 => block + 1,
        5 => 12 * block,
        6 => 12 * block + 1,
        7 => 300 * 1024,
        8 => 1_300_000,
        9 => (12 + block / 4) * block + 5,
        _ => d.below(20_000) as usize,
    };
    let mut x = d.next();
    (0..size.min(6 << 20))
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

/// Linux's checker on a volume's bytes (None: it isn't on this computer).
fn checked(data: &[u8]) -> Option<(bool, String)> {
    let checker = ["/usr/sbin/e2fsck", "/sbin/e2fsck"].into_iter().find(|p| Path::new(p).exists())?;
    let file = std::env::temp_dir().join(format!("bravotest-extw-{}.img", std::process::id()));
    let file = if Path::new("/dev/shm").is_dir() { Path::new("/dev/shm").join(file.file_name()?) } else { file };
    std::fs::write(&file, data).ok()?;
    let out = std::process::Command::new(checker).arg("-fn").arg(&file).output().ok();
    let _ = std::fs::remove_file(&file);
    let out = out?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    Some((out.status.code() == Some(0), text.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ")))
}

/// The writing part's own functions asked one at a time with made-up bytes, each held to
/// the Rust's own function for the same: the two checksums, the folder index's three
/// hashes (each with a name's bytes taken as they are and with the top bit meaning
/// minus), a name put into a folder's block, a block of names packed, and an extent added
/// to a node.
fn pieces(score: &mut Score) {
    use crate::fs_old::ext4::Ext;
    use crate::fs_old::ext4w as old;
    use crate::host_parts::{ask_values, Value};
    let mut d = Dice(0x0e87_77a1);
    let mut wrong: Vec<String> = Vec::new();
    let mut counts = [0usize; 6];
    // (Where the Rust stops, it's counted instead of printed, and nothing's held to it.)
    let mut stopped = 0usize;
    let loud = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let bytes = |b: &[u8]| Value::of_bytes(b.to_vec());
    let whole = |n: u64| Value::Whole(n as i64);
    let ask = |f: &str, args: Vec<Value>| ask_values("extwrite", f, args);
    let some = |d: &mut Dice, n: usize| -> Vec<u8> { (0..n).map(|_| if d.below(3) == 0 { 0x80 | d.below(128) as u8 } else { d.below(256) as u8 }).collect() };
    // Checksums: any bytes, any stretch of them, any sum to carry on from.
    for _ in 0..4_000 {
        let n = [0usize, 1, 2, 30, 124, 256, 1020, 1024, 4096][d.below(9) as usize] + d.below(5) as usize;
        let data = some(&mut d, n);
        let (from, sum) = (d.below(n as u64 + 1) as usize, d.next() as u32);
        let upto = from + d.below((n - from) as u64 + 1) as usize;
        let was = bravotest::math::check::crc32c_raw(sum, &data[from..upto]);
        let now = ask("crc32c", vec![whole(sum as u64), bytes(&data), whole(from as u64), whole(upto as u64)]).map(|v| v.whole());
        if now != Some(was as i64) {
            wrong.push(format!("CRC-32C of {} bytes from {:#x}: Rust {:#x}, Bravo {:?}", upto - from, sum, was, now));
            break;
        }
        let was = bravotest::math::check::crc16(sum as u16, &data[from..upto]);
        let now = ask("crc16", vec![whole(sum as u16 as u64), bytes(&data), whole(from as u64), whole(upto as u64)]).map(|v| v.whole());
        if now != Some(was as i64) {
            wrong.push(format!("CRC-16 of {} bytes from {:#x}: Rust {:#x}, Bravo {:?}", upto - from, sum as u16, was, now));
            break;
        }
        counts[0] += 1;
    }
    // The hashes: names of every length, bytes of every kind, all six ways, with and
    // without numbers of the volume's own to start from.
    for k in 0..crate::extcheck_rounds(30_000, &wrong) {
        let n = if k < 256 { k } else { d.below(256) as usize };
        let name: Vec<u8> = match d.below(4) {
            0 => (0..n).map(|_| b'a' + d.below(26) as u8).collect(),
            1 => "é日本😀x".bytes().cycle().take(n).collect(),
            _ => some(&mut d, n),
        };
        let seed: [u32; 4] = if d.below(3) == 0 { [0; 4] } else { core::array::from_fn(|_| if d.below(5) == 0 { 0 } else { d.next() as u32 }) };
        let version = (k % 6) as u32;
        let was = old::dirhash(&name, version, &seed);
        let now = ask("dirhash", vec![bytes(&name), whole(version as u64), Value::of_items(seed.iter().map(|&s| whole(s as u64)).collect())]).map(|v| v.whole());
        if now != was.map(|h| h as i64) {
            wrong.push(format!("the hash (kind {}) of a name of {} bytes {:02x?} from {:08x?}: Rust {:x?}, Bravo {:x?}", version, n, &name[..n.min(12)], seed, was, now));
            break;
        }
        counts[1] += 1;
    }
    // A name put into a folder's block: blocks of entries made every way (gaps, names
    // taken out, lengths that don't add up), with and without the checksum's room.
    for _ in 0..crate::extcheck_rounds(20_000, &wrong) {
        let block = [1024usize, 2048, 4096][d.below(3) as usize];
        let tail = if d.below(2) == 0 { 12 } else { 0 };
        let upto = block - tail;
        let mut blk = vec![0u8; block];
        let mut p = 0usize;
        while p + 12 <= upto {
            let n = 1 + d.below(40) as usize;
            let used = (8 + n + 3) & !3;
            let mut rec = used + [0usize, 0, 4, 40, 300][d.below(5) as usize];
            if p + rec + 12 > upto || d.below(30) == 0 {
                rec = upto - p;
            }
            if d.below(40) == 0 {
                rec = [0usize, 4, 7, block][d.below(4) as usize];
            }
            // (Now and then an entry that says it's shorter than its own name.)
            if d.below(25) == 0 && used > 8 {
                rec = 8 + d.below(used as u64 - 8) as usize;
            }
            blk[p..p + 4].copy_from_slice(&(if d.below(8) == 0 { 0u32 } else { 11 + d.below(5000) as u32 }).to_le_bytes());
            blk[p + 4..p + 6].copy_from_slice(&(rec as u16).to_le_bytes());
            blk[p + 6] = n as u8;
            blk[p + 7] = d.below(3) as u8;
            let e = (p + 8 + n).min(block);
            for b in &mut blk[(p + 8).min(block)..e] {
                *b = b'a' + d.below(26) as u8;
            }
            if rec < 8 {
                break;
            }
            p += rec;
        }
        let most = [8u64, 40, 255][d.below(3) as usize];
        let n = 1 + d.below(most) as usize;
        let name = some(&mut d, n);
        let need = (8 + name.len() + 3) & !3;
        let (ino, typ) = (12 + d.below(60_000) as u32, d.below(3) as u8);
        let mut was = blk.clone();
        let now = ask("name_put", vec![bytes(&blk), whole(upto as u64), whole(need as u64), whole(ino as u64), bytes(&name), whole(typ as u64)]).map(Value::into_bytes);
        let Ok(fitted) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| old::put_name(&mut was, upto, need, ino, &name, typ))) else {
            // (An entry that says it's shorter than its own name: the Rust stopped; the
            // part must have answered, one way or the other.)
            stopped += 1;
            if now.is_none() {
                wrong.push(String::from("a name put into a block the Rust stopped on: the part didn't answer either"));
                break;
            }
            continue;
        };
        if now.as_deref() != Some(if fitted { &was[..] } else { &[][..] }) {
            wrong.push(format!("a name of {} bytes put into a block of {} ({} kept for the checksum): the Rust {}, the part's block is {}", name.len(), block, tail, if fitted { "put it in" } else { "found no room" }, now.map_or(String::from("none"), |b| if b.is_empty() { String::from("empty (no room)") } else { String::from("another") })));
            break;
        }
        counts[2] += 1;
    }
    // A block of names packed.
    for _ in 0..crate::extcheck_rounds(6_000, &wrong) {
        let block = [1024usize, 2048, 4096][d.below(3) as usize];
        let tail = if d.below(2) == 0 { 12 } else { 0 };
        let mut ents: Vec<(u32, u8, Vec<u8>)> = Vec::new();
        let mut room = block - tail;
        for _ in 0..d.below(60) {
            let n = 1 + d.below(60) as usize;
            if room < ((8 + n + 3) & !3) + 12 {
                break;
            }
            room -= (8 + n + 3) & !3;
            ents.push((12 + d.below(60_000) as u32, d.below(8) as u8, some(&mut d, n)));
        }
        let Some(record) = crate::host_parts::record_of("extwrite", "Name") else {
            wrong.push(String::from("the part has no record called Name"));
            break;
        };
        let names = Value::of_items(ents.iter().map(|(i, t, n)| Value::Record(record, bravotest::bravo::share::Counted::new(Items(vec![whole(0), whole(*i as u64), whole(*t as u64), bytes(n)])))).collect());
        let was = old::leaf_block(&ents, block, tail);
        let now = ask("names_block", vec![names, whole(block as u64), whole(tail as u64)]).map(Value::into_bytes);
        if now.as_ref() != Some(&was) {
            wrong.push(format!("a block of {} of {} names ({} kept for the checksum): the part's isn't the Rust's", block, ents.len(), tail));
            break;
        }
        counts[3] += 1;
    }
    // An extent added to a node (the sixty bytes in an inode, or a block).
    for _ in 0..crate::extcheck_rounds(20_000, &wrong) {
        let room = [4usize, 4, 84, 340][d.below(4) as usize];
        let mut node = vec![0u8; 12 + 12 * room + 4];
        let n = d.below(room as u64 + 1) as usize;
        node[2..4].copy_from_slice(&(n as u16).to_le_bytes());
        let (mut l, mut p) = (0u64, 1000 + d.below(1 << 20));
        for k in 0..n {
            let len = [1u64, 2, 100, 32767, 32768][d.below(5) as usize];
            let e = 12 + 12 * k;
            node[e..e + 4].copy_from_slice(&(l as u32).to_le_bytes());
            node[e + 4..e + 6].copy_from_slice(&(len as u16).to_le_bytes());
            node[e + 6..e + 8].copy_from_slice(&((p >> 32) as u16).to_le_bytes());
            node[e + 8..e + 12].copy_from_slice(&(p as u32).to_le_bytes());
            if k + 1 < n {
                l += len + d.below(3);
                p += len + d.below(3) * (1 << [0u32, 20, 33][d.below(3) as usize]);
            }
        }
        // (The block that follows on, in the file and on the volume, or one that doesn't.)
        let last_len = if n > 0 { u16::from_le_bytes([node[12 * n + 4], node[12 * n + 5]]) as u64 } else { 0 };
        let lb = l + last_len + [0u64, 0, 0, 1][d.below(4) as usize];
        let pb = p + last_len + [0u64, 0, 0, 1, 1 << 32][d.below(5) as usize];
        let mut was = node.clone();
        let fitted = Ext::extent_append(&mut was, room, lb, pb);
        let now = ask("extent_added", vec![bytes(&node), whole(0), whole(room as u64), whole(lb), whole(pb)]).map(Value::into_bytes);
        if now.as_deref() != Some(if fitted { &was[..] } else { &[][..] }) {
            wrong.push(format!("an extent ({} at {}) added to a node of {} of {}: the Rust {}, the part's node is {}", lb, pb, n, room, if fitted { "added it" } else { "had no room" }, now.map_or(String::from("none"), |b| if b.is_empty() { String::from("empty (no room)") } else { String::from("another") })));
            break;
        }
        counts[4] += 1;
    }
    std::panic::set_hook(loud);
    score.check(
        &format!(
            "parts: extwrite's own functions asked one at a time answer as the Rust's did ({} stretches of bytes summed both ways, CRC-32C and CRC-16; {} names hashed, the folder index's six ways; {} names put into folders' blocks, and {} more blocks that the Rust stopped on; {} blocks of names packed; {} extents added to nodes)",
            counts[0], counts[1], counts[2], stopped, counts[3], counts[4]
        ),
        wrong.is_empty(),
        || wrong.join("\n"),
    );
}

/// The part's say on a superblock, held to the Rust's on superblocks made up from a real
/// one (its state, features, counts and seed changed every way): whether Theos may write
/// to the volume and why not, the room for files, the number checksums start from, the
/// superblock as written with its checksum and with the marks "in use" and "clean", and
/// whether a file of a size fits (its length, and the blocks it and its folder need).
fn pieces_sb(score: &mut Score) {
    use crate::fs_old::ext4::Ext;
    use crate::host_parts::{ask_values, Value};
    use bravotest::math::check::crc32c_raw;
    let Some(image) = volumes().into_iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("w15"))).or_else(|| volumes().into_iter().next()) else { return };
    let Ok(base) = std::fs::read(&image) else { return };
    let mut m = Mem { data: base, bs: 512 };
    let Some((mut o, _, _, _)) = Ext::mount(&mut m, 0) else { return };
    let real: Vec<u8> = m.data[1024..2048].to_vec();
    let mut d = Dice(0x5b5b_0e47);
    let mut wrong: Vec<String> = Vec::new();
    let mut tried = 0usize;
    let mut stopped = 0usize;
    let loud = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let le16 = |b: &[u8], p: usize| u16::from_le_bytes([b[p], b[p + 1]]);
    let le32 = |b: &[u8], p: usize| u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]);
    let bytes = |b: &[u8]| Value::of_bytes(b.to_vec());
    let whole = |n: u64| Value::Whole(n as i64);
    let ask = |f: &str, args: Vec<Value>| ask_values("extwrite", f, args);
    let Some(geo) = ask("ext_geometry", vec![bytes(&real)]).filter(|g| !matches!(g, Value::Nothing)) else { return };
    let block = o.block as u64;
    for _ in 0..crate::extcheck_rounds(20_000, &wrong) {
        let mut sb = real.clone();
        // (State: clean, not clean, with errors. Features a reader, and a writer, must
        // know: the volume's own, with some bit more or less. The counts, the seed.)
        sb[58..60].copy_from_slice(&[1u16, 0, 2, 3, d.next() as u16][d.below(5) as usize].to_le_bytes());
        let flip = |d: &mut Dice, v: u32| match d.below(4) {
            0 => v ^ (1 << d.below(32)),
            1 => v | 0x4,
            2 => v ^ 0x2000,
            _ => v,
        };
        let incompat = flip(&mut d, le32(&sb, 96));
        sb[96..100].copy_from_slice(&incompat.to_le_bytes());
        let ro = match d.below(4) {
            0 => le32(&sb, 100) ^ (1 << d.below(32)),
            1 => le32(&sb, 100) ^ 0x2,
            _ => le32(&sb, 100),
        };
        sb[100..104].copy_from_slice(&ro.to_le_bytes());
        sb[76..80].copy_from_slice(&[1u32, 1, 1, 0, 2][d.below(5) as usize].to_le_bytes());
        let free = [d.below(100), d.below(1 << 20), d.below(1 << 34), d.next() >> d.below(30)][d.below(4) as usize];
        sb[12..16].copy_from_slice(&(free as u32).to_le_bytes());
        sb[0x158..0x15C].copy_from_slice(&((free >> 32) as u32).to_le_bytes());
        let kept = [0u32, d.below(50) as u32, d.below(1 << 20) as u32, d.next() as u32][d.below(4) as usize];
        sb[8..12].copy_from_slice(&kept.to_le_bytes());
        sb[0x270..0x274].copy_from_slice(&(d.next() as u32).to_le_bytes());
        if d.below(3) == 0 {
            sb[104 + d.below(16) as usize] ^= 1 << d.below(8);
        }
        let now_s = d.next() as u32;
        let staging = d.below(3) as u32;
        o.staging = staging;
        o.block = [1024usize, 4096, 32768, 65536][d.below(4) as usize];
        let dev_block = [512usize, 4096][d.below(2) as usize];
        // Whether it may be written to.
        let mut dev = Mem { data: vec![0u8; 8192], bs: dev_block };
        dev.data[1024..2048].copy_from_slice(&sb);
        let mut dio = crate::fs_old::VolumeIo::new(0, dev_block);
        let was = match o.write_refusal(&mut dio, &mut dev) {
            None => 0,
            Some(t) if t.starts_with("Linux") => 1,
            Some(t) if t.starts_with("it uses") => 2,
            Some(_) => 3,
        };
        let said = ask("refusal", vec![bytes(&sb), whole(staging as u64), whole(o.block as u64), whole(dev_block as u64)]).map(|v| v.whole());
        if said != Some(was) {
            wrong.push(format!("whether a volume may be written to (state {:#x}, features {:#x} and {:#x}, revision {}, blocks of {} on a drive of {}, {} files part added): Rust {}, Bravo {:?}", le16(&sb, 58), incompat, ro, le32(&sb, 76), o.block, dev_block, staging, was, said));
            break;
        }
        o.block = block as usize;
        // The room for files (the Rust stops where the sum doesn't fit its number).
        let said = ask("room_for_files", vec![bytes(&sb), whole(block)]).map(|v| v.whole() as u64);
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| o.free_bytes(&mut dio, &mut dev))) {
            Ok(Ok(was)) if said != Some(was) => {
                wrong.push(format!("the room for files ({} free, {} kept): Rust {}, Bravo {:?}", free, kept, was, said));
                break;
            }
            Ok(_) => {}
            Err(_) => stopped += 1,
        }
        // The number checksums start from, and the superblock as written.
        let seed = if incompat & 0x2000 != 0 { le32(&sb, 0x270) } else { crc32c_raw(!0, &sb[104..120]) };
        let said = ask("seed_of", vec![bytes(&sb)]).map(|v| v.whole());
        if said != Some(seed as i64) {
            wrong.push(format!("the number checksums start from (features {:#x}): Rust {:#x}, Bravo {:x?}", incompat, seed, said));
            break;
        }
        let sealed = |raw: &[u8]| {
            let mut out = raw.to_vec();
            if le32(raw, 100) & 0x400 != 0 {
                let c = crc32c_raw(!0, &raw[..0x3FC]);
                out[0x3FC..0x400].copy_from_slice(&c.to_le_bytes());
            }
            out
        };
        if ask("sealed_sb", vec![bytes(&sb)]).map(Value::into_bytes) != Some(sealed(&sb)) {
            wrong.push(String::from("a superblock as written, with its checksum: the part's isn't the Rust's"));
            break;
        }
        let state = le16(&sb, 58);
        let mut busy = sb.clone();
        busy[58..60].copy_from_slice(&(state & !1).to_le_bytes());
        busy[48..52].copy_from_slice(&now_s.to_le_bytes());
        let busy = sealed(&busy);
        let said = ask("marked_busy", vec![bytes(&sb), whole(now_s as u64)]).map(|v| (v.field(0).map_or(-1, Value::whole), v.field(1).map_or(Vec::new(), |b| b.bytes().to_vec())));
        if said != Some((state as i64, busy.clone())) {
            wrong.push(format!("a superblock marked in use (state {:#x}): the part's isn't the Rust's", state));
            break;
        }
        let mut done = busy.clone();
        if staging == 0 {
            done[58..60].copy_from_slice(&(state | 1).to_le_bytes());
        }
        if ask("marked_done", vec![bytes(&busy), whole(state as u64), whole(staging as u64)]).map(Value::into_bytes) != Some(sealed(&done)) {
            wrong.push(format!("a superblock marked clean again (state {:#x}, {} files part added): the part's isn't the Rust's", state, staging));
            break;
        }
        // Whether a file fits: its length, and the blocks it and its folder need, around
        // where there are just enough.
        let n = [1u64, 2, 12, 13, 300, 70_000, 1 << 22][d.below(7) as usize];
        let per = block / 4;
        let maps = if o.incompat & 0x40 != 0 { 1 } else { n.div_ceil(per) + n.div_ceil(per * per) + 1 };
        let near = (n + maps + 3 + kept as u64).wrapping_add(d.below(5)).wrapping_sub(2);
        let mut tight = sb.clone();
        tight[12..16].copy_from_slice(&(near as u32).to_le_bytes());
        tight[0x158..0x15C].copy_from_slice(&((near >> 32) as u32).to_le_bytes());
        let size = n * block - d.below(block);
        let was = !(near < n + maps + 3 + kept as u64);
        let said = ask("has_room", vec![geo.clone(), bytes(&tight), whole(size)]).map(|v| v.truth());
        if said != Some(was) {
            wrong.push(format!("whether there's room for a file of {} bytes ({} blocks, {} free, {} kept): Rust {}, Bravo {:?}", size, n, near, kept, was, said));
            break;
        }
        let was = !(near < n + kept as u64);
        let said = ask("enough_free", vec![bytes(&tight), whole(n)]).map(|v| v.truth());
        if said != Some(was) {
            wrong.push(format!("whether {} blocks can be taken ({} free, {} kept): Rust {}, Bravo {:?}", n, near, kept, was, said));
            break;
        }
        let long = [0u64, (1 << 31) - 1, 1 << 31, (1 << 31) + 1, 1 << 40, d.next() >> 1][d.below(6) as usize];
        let was = long >= 1 << 31 && ro & 0x2 == 0;
        let said = ask("too_long", vec![bytes(&sb), whole(long)]).map(|v| v.truth());
        if said != Some(was) {
            wrong.push(format!("whether a file of {} bytes is too long (features {:#x}): Rust {}, Bravo {:?}", long, ro, was, said));
            break;
        }
        tried += 1;
    }
    let sb_wrong = std::mem::take(&mut wrong);
    // Checksums of an inode, a group's descriptor, a folder's block and an index block, on
    // bytes made up (inodes of 128 bytes and more, their extra fields of every length;
    // descriptors of 32 and 64 bytes; volumes with each kind of checksum and with none),
    // each held to the Rust's lines for it, copied out here.
    let mut sums = 0usize;
    for _ in 0..crate::extcheck_rounds(20_000, &wrong) {
        let mut sb = real.clone();
        let ro = (le32(&sb, 100) & !0x410) | [0u32, 0x400, 0x10, 0x410][d.below(4) as usize];
        sb[100..104].copy_from_slice(&ro.to_le_bytes());
        let csum = ro & 0x400 != 0;
        let seed = d.next() as u32;
        let inode_seed = |ino: u32, gen: u32| crc32c_raw(crc32c_raw(seed, &ino.to_le_bytes()), &gen.to_le_bytes());
        // An inode.
        let size = [128usize, 256, 256, 512][d.below(4) as usize];
        let mut raw: Vec<u8> = (0..size).map(|_| d.next() as u8).collect();
        if size > 128 {
            raw[128..130].copy_from_slice(&[0u16, 2, 3, 4, 32, 32, 100][d.below(7) as usize].to_le_bytes());
        }
        let ino = d.next() as u32;
        let mut was = raw.clone();
        if csum {
            let mut c = crc32c_raw(inode_seed(ino, le32(&raw, 100)), &raw[..124]);
            c = crc32c_raw(c, &[0, 0]);
            c = crc32c_raw(c, &raw[126..128]);
            let big = raw.len() > 128;
            let fits_hi = big && le16(&raw, 128) >= 4;
            if big {
                c = crc32c_raw(c, &raw[128..130]);
                if fits_hi {
                    c = crc32c_raw(c, &[0, 0]);
                    c = crc32c_raw(c, &raw[132..]);
                } else {
                    c = crc32c_raw(c, &raw[130..]);
                }
            }
            was[124..126].copy_from_slice(&(c as u16).to_le_bytes());
            if fits_hi {
                was[130..132].copy_from_slice(&((c >> 16) as u16).to_le_bytes());
            }
        }
        if ask("sealed_inode", vec![bytes(&sb), whole(seed as u64), whole(ino as u64), bytes(&raw)]).map(Value::into_bytes) != Some(was) {
            wrong.push(format!("an inode of {} bytes as written, with its checksum (extra fields of {} bytes): the part's isn't the Rust's", size, if size > 128 { le16(&raw, 128) } else { 0 }));
            break;
        }
        // A group's descriptor.
        let dsize = [32usize, 64][d.below(2) as usize];
        let desc: Vec<u8> = (0..dsize).map(|_| d.next() as u8).collect();
        let g = [0u32, 1, 31, d.next() as u32][d.below(4) as usize];
        let mut was = desc.clone();
        let sum = if csum {
            let mut c = crc32c_raw(seed, &g.to_le_bytes());
            c = crc32c_raw(c, &desc[..30]);
            c = crc32c_raw(c, &[0, 0]);
            if desc.len() > 32 {
                c = crc32c_raw(c, &desc[32..]);
            }
            Some(c as u16)
        } else if ro & 0x10 != 0 {
            let mut c = bravotest::math::check::crc16(!0, &sb[104..120]);
            c = bravotest::math::check::crc16(c, &g.to_le_bytes());
            c = bravotest::math::check::crc16(c, &desc[..30]);
            if desc.len() > 32 {
                c = bravotest::math::check::crc16(c, &desc[32..]);
            }
            Some(c)
        } else {
            None
        };
        if let Some(c) = sum {
            was[30..32].copy_from_slice(&c.to_le_bytes());
        }
        if ask("sealed_desc", vec![bytes(&sb), whole(seed as u64), whole(g as u64), bytes(&desc)]).map(Value::into_bytes) != Some(was) {
            wrong.push(format!("a descriptor of {} bytes as written, with its checksum (features {:#x}, group {}): the part's isn't the Rust's", dsize, ro, g));
            break;
        }
        // A folder's block, and an index block.
        let bsize = [1024usize, 4096][d.below(2) as usize];
        let blk: Vec<u8> = (0..bsize).map(|_| d.next() as u8).collect();
        let (dir, gen) = (d.next() as u32, d.next() as u32);
        let mut was = blk.clone();
        if csum {
            let c = crc32c_raw(inode_seed(dir, gen), &blk[..bsize - 12]);
            was[bsize - 4..].copy_from_slice(&c.to_le_bytes());
        }
        if ask("folder_sealed", vec![bytes(&sb), whole(seed as u64), whole(dir as u64), whole(gen as u64), bytes(&blk)]).map(Value::into_bytes) != Some(was) {
            wrong.push(String::from("a folder's block as written, with its checksum: the part's isn't the Rust's"));
            break;
        }
        let at = [8usize, 32][d.below(2) as usize];
        let most = (bsize - at) / 8;
        let limit = [most - 1, most, most - 1, 5][d.below(4) as usize];
        let count = d.below(limit as u64 + 1) as usize;
        let mut node = blk.clone();
        node[at..at + 2].copy_from_slice(&(limit as u16).to_le_bytes());
        node[at + 2..at + 4].copy_from_slice(&(count as u16).to_le_bytes());
        let mut was = node.clone();
        let t = at + 8 * limit;
        if csum && t + 8 <= node.len() {
            let mut c = crc32c_raw(inode_seed(dir, gen), &node[..at + 8 * count]);
            c = crc32c_raw(c, &node[t..t + 4]);
            c = crc32c_raw(c, &[0; 4]);
            was[t + 4..t + 8].copy_from_slice(&c.to_le_bytes());
        }
        if ask("index_sealed", vec![bytes(&sb), whole(seed as u64), whole(dir as u64), whole(gen as u64), bytes(&node), whole(at as u64)]).map(Value::into_bytes) != Some(was) {
            wrong.push(format!("an index block as written, with its checksum ({} entries of {}, from byte {}): the part's isn't the Rust's", count, limit, at));
            break;
        }
        sums += 1;
    }
    std::panic::set_hook(loud);
    score.check(
        &format!("parts: extwrite's checksums of inodes, descriptors, folders' blocks and index blocks are the Rust's ({} of each, on bytes made up, with each kind of checksum and with none)", sums),
        wrong.is_empty() && sums > 0,
        || wrong.join("\n"),
    );
    score.check(
        &format!("parts: extwrite's say on a superblock is the Rust's ({} superblocks made up from a real one: whether the volume may be written to, the room for files, the number checksums start from, the superblock as written, marked in use and clean again, whether a file fits; the Rust stopped on {} of the rooms)", tried, stopped),
        sb_wrong.is_empty() && tried > 0,
        || sb_wrong.join("\n"),
    );
}

/// A file's block maps both ways, for files of sizes no test volume has room for: the
/// inode's pointers and the blocks of pointers one, two and three levels deep (a file of
/// 70,000 blocks of 1 KB needs all three), as the Rust wrote them to a drive and as the
/// part gives them to be written.
fn pieces_map(score: &mut Score) {
    use crate::fs_old::ext4::Ext;
    use crate::host_parts::{ask_values, Value};
    let Some(image) = volumes().into_iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("w6-"))) else { return };
    let Ok(base) = std::fs::read(&image) else { return };
    let mut m = Mem { data: base, bs: 512 };
    let Some((o, mut io, _, _)) = Ext::mount(&mut m, 0) else { return };
    let sb: Vec<u8> = m.data[1024..2048].to_vec();
    let Some(geo) = ask_values("extwrite", "ext_geometry", vec![Value::of_bytes(sb)]).filter(|g| !matches!(g, Value::Nothing)) else { return };
    let block = o.block;
    let per = block / 4;
    let mut d = Dice(0x3a9_0e47);
    let mut wrong: Vec<String> = Vec::new();
    let mut tried = 0usize;
    for many in [0usize, 1, 5, 12, 13, 12 + per, 13 + per, 300, 12 + per + per * per, 13 + per + per * per, 70_000, 12 + per + 2 * per * per + 77] {
        // The file's blocks, in runs anywhere (their numbers needn't be on the drive: only
        // the blocks of pointers are written), and blocks of pointers from the drive's own.
        let mut runs: Vec<(u64, u64)> = Vec::new();
        let mut left = many as u64;
        let mut at = 5_000u64;
        while left > 0 {
            let n = (1 + d.below(40_000)).min(left);
            runs.push((at, n));
            at += n + 1 + d.below(1 << 20);
            left -= n;
        }
        let rest = many.saturating_sub(12);
        let need = if rest == 0 { 0 } else { 1 + if rest > per { let r2 = (rest - per).min(per * per); 1 + r2.div_ceil(per) + if rest - per > per * per { let r3 = rest - per - per * per; 1 + r3.div_ceil(per * per) + r3.div_ceil(per) } else { 0 } } else { 0 } };
        // (Now and then a block of pointers too few: both must say there isn't room.)
        let short = many > 12 && d.below(4) == 0;
        let offered = (need - (short && need > 0) as usize) as u64;
        let spare_runs: Vec<(u64, u64)> = [(2_000u64, offered.min(3)), (2_100, offered.saturating_sub(3))].into_iter().filter(|r| r.1 > 0).collect();
        let blocks: Vec<u64> = runs.iter().flat_map(|&(a, n)| a..a + n).collect();
        let spare: Vec<u64> = spare_runs.iter().flat_map(|&(a, n)| a..a + n).collect();
        let raw: Vec<u8> = (0..o.inode_size).map(|_| d.next() as u8).collect();
        let mut drive = Mem { data: m.data.clone(), bs: 512 };
        let mut was = raw.clone();
        let fine = o.write_block_map(&mut io, &mut drive, &mut was, &blocks, &spare).is_ok();
        let list = |r: &[(u64, u64)]| Value::of_items(r.iter().flat_map(|&(a, n)| [Value::Whole(a as i64), Value::Whole(n as i64)]).collect());
        let Some(said) = ask_values("extwrite", "block_map", vec![geo.clone(), Value::of_bytes(raw.clone()), list(&runs), list(&spare_runs)]) else {
            wrong.push(format!("a file of {} blocks' block maps: the part didn't answer", many));
            break;
        };
        let mut said = said.into_items();
        if said[0].truth() != fine {
            wrong.push(format!("a file of {} blocks' block maps with {} blocks of pointers to take: the Rust {}, the part {}", many, spare.len(), if fine { "made them" } else { "ran out" }, if said[0].truth() { "made them" } else { "ran out" }));
            break;
        }
        if fine {
            let inode = core::mem::replace(&mut said[1], Value::Nothing).into_bytes();
            let mut theirs = Mem { data: m.data.clone(), bs: 512 };
            let written = core::mem::replace(&mut said[2], Value::Nothing).into_items();
            let count = written.len();
            for w in written {
                let w = w.into_items();
                let (number, data) = (w[0].whole() as usize, w[1].bytes());
                theirs.data[number * block..number * block + data.len()].copy_from_slice(data);
            }
            if inode != was || theirs.data != drive.data {
                wrong.push(format!("a file of {} blocks' block maps: the inode's pointers {}, the blocks of pointers {} ({} written, {} offered)", many, if inode == was { "the same" } else { "differ" }, if theirs.data == drive.data { "the same" } else { "differ" }, count, spare.len()));
                break;
            }
        }
        tried += 1;
    }
    score.check(
        &format!("parts: extwrite's block maps are the Rust's ({} files of up to 131,000 blocks, their pointers one, two and three levels deep, and with a block of pointers too few)", tried),
        wrong.is_empty() && tried > 0,
        || wrong.join("\n"),
    );
}

/// A full block of an indexed folder split to take a name more, and a way down an index
/// block by a hash, on blocks made up so that hashes meet: names given twice (so two
/// entries have one hash, and a split can fall between them), a new name of the very hash
/// the split falls on, an index entry of the very hash looked for. The Rust's lines for
/// both, copied out here, against the part's.
fn pieces_split(score: &mut Score) {
    use crate::fs_old::ext4w as old;
    use crate::host_parts::{ask_values, Value};
    let Some(image) = volumes().into_iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("w1-"))).or_else(|| volumes().into_iter().next()) else { return };
    let Ok(base) = std::fs::read(&image) else { return };
    // (A superblock of a volume without checksums: the blocks are as packed, with no
    // twelve bytes kept at their ends.)
    let mut sb: Vec<u8> = base[1024..2048].to_vec();
    let ro = u32::from_le_bytes([sb[100], sb[101], sb[102], sb[103]]) & !0x400;
    sb[100..104].copy_from_slice(&ro.to_le_bytes());
    let bytes = |b: &[u8]| Value::of_bytes(b.to_vec());
    let whole = |n: u64| Value::Whole(n as i64);
    let ask = |f: &str, args: Vec<Value>| ask_values("extwrite", f, args);
    let le16 = |b: &[u8], p: usize| u16::from_le_bytes([b[p], b[p + 1]]) as usize;
    let le32 = |b: &[u8], p: usize| u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]);
    let mut d = Dice(0x5917_0e47);
    let mut wrong: Vec<String> = Vec::new();
    let (mut splits, mut none, mut steps) = (0usize, 0usize, 0usize);
    for _ in 0..crate::extcheck_rounds(6_000, &wrong) {
        // A folder's block of the volume's size, full of names from a small pool (so some
        // come twice), and a name to add.
        let geo_sb = sb.clone();
        let Some(geo) = ask("ext_geometry", vec![bytes(&geo_sb)]).filter(|g| !matches!(g, Value::Nothing)) else { return };
        let block = 1024usize << u32::from_le_bytes([sb[24], sb[25], sb[26], sb[27]]).min(6);
        let pool: Vec<Vec<u8>> = (0..(2 + d.below(60))).map(|k| format!("name {} {}", k, "x".repeat(d.below(30) as usize)).into_bytes()).collect();
        let mut ents: Vec<(u32, u8, Vec<u8>)> = Vec::new();
        let mut used = 0usize;
        loop {
            let name = d.pick(&pool).clone();
            let size = (8 + name.len() + 3) & !3;
            if used + size > block || (d.below(200) == 0 && ents.len() > 1) {
                break;
            }
            used += size;
            ents.push((12 + d.below(50_000) as u32, d.below(3) as u8, name));
        }
        if d.below(40) == 0 {
            ents.truncate(d.below(2) as usize);
        }
        let blk = old::leaf_block(&ents, block, 0);
        let version = d.below(6) as u32;
        let seed: [u32; 4] = if d.below(2) == 0 { [0; 4] } else { core::array::from_fn(|_| d.next() as u32) };
        let name = if d.below(3) == 0 { d.pick(&pool).clone() } else { format!("a new name {}", d.below(1000)).into_bytes() };
        let (ino, typ) = (60_000 + d.below(100) as u32, d.below(3) as u8);
        let new_hash = old::dirhash(&name, version, &seed).unwrap_or(0);
        // The Rust's split (`link`, where the index chose a full block), copied out.
        let was: Option<(Vec<u8>, Vec<u8>, u32, usize)> = (|| {
            let end = block;
            let mut found: Vec<(u32, u32, u8, Vec<u8>)> = Vec::new();
            let mut p = 0usize;
            while p + 8 <= end {
                let rec = le16(&blk, p + 4);
                if rec < 8 || p + rec > end {
                    break;
                }
                let n = blk[p + 6] as usize;
                if le32(&blk, p) != 0 && p + 8 + n <= end {
                    let nm = blk[p + 8..p + 8 + n].to_vec();
                    found.push((old::dirhash(&nm, version, &seed)?, le32(&blk, p), blk[p + 7], nm));
                }
                p += rec;
            }
            if found.len() < 2 {
                return None;
            }
            found.sort_by_key(|e| e.0);
            let size = |e: &(u32, u32, u8, Vec<u8>)| (8 + e.3.len() + 3) & !3;
            let (mut moved, mut take) = (0usize, 0usize);
            let mut i = found.len() as isize - 1;
            while i >= 0 {
                let s = size(&found[i as usize]);
                if moved + s / 2 > block / 2 {
                    break;
                }
                moved += s;
                take += 1;
                i -= 1;
            }
            let split = if i > 0 { found.len() - take } else { found.len() / 2 };
            let hash2 = found[split].0;
            let continued = (hash2 == found[split - 1].0) as u32;
            let mut low: Vec<(u32, u8, Vec<u8>)> = found[..split].iter().map(|e| (e.1, e.2, e.3.clone())).collect();
            let mut high: Vec<(u32, u8, Vec<u8>)> = found[split..].iter().map(|e| (e.1, e.2, e.3.clone())).collect();
            if new_hash >= hash2 {
                high.push((ino, typ, name.clone()));
            } else {
                low.push((ino, typ, name.clone()));
            }
            let fits = |v: &[(u32, u8, Vec<u8>)]| v.iter().map(|e| (8 + e.2.len() + 3) & !3).sum::<usize>() <= end;
            if !fits(&low) || !fits(&high) {
                return None;
            }
            Some((old::leaf_block(&low, block, 0), old::leaf_block(&high, block, 0), hash2 | continued, take))
        })();
        let said = ask(
            "split_block",
            vec![geo.clone(), bytes(&sb), whole(0), whole(2), whole(1), bytes(&blk), whole(version as u64), Value::of_items(seed.iter().map(|&x| whole(x as u64)).collect()), whole(new_hash as u64), whole(ino as u64), whole(typ as u64), bytes(&name)],
        )
        .map(Value::into_items);
        let now = said.as_ref().and_then(|f| f[0].truth().then(|| (f[1].bytes().to_vec(), f[2].bytes().to_vec(), f[3].whole() as u32, f[4].whole() as usize)));
        if said.is_none() || now != was {
            wrong.push(format!(
                "a block of {} names split (hash {}, the new name's {:#x}): the Rust {}, the part {}",
                ents.len(),
                version,
                new_hash,
                was.as_ref().map_or(String::from("couldn't"), |w| format!("moved {} with {:#x}", w.3, w.2)),
                now.as_ref().map_or(String::from(if said.is_none() { "didn't answer" } else { "couldn't" }), |w| format!("moved {} with {:#x}{}", w.3, w.2, if was.as_ref().is_some_and(|x| x.0 == w.0 && x.1 == w.1) { "" } else { ", other blocks" }))
            ));
            break;
        }
        if was.is_some() {
            splits += 1;
        } else {
            none += 1;
        }
        // An index block gone down by a hash that some entry has, or none has.
        let at = [8usize, 32][d.below(2) as usize];
        let most = (block - at) / 8;
        let limit = [most, most - 1, 6][d.below(3) as usize];
        let count = [0usize, 1, 2, limit, limit + 1][d.below(5) as usize].min(most).max(if d.below(30) == 0 { 0 } else { 1 });
        let count = if d.below(4) == 0 { count } else { 1 + d.below(limit as u64) as usize };
        let mut node = vec![0u8; block];
        node[at..at + 2].copy_from_slice(&(limit as u16).to_le_bytes());
        node[at + 2..at + 4].copy_from_slice(&(count as u16).to_le_bytes());
        node[at + 4..at + 8].copy_from_slice(&(d.below(1000) as u32).to_le_bytes());
        let mut h = 0u32;
        let mut hashes = vec![0u32];
        for j in 1..count.min(most) {
            h = h.wrapping_add(2 * (1 + d.below(1 << 20) as u32));
            hashes.push(h);
            node[at + 8 * j..at + 8 * j + 4].copy_from_slice(&h.to_le_bytes());
            node[at + 8 * j + 4..at + 8 * j + 8].copy_from_slice(&(d.below(1000) as u32).to_le_bytes());
        }
        let hash = match d.below(3) {
            0 => *d.pick(&hashes),
            1 => d.pick(&hashes).wrapping_add(2 * d.below(3) as u32).wrapping_sub(2),
            _ => d.next() as u32 & !1,
        };
        let was = if count == 0 || count > limit || at + 8 * limit > block {
            None
        } else {
            let mut k = 0;
            for j in 1..count {
                if le32(&node, at + 8 * j) <= hash {
                    k = j;
                } else {
                    break;
                }
            }
            Some((k, count, limit, le32(&node, at + 8 * k + 4) as usize))
        };
        let said = ask("index_step", vec![bytes(&node), whole(at as u64), whole(hash as u64), whole(block as u64)]).map(Value::into_items);
        let now = said.as_ref().and_then(|f| f[0].truth().then(|| (f[1].whole() as usize, f[2].whole() as usize, f[3].whole() as usize, f[4].whole() as usize)));
        if said.is_none() || now != was {
            wrong.push(format!("an index block of {} entries of {} gone down by hash {:#x}: Rust {:?}, Bravo {:?}", count, limit, hash, was, now));
            break;
        }
        steps += 1;
    }
    // And four small sayings, each against the Rust's lines for it: how a file's runs are
    // cut into extents (none longer than 32,768 blocks; no volume here has a file that
    // long), a folder's inode after something's added (its links counted up to where
    // they stop), whether a name can be written, and whether a folder can be given a block
    // more.
    let split_wrong = std::mem::take(&mut wrong);
    let mut small = 0usize;
    let Some(geo) = ask("ext_geometry", vec![bytes(&sb)]).filter(|g| !matches!(g, Value::Nothing)) else { return };
    let block = 1024usize << u32::from_le_bytes([sb[24], sb[25], sb[26], sb[27]]).min(6);
    let tree = u32::from_le_bytes([sb[96], sb[97], sb[98], sb[99]]) & 0x40 != 0;
    for _ in 0..crate::extcheck_rounds(6_000, &wrong) {
        let runs: Vec<(u64, u64)> = (0..d.below(6)).map(|_| (1000 + d.below(1 << 30), [1u64, 5, 32_767, 32_768, 32_769, 65_536, 100_000][d.below(7) as usize])).collect();
        let mut was: Vec<i64> = Vec::new();
        let mut logical = 0u64;
        for &(at, len) in &runs {
            let mut off = 0;
            while off < len {
                let l = (len - off).min(32768);
                was.extend([logical as i64, (at + off) as i64, l as i64]);
                logical += l;
                off += l;
            }
        }
        let leaf_max = (block - 12) / 12;
        let fits = !(tree && was.len() / 3 > leaf_max);
        let said = ask("file_plan", vec![geo.clone(), bytes(&sb), Value::of_items(runs.iter().flat_map(|&(a, n)| [whole(a), whole(n)]).collect())]).map(Value::into_items);
        let now = said.as_ref().map(|f| (f[0].items().iter().map(Value::whole).collect::<Vec<i64>>(), f[1].whole() as usize, f[2].truth()));
        if now != Some((was.clone(), leaf_max, fits)) {
            wrong.push(format!("{} runs cut into extents: Rust {} of them (a leaf holds {}, fits {}), Bravo {:?}", runs.len(), was.len() / 3, leaf_max, fits, now.map(|n| (n.0.len() / 3, n.1, n.2))));
            break;
        }
        let mut pino: Vec<u8> = (0..256).map(|_| d.next() as u8).collect();
        pino[26..28].copy_from_slice(&[1u16, 2, 64_998, 64_999, 65_000, d.next() as u16][d.below(6) as usize].to_le_bytes());
        let mut sb2 = sb.clone();
        let ro2 = u32::from_le_bytes([sb[100], sb[101], sb[102], sb[103]]) ^ if d.below(2) == 0 { 0x20 } else { 0 };
        sb2[100..104].copy_from_slice(&ro2.to_le_bytes());
        let (now_s, folder) = (d.next() as u32, d.below(2) == 0);
        let mut was = pino.clone();
        was[12..16].copy_from_slice(&now_s.to_le_bytes());
        was[16..20].copy_from_slice(&now_s.to_le_bytes());
        if folder {
            let links = le16(&pino, 26) as u16;
            if links < 64999 {
                was[26..28].copy_from_slice(&(links + 1).to_le_bytes());
            } else if ro2 & 0x20 != 0 {
                was[26..28].copy_from_slice(&1u16.to_le_bytes());
            }
        }
        if ask("folder_touched", vec![bytes(&sb2), bytes(&pino), whole(now_s as u64), Value::Truth(folder)]).map(Value::into_bytes) != Some(was) {
            wrong.push(format!("a folder's inode after {} was added ({} links): the part's isn't the Rust's", if folder { "a folder" } else { "a file" }, le16(&pino, 26)));
            break;
        }
        // (Half of them names of letters only, so that their length alone decides; the
        // rest with a slash or a nought somewhere among them.)
        let plain = d.below(2) == 0;
        let name: Vec<u8> = (0..[0usize, 1, 254, 255, 256, 300][d.below(6) as usize]).map(|_| if plain || d.below(40) != 0 { b'a' + d.below(26) as u8 } else { [b'/', 0][d.below(2) as usize] }).collect();
        let was = !(name.is_empty() || name.len() > 255 || name.contains(&b'/') || name.contains(&0));
        if ask("name_fine", vec![bytes(&name)]).map(|v| v.truth()) != Some(was) {
            wrong.push(format!("whether a name of {} bytes can be written: Rust {}", name.len(), was));
            break;
        }
        // (A folder's inode: an extent tree of each depth and count, or block maps.)
        let mut pino: Vec<u8> = (0..256).map(|_| d.next() as u8).collect();
        let extents = d.below(2) == 0;
        let flags = (u32::from_le_bytes([pino[32], pino[33], pino[34], pino[35]]) & !0x8_0000) | if extents { 0x8_0000 } else { 0 };
        pino[32..36].copy_from_slice(&flags.to_le_bytes());
        pino[46..48].copy_from_slice(&(d.below(3) as u16).to_le_bytes());
        pino[42..44].copy_from_slice(&(d.below(6) as u16).to_le_bytes());
        let lb = [0u64, 11, 12, 10 + (block / 4) as u64, 11 + (block / 4) as u64, 12 + (block / 4) as u64][d.below(6) as usize];
        let was: (u64, u64) = if extents {
            match (le16(&pino, 46), le16(&pino, 42)) {
                (0, _) => (1, 0),
                (1, n) if n >= 4 => (2, (le16(&pino, 40 + 56) as u64) << 32 | le32(&pino, 40 + 52) as u64),
                (1, n) => ((n >= 1) as u64, 0),
                _ => (0, 0),
            }
        } else {
            ((lb + 1 < 12 + (block / 4) as u64) as u64, 0)
        };
        let now = ask("growable", vec![geo.clone(), bytes(&pino), whole(lb)]).map(|v| (v.field(0).map_or(9, Value::whole) as u64, v.field(2).map_or(0, Value::whole) as u64));
        if now != Some(was) {
            wrong.push(format!("whether a folder can be given block {} ({}): Rust {:?}, Bravo {:?}", lb, if extents { "extents" } else { "block maps" }, was, now));
            break;
        }
        small += 1;
    }
    score.check(
        &format!("parts: extwrite cuts runs into extents, counts a folder's links, takes or turns down a name and says whether a folder can grow as the Rust did ({} of each)", small),
        wrong.is_empty() && small > 0,
        || wrong.join("\n"),
    );
    score.check(
        &format!("parts: extwrite splits a full block of an indexed folder, and goes down an index block, as the Rust did ({} blocks split, {} that couldn't be, names given twice and hashes that meet among them; {} index blocks gone down by a hash)", splits, none, steps),
        split_wrong.is_empty() && splits > 0,
        || split_wrong.join("\n"),
    );
}

/// A never-used group's block bitmap as Linux makes it, for every group of every volume
/// here (the ones with a copy of the superblock and the ones without, descriptors kept
/// together and kept apart, the last group where it's short), whether or not what's added
/// in the steps below ever reaches the group: the Rust's against the part's.
fn pieces_bitmap(score: &mut Score) {
    use crate::fs_old::ext4::Ext;
    use crate::host_parts::{ask_values, Value};
    let mut wrong: Vec<String> = Vec::new();
    let (mut groups, mut short) = (0usize, 0usize);
    'volumes: for image in volumes() {
        let name = image.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let Ok(base) = std::fs::read(&image) else { continue };
        let mut m = Mem { data: base, bs: 512 };
        let Some((o, mut io, _, _)) = Ext::mount(&mut m, 0) else { continue };
        let Ok(sb) = o.load_sb(&mut io, &mut m) else { continue };
        let Some(geo) = ask_values("extwrite", "ext_geometry", vec![Value::of_bytes(sb.raw.clone())]).filter(|g| !matches!(g, Value::Nothing)) else { continue };
        let total = u32::from_le_bytes([sb.raw[4], sb.raw[5], sb.raw[6], sb.raw[7]]) as u64;
        for g in (0..o.groups).take(300) {
            let Ok(d) = o.read_desc(&mut io, &mut m, g) else { continue };
            let Ok(was) = o.new_block_bitmap(&mut io, &mut m, &sb, g, &d) else { continue };
            let now = ask_values("extwrite", "fresh_block_bitmap", vec![geo.clone(), Value::of_bytes(sb.raw.clone()), Value::Whole(g as i64), Value::of_bytes(d)]).map(Value::into_bytes);
            if now.as_ref() != Some(&was) {
                let at = now.as_ref().and_then(|n| n.iter().zip(&was).position(|(x, y)| x != y));
                wrong.push(format!("{}: group {}'s block bitmap as it would be made: the part's isn't the Rust's (first at byte {:?})", name, g, at));
                break 'volumes;
            }
            groups += 1;
            if g + 1 == o.groups && (total - o.first_data_block) % o.blocks_per_group as u64 != 0 {
                short += 1;
            }
        }
    }
    let bitmap_wrong = std::mem::take(&mut wrong);
    // And free blocks taken from a group's bitmap: bitmaps made up (full, empty, in
    // stretches), from any block of the group on, any number wanted, after a run that the
    // first of them follows on from or doesn't. The Rust's loop, copied out here, against
    // the part's: how many were taken, the runs, the bitmap after.
    let mut taken_checks = 0usize;
    let mut d = Dice(0x7a4e_0e47);
    if let Some(image) = volumes().into_iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("w19-"))) {
        if let Ok(base) = std::fs::read(&image) {
            let mut m = Mem { data: base, bs: 512 };
            if let Some((o, mut io, _, _)) = Ext::mount(&mut m, 0) {
                if let (Ok(sb), Some(geo)) = (o.load_sb(&mut io, &mut m), ask_values("extwrite", "ext_geometry", vec![Value::of_bytes(m.data[1024..2048].to_vec())]).filter(|g| !matches!(g, Value::Nothing))) {
                    let total = u32::from_le_bytes([sb.raw[4], sb.raw[5], sb.raw[6], sb.raw[7]]) as u64;
                    let bpg = o.blocks_per_group as u64;
                    for _ in 0..crate::extcheck_rounds(6_000, &wrong) {
                        let g = d.below(o.groups);
                        let start = o.first_data_block + g * bpg;
                        let count = (total - start).min(bpg);
                        let mut bits = vec![0u8; o.block];
                        let mut b = 0usize;
                        while b < o.block * 8 {
                            let most = [3u64, 20, 300][d.below(3) as usize];
                            let n = 1 + d.below(most) as usize;
                            if d.below(2) == 0 {
                                for i in b..(b + n).min(o.block * 8) {
                                    bits[i / 8] |= 1 << (i % 8);
                                }
                            }
                            b += n;
                        }
                        let from = [0u64, 0, d.below(bpg), bpg - 1, bpg][d.below(5) as usize];
                        let want = [1u64, 1, 12, 300, 5000][d.below(5) as usize];
                        // (The run before: none, one these follow on from, one they don't.)
                        let first_free = (from..count).find(|&i| bits[(i / 8) as usize] >> (i % 8) & 1 == 0);
                        let before: Vec<(u64, u64)> = match (d.below(4), first_free) {
                            (0, _) | (_, None) => Vec::new(),
                            (1, Some(f)) => vec![((start + f).saturating_sub(7), 7.min(start + f))],
                            (2, Some(f)) => vec![((start + f).saturating_sub(8), 7.min(start + f))],
                            (_, Some(_)) => vec![(d.below(1 << 30), 1 + d.below(50))],
                        };
                        let (mut bm, mut runs, mut left, mut taken, mut b) = (bits.clone(), before.clone(), want, 0u64, from);
                        while b < count && left > 0 {
                            if bm[(b / 8) as usize] >> (b % 8) & 1 != 0 {
                                b += 1;
                                continue;
                            }
                            let first = b;
                            while b < count && left > 0 && bm[(b / 8) as usize] >> (b % 8) & 1 == 0 {
                                bm[(b / 8) as usize] |= 1 << (b % 8);
                                b += 1;
                                left -= 1;
                                taken += 1;
                            }
                            match runs.last_mut() {
                                Some(r) if r.0 + r.1 == start + first => r.1 += b - first,
                                _ => runs.push((start + first, b - first)),
                            }
                        }
                        let desc: Vec<u8> = (0..o.desc_size).map(|_| d.next() as u8).collect();
                        let list = |r: &[(u64, u64)]| Value::of_items(r.iter().flat_map(|&(a, n)| [Value::Whole(a as i64), Value::Whole(n as i64)]).collect());
                        let said = ask_values("extwrite", "blocks_taken", vec![geo.clone(), Value::of_bytes(sb.raw.clone()), Value::Whole(sb.seed as i64), Value::of_bytes(desc), Value::of_bytes(bits.clone()), Value::Whole(g as i64), Value::Whole(from as i64), Value::Whole(want as i64), list(&before)]).map(Value::into_items);
                        let now = said.as_ref().map(|f| (f[0].whole() as u64, f[1].items().chunks_exact(2).map(|r| (r[0].whole() as u64, r[1].whole() as u64)).collect::<Vec<_>>(), f[2].bytes().to_vec()));
                        let want_bitmap = if taken == 0 { Vec::new() } else { bm };
                        if now != Some((taken, runs.clone(), want_bitmap)) {
                            wrong.push(format!("{} blocks wanted from block {} of group {} after {:?}: the Rust took {} in {:?}, the part {:?}", want, from, g, before, taken, runs, now.map(|n| (n.0, n.1))));
                            break;
                        }
                        taken_checks += 1;
                    }
                }
            }
        }
    }
    score.check(
        &format!("parts: extwrite takes free blocks from a bitmap as the Rust did ({} bitmaps made up, from any block on, after runs they follow on from and runs they don't)", taken_checks),
        wrong.is_empty() && taken_checks > 0,
        || wrong.join("\n"),
    );
    score.check(
        &format!("parts: extwrite makes a never-used group's block bitmap as the Rust did ({} groups of the volumes here, {} of them a last group that's short)", groups, short),
        bitmap_wrong.is_empty() && groups > 0,
        || bitmap_wrong.join("\n"),
    );
}

/// A big folder's index made to look full on every level (its blocks say they have room for
/// as many entries as they have), so that it can't take one more: whether there was one.
fn full_index(m: &mut Mem) -> Option<Vec<String>> {
    use crate::fs_old::ext4::Ext;
    let (mut fs, mut io, _, _) = Ext::mount(m, 0)?;
    let root = fs.root();
    let folder = fs.list(&mut io, m, &root).ok()?.into_iter().find(|e| e.is_dir)?;
    let ino = fs.inode(&mut io, m, folder.first_cluster).ok()?;
    if ino[33] & 0x10 == 0 {
        return None;
    }
    let runs = fs.runs(&mut io, m, &ino).ok()?;
    let b = fs.block;
    let place = |lb: u64| runs.iter().find(|r| lb >= r.0 && lb < r.0 + r.1).and_then(|r| r.2.map(|p| (p + lb - r.0) as usize * b));
    let top = place(0)?;
    let r16 = |m: &Mem, at: usize| u16::from_le_bytes([m.data[at], m.data[at + 1]]) as usize;
    if m.data[top + 30] == 0 {
        return None;
    }
    let many = r16(m, top + 34);
    m.data.copy_within(top + 34..top + 36, top + 32);
    for k in 0..many {
        let at = top + 32 + 8 * k + 4;
        let node = place(u32::from_le_bytes([m.data[at], m.data[at + 1], m.data[at + 2], m.data[at + 3]]) as u64)?;
        m.data.copy_within(node + 10..node + 12, node + 8);
    }
    Some(vec![folder.name])
}

/// What's at the edges, on each of the volumes here: files as long as the free space and a
/// little less and more (each begun and given up, or turned down), files of two gigabytes and
/// more on a volume that says it has some and on one that doesn't, a file finished when no
/// inode is left for it, and an index that's full on both its levels. Every answer, every
/// byte and the order of the writes held to the Rust's.
fn edges(score: &mut Score) {
    let only = std::env::var("EXTW_ONLY").ok();
    let mut wrong: Vec<String> = Vec::new();
    let (mut lengths, mut taken_on, mut unfinished, mut indexes, mut volumes_tried) = (0usize, 0usize, 0usize, 0usize, 0usize);
    for image in volumes() {
        let short = image.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if only.as_ref().is_some_and(|o| !short.contains(o.as_str())) || image.metadata().map_or(true, |m| m.len() > 80 << 20) {
            continue;
        }
        let Ok(base) = std::fs::read(&image) else { continue };
        volumes_tried += 1;
        let block = 1024u64 << (u32::from_le_bytes([base[1048], base[1049], base[1050], base[1051]]).min(6));
        for large in [true, false] {
            let mut data = base.clone();
            data[1024 + 100] = if large { data[1024 + 100] | 2 } else { data[1024 + 100] & !2 };
            let (mut a, mut b) = (Mem { data: data.clone(), bs: 512 }, Mem { data, bs: 512 });
            // (Its room, said by the Rust.)
            let room = {
                use crate::fs_old::ext4::Ext;
                Ext::mount(&mut a, 0).and_then(|(fs, mut io, _, _)| fs.free_bytes(&mut io, &mut a).ok()).unwrap_or(0)
            };
            // (From three blocks over it down past what the folder and the file's own map may
            // take, half a block at a time, and then in longer steps.)
            let near = (0..40u64).chain((40..400).step_by(9)).map(|k| (room + 3 * block).saturating_sub(k * block / 2 + (k & 1)));
            let far = [(1u64 << 31) - 1, 1 << 31, (1 << 31) + 1, 1 << 32, 1 << 40, 1 << 50];
            for (k, len) in near.chain(far).enumerate() {
                let (mut x, mut y) = (Cut::on(&mut a, usize::MAX), Cut::on(&mut b, usize::MAX));
                let was = begun_old(&mut x, len, k % 3 == 2);
                let (now, _) = crate::listen(|| begun_new(&mut y, len, k % 3 == 2));
                lengths += 1;
                taken_on += was.first().is_some_and(|w| w.starts_with("begun")) as usize;
                let order = x.log == y.log;
                if was != now || !order || a.data != b.data {
                    wrong.push(format!("{} (big files {}): a file of {} bytes ({} free): the Rust said {:?}, the part {:?}; the disks {}, the writes {}", short, if large { "said" } else { "not said" }, len, room, was, now, if a.data == b.data { "the same" } else { "differ" }, if order { "the same" } else { "not" }));
                    break;
                }
            }
        }
        // Begun, then every inode taken, then finished.
        let (mut a, mut b) = (Mem { data: base.clone(), bs: 512 }, Mem { data: base.clone(), bs: 512 });
        let free_inodes = u32::from_le_bytes([base[1040], base[1041], base[1042], base[1043]]) as usize;
        if free_inodes < 1500 {
            let (mut x, mut y) = (Cut::on(&mut a, usize::MAX), Cut::on(&mut b, usize::MAX));
            let was = unfinished_old(&mut x, free_inodes + 2);
            let (now, _) = crate::listen(|| unfinished_new(&mut y, free_inodes + 2));
            unfinished += was.last().is_some_and(|w| w == "finished Err(Full)") as usize;
            let order = x.log == y.log;
            if was != now || !order || a.data != b.data {
                wrong.push(format!("{}: a file finished with no inode left: the Rust said {:?}, the part {:?}; the disks {}, the writes {}", short, was.last(), now.last(), if a.data == b.data { "the same" } else { "differ" }, if order { "the same" } else { "not" }));
            }
        }
        // An index full on both levels: names put in until one needs a block split.
        let (mut a, mut b) = (Mem { data: base.clone(), bs: 512 }, Mem { data: base, bs: 512 });
        if let (Some(folder), Some(_)) = (full_index(&mut a), full_index(&mut b)) {
            let step = Step { folder, name: "a name that wants some room of its own in the folder's block ".repeat(3), what: What::Fill(60), now: 1_796_600_000 };
            let (mut x, mut y) = (Cut::on(&mut a, usize::MAX), Cut::on(&mut b, usize::MAX));
            let was = take_old(&mut x, &step);
            let (now, _) = crate::listen(|| take_new(&mut y, &step));
            indexes += was.iter().any(|w| w == "Full") as usize;
            let order = x.log == y.log;
            if was != now || !order || a.data != b.data {
                let at = was.iter().zip(&now).position(|(x, y)| x != y).unwrap_or(0);
                wrong.push(format!("{}: names put in a folder whose index is full: the Rust said {:?}, the part {:?}; the disks {}, the writes {}", short, was.get(at), now.get(at), if a.data == b.data { "the same" } else { "differ" }, if order { "the same" } else { "not" }));
            }
        }
        if !wrong.is_empty() && std::env::var_os("EXTW_FIRST").is_some() {
            break;
        }
    }
    score.check(
        &format!(
            "parts: ext2/3/4's writing at the edges is the Rust's ({} volumes: {} lengths of file asked for, from a little under the free space to a petabyte, {} of them taken on and given up; {} files that no inode was left for when they were finished; {} folders whose index was full on both levels)",
            volumes_tried, lengths, taken_on, unfinished, indexes
        ),
        wrong.is_empty() && (only.is_some() || taken_on > 0 && taken_on < lengths && unfinished > 0 && indexes > 0),
        || wrong.join("\n"),
    );
}

macro_rules! at_the_edge {
    ($begun:ident, $unfinished:ident, $m:ident) => {
        /// A file of `len` bytes begun and given up (its first piece written, or not).
        fn $begun(dev: &mut dyn crate::fsshim::BlockDev, len: u64, piece: bool) -> Vec<String> {
            use crate::$m::ext4::Ext;
            let Some((mut fs, mut io, _, _)) = Ext::mount(dev, 0) else { return vec![String::from("doesn't mount")] };
            let root = fs.root();
            match fs.begin(&mut io, dev, &root, "as long as that", len, 1_796_700_000) {
                Err(e) => vec![format!("{:?}", e)],
                Ok(p) => {
                    let mut said = vec![format!("begun, {} bytes, {:?} free", p.len, fs.free_bytes(&mut io, dev).ok())];
                    if piece {
                        said.push(format!("piece {:?}", fs.write_part(&mut io, dev, &p, 0, &[0x5A; 3000]).err()));
                    }
                    said.push(format!("given up {:?}", fs.abort(&mut io, dev, p).err()));
                    said
                }
            }
        }
        /// A file begun, then so many small ones added, then finished.
        fn $unfinished(dev: &mut dyn crate::fsshim::BlockDev, others: usize) -> Vec<String> {
            use crate::$m::ext4::Ext;
            let Some((mut fs, mut io, _, _)) = Ext::mount(dev, 0) else { return vec![String::from("doesn't mount")] };
            let root = fs.root();
            let mut said = Vec::new();
            match fs.begin(&mut io, dev, &root, "too late", 5000, 1_796_700_000) {
                Err(e) => said.push(format!("{:?}", e)),
                Ok(p) => {
                    for k in 0..others {
                        said.push(line(fs.create(&mut io, dev, &root, &format!("one of many {}", k), Some(b""), 1_796_700_001)));
                    }
                    said.push(format!("finished {:?}", fs.finish(&mut io, dev, p, 1_796_700_002).map(|e| e.name)));
                }
            }
            said
        }
    };
}
at_the_edge!(begun_old, unfinished_old, fs_old);
at_the_edge!(begun_new, unfinished_new, fs_new);

/// ext2/3/4's writing, both ways.
pub fn writes(score: &mut Score) {
    // (The part with its machine code, as the kernel has it, for the askings one at a time
    // too: `EXTW_PLAIN=1` asks those of the part run as instructions, as they were until 22
    // December 2026.)
    let plain = std::env::var_os("EXTW_PLAIN").is_some();
    if !plain {
        crate::host_parts::with_machine_code(|code| {
            bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
        });
    }
    pieces(score);
    pieces_sb(score);
    pieces_map(score);
    pieces_split(score);
    pieces_bitmap(score);
    edges(score);
    if std::env::var_os("EXTW_FIRST").is_some() && score.bad > 0 {
        return;
    }
    if plain {
        crate::host_parts::with_machine_code(|code| {
            bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
        });
    }
    let only = std::env::var("EXTW_ONLY").ok();
    let first_only = std::env::var_os("EXTW_FIRST").is_some();
    let rounds: u64 = std::env::var("EXTW_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(2);
    let mut wrong: Vec<String> = Vec::new();
    let (mut tried, mut steps, mut added, mut refused, mut clean, mut unclean) = (0, 0, 0usize, 0usize, 0, Vec::new());
    let (mut old_ms, mut new_ms) = (0.0f64, 0.0f64);
    let mut kinds: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut cuts = 0usize;
    let mut writes = (0usize, 0usize);
    let mut sectors = 0usize;
    'volumes: for image in volumes() {
        let short = image.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if only.as_ref().is_some_and(|o| !short.contains(o.as_str())) {
            continue;
        }
        let Ok(base) = std::fs::read(&image) else { continue };
        let block = 1024usize << (u32::from_le_bytes([base[1048], base[1049], base[1050], base[1051]]).min(6));
        tried += 1;
        for round in 0..rounds {
            let mut d = Dice(0x5eed_0e47 ^ (round + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ short.bytes().fold(7u64, |h, b| h.wrapping_mul(131) ^ b as u64));
            let (mut a, mut b) = (Mem { data: base.clone(), bs: 512 }, Mem { data: base.clone(), bs: 512 });
            // The folders to add to: the volume's own at its top (a big indexed one among
            // them, on the volumes made with one), and those the steps make.
            let mut folders: Vec<Vec<String>> = vec![Vec::new()];
            {
                use crate::fs_old::ext4::Ext;
                if let Some((mut fs, mut io, _, _)) = Ext::mount(&mut a, 0) {
                    let root = fs.root();
                    folders.extend(fs.list(&mut io, &mut a, &root).unwrap_or_default().into_iter().filter(|e| e.is_dir).take(4).map(|e| vec![e.name]));
                }
            }
            let mut taken: Vec<String> = Vec::new();
            // (The volume's own first folder, the big one where it has one: after the
            // steps by the dice, hundreds of names more go into it, twice, so that an
            // index's blocks split, its root fills and it's given a level.)
            let big = folders.get(1).cloned();
            for k in 0..16 {
                let (folder, what) = match (k, &big) {
                    (14, Some(big)) => (big.clone(), What::Fill(400 + 150 * round as usize)),
                    (15, Some(big)) => (big.clone(), What::Fill(700)),
                    (14 | 15, None) => break,
                    _ => (
                        d.pick(&folders).clone(),
                        match d.below(10) {
                            0 | 1 => What::Folder,
                            2 => What::Fill(120 + d.below(260) as usize),
                            3 => {
                                let data = content(&mut d, block);
                                let pieces = data.len().div_ceil(1 << 20).max(1);
                                What::Stream(data, *d.pick(&[1usize << 20, 1 << 20, 65536, 1000]), (d.below(4) == 0).then(|| d.below(pieces as u64 + 1) as usize))
                            }
                            _ => What::File(content(&mut d, block)),
                        },
                    ),
                };
                let step = Step { folder, name: name(&mut d, k, &taken), what, now: 1_796_400_000 + 3600 * k as u32 + d.below(3000) as u32 };
                let t = std::time::Instant::now();
                let mut on = Cut::on(&mut a, usize::MAX);
                let was = take_old(&mut on, &step);
                writes.0 += on.asked;
                let order = on.log;
                old_ms += t.elapsed().as_secs_f64() * 1000.0;
                let t = std::time::Instant::now();
                let mut on = Cut::on(&mut b, usize::MAX);
                let (now, log) = crate::listen(|| take_new(&mut on, &step));
                writes.1 += on.asked;
                let same_order = order == on.log;
                sectors += order.len();
                new_ms += t.elapsed().as_secs_f64() * 1000.0;
                // (What the writer said of the rarer things it did, counted by kind.)
                for line in log {
                    let kind: String = line.strip_prefix("ext4: ").unwrap_or(&line).split(['"', '(']).next().unwrap_or("").trim().to_string();
                    *kinds.entry(kind).or_insert(0usize) += 1;
                }
                steps += 1;
                if was != now {
                    let at = was.iter().zip(&now).position(|(x, y)| x != y).unwrap_or(was.len().min(now.len()));
                    wrong.push(format!("{} (round {}, step {}: {}): the Rust said {:?}, the part's writer {:?} (turn {} of {} and {})", short, round, k, step.said(), was.get(at), now.get(at), at, was.len(), now.len()));
                    if first_only {
                        break 'volumes;
                    }
                    continue 'volumes;
                }
                if a.data != b.data {
                    let at = a.data.iter().zip(&b.data).position(|(x, y)| x != y).unwrap_or(0);
                    wrong.push(format!("{} (round {}, step {}: {}): the disks differ after it, first at byte {} (block {}, byte {} of it): the Rust's {:02x?}, the part's writer's {:02x?}", short, round, k, step.said(), at, at / block, at % block, &a.data[at..(at + 8).min(a.data.len())], &b.data[at..(at + 8).min(b.data.len())]));
                    if first_only {
                        break 'volumes;
                    }
                    continue 'volumes;
                }
                if !same_order {
                    wrong.push(format!("{} (round {}, step {}: {}): the same bytes on the disk after it, but not written in the same order", short, round, k, step.said()));
                    if first_only {
                        break 'volumes;
                    }
                    continue 'volumes;
                }
                added += was.iter().filter(|l| l.starts_with("ok ")).count();
                refused += was.iter().filter(|l| !l.starts_with("ok ") && !l.starts_with("room left") && !l.starts_with("piece") && !l.starts_with("begun")).count();
                if matches!(step.what, What::Folder) && was.iter().any(|l| l.starts_with("ok ")) {
                    let mut path = step.folder.clone();
                    path.push(step.name.clone());
                    folders.push(path);
                }
                if was.iter().any(|l| l.starts_with("ok ")) && !matches!(step.what, What::Fill(_)) {
                    taken.push(step.name.clone());
                }
            }
            // What's left, by Linux's own checker.
            match checked(&b.data) {
                Some((true, _)) => clean += 1,
                Some((false, said)) => unclean.push(format!("{} (round {}): {}", short, round, said)),
                None => {}
            }
            // And the power going part way through one thing more: after so many writes
            // the drive takes no more. Both must have written the same up to there (the
            // same things in the same order), and say the same of it.
            for k in 0..3 {
                let folder = d.pick(&folders).clone();
                let what = match d.below(4) {
                    0 => What::Folder,
                    1 => What::Fill(30),
                    2 => What::Stream(content(&mut d, block), 1 << 20, None),
                    _ => What::File(content(&mut d, block)),
                };
                let step = Step { folder, name: format!("as the power went {}", k), what, now: 1_796_500_000 + k };
                let left = d.below(24) as usize;
                let (mut x, mut y) = (Mem { data: a.data.clone(), bs: 512 }, Mem { data: b.data.clone(), bs: 512 });
                let was = take_old(&mut Cut::on(&mut x, left), &step);
                let now = take_new(&mut Cut::on(&mut y, left), &step);
                cuts += 1;
                if was != now || x.data != y.data {
                    let at = x.data.iter().zip(&y.data).position(|(p, q)| p != q);
                    wrong.push(format!("{} (round {}: {}, the power gone after {} writes): the Rust said {:?} and the part's writer {:?}; the disks {}", short, round, step.said(), left, was.last(), now.last(), at.map_or(String::from("are the same"), |at| format!("differ first at byte {} (block {})", at, at / block))));
                    if first_only {
                        break 'volumes;
                    }
                    continue 'volumes;
                }
            }
        }
    }
    for u in unclean.iter().take(6) {
        wrong.push(format!("Linux's checker isn't satisfied with {}", u));
    }
    println!("      the steps took the Rust {:.0} ms and {} writes to the drives, the part {:.0} ms and {}", old_ms, writes.0, new_ms, writes.1);
    println!("      what the part's writer said along the way: {}", kinds.iter().map(|(k, n)| format!("{} x \"{}\"", n, k)).collect::<Vec<_>>().join("; "));
    score.check(
        &format!(
            "parts: ext2/3/4's writing leaves the disks the Rust did ({} volumes on this computer, each written {} times over from different dice: {} steps, {} files and folders added, {} turned down, every answer and every byte of the disk the same after each step, and the {} sectors written in the same order; {} of the disks left clean by Linux's checker; and {} more things begun with the power going after a few writes, the same bytes on the drive at that moment both ways)",
            tried,
            rounds,
            steps,
            added,
            refused,
            sectors,
            clean,
            cuts
        ),
        wrong.is_empty() && tried > 0,
        || if tried == 0 { String::from("no ext volumes on this computer to write to") } else { wrong.join("\n") },
    );
}
