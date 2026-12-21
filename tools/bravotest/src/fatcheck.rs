//! The FAT family's reading in Bravo (`src/parts/fat.bravo`, asked by `src/fs/fat.rs` and
//! `exfat.rs`) held against the Rust it replaced on 21 December 2026 (`src/reference/fat.rs`
//! and `exfat.rs`): FAT12, FAT16 and FAT32 volumes made here and exFAT volumes made by Theos's
//! own formatter, filled by Theos's own writers with files and folders under every kind of name
//! and made fragmented, each damaged at random; and the disk images on this computer. For each:
//! whether its boot sector is one, mounting it (kind, label, size), every folder listed, every
//! file read whole and in parts, the two ways the same.

use std::path::Path;

use crate::fsshim::{BlockDev, DirEntry, FsError};
use crate::six::Dice;
use crate::Score;

/// A drive in memory.
pub struct Mem {
    pub data: Vec<u8>,
    pub bs: usize,
}

impl BlockDev for Mem {
    fn block_size(&self) -> usize {
        self.bs
    }
    fn read_blocks(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), FsError> {
        let at = (lba as usize).checked_mul(self.bs).ok_or(FsError::Io)?;
        let end = at.checked_add(buf.len()).ok_or(FsError::Io)?;
        if end > self.data.len() {
            return Err(FsError::Io);
        }
        buf.copy_from_slice(&self.data[at..end]);
        Ok(())
    }
    fn write_blocks(&mut self, lba: u64, buf: &[u8]) -> Result<(), FsError> {
        let at = (lba as usize).checked_mul(self.bs).ok_or(FsError::Io)?;
        let end = at.checked_add(buf.len()).ok_or(FsError::Io)?;
        if end > self.data.len() {
            return Err(FsError::Io);
        }
        self.data[at..end].copy_from_slice(buf);
        Ok(())
    }
}

fn hash(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01b3))
}

fn said<T: std::fmt::Debug>(r: &Result<Vec<u8>, T>) -> String {
    match r {
        Ok(b) => format!("{} bytes {:016x}", b.len(), hash(b)),
        Err(e) => format!("{:?}", e),
    }
}

/// Everything a reader makes of a volume, written out: whether it's FAT or exFAT, what
/// mounting it says, every folder's entries (four deep, two hundred to a folder), and the
/// first sixty files read whole (up to 4 MB) and in three parts.
macro_rules! survey {
    ($name:ident, $m:ident) => {
        fn $name(dev: &mut Mem, start: u64) -> String {
            use crate::$m::{exfat, fat};
            let mut out = String::new();
            let mut boot = vec![0u8; dev.bs];
            if dev.read_blocks(start, &mut boot).is_err() {
                return String::from("unreadable");
            }
            macro_rules! tree {
                ($fs:ident, $io:ident, $root:expr) => {{
                    let mut stack = vec![($root, 0usize)];
                    let mut files = 0;
                    while let Some((d, depth)) = stack.pop() {
                        match $fs.list(&mut $io, dev, &d) {
                            Err(e) => out += &format!("listing {:?}: {:?}\n", d.name, e),
                            Ok(list) => {
                                out += &format!("{:?} has {}\n", d.name, list.len());
                                for e in list.iter().take(200) {
                                    out += &format!("{:?}\n", e);
                                    if e.is_dir {
                                        if depth < 4 && e.first_cluster != d.first_cluster {
                                            stack.push((e.clone(), depth + 1));
                                        }
                                    } else if files < 60 {
                                        files += 1;
                                        if e.size <= 4 << 20 {
                                            out += &format!("  whole: {}\n", said(&$fs.read_file(&mut $io, dev, e)));
                                        }
                                        for k in 0..3u64 {
                                            let off = (e.size.wrapping_mul(k * 7 + 3) / 11).min(e.size.wrapping_add(10));
                                            let len = [1usize, 4096, 70_000][k as usize];
                                            out += &format!("  {} at {}: {}\n", len, off, said(&$fs.read_part(&mut $io, dev, e, off, len)));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }};
            }
            if exfat::is_exfat(&boot) {
                out += "exFAT\n";
                match exfat::ExFat::mount(dev, start, &boot) {
                    None => out += "doesn't mount\n",
                    Some((mut fs, mut io, label, size)) => {
                        out += &format!("label {:?}, {} bytes\n", label, size);
                        let root = DirEntry::dir(String::new(), fs.root_cluster());
                        tree!(fs, io, root);
                    }
                }
            } else if fat::is_fat(&boot) {
                match fat::Fat::mount(dev, start, &boot) {
                    None => out += "FAT that doesn't mount\n",
                    Some((mut fs, mut io, label, size)) => {
                        out += &format!("{:?}, label {:?}, {} bytes\n", fs.kind(), label, size);
                        let root = DirEntry::dir(String::new(), fs.root_cluster());
                        tree!(fs, io, root);
                    }
                }
            } else {
                out += "neither\n";
            }
            out
        }
    };
}

survey!(survey_old, fs_old);
survey!(survey_new, fs_new);

// ---- volumes made -------------------------------------------------------------------------

const NAMES: [&str; 22] = [
    "README.TXT",
    "readme.txt",
    "Mixed Case.Txt",
    "a very long file name with many letters in it indeed.mp3",
    "Frère Jacques.ogg",
    "日本語のファイル.txt",
    "😀 smile.png",
    "x",
    "dots.in.the.name.tar.gz",
    "UPPER",
    "lower",
    "8CHARS12.ABC",
    "with space",
    "~tilde",
    "photo 2024-05-17.jpg",
    "notes",
    "Ünïcödé Ñame",
    "LONGERTHAN8.TXT",
    "short.longext",
    "ab.c",
    "Thirteen-char",
    "exactly-26-letters-long-aa",
];

fn content(d: &mut Dice) -> Vec<u8> {
    let n = [0usize, 1, 100, 511, 512, 513, 4096, 20_000, 70_000, 200_000][d.below(10) as usize];
    let seed = d.next();
    (0..n).map(|i| (seed.wrapping_add(i as u64 * 31) >> 3) as u8).collect()
}

/// A FAT volume of a kind, formatted as a PC formats one (FAT32 small, as Linux makes it).
fn fat_volume(kind: u32, d: &mut Dice) -> Mem {
    let bps = 512usize;
    let (total, spc, root_entries, rsvd) = match kind {
        12 => (8192u32, 2u8, 512u16, 1u16),
        16 => (65536, 2, 512, 4),
        _ => (32768, 1, 0, 32),
    };
    let clusters_guess = total / spc as u32;
    let fat_size = match kind {
        12 => (clusters_guess * 3 / 2 + bps as u32 - 1) / bps as u32 + 1,
        16 => (clusters_guess * 2 + bps as u32 - 1) / bps as u32 + 1,
        _ => (clusters_guess * 4 + bps as u32 - 1) / bps as u32 + 1,
    };
    let mut data = vec![0u8; total as usize * bps];
    let b = &mut data[..512];
    b[0..3].copy_from_slice(&[0xEB, 0x3C, 0x90]);
    b[3..11].copy_from_slice(b"MSWIN4.1");
    b[11..13].copy_from_slice(&(bps as u16).to_le_bytes());
    b[13] = spc;
    b[14..16].copy_from_slice(&rsvd.to_le_bytes());
    b[16] = 2;
    b[17..19].copy_from_slice(&root_entries.to_le_bytes());
    if total < 65536 && kind != 32 {
        b[19..21].copy_from_slice(&(total as u16).to_le_bytes());
    } else {
        b[32..36].copy_from_slice(&total.to_le_bytes());
    }
    b[21] = 0xF8;
    let label: &[u8; 11] = [b"THEOS TEST ", b"NO NAME    ", b"CAMERA\x01    "][d.below(3) as usize];
    if kind == 32 {
        b[36..40].copy_from_slice(&fat_size.to_le_bytes());
        b[44..48].copy_from_slice(&2u32.to_le_bytes());
        b[48..50].copy_from_slice(&1u16.to_le_bytes());
        b[66] = 0x29;
        b[71..82].copy_from_slice(label);
        b[82..90].copy_from_slice(b"FAT32   ");
    } else {
        b[22..24].copy_from_slice(&(fat_size as u16).to_le_bytes());
        b[38] = 0x29;
        b[43..54].copy_from_slice(label);
        b[54..62].copy_from_slice(if kind == 12 { b"FAT12   " } else { b"FAT16   " });
    }
    b[510] = 0x55;
    b[511] = 0xAA;
    if kind == 32 {
        let f = &mut data[512..1024];
        f[0..4].copy_from_slice(&0x4161_5252u32.to_le_bytes());
        f[484..488].copy_from_slice(&0x6141_7272u32.to_le_bytes());
        f[488..492].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        f[492..496].copy_from_slice(&3u32.to_le_bytes());
        f[508..512].copy_from_slice(&0xAA55_0000u32.to_le_bytes());
    }
    for k in 0..2 {
        let at = (rsvd as usize + k * fat_size as usize) * bps;
        match kind {
            12 => data[at..at + 3].copy_from_slice(&[0xF8, 0xFF, 0xFF]),
            16 => data[at..at + 4].copy_from_slice(&[0xF8, 0xFF, 0xFF, 0xFF]),
            _ => data[at..at + 12].copy_from_slice(&[0xF8, 0xFF, 0xFF, 0x0F, 0xFF, 0xFF, 0xFF, 0x0F, 0xFF, 0xFF, 0xFF, 0x0F]),
        }
    }
    // A label in the root folder too, now and then.
    if d.below(2) == 0 {
        let root = if kind == 32 { (rsvd as usize + 2 * fat_size as usize) * bps } else { (rsvd as usize + 2 * fat_size as usize) * bps };
        data[root..root + 11].copy_from_slice(b"ROOT LABEL ");
        data[root + 11] = 0x08;
    }
    Mem { data, bs: bps }
}

/// Files and folders put in by the writer: some deleted and others added after, so later
/// files' clusters are scattered.
macro_rules! fill {
    ($fs:ident, $io:ident, $dev:ident, $d:ident, $delete:expr) => {{
        let root = DirEntry::dir(String::new(), $fs.root_cluster());
        let mut dirs = vec![root];
        let mut made: Vec<(DirEntry, DirEntry)> = Vec::new();
        for _ in 0..8 + $d.below(30) {
            let parent = dirs[$d.below(dirs.len() as u64) as usize].clone();
            let name = format!("{}{}", NAMES[$d.below(NAMES.len() as u64) as usize], if $d.below(3) == 0 { format!(" {}", $d.below(100)) } else { String::new() });
            if $d.below(6) == 0 {
                if let Ok(e) = $fs.create(&mut $io, &mut $dev, &parent, &name, None) {
                    dirs.push(e);
                }
            } else {
                let bytes = content($d);
                if let Ok(e) = $fs.create(&mut $io, &mut $dev, &parent, &name, Some(&bytes)) {
                    made.push((parent, e));
                }
            }
            if $d.below(5) == 0 && !made.is_empty() {
                let k = $d.below(made.len() as u64) as usize;
                let (parent, e) = made.remove(k);
                $delete(&mut $fs, &mut $io, &mut $dev, &parent, &e);
            }
        }
    }};
}

fn made_fat(kind: u32, d: &mut Dice) -> Mem {
    use crate::fs_old::fat::Fat;
    let mut dev = fat_volume(kind, d);
    let mut boot = vec![0u8; 512];
    dev.read_blocks(0, &mut boot).unwrap();
    let Some((mut fs, mut io, _, _)) = Fat::mount(&mut dev, 0, &boot) else { return dev };
    fill!(fs, io, dev, d, |fs: &mut Fat, io: &mut crate::fsshim::VolumeIo, dev: &mut Mem, parent: &DirEntry, e: &DirEntry| {
        let _ = fs.delete_file(io, dev, parent, &e.name);
    });
    dev
}

fn made_exfat(d: &mut Dice) -> Mem {
    use crate::fs_old::exfat::{format, ExFat};
    let bs = if d.below(4) == 0 { 4096 } else { 512 };
    let size: u64 = [8u64 << 20, 16 << 20, 24 << 20][d.below(3) as usize];
    let mut dev = Mem { data: vec![0u8; size as usize], bs };
    if format(&mut dev, 0, size / bs as u64, ["Theos", "Ünï ★", ""][d.below(3) as usize], d.next() as u32).is_err() {
        return dev;
    }
    let mut boot = vec![0u8; bs];
    dev.read_blocks(0, &mut boot).unwrap();
    let Some((mut fs, mut io, _, _)) = ExFat::mount(&mut dev, 0, &boot) else { return dev };
    if fs.enable_writes(&mut io, &mut dev).is_err() {
        return dev;
    }
    fill!(fs, io, dev, d, |fs: &mut ExFat, io: &mut crate::fsshim::VolumeIo, dev: &mut Mem, _parent: &DirEntry, e: &DirEntry| {
        let _ = fs.delete(io, dev, e);
    });
    dev
}

/// Bytes changed at random: in the boot sector, the FATs and the first folders mostly, and
/// anywhere; sometimes a whole sector cleared.
fn damaged(m: &Mem, d: &mut Dice) -> Mem {
    let mut v = m.data.clone();
    let early = (v.len()).min(256 * 1024);
    for _ in 0..1 + d.below(12) {
        let at = if d.below(4) == 0 { d.below(v.len() as u64) as usize } else { d.below(early as u64) as usize };
        match d.below(6) {
            0 => {
                let s = at / m.bs * m.bs;
                v[s..s + m.bs].fill(0);
            }
            1 => v[at] ^= 1 << d.below(8),
            _ => v[at] = d.next() as u8,
        }
    }
    Mem { data: v, bs: m.bs }
}

/// The volumes in the disk images on this computer (the test libraries Theos is tried on, and
/// the USB image's boot partition): whole-image volumes, and a GPT's partitions.
fn found_volumes() -> Vec<(String, Mem, u64)> {
    let mut out = Vec::new();
    let Some(home) = std::env::var_os("HOME") else { return out };
    let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(Path::new(&home).join(".cache/theos-test")).map(|r| r.filter_map(|e| e.ok()).map(|e| e.path()).collect()).unwrap_or_default();
    paths.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/theos.img"));
    paths.sort();
    for p in paths {
        if out.len() >= 6 {
            break;
        }
        if p.extension().and_then(|e| e.to_str()) != Some("img") || p.metadata().map_or(true, |m| m.len() > 160 << 20) {
            continue;
        }
        let Ok(data) = std::fs::read(&p) else { continue };
        let starts: Vec<u64> = if data.get(512..520) == Some(b"EFI PART") {
            (0..16).filter_map(|k| {
                let e = 1024 + k * 128;
                let lba = u64::from_le_bytes(data.get(e + 32..e + 40)?.try_into().ok()?);
                (lba > 0).then_some(lba)
            }).collect()
        } else {
            vec![0]
        };
        for s in starts {
            let at = s as usize * 512;
            let looks = data.get(at + 3..at + 11).is_some_and(|w| w == b"EXFAT   ") || data.get(at + 510..at + 512) == Some(&[0x55, 0xAA]);
            if looks {
                out.push((format!("{} (from block {})", p.display(), s), Mem { data: data.clone(), bs: 512 }, s));
            }
        }
    }
    out
}

/// Both readers on one volume: Ok(how much was listed and read), or what differed.
fn both(name: &str, m: &Mem, start: u64, timed: &mut (f64, f64)) -> Result<(usize, usize, bool), String> {
    let mut a = Mem { data: m.data.clone(), bs: m.bs };
    let t = std::time::Instant::now();
    let old = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| survey_old(&mut a, start)));
    timed.0 += t.elapsed().as_secs_f64();
    drop(a);
    let mut b = Mem { data: m.data.clone(), bs: m.bs };
    let t = std::time::Instant::now();
    let new = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| survey_new(&mut b, start)));
    timed.1 += t.elapsed().as_secs_f64();
    match (old, new) {
        (Ok(o), Ok(n)) => {
            if o != n {
                let line = o.lines().zip(n.lines()).position(|(x, y)| x != y).unwrap_or(0);
                return Err(format!("{}: first difference at line {}\nRust:  {}\nBravo: {}", name, line, o.lines().nth(line).unwrap_or("(nothing)"), n.lines().nth(line).unwrap_or("(nothing)")));
            }
            Ok((o.lines().filter(|l| l.starts_with("DirEntry")).count(), o.lines().filter(|l| l.starts_with("  ")).count(), false))
        }
        (Err(_), _) => Ok((0, 0, true)),
        (Ok(_), Err(_)) => Err(format!("{}: the new reader panicked", name)),
    }
}

pub fn exact(score: &mut Score) {
    // (The part with machine code, as the kernel runs it.)
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut d = Dice(0x0fa7_c0de);
    let mut wrong = Vec::new();
    let (mut tried, mut rust_panics, mut entries, mut reads) = (0, 0, 0, 0);
    let mut timed = (0.0f64, 0.0f64);
    let mut tally = |r: Result<(usize, usize, bool), String>, wrong: &mut Vec<String>| {
        tried += 1;
        match r {
            Ok((e, n, panicked)) => {
                entries += e;
                reads += n;
                rust_panics += panicked as usize;
            }
            Err(w) => {
                if wrong.len() < 3 {
                    wrong.push(w);
                }
            }
        }
    };
    for k in 0..36 {
        let (kind, m) = match k % 4 {
            0 => ("FAT12", made_fat(12, &mut d)),
            1 => ("FAT16", made_fat(16, &mut d)),
            2 => ("FAT32", made_fat(32, &mut d)),
            _ => ("exFAT", made_exfat(&mut d)),
        };
        let name = format!("{} volume {}", kind, k);
        tally(both(&name, &m, 0, &mut timed), &mut wrong);
        for n in 0..6 {
            let bad = damaged(&m, &mut d);
            tally(both(&format!("{} damaged ({})", name, n), &bad, 0, &mut timed), &mut wrong);
        }
    }
    let real = found_volumes();
    for (name, m, start) in &real {
        tally(both(name, m, *start, &mut timed), &mut wrong);
    }
    std::panic::set_hook(quiet);
    println!("      reading them all: Rust {:.0} ms, with the part {:.0} ms", timed.0 * 1000.0, timed.1 * 1000.0);
    speed();
    score.check(
        &format!(
            "parts: the FAT family's reading in Bravo reads as the Rust did ({} volumes: 36 made (FAT12, FAT16, FAT32 and exFAT, filled, emptied in places and filled again), each damaged 6 times, and {} on this computer; {} entries listed, {} reads; the Rust stopped on {})",
            tried,
            real.len(),
            entries,
            reads,
            rust_panics
        ),
        wrong.is_empty(),
        || wrong.join("\n"),
    );
}

/// How long a folder of a thousand long-named files takes to list, and a file of 8,192
/// clusters to read (its chain followed through the FAT), each way: the quickest of five.
fn speed() {
    use crate::fs_new::fat::Fat as New;
    use crate::fs_old::fat::Fat as Old;
    let mut d = Dice(0x5eed);
    let mut dev = fat_volume(32, &mut d);
    let mut boot = vec![0u8; 512];
    dev.read_blocks(0, &mut boot).unwrap();
    let Some((mut fs, mut io, _, _)) = Old::mount(&mut dev, 0, &boot) else { return };
    let root = DirEntry::dir(String::new(), fs.root_cluster());
    let Ok(folder) = fs.create(&mut io, &mut dev, &root, "A folder", None) else { return };
    for k in 0..1000 {
        let _ = fs.create(&mut io, &mut dev, &folder, &format!("A song with a long name number {}.mp3", k), Some(&[1, 2, 3]));
    }
    let big: Vec<u8> = (0..8192 * 512).map(|i| (i / 512) as u8).collect();
    let Ok(file) = fs.create(&mut io, &mut dev, &root, "big.bin", Some(&big)) else { return };
    let best = |f: &mut dyn FnMut()| (0..5).map(|_| {
        let t = std::time::Instant::now();
        f();
        t.elapsed().as_secs_f64() * 1000.0
    }).fold(f64::MAX, f64::min);
    let (Some((mut o, mut oi, _, _)), Some((mut n, mut ni, _, _))) = (Old::mount(&mut dev, 0, &boot), New::mount(&mut dev, 0, &boot)) else { return };
    let list_old = best(&mut || drop(o.list(&mut oi, &mut dev, &folder)));
    let list_new = best(&mut || drop(n.list(&mut ni, &mut dev, &folder)));
    let read_old = best(&mut || drop(o.read_file(&mut oi, &mut dev, &file)));
    let read_new = best(&mut || drop(n.read_file(&mut ni, &mut dev, &file)));
    let count = n.list(&mut ni, &mut dev, &folder).map_or(0, |l| l.len());
    println!("      FAT32: a folder of {} files listed: Rust {:.2} ms, with the part {:.2} ms; a file of 8,192 clusters read: Rust {:.2} ms, with the part {:.2} ms", count, list_old, list_new, read_old, read_new);
    // exFAT, as Theos storage is.
    use crate::fs_new::exfat::ExFat as NewEx;
    use crate::fs_old::exfat::{format, ExFat as OldEx};
    let mut dev = Mem { data: vec![0u8; 24 << 20], bs: 512 };
    if format(&mut dev, 0, (24 << 20) / 512, "Theos", 7).is_err() {
        return;
    }
    let mut boot = vec![0u8; 512];
    dev.read_blocks(0, &mut boot).unwrap();
    let Some((mut fs, mut io, _, _)) = OldEx::mount(&mut dev, 0, &boot) else { return };
    if fs.enable_writes(&mut io, &mut dev).is_err() {
        return;
    }
    let root = DirEntry::dir(String::new(), fs.root_cluster());
    let Ok(folder) = fs.create(&mut io, &mut dev, &root, "A folder", None) else { return };
    for k in 0..1000 {
        let _ = fs.create(&mut io, &mut dev, &folder, &format!("A song with a long name number {}.mp3", k), Some(&[1, 2, 3]));
    }
    let (Some((mut o, mut oi, _, _)), Some((mut n, mut ni, _, _))) = (OldEx::mount(&mut dev, 0, &boot), NewEx::mount(&mut dev, 0, &boot)) else { return };
    let Ok(folder) = o.list(&mut oi, &mut dev, &root).map(|l| l.into_iter().find(|e| e.name == "A folder")) else { return };
    let Some(folder) = folder else { return };
    let list_old = best(&mut || drop(o.list(&mut oi, &mut dev, &folder)));
    let list_new = best(&mut || drop(n.list(&mut ni, &mut dev, &folder)));
    let count = n.list(&mut ni, &mut dev, &folder).map_or(0, |l| l.len());
    println!("      exFAT: a folder of {} files listed: Rust {:.2} ms, with the part {:.2} ms", count, list_old, list_new);
}
