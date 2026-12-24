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
        if UNTIL.with(|u| u.get()).is_some_and(|t| std::time::Instant::now() > t) {
            panic!("it went on for ever");
        }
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
        note_written(at as u64, buf, &self.data[at..end]);
        self.data[at..end].copy_from_slice(buf);
        Ok(())
    }
    fn flush(&mut self) -> Result<(), FsError> {
        note_finished();
        Ok(())
    }
}

/// Bytes written on a drive at `at`, over what was there: noted, if anybody's counting.
pub fn note_written(at: u64, buf: &[u8], was: &[u8]) {
    WRITTEN.with(|w| w.set(w.get() + (buf.len() / 512) as u64));
    CHANGES.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            for (k, (new, old)) in buf.chunks(512).zip(was.chunks(512)).enumerate() {
                if new != old {
                    c.push((at / 512 + k as u64 + 1, hash(new)));
                }
            }
        }
    });
}

/// A drive told to finish what it was given: noted likewise.
pub fn note_finished() {
    CHANGES.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            c.push((0, 0));
        }
    });
}

thread_local! {
    /// How many sectors have been written, changed or not.
    static WRITTEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// When whatever's reading a drive is taken to be going round for ever, and stopped.
    static UNTIL: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    /// While somebody wants to know: every sector whose bytes a write changed, in order (which,
    /// from 1, and what it holds then), and a 0 where a drive was told to finish.
    static CHANGES: std::cell::RefCell<Option<Vec<(u64, u64)>>> = const { std::cell::RefCell::new(None) };
}

/// Something done, and what it changed on drives, in order: the states a drive was in, one
/// after another. (A sector changed several times with nothing else between counts once, as
/// it was left: one write where there were five is one state where there were five, of the
/// same sector, and the last of them.)
pub fn changes<T>(f: impl FnOnce() -> T) -> (T, Vec<(u64, u64)>) {
    CHANGES.with(|c| *c.borrow_mut() = Some(Vec::new()));
    let r = f();
    let all = CHANGES.with(|c| c.borrow_mut().take()).unwrap_or_default();
    let mut out: Vec<(u64, u64)> = Vec::with_capacity(all.len());
    for x in all {
        match out.last_mut() {
            Some(l) if l.0 == x.0 && x.0 != u64::MAX => *l = x,
            _ => out.push(x),
        }
    }
    (r, out)
}

/// A step begun, noted among the changes (so that a difference can say which it's in).
pub fn step_begins(k: usize) {
    CHANGES.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            c.push((u64::MAX, k as u64));
        }
    });
}

/// How many sectors something writes to drives, whether that changes them or not.
pub fn sectors_written<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let before = WRITTEN.with(|w| w.get());
    let r = f();
    (r, WRITTEN.with(|w| w.get()) - before)
}

/// Something done that may never end by itself: stopped (a panic) at its first reading of a
/// drive after so many seconds.
pub fn within<T>(seconds: u64, f: impl FnOnce() -> T) -> T {
    UNTIL.with(|u| u.set(Some(std::time::Instant::now() + std::time::Duration::from_secs(seconds))));
    let r = f();
    UNTIL.with(|u| u.set(None));
    r
}

/// Where two rows of changes first differ, in words.
pub fn same_changes(what: &str, a: &[(u64, u64)], b: &[(u64, u64)]) -> Result<usize, String> {
    match (0..a.len().max(b.len())).find(|&k| a.get(k) != b.get(k)) {
        None => Ok(a.len()),
        Some(k) => {
            let said = |x: Option<&(u64, u64)>| match x {
                None => String::from("nothing more"),
                Some((0, _)) => String::from("the drive told to finish"),
                Some((u64::MAX, k)) => format!("step {} begun", k),
                Some((s, _)) => format!("sector {} written", s - 1),
            };
            let step = a[..k.min(a.len())].iter().rev().find(|x| x.0 == u64::MAX).map_or(String::new(), |x| format!("in step {}, ", x.1));
            Err(format!("{}: the drive isn't written in the same order: {}change {} of {} is {} in the Rust's and {} in the part's ({} after {})", what, step, k, a.len(), said(a.get(k)), said(b.get(k)), if a.get(k).map(|x| x.0) == b.get(k).map(|x| x.0) { "other bytes" } else { "another place" }, said(k.checked_sub(1).and_then(|k| a.get(k)))))
        }
    }
}

pub fn hash(b: &[u8]) -> u64 {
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
        pub fn $name(dev: &mut dyn BlockDev, start: u64) -> String {
            use crate::$m::{exfat, fat};
            let mut out = String::new();
            let mut boot = vec![0u8; dev.block_size()];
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
pub fn fat_volume(kind: u32, d: &mut Dice) -> Mem {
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

/// Every file of a FAT12, FAT16, FAT32 or exFAT volume (at an image's start) as the Rust
/// that was replaced reads it: a line for each, its path, length and CRC-32, as the
/// kernel's `selftest=files` logs them after "selftest: raid file <drive>|". For holding
/// the kernel in the test machine to (`bravotest fat files IMAGE`).
pub fn files(image: &std::path::Path) -> i32 {
    use crate::fs_old::exfat::ExFat;
    use crate::fs_old::fat::Fat;
    let Ok(data) = std::fs::read(image) else {
        println!("can't read {}", image.display());
        return 2;
    };
    let mut m = Mem { data, bs: 512 };
    let mut boot = vec![0u8; 512];
    if m.read_blocks(0, &mut boot).is_err() {
        return 2;
    }
    let mut lines = Vec::new();
    // (One walk for either kind: its folders listed and its files read by what's handed in.)
    let mut walk = |root: DirEntry, list: &mut dyn FnMut(&mut Mem, &DirEntry) -> Result<Vec<DirEntry>, FsError>, read: &mut dyn FnMut(&mut Mem, &DirEntry) -> Result<Vec<u8>, FsError>, m: &mut Mem| {
        let mut todo = vec![(String::new(), root)];
        while let Some((path, dir)) = todo.pop() {
            let Ok(found) = list(m, &dir) else {
                lines.push(format!("can't list {}", path));
                continue;
            };
            for e in found {
                let p = format!("{}/{}", path, e.name);
                if e.is_dir {
                    todo.push((p, e));
                } else if e.size <= crate::fsshim::MAX_FILE {
                    match read(m, &e) {
                        Ok(data) => lines.push(format!("{}|{}|{:08x}", p, data.len(), bravotest::math::check::crc32(&data))),
                        Err(err) => lines.push(format!("{}|error {:?}", p, err)),
                    }
                }
            }
        }
    };
    if let Some((fs, io, _, _)) = ExFat::mount(&mut m, 0, &boot) {
        let (fs, io) = (std::cell::RefCell::new(fs), std::cell::RefCell::new(io));
        let root = DirEntry::dir(String::new(), fs.borrow().root_cluster());
        walk(root, &mut |m, d| fs.borrow_mut().list(&mut io.borrow_mut(), m, d), &mut |m, f| fs.borrow_mut().read_file(&mut io.borrow_mut(), m, f), &mut m);
    } else if let Some((fs, io, _, _)) = Fat::mount(&mut m, 0, &boot) {
        let (fs, io) = (std::cell::RefCell::new(fs), std::cell::RefCell::new(io));
        let root = DirEntry::dir(String::new(), fs.borrow().root_cluster());
        walk(root, &mut |m, d| fs.borrow_mut().list(&mut io.borrow_mut(), m, d), &mut |m, f| fs.borrow_mut().read_file(&mut io.borrow_mut(), m, f), &mut m);
    } else {
        println!("{} doesn't begin with a FAT or exFAT volume that mounts", image.display());
        return 2;
    }
    lines.sort();
    for l in lines {
        println!("{}", l);
    }
    0
}

/// Only how long the FAT family's reading and writing take each way (`bravotest fat
/// speed`), timed as the kernel runs them, which counts no memory.
pub fn speed_only() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let counted = crate::COUNTED.swap(false, std::sync::atomic::Ordering::Relaxed);
    speed();
    // (`FAT_PROFILE=1`: only the part's reader listing a folder over and over, for a profiler.)
    if std::env::var_os("FAT_PROFILE").is_none() {
        write_speed();
    }
    crate::COUNTED.store(counted, std::sync::atomic::Ordering::Relaxed);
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
    // (`FAT_KEEP=PATH`: the two volumes written out as PATH-fat32.img and PATH-exfat.img,
    // for the kernel in the test machine to read, held to `bravotest fat files`.)
    let keep = std::env::var("FAT_KEEP").ok();
    if let Some(keep) = &keep {
        let _ = std::fs::write(format!("{}-fat32.img", keep), &dev.data);
    }
    let best = |f: &mut dyn FnMut()| (0..5).map(|_| {
        let t = std::time::Instant::now();
        f();
        t.elapsed().as_secs_f64() * 1000.0
    }).fold(f64::MAX, f64::min);
    let (Some((mut o, mut oi, _, _)), Some((mut n, mut ni, _, _))) = (Old::mount(&mut dev, 0, &boot), New::mount(&mut dev, 0, &boot)) else { return };
    // (`bravotest fat profile`: only the part's reader listing the folder, three hundred
    // times, for a profiler.)
    if std::env::var_os("FAT_PROFILE").is_some() {
        let t = std::time::Instant::now();
        for _ in 0..2000 {
            drop(n.list(&mut ni, &mut dev, &folder));
        }
        println!("      a FAT32 folder of a thousand listed two thousand times in {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
        return;
    }
    let list_old = best(&mut || drop(o.list(&mut oi, &mut dev, &folder)));
    let list_new = best(&mut || drop(n.list(&mut ni, &mut dev, &folder)));
    let read_old = best(&mut || drop(o.read_file(&mut oi, &mut dev, &file)));
    let read_new = best(&mut || drop(n.read_file(&mut ni, &mut dev, &file)));
    let count = n.list(&mut ni, &mut dev, &folder).map_or(0, |l| l.len());
    // (And how many times each takes memory for it: a count doesn't wobble as a timing does.)
    let took_old = crate::taken(|| drop(o.list(&mut oi, &mut dev, &folder))).1;
    let took_new = crate::taken(|| drop(n.list(&mut ni, &mut dev, &folder))).1;
    println!("      FAT32: a folder of {} files listed: Rust {:.2} ms (memory taken {} times), with the part {:.2} ms ({} times); a file of 8,192 clusters read: Rust {:.2} ms, with the part {:.2} ms", count, list_old, took_old, list_new, took_new, read_old, read_new);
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
    if let Some(keep) = &keep {
        let _ = std::fs::write(format!("{}-exfat.img", keep), &dev.data);
    }
    let (Some((mut o, mut oi, _, _)), Some((mut n, mut ni, _, _))) = (OldEx::mount(&mut dev, 0, &boot), NewEx::mount(&mut dev, 0, &boot)) else { return };
    let Ok(folder) = o.list(&mut oi, &mut dev, &root).map(|l| l.into_iter().find(|e| e.name == "A folder")) else { return };
    let Some(folder) = folder else { return };
    let list_old = best(&mut || drop(o.list(&mut oi, &mut dev, &folder)));
    let list_new = best(&mut || drop(n.list(&mut ni, &mut dev, &folder)));
    let count = n.list(&mut ni, &mut dev, &folder).map_or(0, |l| l.len());
    let took_old = crate::taken(|| drop(o.list(&mut oi, &mut dev, &folder))).1;
    let took_new = crate::taken(|| drop(n.list(&mut ni, &mut dev, &folder))).1;
    println!("      exFAT: a folder of {} files listed: Rust {:.2} ms (memory taken {} times), with the part {:.2} ms ({} times)", count, list_old, took_old, list_new, took_new);
}

// ---- writing (21 December 2026, the part `fatwrite`) ------------------------------------------

/// Names for writing: those above, and ones that test what's chosen and what's turned down.
const MORE_NAMES: [&str; 14] = [
    "Readme.txt",
    "README.txt",
    "a:b.txt",
    "with/slash",
    ".hidden",
    "name~1.txt",
    "LONGNA~1.TXT",
    "con",
    "über.TXT",
    "tab\there",
    "café au lait.doc",
    "MiXeD.tXt",
    "lower.ext",
    "UP.TXT",
];

pub fn some_name(d: &mut Dice) -> String {
    let base = if d.below(3) == 0 { MORE_NAMES[d.below(MORE_NAMES.len() as u64) as usize] } else { NAMES[d.below(NAMES.len() as u64) as usize] };
    match d.below(6) {
        0 => format!("{} {}", base, d.below(50)),
        1 => format!("{}{}", base, d.below(10)),
        2 if base.len() < 120 => format!("{}{}", base, "z".repeat(d.below(140) as usize)),
        _ => String::from(base),
    }
}

/// A FAT volume written step by step by one of the two writers: each step's result and a sum
/// of the whole disk after it.
macro_rules! fat_writes {
    ($m:ident, $dev:expr, $d:expr) => {{
        use crate::$m::fat::Fat;
        let mut dev = $dev;
        let mut d = $d;
        let mut log: Vec<String> = Vec::new();
        let mut boot = vec![0u8; 512];
        let _ = dev.read_blocks(0, &mut boot);
        if let Some((mut fs, mut io, _, _)) = Fat::mount(&mut dev, 0, &boot) {
            let root = DirEntry::dir(String::new(), fs.root_cluster());
            let mut dirs = vec![root];
            let mut files: Vec<(usize, String)> = Vec::new();
            for _ in 0..30 + d.below(40) {
                let p = d.below(dirs.len() as u64) as usize;
                let parent = dirs[p].clone();
                let step = match d.below(10) {
                    0 | 1 | 2 | 3 => {
                        let name = some_name(&mut d);
                        let bytes = content(&mut d);
                        let r = fs.create(&mut io, &mut dev, &parent, &name, Some(&bytes));
                        if r.is_ok() {
                            files.push((p, name.clone()));
                        }
                        format!("create {:?} {} bytes: {:?}", name, bytes.len(), r)
                    }
                    4 => {
                        let name = some_name(&mut d);
                        let r = fs.create(&mut io, &mut dev, &parent, &name, None);
                        if let Ok(e) = &r {
                            dirs.push(e.clone());
                        }
                        format!("folder {:?}: {:?}", name, r)
                    }
                    5 => {
                        // A folder filled until it grows.
                        let mut said = String::new();
                        for k in 0..20 + d.below(60) {
                            let name = format!("{} {}", some_name(&mut d), k);
                            let r = fs.create(&mut io, &mut dev, &parent, &name, Some(&[k as u8]));
                            if r.is_ok() {
                                files.push((p, name));
                            }
                            said.push_str(&format!("{:?};", r.map(|e| e.first_cluster)));
                        }
                        format!("filled: {}", said)
                    }
                    6 | 7 if !files.is_empty() => {
                        let (fp, name) = files.remove(d.below(files.len() as u64) as usize);
                        let r = fs.delete_file(&mut io, &mut dev, &dirs[fp].clone(), &name);
                        format!("delete {:?}: {:?}", name, r)
                    }
                    8 if files.len() >= 2 => {
                        // One file's data swapped into another's in the same folder.
                        let (fp, target) = files[d.below(files.len() as u64) as usize].clone();
                        let source = format!("new {}", d.below(1000));
                        let bytes = content(&mut d);
                        let made = fs.create(&mut io, &mut dev, &dirs[fp].clone(), &source, Some(&bytes));
                        let r = fs.swap_in(&mut io, &mut dev, &dirs[fp].clone(), &target, &source);
                        format!("swap {:?} into {:?}: {:?} {:?}", source, target, made.map(|e| e.first_cluster), r)
                    }
                    _ => {
                        let name = some_name(&mut d);
                        format!("delete missing {:?}: {:?}", name, fs.delete_file(&mut io, &mut dev, &parent, &name))
                    }
                };
                log.push(format!("{} => {:016x}", step, hash(&dev.data)));
            }
            for dir in &dirs {
                log.push(format!("{:?}", fs.list(&mut io, &mut dev, dir)));
            }
        } else {
            log.push(String::from("didn't mount"));
        }
        (log, dev)
    }};
}

/// The same for exFAT, with its own ways of writing.
macro_rules! exfat_writes {
    ($m:ident, $dev:expr, $d:expr) => {{
        use crate::$m::exfat::ExFat;
        let mut dev = $dev;
        let mut d = $d;
        let mut log: Vec<String> = Vec::new();
        let mut boot = vec![0u8; dev.bs];
        let _ = dev.read_blocks(0, &mut boot);
        let mounted = ExFat::mount(&mut dev, 0, &boot);
        if let Some((mut fs, mut io, _, _)) = mounted {
            log.push(format!("writes: {:?}", fs.enable_writes(&mut io, &mut dev)));
            let root = DirEntry::dir(String::new(), fs.root_cluster());
            let mut dirs = vec![root];
            let mut files: Vec<(usize, DirEntry)> = Vec::new();
            for _ in 0..30 + d.below(40) {
                let p = d.below(dirs.len() as u64) as usize;
                let parent = dirs[p].clone();
                let step = match d.below(12) {
                    0 | 1 | 2 => {
                        let name = some_name(&mut d);
                        let bytes = content(&mut d);
                        let r = fs.create(&mut io, &mut dev, &parent, &name, Some(&bytes));
                        if let Ok(e) = &r {
                            files.push((p, e.clone()));
                        }
                        format!("create {:?} {} bytes: {:?}", name, bytes.len(), r)
                    }
                    3 => {
                        let name = some_name(&mut d);
                        let r = fs.create(&mut io, &mut dev, &parent, &name, None);
                        if let Ok(e) = &r {
                            dirs.push(e.clone());
                        }
                        format!("folder {:?}: {:?}", name, r)
                    }
                    4 => {
                        let mut said = String::new();
                        for k in 0..20 + d.below(80) {
                            let name = format!("{} {}", some_name(&mut d), k);
                            let r = fs.create(&mut io, &mut dev, &dirs[p].clone(), &name, Some(&[k as u8; 3]));
                            if let Ok(e) = &r {
                                files.push((p, e.clone()));
                            }
                            said.push_str(&format!("{:?};", r.map(|e| e.loc)));
                        }
                        // (The folder's entry has grown: read again.)
                        format!("filled: {}", said)
                    }
                    5 => {
                        // Written in parts, then finished or let go of.
                        let name = some_name(&mut d);
                        let len = [0u64, 1, 4096, 70_000, 300_000][d.below(5) as usize];
                        match fs.begin(&mut io, &mut dev, &parent, &name, len) {
                            Ok(pending) => {
                                let mut said = String::new();
                                let mut at = 0u64;
                                while at < len {
                                    let n = (len - at).min(32 * 1024);
                                    let part: Vec<u8> = (0..n).map(|i| (at + i) as u8 ^ 0x5A).collect();
                                    said.push_str(&format!("{:?};", fs.write_part(&mut io, &mut dev, &pending, at, &part)));
                                    at += n;
                                }
                                if d.below(4) == 0 {
                                    format!("begun {:?} {}: {} let go: {:?}", name, len, said, fs.abort(&mut io, &mut dev, pending))
                                } else {
                                    let r = fs.finish(&mut io, &mut dev, pending);
                                    if let Ok(e) = &r {
                                        files.push((p, e.clone()));
                                    }
                                    format!("begun {:?} {}: {} finished: {:?}", name, len, said, r)
                                }
                            }
                            Err(e) => format!("begin {:?}: {:?}", name, e),
                        }
                    }
                    6 | 7 if !files.is_empty() => {
                        let k = d.below(files.len() as u64) as usize;
                        let (fp, e) = files[k].clone();
                        let to = d.below(dirs.len() as u64) as usize;
                        let name = if d.below(3) == 0 { e.name.to_uppercase() } else { some_name(&mut d) };
                        let r = fs.relink(&mut io, &mut dev, &e, &dirs[to].clone(), &name);
                        if let Ok(moved) = &r {
                            files[k] = (to, moved.clone());
                        }
                        let _ = fp;
                        format!("relink {:?} as {:?}: {:?}", e.name, name, r)
                    }
                    8 | 9 if !files.is_empty() => {
                        let (_, e) = files.remove(d.below(files.len() as u64) as usize);
                        format!("delete {:?}: {:?}", e.name, fs.delete(&mut io, &mut dev, &e))
                    }
                    10 if dirs.len() > 1 => {
                        let k = 1 + d.below(dirs.len() as u64 - 1) as usize;
                        let e = dirs.remove(k);
                        files.retain(|(fp, _)| *fp != k);
                        for f in files.iter_mut() {
                            if f.0 > k {
                                f.0 -= 1;
                            }
                        }
                        // (A folder inside it may still be among `dirs`: its writes fail alike.)
                        format!("delete tree {:?}: {:?}", e.name, fs.delete_tree(&mut io, &mut dev, &e))
                    }
                    _ => {
                        let name = some_name(&mut d);
                        format!("create again {:?}: {:?}", name, fs.create(&mut io, &mut dev, &parent, &name, Some(&[1, 2])).map(|e| e.loc))
                    }
                };
                log.push(format!("{} => {:016x}", step, hash(&dev.data)));
            }
            log.push(format!("free {}", fs.free_bytes()));
            for dir in &dirs {
                log.push(format!("{:?}", fs.list(&mut io, &mut dev, dir)));
            }
        } else {
            log.push(String::from("didn't mount"));
        }
        (log, dev)
    }};
}

/// Two logs the same, or where they first part.
pub fn same_logs(what: &str, a: &[String], b: &[String], da: &Mem, db: &Mem) -> Result<usize, String> {
    if let Some(k) = (0..a.len().max(b.len())).find(|&k| a.get(k) != b.get(k)) {
        let byte = da.data.iter().zip(&db.data).position(|(x, y)| x != y);
        return Err(format!(
            "{}: step {} differs\n  Rust:  {}\n  Bravo: {}\n  (first byte of the disks that differs: {:?})",
            what,
            k,
            a.get(k).map_or("(nothing)", |s| &s[..s.len().min(300)]),
            b.get(k).map_or("(nothing)", |s| &s[..s.len().min(300)]),
            byte
        ));
    }
    if da.data != db.data {
        return Err(format!("{}: the disks differ at the end", what));
    }
    Ok(a.len())
}

/// The FAT family's writing in Bravo (`src/parts/fatwrite.bravo`) held against the Rust it
/// replaced: exFAT volumes formatted both ways, and FAT12, FAT16, FAT32 and exFAT volumes
/// written both ways, step for step, the whole disk the same after every step.
// ---- new names in odd folders and in crowds (the part's `fat_new_name`) ----------------------

const PLACES: [usize; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];

/// A long name's records as a PC writes them: its pieces last first, then the short record.
fn long_records(units: &[u16], sn: [u8; 11], attr: u8) -> Vec<[u8; 32]> {
    let mut sum = 0u8;
    for &c in &sn {
        sum = (sum >> 1 | sum << 7).wrapping_add(c);
    }
    let mut padded: Vec<u16> = units.to_vec();
    if padded.len() % 13 != 0 || padded.is_empty() {
        padded.push(0);
    }
    while padded.len() % 13 != 0 {
        padded.push(0xFFFF);
    }
    let n = padded.len() / 13;
    let mut out = Vec::new();
    for i in (0..n).rev() {
        let mut e = [0u8; 32];
        e[0] = (i + 1) as u8 | if i + 1 == n { 0x40 } else { 0 };
        e[11] = 0x0F;
        e[13] = sum;
        for (k, off) in PLACES.iter().enumerate() {
            e[*off..*off + 2].copy_from_slice(&padded[i * 13 + k].to_le_bytes());
        }
        out.push(e);
    }
    let mut short = [0u8; 32];
    short[..11].copy_from_slice(&sn);
    short[11] = attr;
    out.push(short);
    out
}

/// A short name like those numbered ones are given (`CROWDE~3`, `CROWD~12`, `CRO~1000`), or
/// nearly: a nought before the number, a small letter, a tab, a space inside, a byte past 127.
fn odd_short(d: &mut Dice) -> [u8; 11] {
    let mut sn = [b' '; 11];
    let base: &[u8] = [b"CROWDE".as_slice(), b"CROWD", b"CROW", b"CRO", b"CR", b"AB", b"", b"NAME~1", b"NAME~", b"README", b"X"][d.below(11) as usize];
    let mut name: Vec<u8> = base.to_vec();
    if d.below(4) != 0 {
        name.push(b'~');
        let n = match d.below(6) {
            0 => d.below(10),
            1 => d.below(100),
            2 => 100 + d.below(60),
            3 => 990 + d.below(20),
            4 => 9990 + d.below(20),
            _ => 1 + d.below(140),
        };
        if d.below(20) == 0 {
            name.push(b'0');
        }
        name.extend(n.to_string().bytes());
    }
    name.truncate(8);
    sn[..name.len()].copy_from_slice(&name);
    let ext: &[u8] = [b"TXT".as_slice(), b"TXT", b"", b"TX", b"MP3", b"DOC"][d.below(6) as usize];
    sn[8..8 + ext.len()].copy_from_slice(ext);
    match d.below(24) {
        0 => sn[d.below(11) as usize] = b'a' + d.below(26) as u8,
        1 => sn[d.below(11) as usize] = 9,
        2 => sn[0] = 5,
        3 => sn[d.below(11) as usize] = 0x80 + d.below(100) as u8,
        4 => sn[d.below(8) as usize] = b' ',
        _ => {}
    }
    sn
}

/// A long name of a kind that comes many times over: names that share their first letters
/// (so their short names are numbered), names of letters a short name can't hold, pairs of
/// UTF-16, and the names above.
fn odd_long(d: &mut Dice) -> String {
    let k = d.below(140);
    match d.below(10) {
        0 => format!("Crowded house {}.txt", k),
        1 => format!("ab{}.txt", "é".repeat(1 + (k % 5) as usize)),
        2 => "é".repeat(1 + (k % 6) as usize),
        3 => format!("name~1 x{}.txt", k),
        4 => String::from(["😀 smile.txt", "😁 smile.txt", "smile 😀", "😀", "smile 😁"][d.below(5) as usize]),
        5 => String::from("A file with a name far longer than thirteen letters, so it has pieces.bin"),
        6 => String::from(["Readme.txt", "README.TXT", "readme.txt", "Über.txt", "über.TXT", "exactly 13 ch", "exactly-26-letters-long-aa"][d.below(7) as usize]),
        _ => some_name(d),
    }
}

/// A name to make in such a folder: one of those, or a short name written out, sometimes
/// with its ASCII letters' case changed.
fn odd_wanted(d: &mut Dice) -> String {
    let name = match d.below(8) {
        0 => String::from(
            ["CROWDE~1.TXT", "crowde~3.txt", "CROWD~12.TXT", "AB~1.TXT", "~1", "~2.TXT", "NAME~1~1.TXT", "README.TXT", "readme", "X", "x.txt", "CRO~1000.TXT", "README", "CR~10000.TXT"][d.below(14) as usize],
        ),
        _ => odd_long(d),
    };
    if d.below(3) == 0 {
        return name.chars().map(|c| if d.below(2) == 0 { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect();
    }
    name
}

/// A folder's records as no writer leaves them all at once: short names like the numbered
/// ones, long names whole and damaged (a wrong sum, pieces changed over or first piece first,
/// marks missing or one too many, two pieces with one number, half a pair of UTF-16), records
/// deleted, labels, the dot names, and sometimes the folder's end with records after it.
fn odd_records(d: &mut Dice, most: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let n = 20 + d.below(120);
    let end_at = if d.below(3) == 0 { Some(d.below(n)) } else { None };
    for i in 0..n {
        if end_at == Some(i) {
            out.extend([0u8; 32]);
            continue;
        }
        let sn = odd_short(d);
        match d.below(12) {
            0..=3 => {
                let mut e = [0u8; 32];
                e[..11].copy_from_slice(&sn);
                e[11] = [0x20, 0x20, 0x10, 0x01, 0x08, 0x20][d.below(6) as usize];
                e[12] = [0, 0, 0x08, 0x10, 0x18][d.below(5) as usize];
                if d.below(12) == 0 {
                    e[0] = 0xE5;
                }
                out.extend(e);
            }
            4..=9 => {
                let name = odd_long(d);
                let units: Vec<u16> = name.encode_utf16().collect();
                let mut recs = long_records(&units, sn, if d.below(8) == 0 { 0x10 } else { 0x20 });
                let pieces = recs.len() - 1;
                match d.below(16) {
                    0 => recs[0][13] ^= 0x55,
                    1 => recs[pieces - 1][13] = recs[pieces - 1][13].wrapping_add(1),
                    2 if pieces >= 2 => {
                        recs[..pieces].reverse();
                        for r in recs[..pieces].iter_mut() {
                            r[0] &= 0x1F;
                        }
                    }
                    3 if pieces >= 2 => recs.swap(0, 1),
                    4 => recs[0][0] &= 0x1F,
                    5 if pieces >= 2 => recs[pieces - 1][0] |= 0x40,
                    6 => {
                        let k = d.below(pieces as u64) as usize;
                        let off = PLACES[d.below(13) as usize];
                        let half = [0xD800u16, 0xDC00, 0xD83D, 0xDE00][d.below(4) as usize];
                        recs[k][off..off + 2].copy_from_slice(&half.to_le_bytes());
                    }
                    7 if pieces >= 2 => recs[0][0] = recs[1][0] | 0x40,
                    8 => recs[pieces][0] = 0xE5,
                    9 => {
                        // (No nought at the name's end: the letters run to the piece's end.)
                        let off = PLACES[12];
                        recs[0][off..off + 2].copy_from_slice(&0x0041u16.to_le_bytes());
                    }
                    _ => {}
                }
                for r in recs {
                    out.extend(r);
                }
            }
            10 => {
                let mut e = [0u8; 32];
                e[..11].copy_from_slice(if d.below(2) == 0 { b".          " } else { b"..         " });
                e[11] = 0x10;
                out.extend(e);
            }
            _ => {
                // A long name's piece by itself, sometimes deleted.
                let mut e = long_records(&[0x41, 0x42], sn, 0x20)[0];
                if d.below(2) == 0 {
                    e[0] = 0xE5;
                }
                out.extend(e);
            }
        }
    }
    out.truncate(most * 32);
    out
}

/// Names aimed at a folder's own records: each short name as its bytes say (a first byte of
/// 5 and a tab kept as they are, which the list shows otherwise), each long name from its
/// pieces as they lie, and each of those a little changed (the dot another letter, a letter
/// more or less, another last letter, the letters' case), so the question whether a name is
/// there is asked close to every name that is.
fn aimed_names(records: &[u8], d: &mut Dice, most: usize) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut pieces: Vec<&[u8]> = Vec::new();
    for e in records.chunks_exact(32) {
        if e[0] == 0 || e[0] == 0xE5 {
            pieces.clear();
            continue;
        }
        if e[11] & 0x3F == 0x0F {
            pieces.push(e);
            continue;
        }
        let part = |b: &[u8]| -> String {
            let text: String = b.iter().map(|&c| if c < 128 { c as char } else { '?' }).collect();
            String::from(text.trim_end_matches(' '))
        };
        let (base, ext) = (part(&e[..8]), part(&e[8..11]));
        found.push(if ext.is_empty() { base } else { format!("{}.{}", base, ext) });
        if !pieces.is_empty() {
            let mut units: Vec<u16> = Vec::new();
            'name: for piece in pieces.iter().rev() {
                for off in PLACES {
                    let u = u16::from_le_bytes([piece[off], piece[off + 1]]);
                    if u == 0 || u == 0xFFFF {
                        break 'name;
                    }
                    units.push(u);
                }
            }
            found.push(String::from_utf16_lossy(&units));
        }
        pieces.clear();
    }
    let mut out = Vec::new();
    for _ in 0..most {
        if found.is_empty() {
            break;
        }
        let name = found[d.below(found.len() as u64) as usize].clone();
        let mut letters: Vec<char> = name.chars().collect();
        match d.below(9) {
            0 | 1 => {}
            2 => letters = letters.iter().map(|c| if *c == '.' { ['X', '_', ' ', '-'][d.below(4) as usize] } else { *c }).collect(),
            3 => {
                letters.pop();
            }
            4 => letters.push(['x', '1', 'é', '.'][d.below(4) as usize]),
            5 if !letters.is_empty() => {
                let k = d.below(letters.len() as u64) as usize;
                letters[k] = ['q', 'Q', '7', '~', 'é', '😀'][d.below(6) as usize];
            }
            6 => letters = letters.iter().map(|c| c.to_ascii_lowercase()).collect(),
            7 => letters = letters.iter().map(|c| c.to_ascii_uppercase()).collect(),
            _ => letters = letters.iter().map(|c| if d.below(2) == 0 { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect(),
        }
        out.push(letters.into_iter().collect());
    }
    out
}

/// Names made in a folder, some taken out again, by one of the two writers: each step's
/// answer and a sum of the disk's first megabyte after it (the FATs and the folder are there).
macro_rules! new_names {
    ($m:ident, $dev:expr, $folder:expr, $names:expr, $deletes:expr) => {{
        use crate::$m::fat::Fat;
        let mut dev = $dev;
        let names: &[String] = $names;
        let mut log: Vec<String> = Vec::new();
        let mut boot = vec![0u8; 512];
        let _ = dev.read_blocks(0, &mut boot);
        if let Some((mut fs, mut io, _, _)) = Fat::mount(&mut dev, 0, &boot) {
            let root = DirEntry::dir(String::new(), fs.root_cluster());
            let folder = match $folder {
                true => fs.create(&mut io, &mut dev, &root, "Crowd", None).unwrap_or(root.clone()),
                false => root.clone(),
            };
            for (k, name) in names.iter().enumerate() {
                let r = fs.create(&mut io, &mut dev, &folder, name, Some(&[k as u8]));
                log.push(format!("new {:?}: {:?} => {:016x}", name, r.map(|e| e.first_cluster), hash(&dev.data[..dev.data.len().min(1 << 20)])));
                if $deletes && k % 5 == 3 {
                    let gone = &names[(k * 7 + 1) % (k + 1)];
                    let r = fs.delete_file(&mut io, &mut dev, &folder, gone);
                    log.push(format!("delete {:?}: {:?} => {:016x}", gone, r, hash(&dev.data[..dev.data.len().min(1 << 20)])));
                }
            }
            log.push(format!("{:?}", fs.list(&mut io, &mut dev, &folder)));
        } else {
            log.push(String::from("didn't mount"));
        }
        (log, dev)
    }};
}

/// New names in folders of odd records, and crowds of names of one kind (so the numbers go
/// past `~9`, `~99` and `~999`, with gaps where files were deleted), made both ways.
fn new_names_both(d: &mut Dice, wrong: &mut Vec<String>) -> (usize, usize, usize) {
    let (mut folders, mut crowds, mut steps) = (0, 0, 0);
    let mut both = |what: String, base: &Mem, in_folder: bool, names: &[String], deletes: bool, wrong: &mut Vec<String>| {
        let a = Mem { data: base.data.clone(), bs: base.bs };
        let b = Mem { data: base.data.clone(), bs: base.bs };
        let ra = changes(move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || new_names!(fs_old, a, in_folder, names, deletes))));
        let rb = changes(move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || new_names!(fs_new, b, in_folder, names, deletes))));
        let ((ra, ca), (rb, cb)) = (ra, rb);
        match (ra, rb) {
            (Ok((la, da)), Ok((lb, db))) => match same_logs(&what, &la, &lb, &da, &db).and_then(|n| same_changes(&what, &ca, &cb).map(|_| n)) {
                Ok(n) => steps += n,
                Err(e) => wrong.push(e),
            },
            (Err(_), Err(_)) => {}
            (Ok(_), Err(_)) => wrong.push(format!("{}: the new writer panicked", what)),
            (Err(_), Ok(_)) => wrong.push(format!("{}: the Rust panicked and the new writer didn't", what)),
        }
    };
    // Odd records put where a FAT12 volume's root folder is (512 records), then names made.
    for k in 0..160 {
        let mut base = fat_volume(12, d);
        let root_at = (u16::from_le_bytes([base.data[14], base.data[15]]) as usize + 2 * u16::from_le_bytes([base.data[22], base.data[23]]) as usize) * 512;
        let records = odd_records(d, [200, 400, 500, 512][k % 4]);
        base.data[root_at..root_at + records.len()].copy_from_slice(&records);
        let mut names: Vec<String> = (0..10 + d.below(14)).map(|_| odd_wanted(d)).collect();
        for (k, name) in aimed_names(&records, d, 14).into_iter().enumerate() {
            names.insert((k * 2 + 1).min(names.len()), name);
        }
        folders += 1;
        both(format!("odd folder {}", k), &base, false, &names, k % 3 == 0, wrong);
    }
    // Crowds: 150 names of one kind in a folder of their own, files taken out in between.
    for k in 0..10 {
        let base = fat_volume([12, 16, 32][k % 3], d);
        let names: Vec<String> = (0..150)
            .map(|i| match k % 5 {
                0 => format!("Crowded house {}.txt", i),
                1 => format!("ab{}.txt", "é".repeat(1 + i)),
                2 => "é".repeat(1 + i),
                3 => format!("name~1 x{}.txt", i),
                _ => odd_long(d),
            })
            .collect();
        crowds += 1;
        both(format!("crowd {}", k), &base, true, &names, k >= 5, wrong);
    }
    // And one of 1,100, on FAT32, so a number has four figures.
    let base = fat_volume(32, d);
    let names: Vec<String> = (0..1100).map(|i| format!("Crowded house {}.txt", i)).collect();
    crowds += 1;
    both(String::from("crowd of 1,100"), &base, true, &names, false, wrong);
    (folders, crowds, steps)
}

/// The same on exFAT (Theos's own storage), where which letters are the same is said by the
/// volume's up-case table: names made, files begun (which asks if the name is there) and let
/// go of, and the folder's files renamed.
macro_rules! exfat_new_names {
    ($m:ident, $dev:expr, $names:expr) => {{
        use crate::$m::exfat::ExFat;
        let mut dev = $dev;
        let names: &[String] = $names;
        let mut log: Vec<String> = Vec::new();
        let mut boot = vec![0u8; dev.bs];
        let _ = dev.read_blocks(0, &mut boot);
        if let Some((mut fs, mut io, _, _)) = ExFat::mount(&mut dev, 0, &boot) {
            log.push(format!("writes: {:?}", fs.enable_writes(&mut io, &mut dev)));
            let root = DirEntry::dir(String::new(), fs.root_cluster());
            for (k, name) in names.iter().enumerate() {
                let said = match k % 5 {
                    0 | 1 | 2 => format!("new {:?}: {:?}", name, fs.create(&mut io, &mut dev, &root, name, Some(&[k as u8])).map(|e| e.loc)),
                    3 => match fs.begin(&mut io, &mut dev, &root, name, 5000) {
                        Ok(pending) => format!("begin {:?}: let go {:?}", name, fs.abort(&mut io, &mut dev, pending)),
                        Err(e) => format!("begin {:?}: {:?}", name, e),
                    },
                    _ => {
                        let there = fs.list(&mut io, &mut dev, &root).unwrap_or_default();
                        match there.get((k * 7) % there.len().max(1)) {
                            Some(e) => format!("rename {:?} to {:?}: {:?}", e.name, name, fs.relink(&mut io, &mut dev, e, &root, name).map(|e| e.loc)),
                            None => String::from("nothing to rename"),
                        }
                    }
                };
                log.push(format!("{} => {:016x}", said, hash(&dev.data[..dev.data.len().min(4 << 20)])));
            }
            log.push(format!("{:?}", fs.list(&mut io, &mut dev, &root)));
        } else {
            log.push(String::from("didn't mount"));
        }
        (log, dev)
    }};
}

/// An exFAT volume's root folder as the old reader lists it.
pub fn exfat_root(dev: &mut Mem) -> Vec<DirEntry> {
    use crate::fs_old::exfat::ExFat;
    let mut boot = vec![0u8; dev.bs];
    if dev.read_blocks(0, &mut boot).is_err() {
        return Vec::new();
    }
    let Some((mut fs, mut io, _, _)) = ExFat::mount(dev, 0, &boot) else { return Vec::new() };
    let root = DirEntry::dir(String::new(), fs.root_cluster());
    fs.list(&mut io, dev, &root).unwrap_or_default()
}

/// Some of a root folder's names damaged where they lie: a letter made half a pair of UTF-16,
/// a nought, FFFF or another letter; the name's length or the count of records wrong; the
/// last record of a name not one.
pub fn damage_exfat_names(dev: &mut Mem, d: &mut Dice) -> Vec<u64> {
    let mut done = Vec::new();
    for e in exfat_root(dev) {
        if e.loc.len() < 3 || d.below(2) != 0 {
            continue;
        }
        let at = |k: usize| e.loc[k] as usize;
        match d.below(7) {
            0 | 1 | 2 => {
                let spot = at(2 + d.below(e.loc.len() as u64 - 2) as usize) + 2 + 2 * d.below(15) as usize;
                let u = [0xD800u16, 0xDC00, 0, 0xFFFF, 0x0041, 0x00E9, 0x0061][d.below(7) as usize];
                dev.data[spot..spot + 2].copy_from_slice(&u.to_le_bytes());
            }
            3 => dev.data[at(1) + 3] = dev.data[at(1) + 3].wrapping_add([1, 255, 15, 241][d.below(4) as usize]),
            4 => dev.data[at(0) + 1] = dev.data[at(0) + 1].wrapping_add([1, 255][d.below(2) as usize]),
            _ => dev.data[at(e.loc.len() - 1)] = 0x41,
        }
        done.push(e.loc[0]);
    }
    done
}

/// Names aimed at an exFAT folder's own: each as it is and a little changed (capitals and
/// small letters of any alphabet, a letter more, less or another).
fn aimed_exfat(there: &[DirEntry], d: &mut Dice, most: usize) -> Vec<String> {
    let mut out = Vec::new();
    for _ in 0..most {
        if there.is_empty() {
            break;
        }
        let name = &there[d.below(there.len() as u64) as usize].name;
        let mut letters: Vec<char> = name.chars().collect();
        out.push(match d.below(9) {
            0 => name.clone(),
            1 => name.to_uppercase(),
            2 => name.to_lowercase(),
            3 => name.chars().map(|c| if d.below(2) == 0 { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect(),
            4 => {
                letters.pop();
                letters.into_iter().collect()
            }
            5 => format!("{}{}", name, ['x', '1', 'é', '😀'][d.below(4) as usize]),
            6 if !letters.is_empty() => {
                let k = d.below(letters.len() as u64) as usize;
                letters[k] = ['q', 'Q', '7', 'é', 'É', '😀', '😁', 'ß'][d.below(8) as usize];
                letters.into_iter().collect()
            }
            7 => name.chars().map(|c| if c == '?' { '!' } else { c }).collect(),
            _ => name.chars().rev().collect(),
        });
    }
    out
}

/// New names on exFAT volumes, some of whose names were damaged first, and a crowd of names
/// of one length, made both ways.
fn exfat_names_both(d: &mut Dice, wrong: &mut Vec<String>) -> (usize, usize, usize) {
    let (mut volumes, mut damaged, mut steps) = (0, 0, 0);
    for k in 0..48 {
        let mut base = made_exfat(d);
        let hurt = if k % 2 == 1 { damage_exfat_names(&mut base, d) } else { Vec::new() };
        damaged += hurt.len();
        let there = exfat_root(&mut base);
        let mut names: Vec<String> = match k % 8 {
            0 => (0..300).map(|i| if i % 9 == 8 { format!("CROWDED House {}.TXT", i / 2) } else { format!("Crowded house {}.txt", i) }).collect(),
            _ => (0..14 + d.below(10)).map(|_| if d.below(2) == 0 { odd_wanted(d) } else { some_name(d) }).collect(),
        };
        for (i, name) in aimed_exfat(&there, d, 24).into_iter().enumerate() {
            names.insert((i * 2 + 1).min(names.len()), name);
        }
        // (Every damaged name asked for as the list shows it now, and in capitals.)
        for e in there.iter().filter(|e| e.loc.first().is_some_and(|l| hurt.contains(l))) {
            names.insert(0, e.name.to_uppercase());
            names.insert(0, e.name.clone());
        }
        volumes += 1;
        let what = format!("exFAT names {}", k);
        let a = Mem { data: base.data.clone(), bs: base.bs };
        let b = Mem { data: base.data.clone(), bs: base.bs };
        let names = &names;
        let ra = changes(move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || exfat_new_names!(fs_old, a, names))));
        let rb = changes(move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || exfat_new_names!(fs_new, b, names))));
        let ((ra, ca), (rb, cb)) = (ra, rb);
        match (ra, rb) {
            (Ok((la, da)), Ok((lb, db))) => match same_logs(&what, &la, &lb, &da, &db).and_then(|n| same_changes(&what, &ca, &cb).map(|_| n)) {
                Ok(n) => steps += n,
                Err(e) => wrong.push(e),
            },
            (Err(_), Err(_)) => {}
            (Ok(_), Err(_)) => wrong.push(format!("{}: the new writer panicked", what)),
            (Err(_), Ok(_)) => wrong.push(format!("{}: the Rust panicked and the new writer didn't", what)),
        }
    }
    (volumes, damaged, steps)
}

/// How long a thousand long-named files take to make in one folder, and a file of 8,192
/// clusters to write, each way: the quickest of three goes, each on a fresh copy.
fn write_speed() {
    let mut d = Dice(0x5eed);
    let big: Vec<u8> = (0..8192 * 512).map(|i| (i / 512) as u8).collect();
    let fat = fat_volume(32, &mut d);
    let mut ex = Mem { data: vec![0u8; 24 << 20], bs: 512 };
    if crate::fs_old::exfat::format(&mut ex, 0, (24 << 20) / 512, "Theos", 7).is_err() {
        return;
    }
    macro_rules! go {
        ($base:expr, $mount:expr, $ready:expr) => {{
            let mut best = (f64::MAX, f64::MAX);
            for _ in 0..3 {
                let mut dev = Mem { data: $base.data.clone(), bs: $base.bs };
                let mut boot = vec![0u8; 512];
                dev.read_blocks(0, &mut boot).unwrap();
                let Some((mut fs, mut io, _, _)) = $mount(&mut dev, 0, &boot) else { return };
                if !$ready(&mut fs, &mut io, &mut dev) {
                    return;
                }
                let root = DirEntry::dir(String::new(), fs.root_cluster());
                let Ok(folder) = fs.create(&mut io, &mut dev, &root, "A folder", None) else { return };
                let t = std::time::Instant::now();
                for k in 0..1000 {
                    if fs.create(&mut io, &mut dev, &folder, &format!("A song with a long name number {}.mp3", k), Some(&[1, 2, 3])).is_err() {
                        return;
                    }
                }
                best.0 = best.0.min(t.elapsed().as_secs_f64() * 1000.0);
                let t = std::time::Instant::now();
                if fs.create(&mut io, &mut dev, &root, "big.bin", Some(&big)).is_err() {
                    return;
                }
                best.1 = best.1.min(t.elapsed().as_secs_f64() * 1000.0);
            }
            best
        }};
    }
    let old = go!(fat, crate::fs_old::fat::Fat::mount, |_: &mut crate::fs_old::fat::Fat, _: &mut crate::fsshim::VolumeIo, _: &mut Mem| true);
    let new = go!(fat, crate::fs_new::fat::Fat::mount, |_: &mut crate::fs_new::fat::Fat, _: &mut crate::fsshim::VolumeIo, _: &mut Mem| true);
    println!("      FAT32: a thousand files made in one folder: Rust {:.0} ms, with the part {:.0} ms; a file of 8,192 clusters written: Rust {:.2} ms, with the part {:.2} ms", old.0, new.0, old.1, new.1);
    let old = go!(ex, crate::fs_old::exfat::ExFat::mount, |fs: &mut crate::fs_old::exfat::ExFat, io: &mut crate::fsshim::VolumeIo, dev: &mut Mem| fs.enable_writes(io, dev).is_ok());
    let new = go!(ex, crate::fs_new::exfat::ExFat::mount, |fs: &mut crate::fs_new::exfat::ExFat, io: &mut crate::fsshim::VolumeIo, dev: &mut Mem| fs.enable_writes(io, dev).is_ok());
    println!("      exFAT: a thousand files made in one folder: Rust {:.0} ms, with the part {:.0} ms; a file of 8,192 clusters written: Rust {:.2} ms, with the part {:.2} ms", old.0, new.0, old.1, new.1);
}

pub fn writes(score: &mut Score) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut d = Dice(0x0fa7_5717);
    let mut wrong = Vec::new();
    let (mut formats, mut volumes, mut steps, mut changed) = (0, 0, 0, 0usize);
    // Formats: sizes from too small to 300 MiB, both sector sizes, labels of every kind.
    for k in 0..48 {
        let bs = if k % 3 == 0 { 4096 } else { 512 };
        let size: usize = [1 << 20, 3 << 20, 8 << 20, 24 << 20, 64 << 20, 300 << 20][k % 6];
        let label = ["Theos", "", "Ünï ★", "A label far too long", "日本語", "x"][(k / 6) % 6];
        let serial = d.next() as u32;
        // (What was on the drive before: nothing, or on every other, but for the biggest, something.)
        let was = if (k / 6) % 2 == 0 && size <= 64 << 20 { 0xA5 } else { 0 };
        let mut a = Mem { data: vec![was; size], bs };
        let mut b = Mem { data: vec![was; size], bs };
        let (ra, ca) = changes(|| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::fs_old::exfat::format(&mut a, 0, (size / bs) as u64, label, serial))));
        let (rb, cb) = changes(|| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::fs_new::exfat::format(&mut b, 0, (size / bs) as u64, label, serial))));
        formats += 1;
        if let Err(e) = same_changes(&format!("format {} MiB, {}-byte sectors", size >> 20, bs), &ca, &cb) {
            wrong.push(e);
        }
        if format!("{:?}", ra) != format!("{:?}", rb) || a.data != b.data {
            let byte = a.data.iter().zip(&b.data).position(|(x, y)| x != y);
            wrong.push(format!("format {} MiB, {}-byte sectors, {:?}: Rust {:?}, Bravo {:?}, first byte that differs {:?}", size >> 20, bs, label, ra, rb, byte));
        }
    }
    // Writing.
    for k in 0..36 {
        let seed = d.next();
        let base = match k % 4 {
            0 => made_fat(12, &mut d),
            1 => made_fat(16, &mut d),
            2 => made_fat(32, &mut d),
            _ => made_exfat(&mut d),
        };
        let what = format!("{} volume {}", ["FAT12", "FAT16", "FAT32", "exFAT"][k % 4], k / 4);
        let a = Mem { data: base.data.clone(), bs: base.bs };
        let b = Mem { data: base.data.clone(), bs: base.bs };
        let run = |old: bool, m: Mem| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || match (old, k % 4) {
                (true, 3) => exfat_writes!(fs_old, m, Dice(seed)),
                (false, 3) => exfat_writes!(fs_new, m, Dice(seed)),
                (true, _) => fat_writes!(fs_old, m, Dice(seed)),
                (false, _) => fat_writes!(fs_new, m, Dice(seed)),
            }))
        };
        volumes += 1;
        let ((ra, ca), (rb, cb)) = (changes(|| run(true, a)), changes(|| run(false, b)));
        match (ra, rb) {
            (Ok((la, da)), Ok((lb, db))) => match same_logs(&what, &la, &lb, &da, &db).and_then(|n| same_changes(&what, &ca, &cb).map(|_| n)) {
                Ok(n) => {
                    steps += n;
                    changed += ca.len();
                }
                Err(e) => wrong.push(e),
            },
            (Err(_), Err(_)) => {}
            (Ok(_), Err(_)) => wrong.push(format!("{}: the new writer panicked", what)),
            (Err(_), Ok(_)) => wrong.push(format!("{}: the Rust panicked and the new writer didn't", what)),
        }
    }
    // New names: is the name there, and which short name it gets.
    let mut wrong_names = Vec::new();
    let (folders, crowds, name_steps) = new_names_both(&mut d, &mut wrong_names);
    let mut wrong_exfat = Vec::new();
    let (ex_volumes, ex_damaged, ex_steps) = exfat_names_both(&mut d, &mut wrong_exfat);
    std::panic::set_hook(quiet);
    score.check(
        &format!("parts: the FAT family's writing in Bravo leaves the disks the Rust did ({} exFAT volumes formatted, {} volumes written, {} steps, every byte the same after each, and the drives' {} changes in the same order)", formats, volumes, steps, changed),
        wrong.is_empty(),
        || wrong.iter().take(3).cloned().collect::<Vec<_>>().join("\n"),
    );
    score.check(
        &format!(
            "parts: a new name in a FAT folder is there or isn't, and gets the short name, as the Rust said ({} folders of odd records, {} crowds of names of one kind, the largest of 1,100; {} steps, the disks the same after each)",
            folders, crowds, name_steps
        ),
        wrong_names.is_empty(),
        || wrong_names.iter().take(3).cloned().collect::<Vec<_>>().join("\n"),
    );
    score.check(
        &format!(
            "parts: a new name in an exFAT folder is there or isn't as the Rust said ({} volumes, {} of their names damaged where they lie, crowds of 300 names of one kind; made, begun and renamed to: {} steps, the disks the same after each)",
            ex_volumes, ex_damaged, ex_steps
        ),
        wrong_exfat.is_empty(),
        || wrong_exfat.iter().take(3).cloned().collect::<Vec<_>>().join("\n"),
    );
    write_speed();
}
