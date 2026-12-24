//! The partition tables (`src/fs/part.rs`, asking `parts/partitions.bravo`), held to the Rust
//! they were until 23 December 2026 (`src/reference/part.rs`): drives of both sizes of
//! blocks made at random (blank ones, GPT with partitions here and there, MBR with extended
//! partitions, Apple's map, copies in the middle of the drive), some damaged, some that
//! can't be read in places; what's told of each compared, and then every change Theos makes
//! done to a copy by each: the same answer, the same writes in the same order, and the same
//! drive byte for byte.
//!
//! `bravotest partitions` runs it.

use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::fs_new::part as new;
use crate::fs_old::part as old;
use crate::fsshim::{BlockDev, FsError};
use crate::six::Dice;
use crate::Score;

/// A drive in memory that notes what's written to it, in order.
#[derive(Clone)]
struct Drive {
    data: Vec<u8>,
    bs: usize,
    bad: Vec<(usize, usize)>,
    wrote: Vec<(u64, usize)>,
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
        buf.copy_from_slice(&self.data[at..end]);
        Ok(())
    }
    fn write_blocks(&mut self, lba: u64, buf: &[u8]) -> Result<(), FsError> {
        let at = usize::try_from(lba).ok().and_then(|l| l.checked_mul(self.bs)).ok_or(FsError::Io)?;
        let end = at.checked_add(buf.len()).filter(|&e| e <= self.data.len()).ok_or(FsError::Io)?;
        self.wrote.push((lba, buf.len()));
        self.data[at..end].copy_from_slice(buf);
        Ok(())
    }
}

fn w32(d: &mut [u8], at: usize, v: u64) {
    d[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
}
fn w64(d: &mut [u8], at: usize, v: u64) {
    d[at..at + 8].copy_from_slice(&v.to_le_bytes());
}

fn number(d: &mut Dice) -> [u8; 16] {
    let mut n = [0u8; 16];
    n[..8].copy_from_slice(&d.next().to_le_bytes());
    n[8..].copy_from_slice(&d.next().to_le_bytes());
    n
}

/// A GPT table for `total` blocks, with partitions of every kind here and there.
fn gpt(dev: &mut Drive, total: u64, d: &mut Dice) {
    let bs = dev.bs;
    let each = *d.pick(&[128usize, 128, 128, 256, 512]);
    let many = *d.pick(&[128usize, 128, 128, 64, 4, 200]);
    let blocks = (each * many).div_ceil(bs) as u64;
    let mut slots = vec![0u8; each * many];
    let (low, high) = (2 + blocks, total - 2 - blocks);
    let mut at = low + d.below(9000);
    // (Now and then one that ends just where the room does, or a few blocks past it: a table
    // that's to be grown must see that.)
    let edge = d.below(4) == 0;
    for _ in 0..d.below(7) + edge as u64 {
        let mut long = 1 + d.below((total / 3).max(2));
        if edge && at + 100 < high && d.below(2) == 0 {
            long = high + 6 - d.below(8) - at;
        }
        if at + long >= high && !edge || at + long >= total {
            break;
        }
        let s = d.below(many as u64) as usize * each;
        let kind = match d.below(8) {
            0 => old::THEOS_TYPE,
            1 => old::ESP_TYPE,
            k @ 2..=5 => old::DATA_TYPES[k as usize - 2],
            _ => number(d),
        };
        slots[s..s + 16].copy_from_slice(&kind);
        slots[s + 16..s + 32].copy_from_slice(&number(d));
        w64(&mut slots, s + 32, at);
        w64(&mut slots, s + 40, at + long - 1);
        for (k, u) in "A name, Müsik 🎵".encode_utf16().enumerate() {
            slots[s + 56 + 2 * k..s + 58 + 2 * k].copy_from_slice(&u.to_le_bytes());
        }
        at += long + d.below(5000);
    }
    let sum = bravotest::math::check::crc32(&slots);
    let head = *d.pick(&[92usize, 92, 92, 128, 512]);
    // (Sometimes made for a smaller drive, as an image written to a bigger one is.)
    let end = if d.below(4) == 0 { at.max(low) + blocks + 40 + d.below(300) } else { total };
    let end = if edge { total - 1 - d.below(3) } else { end.min(total) };
    let mut h = vec![0u8; bs];
    h[..8].copy_from_slice(b"EFI PART");
    w32(&mut h, 8, 0x10000);
    w32(&mut h, 12, head as u64);
    w64(&mut h, 24, 1);
    w64(&mut h, 32, end - 1);
    w64(&mut h, 40, low);
    w64(&mut h, 48, end - 2 - blocks);
    h[56..72].copy_from_slice(&number(d));
    w64(&mut h, 72, 2);
    w32(&mut h, 80, many as u64);
    w32(&mut h, 84, each as u64);
    w32(&mut h, 88, sum as u64);
    let own = bravotest::math::check::crc32(&h[..head.min(bs)]);
    w32(&mut h, 16, own as u64);
    dev.data[bs..2 * bs].copy_from_slice(&h);
    dev.data[2 * bs..2 * bs + slots.len()].copy_from_slice(&slots);
    let b = &mut dev.data[..bs];
    b[..440].fill(0x90);
    b[446 + 16 * d.below(4) as usize + 4] = 0xEE;
    w32(b, 446 + 12, end - 1);
    b[510] = 0x55;
    b[511] = 0xAA;
}

fn mbr(dev: &mut Drive, total: u64, d: &mut Dice) {
    let bs = dev.bs;
    let entry = |b: &mut [u8], k: usize, kind: u8, start: u64, many: u64| {
        let e = 446 + 16 * k;
        b[e + 4] = kind;
        w32(b, e + 8, start);
        w32(b, e + 12, many);
    };
    let mut b = vec![0u8; bs];
    let mut chain = None;
    for k in 0..4 {
        let kind = *d.pick(&[0u8, 7, 0x83, 0x0C, 0x05, 0x0F, 0x85, 0xEE]);
        if kind == 0xEE && d.below(4) > 0 {
            continue;
        }
        let start = d.below(total + 50);
        entry(&mut b, k, kind, start, 1 + d.below(total));
        if matches!(kind, 5 | 15 | 0x85) && start > 0 && start + 200 < total {
            chain = Some(start);
        }
    }
    b[510] = 0x55;
    b[511] = 0xAA;
    dev.data[..bs].copy_from_slice(&b);
    if let Some(from) = chain {
        let mut at = from;
        for k in 0..d.below(40) {
            let mut t = vec![0u8; bs];
            entry(&mut t, 0, *d.pick(&[7u8, 0x83, 0]), 1 + d.below(60), 1 + d.below(500));
            let step = if d.below(30) == 0 { at - from } else { 1 + d.below((total - from - 1).max(1)) };
            if k < 39 && d.below(9) > 0 {
                entry(&mut t, 1, *d.pick(&[5u8, 15, 0x85]), step, 100);
            }
            t[510] = 0x55;
            t[511] = 0xAA;
            dev.data[at as usize * bs..(at as usize + 1) * bs].copy_from_slice(&t);
            at = from + step;
        }
    }
}

fn apple(dev: &mut Drive, total: u64, d: &mut Dice) {
    let own = *d.pick(&[512usize, 512, 2048, 0]);
    dev.data[..2].copy_from_slice(b"ER");
    dev.data[2..4].copy_from_slice(&(own as u16).to_be_bytes());
    let step = own.max(512);
    let many = 1 + d.below(6) as usize;
    for k in 1..=many {
        let e = &mut dev.data[k * step..k * step + 512];
        e[..2].copy_from_slice(b"PM");
        e[4..8].copy_from_slice(&(many as u32).to_be_bytes());
        e[8..12].copy_from_slice(&(d.below(total) as u32).to_be_bytes());
        e[12..16].copy_from_slice(&(d.below(total) as u32).to_be_bytes());
        let kind: &[u8] = d.pick(&[&b"Apple_HFS"[..], b"Apple_HFSX", b"Apple_Free", b"DOS_FAT_32", b"Apple_UNIX_SVR2", b"Apple_UNIX_SVR2x", b"Apple_partition_map"]);
        e[48..48 + kind.len()].copy_from_slice(kind);
    }
}

/// What's told of a drive.
macro_rules! told_of {
    ($m:ident, $dev:expr, $total:expr, $least:expr, $files:expr, $blank:expr, $gpt:expr) => {{
        let (dev, total): (&mut Drive, u64) = ($dev, $total);
        let bs = dev.bs;
        let l = $m::layout(dev, total);
        let g = $m::read_gpt(dev, total);
        format!(
            "partitions {:?}; Theos's {:?}; disk {:?}; boot {:?}; blank {}; free {:?} and past {} {:?}; stick from {}; people's {:?}",
            $m::partitions(dev, total),
            $m::theos_partitions(dev, total),
            $m::disk_guid(dev, total),
            g.as_ref().and_then(|g| $m::esp(g)),
            $blank(&l),
            $m::largest_free(&l, total, bs, 0),
            $least,
            $m::largest_free(&l, total, bs, $least),
            $m::boot_stick_min_start(&l, bs),
            $gpt(&l).map($files),
        )
    }};
}

pub fn exact(score: &mut Score) {
    let mut d = Dice(0x7ab1_e5);
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let rounds: usize = std::env::var("TABLES_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(120);
    let (mut wrong, mut changes, mut stopped) = (Vec::new(), 0, 0);
    let mut kinds = [0; 5];
    for round in 0..rounds {
        let bs = *d.pick(&[512usize, 512, 4096]);
        let bytes = 24 + d.below(24) as usize;
        let mut dev = Drive { data: vec![0u8; bytes << 20], bs, bad: Vec::new(), wrote: Vec::new() };
        // (Not always a whole number of megabytes.)
        let total = (dev.data.len() / bs) as u64 - d.below(2000);
        dev.data.truncate(total as usize * bs);
        let kind = d.below(5) as usize;
        kinds[kind] += 1;
        match kind {
            0 => {}
            1 | 2 => gpt(&mut dev, total, &mut d),
            3 => mbr(&mut dev, total, &mut d),
            _ => apple(&mut dev, total, &mut d),
        }
        if d.below(3) == 0 {
            for _ in 0..1 + d.below(4) {
                let at = d.below(40 * 512) as usize;
                dev.data[at] = d.next() as u8;
            }
        }
        if d.below(8) == 0 {
            let at = d.below(6) as usize * bs;
            dev.bad.push((at, at + bs));
        }
        let least = d.below(total);
        let was = catch_unwind(AssertUnwindSafe(|| {
            told_of!(old, &mut dev, total, least, |g: &old::Gpt| g.parts.iter().filter(|p| old::DATA_TYPES.contains(&p.type_guid)).map(|p| (p.first, p.last - p.first + 1)).collect::<Vec<_>>(), |l: &old::Layout| matches!(l, old::Layout::Blank), |l: &old::Layout| match l {
                old::Layout::Gpt(g) => Some(unsafe { &*(g as *const old::Gpt) }),
                _ => None,
            })
        }));
        let is = told_of!(new, &mut dev, total, least, |g: new::Gpt| g.files_partitions(), |l: &new::Layout| l.is_blank(), |l: &new::Layout| l.gpt());
        match was {
            Ok(was) if was != is => {
                wrong.push(format!("round {} (kind {}):\nRust:  {}\nBravo: {}", round, kind, was, is));
                continue;
            }
            Err(_) => stopped += 1,
            _ => {}
        }
        // Every change, each on copies of its own.
        let (own, boot) = (number(&mut d), number(&mut d));
        for change in 0..4 {
            let (mut a, mut b) = (dev.clone(), dev.clone());
            let slot = d.below(4) as usize;
            let was = catch_unwind(AssertUnwindSafe(|| match change {
                0 => format!("{:?}", old::create_theos_partition(&mut a, total, own, least / 2)),
                1 => format!("{:?}", old::grow_gpt(&mut a, total)),
                2 => format!("{:?}", old::write_single_mbr(&mut a, total, 7)),
                _ => format!("{:?}", old::read_gpt(&mut a, total).map(|g| old::install_table(&mut a, total, &g, slot, own, boot))),
            }));
            let is = match change {
                0 => format!("{:?}", new::create_theos_partition(&mut b, total, own, least / 2)),
                1 => format!("{:?}", new::grow_gpt(&mut b, total)),
                2 => format!("{:?}", new::write_single_mbr(&mut b, total, 7)),
                _ => format!("{:?}", new::read_gpt(&mut b, total).map(|g| new::install_table(&mut b, total, &g, slot, own, boot))),
            };
            let Ok(was) = was else {
                stopped += 1;
                continue;
            };
            changes += !b.wrote.is_empty() as usize;
            // (A disk whose block 0 can't be read: the Rust found that out with four of its
            // five writes done; the part reads it first and writes nothing.)
            let unread = change == 3 && b.wrote.is_empty() && was.contains("Err(Io)") && is.contains("Err(Io)");
            if was != is || (!unread && (a.wrote != b.wrote || a.data != b.data)) {
                let at = a.data.iter().zip(&b.data).position(|(x, y)| x != y);
                wrong.push(format!("round {} (kind {}), change {}: Rust {}, Bravo {}; writes {:?} and {:?}; first byte otherwise {:?}", round, kind, change, was, is, &a.wrote[..a.wrote.len().min(6)], &b.wrote[..b.wrote.len().min(6)], at));
                break;
            }
        }
    }
    std::panic::set_hook(quiet);
    score.check(
        &format!("partitions: {} drives ({} blank, {} GPT, {} MBR, {} Apple's) told of as in Rust, and {} changes written the same, in the same order, byte for byte ({} the Rust stopped the program on)", rounds, kinds[0], kinds[1] + kinds[2], kinds[3], kinds[4], changes, stopped),
        wrong.is_empty(),
        || format!("{} otherwise; {}", wrong.len(), wrong.iter().take(4).cloned().collect::<Vec<_>>().join("\n")),
    );
}
