//! More of FAT's and exFAT's file systems in Bravo held to the Rust they were (`fatcheck.rs`
//! has the first of it): volumes of every shape cards and sticks come in (sectors of 512 to 4096
//! bytes, clusters of 512 bytes to 128 KB, one FAT or two, exFAT's map and table of capitals in
//! pieces, tables of every kind and none), their free space scattered so that nothing new
//! lies in a row; filled to the brim; damaged and written to all the same; drives with sectors
//! that can't be read any more; the look at exFAT's health and what it puts right; and a file
//! written over where it lies. Every answer, every byte, and every change to the drive in
//! the same order.

use crate::fatcheck::{changes, damage_exfat_names, exfat_root, hash, note_finished, note_written, same_changes, same_logs, sectors_written, some_name, step_begins, fat_volume, survey_new, survey_old, within, Mem};
use crate::fsshim::{BlockDev, DirEntry, FsError};
use crate::six::Dice;
use crate::Score;

// ---- volumes of every shape --------------------------------------------------------------------

fn put(d: &mut [u8], at: usize, v: u64, n: usize) {
    d[at..at + n].copy_from_slice(&v.to_le_bytes()[..n]);
}

/// A FAT volume of any shape a card or a stick may have, some of its clusters marked bad or in
/// use here and there (`scatter`), so that a file's lie apart.
fn fat_any(d: &mut Dice) -> (String, Mem) {
    let kind = [12u32, 16, 32][d.below(3) as usize];
    let bps = [512usize, 512, 1024, 2048, 4096][d.below(5) as usize];
    // (Few clusters, which fill up, as often as many.)
    let few = d.below(2) == 0;
    let clusters = match kind {
        12 => 60 + d.below(if few { 300 } else { 4000 }) as u32,
        16 => 4085 + d.below(3000) as u32,
        _ => 100 + d.below(if few { 400 } else { 6000 }) as u32,
    };
    let mut spc = 1usize << d.below(7);
    while spc > 1 && (spc * bps > 32768 || spc * bps * clusters as usize > 16 << 20) {
        spc /= 2;
    }
    let fats = 1 + (d.below(4) != 0) as usize;
    let reserved = if kind == 32 { 32 } else { [1usize, 4, 9][d.below(3) as usize] };
    let names = if kind == 32 { 0 } else { [16usize, 112, 224, 512][d.below(4) as usize].max(bps / 32) };
    let root_sectors = (names * 32).div_ceil(bps);
    let entry = |c: usize| match kind {
        12 => c + c / 2,
        16 => c * 2,
        _ => c * 4,
    };
    let fat_size = (entry(clusters as usize + 2) + 4).div_ceil(bps) + d.below(3) as usize;
    let total = reserved + fats * fat_size + root_sectors + clusters as usize * spc + d.below(spc as u64) as usize;
    let mut data = vec![0u8; total * bps];
    data[..3].copy_from_slice(&[0xEB, 0x58, 0x90]);
    data[3..11].copy_from_slice(b"mkfs.fat");
    put(&mut data, 11, bps as u64, 2);
    data[13] = spc as u8;
    put(&mut data, 14, reserved as u64, 2);
    data[16] = fats as u8;
    put(&mut data, 17, names as u64, 2);
    if total < 65536 && kind != 32 {
        put(&mut data, 19, total as u64, 2);
    } else {
        put(&mut data, 32, total as u64, 4);
    }
    data[21] = 0xF8;
    let info = [1u64, 1, 0, 6][d.below(4) as usize];
    if kind == 32 {
        put(&mut data, 36, fat_size as u64, 4);
        put(&mut data, 44, 2, 4);
        put(&mut data, 48, info, 2);
        data[71..82].copy_from_slice(b"ANY SHAPE  ");
        if info == 1 {
            put(&mut data, bps, if d.below(5) == 0 { 0x1234 } else { 0x4161_5252 }, 4);
            put(&mut data, bps + 488, 77, 4);
            put(&mut data, bps + 492, 5, 4);
        }
    } else {
        put(&mut data, 22, fat_size as u64, 2);
        data[43..54].copy_from_slice(b"ANY SHAPE  ");
    }
    data[510] = 0x55;
    data[511] = 0xAA;
    // The FAT: the media's two entries, the root folder's cluster (FAT32), and the scattered ones.
    let mut says: Vec<(usize, u64)> = vec![(0, 0x0FFF_FFF8), (1, 0x0FFF_FFFF)];
    if kind == 32 {
        says.push((2, 0x0FFF_FFFF));
    }
    let scatter = [0u64, 0, 3, 6, 9][d.below(5) as usize];
    for c in 3..clusters as usize + 2 {
        if d.below(10) < scatter {
            says.push((c, if d.below(2) == 0 { 0x0FFF_FFF7 } else { 0x0FFF_FFFF }));
        }
    }
    for f in 0..fats {
        let base = (reserved + f * fat_size) * bps;
        for &(c, v) in &says {
            let at = base + entry(c);
            match kind {
                32 => put(&mut data, at, v, 4),
                16 => put(&mut data, at, v & 0xFFFF, 2),
                _ => {
                    let had = u16::from_le_bytes([data[at], data[at + 1]]);
                    let v = (v & 0xFFF) as u16;
                    put(&mut data, at, if c % 2 == 1 { had & 0x000F | v << 4 } else { had & 0xF000 | v } as u64, 2);
                }
            }
        }
    }
    let bs = if bps == 4096 && d.below(2) == 0 { 4096 } else { 512 };
    (format!("FAT{} with {} clusters of {} bytes, sectors of {}, {} FAT{}, {} names in its root, a tenth x{} scattered", kind, clusters, spc * bps, bps, fats, if fats == 1 { "" } else { "s" }, names, scatter), Mem { data, bs })
}

/// A table of small letters to capitals as other makers write one, packed (FFFF and a count for
/// letters that stay themselves): a-z, Latin's accents, Greek, Cyrillic, and letters more than
/// one of which become the same.
fn some_capitals(d: &mut Dice) -> Vec<u8> {
    let mut to: Vec<u16> = (0..=0xFFFFu16).collect();
    let run = |to: &mut Vec<u16>, a: u16, z: u16, less: u16| (a..=z).for_each(|c| to[c as usize] = c - less);
    run(&mut to, 0x61, 0x7A, 0x20);
    run(&mut to, 0xE0, 0xF6, 0x20);
    run(&mut to, 0xF8, 0xFE, 0x20);
    run(&mut to, 0x3B1, 0x3C9, 0x20);
    run(&mut to, 0x430, 0x44F, 0x20);
    to[0x131] = 0x49;
    to[0x17F] = 0x53;
    to[0xB5] = 0x39C;
    to[0xFF] = 0x178;
    if d.below(3) == 0 {
        // (Three letters that become one, and a capital that's something else's small letter.)
        for c in [0x100u16, 0x101, 0x102] {
            to[c as usize] = 0x100;
        }
        to[0x51] = 0x71;
    }
    let mut out = Vec::new();
    let mut k = 0usize;
    while k < 65536 {
        let same = (k..65536).take_while(|&c| to[c] == c as u16).count();
        if same > 2 {
            let n = same.min(0xFFFF);
            out.extend([0xFFFFu16, n as u16].iter().flat_map(|u| u.to_le_bytes()));
            k += n;
        } else {
            out.extend(to[k].to_le_bytes());
            k += 1;
        }
    }
    // (All of it, not packed, as some have it.)
    if d.below(4) == 0 {
        return to.iter().flat_map(|u| u.to_le_bytes()).collect();
    }
    out
}

/// An exFAT volume of any shape: sectors of 512 or 4096 bytes, clusters of 512 bytes to 128 KB;
/// its map of what's in use and its root folder in a row or in pieces; a table of capitals
/// of any kind, or none; bits past the map's end set; and some of its space marked in use
/// (`scatter`), so that what's added lies in pieces.
fn exfat_any(d: &mut Dice) -> (String, Mem) {
    let sector = [9u32, 9, 9, 12][d.below(4) as usize];
    let unit_shift = (sector + d.below(9) as u32).min(17);
    let (ss, unit) = (1usize << sector, 1usize << unit_shift);
    let few = d.below(2) == 0;
    let clusters = (24 + d.below(if few { 200 } else { 5000 }) as usize).min((12 << 20) / unit).max(24);
    let table: Vec<u8> = match d.below(6) {
        0 | 1 => (0..128u16).flat_map(|c| if (97..123).contains(&c) { c - 32 } else { c }.to_le_bytes()).collect(),
        2 => crate::host_parts::ask_values("exfat", "upcase_table", Vec::new()).map_or(Vec::new(), |v| v.into_bytes()),
        3 => Vec::new(),
        _ => some_capitals(d),
    };
    // (No more than a third of the volume for it.)
    let table = if table.len().div_ceil(unit) > clusters / 3 { Vec::new() } else { table };
    let map_long = clusters.div_ceil(8);
    let fat_at = 24 + d.below(6) as usize * 8;
    let fat_size = ((clusters + 2) * 4).div_ceil(ss) + d.below(3) as usize;
    let heap = fat_at + fat_size + d.below(20) as usize;
    let sectors = heap + clusters * (unit / ss) + d.below(5) as usize;
    let mut data = vec![0u8; sectors * ss];
    let place = |c: usize| heap * ss + (c - 2) * unit;
    // Where the volume's own things go: one after another, or here and there.
    let apart = d.below(3) == 0;
    let mut used: Vec<usize> = Vec::new();
    let mut next = 2usize;
    let mut take = |n: usize, d: &mut Dice, used: &mut Vec<usize>| -> Vec<usize> {
        let mut v: Vec<usize> = Vec::new();
        for _ in 0..n {
            if apart && next + 40 < clusters {
                next += d.below(2) as usize;
            }
            v.push(next);
            next += 1;
        }
        if apart && v.len() > 1 && d.below(2) == 0 {
            v.reverse();
        }
        used.extend(&v);
        v
    };
    let map_in = take(map_long.div_ceil(unit), d, &mut used);
    let table_in = take(table.len().div_ceil(unit), d, &mut used);
    let root_in = take(1 + (d.below(3) == 0) as usize, d, &mut used);
    let says = |chain: &[usize], data: &mut Vec<u8>| {
        for (k, &c) in chain.iter().enumerate() {
            put(data, fat_at * ss + c * 4, chain.get(k + 1).map_or(0xFFFF_FFFF, |&n| n as u64), 4);
        }
    };
    put(&mut data, fat_at * ss, 0xFFFF_FFF8, 4);
    put(&mut data, fat_at * ss + 4, 0xFFFF_FFFF, 4);
    says(&map_in, &mut data);
    says(&table_in, &mut data);
    says(&root_in, &mut data);
    for (k, piece) in table.chunks(unit).enumerate() {
        data[place(table_in[k])..place(table_in[k]) + piece.len()].copy_from_slice(piece);
    }
    // The map: what the volume uses itself, the scattered ones, and bits that say nothing.
    let mut map = vec![0u8; map_long];
    // (One by one, or in rows: `scatter` 10.)
    let scatter = [0u64, 0, 2, 5, 8, 10, 10][d.below(7) as usize];
    let (mut left, mut taken) = (0u64, false);
    for c in 0..clusters {
        if left == 0 {
            taken = !taken;
            left = 1 + d.below(if taken { 40 } else { 12 });
        }
        left -= 1;
        if used.contains(&(c + 2)) || if scatter == 10 { taken } else { d.below(10) < scatter } {
            map[c / 8] |= 1 << (c % 8);
        }
    }
    if clusters % 8 != 0 && d.below(2) == 0 {
        map[map_long - 1] |= !0u8 << (clusters % 8);
    }
    for (k, piece) in map.chunks(unit).enumerate() {
        data[place(map_in[k])..place(map_in[k]) + piece.len()].copy_from_slice(piece);
    }
    // The root folder: a label, maybe a second map that isn't the one in use, the map, the table.
    let mut root: Vec<[u8; 32]> = Vec::new();
    if d.below(3) != 0 {
        let mut e = [0u8; 32];
        e[0] = 0x83;
        e[1] = 4;
        for (k, u) in "Any★".encode_utf16().enumerate() {
            put(&mut e, 2 + 2 * k, u as u64, 2);
        }
        root.push(e);
    }
    let system = |what: u8, flag: u8, first: usize, long: usize, sum: u64| {
        let mut e = [0u8; 32];
        e[0] = what;
        e[1] = flag;
        put(&mut e, 4, sum, 4);
        put(&mut e, 20, first as u64, 4);
        put(&mut e, 24, long as u64, 8);
        e
    };
    // (The second is said to be nowhere: it can come before the one in use, or after it.)
    let second = d.below(6);
    if second == 0 {
        root.push(system(0x81, 1, 5, 12345, 0));
    }
    root.push(system(0x81, 0, map_in[0], map_long + [0, 0, 3][d.below(3) as usize].min(map_in.len() * unit - map_long), 0));
    if second == 1 {
        root.push(system(0x81, 1, 5, 12345, 0));
    }
    if !table.is_empty() {
        let sum = table.iter().fold(0u32, |s, &b| s.rotate_right(1).wrapping_add(b as u32));
        root.push(system(0x82, 0, table_in[0], table.len(), sum as u64));
    }
    if d.below(3) == 0 {
        root.push(system(0xA0, 0, 0, 0, 0));
    }
    for (k, e) in root.iter().enumerate() {
        data[place(root_in[0]) + 32 * k..place(root_in[0]) + 32 * k + 32].copy_from_slice(e);
    }
    data[..3].copy_from_slice(&[0xEB, 0x76, 0x90]);
    data[3..11].copy_from_slice(b"EXFAT   ");
    put(&mut data, 72, sectors as u64, 8);
    put(&mut data, 80, fat_at as u64, 4);
    put(&mut data, 84, fat_size as u64, 4);
    put(&mut data, 88, heap as u64, 4);
    put(&mut data, 92, clusters as u64, 4);
    put(&mut data, 96, root_in[0] as u64, 4);
    put(&mut data, 104, 0x100, 2);
    data[108] = sector as u8;
    data[109] = (unit_shift - sector) as u8;
    data[110] = 1;
    data[510] = 0x55;
    data[511] = 0xAA;
    let what = format!(
        "exFAT with {} clusters of {} bytes, sectors of {}, its own things {}, a table of {} bytes, a tenth x{} scattered",
        clusters,
        unit,
        ss,
        if apart { "in pieces" } else { "in a row" },
        table.len(),
        scatter
    );
    (what, Mem { data, bs: ss })
}

// ---- everything that's done to them ----------------------------------------------------------------

/// A name: mostly as people give them; now and then one with a letter a name can't have, or
/// about as long as a name may be (255 bytes on FAT, 255 letters on exFAT).
fn a_name(d: &mut Dice) -> String {
    match d.below(14) {
        0 => {
            let bad = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'][d.below(9) as usize];
            let mut n: Vec<char> = "a name with it in".chars().collect();
            let at = d.below(n.len() as u64 + 1) as usize;
            n.insert(at, bad);
            n.into_iter().collect()
        }
        1 => {
            let n = 254 + d.below(3) as usize;
            let c = ['n', 'é', '日', '😀'][d.below(4) as usize];
            // (So many letters of it, or bytes.)
            let each = if d.below(2) == 0 { c.len_utf8() } else { c.len_utf16() };
            let mut s: String = std::iter::repeat_n(c, n / each).collect();
            s.extend(std::iter::repeat_n('x', n % each));
            s
        }
        _ => some_name(d),
    }
}

/// Bytes for a file: lengths about the edges of clusters of `unit` bytes.
fn sized(d: &mut Dice, unit: usize) -> Vec<u8> {
    let n = match d.below(9) {
        0 => 0,
        1 => 1,
        2 => unit - 1,
        3 => unit,
        4 => unit + 1,
        5 => 3 * unit + 7,
        6 => 20 * unit,
        7 => d.below(40 * unit as u64) as usize,
        _ => d.below(5000) as usize,
    }
    .min(400_000);
    let seed = d.next();
    (0..n).map(|i| (seed.wrapping_add(i as u64 * 131) >> 5) as u8).collect()
}

macro_rules! fat_all {
    ($m:ident, $dev:expr, $d:expr) => {{
        use crate::$m::fat::Fat;
        let mut dev = $dev;
        let mut d = $d;
        let mut log: Vec<String> = Vec::new();
        let mut boot = vec![0u8; 4096];
        let _ = dev.read_blocks(0, &mut boot);
        if let Some((mut fs, mut io, label, size)) = Fat::mount(&mut dev, 0, &boot) {
            let unit = u16::from_le_bytes([boot[11], boot[12]]) as usize * boot[13] as usize;
            log.push(format!("{:?} {:?} {}", fs.kind(), label, size));
            let root = DirEntry::dir(String::new(), fs.root_cluster());
            let mut dirs = vec![root];
            let mut files: Vec<(usize, DirEntry)> = Vec::new();
            for _ in 0..24 + d.below(20) {
                let p = d.below(dirs.len() as u64) as usize;
                let parent = dirs[p].clone();
                step_begins(log.len());
                log.push(match d.below(12) {
                    0 | 1 | 2 => {
                        let (name, bytes) = (a_name(&mut d), sized(&mut d, unit));
                        let r = fs.create(&mut io, &mut dev, &parent, &name, Some(&bytes));
                        if let Ok(e) = &r {
                            files.push((p, e.clone()));
                        }
                        format!("create {:?} {} bytes: {:?}", name, bytes.len(), r)
                    }
                    3 => {
                        let name = a_name(&mut d);
                        let r = fs.create(&mut io, &mut dev, &parent, &name, None);
                        if let Ok(e) = &r {
                            dirs.push(e.clone());
                        }
                        format!("folder {:?}: {:?}", name, r)
                    }
                    4 => {
                        let mut said = String::new();
                        for k in 0..10 + d.below(50) {
                            let name = format!("{} {}", a_name(&mut d), k);
                            let r = fs.create(&mut io, &mut dev, &parent, &name, Some(&[k as u8]));
                            said += &format!("{:?};", r.as_ref().map(|e| e.first_cluster));
                            if let Ok(e) = r {
                                files.push((p, e));
                            }
                        }
                        format!("filled: {}", said)
                    }
                    5 | 6 if !files.is_empty() => {
                        let (at, e) = files.remove(d.below(files.len() as u64) as usize);
                        format!("delete {:?}: {:?}", e.name, fs.delete_file(&mut io, &mut dev, &dirs[at].clone(), &e.name))
                    }
                    7 if !files.is_empty() => {
                        let (at, target) = files[d.below(files.len() as u64) as usize].clone();
                        let source = format!("new {}", d.below(1000));
                        let made = fs.create(&mut io, &mut dev, &dirs[at].clone(), &source, Some(&sized(&mut d, unit)));
                        let r = fs.swap_in(&mut io, &mut dev, &dirs[at].clone(), &target.name, if d.below(8) == 0 { "nothing of the name" } else { &source });
                        format!("swap: {:?} {:?}", made.map(|e| e.first_cluster), r)
                    }
                    8 => format!("free {:?}", fs.count_free(&mut io, &mut dev)),
                    9 if !files.is_empty() => {
                        let (_, e) = &files[d.below(files.len() as u64) as usize];
                        let at = d.below(e.size + 2);
                        format!("read {:?} {:?} {:?}", e.name, fs.read_file(&mut io, &mut dev, e).map(|b| hash(&b)), fs.read_part(&mut io, &mut dev, e, at, unit + 3).map(|b| hash(&b)))
                    }
                    10 => {
                        // As long as what's free, or a cluster less, or more.
                        let free = fs.count_free(&mut io, &mut dev).unwrap_or(0) as i64;
                        let n = (free + [-(unit as i64), 0, 1][d.below(3) as usize]).max(0) as usize;
                        let r = fs.create(&mut io, &mut dev, &parent, "to the brim", Some(&vec![0x5A; n]));
                        if let (Ok(e), true) = (&r, d.below(3) != 0) {
                            let _ = fs.delete_file(&mut io, &mut dev, &parent, &e.name);
                        }
                        format!("{} bytes with {} free: {:?}", n, free, r)
                    }
                    _ => {
                        let name = if d.below(3) == 0 { dirs[d.below(dirs.len() as u64) as usize].name.clone() } else { a_name(&mut d) };
                        format!("delete {:?}, maybe there: {:?}", name, fs.delete_file(&mut io, &mut dev, &parent, &name))
                    }
                });
            }
            log.push(format!("free {:?}", fs.count_free(&mut io, &mut dev)));
            for dir in &dirs {
                log.push(format!("{:?}", fs.list(&mut io, &mut dev, dir)));
            }
        } else {
            log.push(String::from("didn't mount"));
        }
        (log, dev)
    }};
}

macro_rules! exfat_all {
    ($m:ident, $dev:expr, $d:expr, $repairs:expr) => {{
        use crate::$m::exfat::ExFat;
        let mut dev = $dev;
        let mut d = $d;
        let mut log: Vec<String> = Vec::new();
        let mut boot = vec![0u8; 4096];
        let _ = dev.read_blocks(0, &mut boot);
        if let Some((mut fs, mut io, label, size)) = ExFat::mount(&mut dev, 0, &boot) {
            let unit = fs.cluster_bytes() as usize;
            log.push(format!("{:?} {} {}", label, size, unit));
            log.push(format!("writes: {:?}, {} free", fs.enable_writes(&mut io, &mut dev), fs.free_bytes()));
            if $repairs {
                log.push(format!("health: {:?}", fs.check(&mut io, &mut dev, false)));
            }
            let root = DirEntry::dir(String::new(), fs.root_cluster());
            let mut dirs = vec![root.clone()];
            let mut files: Vec<(usize, DirEntry)> = Vec::new();
            // (What's there already is changed too.)
            for e in fs.list(&mut io, &mut dev, &root).unwrap_or_default() {
                if e.is_dir {
                    dirs.push(e);
                } else {
                    files.push((0, e));
                }
            }
            for _ in 0..24 + d.below(24) {
                let p = d.below(dirs.len() as u64) as usize;
                let parent = dirs[p].clone();
                step_begins(log.len());
                log.push(match d.below(18) {
                    0 | 1 | 2 => {
                        let (name, bytes) = (a_name(&mut d), sized(&mut d, unit));
                        let r = fs.create(&mut io, &mut dev, &parent, &name, Some(&bytes));
                        if let Ok(e) = &r {
                            files.push((p, e.clone()));
                        }
                        format!("create {:?} {} bytes: {:?}", name, bytes.len(), r)
                    }
                    3 => {
                        let name = a_name(&mut d);
                        let r = fs.create(&mut io, &mut dev, &parent, &name, None);
                        if let Ok(e) = &r {
                            dirs.push(e.clone());
                        }
                        format!("folder {:?}: {:?}", name, r)
                    }
                    4 | 5 => {
                        let mut said = String::new();
                        for k in 0..10 + d.below(60) {
                            let name = format!("{} {}", a_name(&mut d), k);
                            let r = fs.create(&mut io, &mut dev, &parent, &name, Some(&[k as u8; 3]));
                            said += &format!("{:?};", r.as_ref().map(|e| (e.first_cluster, e.loc.clone())));
                            if let Ok(e) = r {
                                files.push((p, e));
                            }
                        }
                        format!("filled: {}", said)
                    }
                    6 => {
                        // Two at once, a piece of each in turn; each finished or given up.
                        let step = unit.max(8192);
                        let mut going = Vec::new();
                        let mut said = String::new();
                        for k in 0..1 + d.below(2) {
                            let bytes = sized(&mut d, unit);
                            match fs.begin(&mut io, &mut dev, &parent, &format!("in pieces {} {}", d.below(1000), k), bytes.len() as u64) {
                                Ok(p) => going.push((p, bytes)),
                                Err(e) => said += &format!("{:?};", e),
                            }
                        }
                        for at in (0..400_000).step_by(step) {
                            for (p, bytes) in &going {
                                if at < bytes.len() {
                                    said += &format!("{:?};", fs.write_part(&mut io, &mut dev, p, at as u64, &bytes[at..(at + step).min(bytes.len())]));
                                }
                            }
                        }
                        for (pending, _) in going {
                            if d.below(3) == 0 {
                                said += &format!("given up {:?};", fs.abort(&mut io, &mut dev, pending));
                            } else {
                                let r = fs.finish(&mut io, &mut dev, pending);
                                said += &format!("finished {:?};", r);
                                if let Ok(e) = r {
                                    files.push((p, e));
                                }
                            }
                        }
                        said
                    }
                    7 | 8 if !files.is_empty() => {
                        let k = d.below(files.len() as u64) as usize;
                        let e = files[k].1.clone();
                        let to = d.below(dirs.len() as u64) as usize;
                        let name = match d.below(4) {
                            0 => e.name.to_uppercase(),
                            1 => e.name.clone(),
                            _ => a_name(&mut d),
                        };
                        let r = fs.relink(&mut io, &mut dev, &e, &dirs[to].clone(), &name);
                        if let Ok(moved) = &r {
                            files[k] = (to, moved.clone());
                        }
                        format!("relink {:?} as {:?}: {:?}", e.name, name, r)
                    }
                    9 | 10 if !files.is_empty() => {
                        let (_, e) = files.remove(d.below(files.len() as u64) as usize);
                        format!("delete {:?}: {:?}", e.name, fs.delete(&mut io, &mut dev, &e))
                    }
                    11 if dirs.len() > 1 => {
                        // A folder, by itself (it may have things in it) or with all that's in it.
                        let k = 1 + d.below(dirs.len() as u64 - 1) as usize;
                        let all = d.below(3) == 0;
                        let e = dirs[k].clone();
                        let r = if all { fs.delete_tree(&mut io, &mut dev, &e) } else { fs.delete(&mut io, &mut dev, &e) };
                        if r.is_ok() {
                            dirs.remove(k);
                            files.retain(|(at, _)| *at != k);
                            files.iter_mut().filter(|f| f.0 > k).for_each(|f| f.0 -= 1);
                        }
                        format!("delete folder {:?} (all: {}): {:?}", e.name, all, r)
                    }
                    12 if $repairs => format!("health: {:?}", fs.check(&mut io, &mut dev, false)),
                    13 if $repairs => format!("put right: {:?}, {} free", fs.check(&mut io, &mut dev, true), fs.free_bytes()),
                    14 | 15 if !files.is_empty() => {
                        // Written over where it lies: whole clusters of it, or what can't be.
                        // (Never with nothing: the Rust then wiped a cluster of a file in
                        // pieces. `by_itself` has the part leave it alone.)
                        let e = files[d.below(files.len() as u64) as usize].1.clone();
                        let many = e.size.div_ceil(unit as u64);
                        let from = d.below(many + 2);
                        let n = (d.below((many.saturating_sub(from) + 1).min(300_000 / unit as u64 + 2)) + (d.below(9) == 0) as u64).max(1);
                        let odd = if d.below(9) == 0 { 1 } else { 0 };
                        let bytes: Vec<u8> = (0..n as usize * unit + odd).map(|i| (i / 7) as u8 ^ 0xA5).collect();
                        let r = fs.overwrite_part(&mut io, &mut dev, &e, from * unit as u64, &bytes);
                        format!("over {:?} from cluster {} for {}: {:?}, then {:?}", e.name, from, bytes.len(), r, fs.read_part(&mut io, &mut dev, &e, from * unit as u64, 5000).map(|b| hash(&b)))
                    }
                    16 => {
                        let n = (fs.free_bytes() as i64 + [-(unit as i64), 0, 1][d.below(3) as usize]).max(0) as usize;
                        let r = fs.create(&mut io, &mut dev, &parent, "to the brim", Some(&vec![0x5A; n]));
                        if let (Ok(e), true) = (&r, d.below(3) != 0) {
                            let _ = fs.delete(&mut io, &mut dev, e);
                        }
                        format!("{} bytes, then {} free: {:?}", n, fs.free_bytes(), r)
                    }
                    _ if !files.is_empty() => {
                        let e = files[d.below(files.len() as u64) as usize].1.clone();
                        let at = d.below(e.size.min(1 << 40) + 2);
                        format!("read {:?} {:?} {:?}", e.name, if e.size < 4 << 20 { fs.read_file(&mut io, &mut dev, &e).map(|b| hash(&b)) } else { Ok(0) }, fs.read_part(&mut io, &mut dev, &e, at, unit + 3).map(|b| hash(&b)))
                    }
                    _ => String::from("nothing"),
                });
            }
            log.push(format!("{} free", fs.free_bytes()));
            for dir in &dirs {
                log.push(format!("{:?}", fs.list(&mut io, &mut dev, dir)));
            }
            if $repairs {
                log.push(format!("health: {:?}", fs.check(&mut io, &mut dev, true)));
                log.push(format!("and after: {:?}, {} free", fs.check(&mut io, &mut dev, false), fs.free_bytes()));
            }
        } else {
            log.push(String::from("didn't mount"));
        }
        (log, dev)
    }};
}

// ---- damage ------------------------------------------------------------------------------------------

/// An exFAT volume hurt where its health is looked at: bits of its map turned over; files said to
/// begin where others do, or nowhere, to be longer than they are, or in a row when they aren't
/// (and the other way); a chain cut short, sent elsewhere or round to itself. (No length past
/// four times the volume's: the Rust would have gone round a chain for as long as it said.)
fn hurt(m: &mut Mem, d: &mut Dice) -> usize {
    let r32 = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize;
    let (ss, unit) = (1usize << m.data[108], 1usize << (m.data[108] + m.data[109]));
    let (fat_at, heap, clusters, root) = (r32(&m.data, 80) * ss, r32(&m.data, 88) * ss, r32(&m.data, 92), r32(&m.data, 96));
    let place = |c: usize| heap + (c - 2) * unit;
    let mut done = 0;
    // The map's first cluster, where its bits are.
    if let Some(e) = (0..unit / 32).map(|k| place(root) + 32 * k).find(|&e| m.data[e] == 0x81 && m.data[e + 1] & 1 == 0) {
        let at = place(r32(&m.data, e + 20));
        for _ in 0..d.below(12) {
            let c = d.below(clusters.min(unit * 8) as u64) as usize;
            m.data[at + c / 8] ^= 1 << (c % 8);
            done += 1;
        }
    }
    let there = exfat_root(m);
    for e in &there {
        if e.loc.len() < 2 || d.below(3) != 0 {
            continue;
        }
        let s = e.loc[1] as usize;
        match d.below(6) {
            0 => {
                let other = there[d.below(there.len() as u64) as usize].first_cluster;
                put(&mut m.data, s + 20, other as u64, 4);
            }
            1 => put(&mut m.data, s + 20, [0, 1, clusters as u64 + 2, u32::MAX as u64, clusters as u64 + 1][d.below(5) as usize], 4),
            2 => {
                let long = d.below(4 * (clusters * unit) as u64);
                put(&mut m.data, s + 8, long, 8);
                put(&mut m.data, s + 24, long, 8);
            }
            3 => m.data[s + 1] ^= 2,
            _ => {
                let c = e.first_cluster as usize + d.below(3) as usize;
                if (2..clusters + 2).contains(&c) {
                    let says = [0u64, 1, e.first_cluster as u64, 2 + d.below(clusters as u64), 0xFFFF_FFFF][d.below(5) as usize];
                    put(&mut m.data, fat_at + 4 * c, says, 4);
                }
            }
        }
        done += 1;
    }
    done
}

/// A FAT volume hurt in its FAT and its root folder: entries that say anything, records' bytes
/// changed, files said to be a little shorter or longer than their clusters go. (The Rust went no
/// further along a chain than a volume is long.)
fn hurt_fat(m: &mut Mem, d: &mut Dice) -> usize {
    let word = |b: &[u8], at: usize| u16::from_le_bytes([b[at], b[at + 1]]) as usize;
    let bps = word(&m.data, 11);
    let reserved = word(&m.data, 14) * bps;
    let mut many = 1 + d.below(12) as usize;
    // (The root folder's first records: of its own place, or the cluster after the FATs.)
    let fat_size = if word(&m.data, 22) != 0 { word(&m.data, 22) } else { word(&m.data, 36) };
    let root = reserved + m.data[16] as usize * fat_size * bps;
    let unit = bps * m.data[13] as usize;
    for k in 0..(unit / 32).min(200) {
        let e = root + 32 * k;
        if e + 32 <= m.data.len() && m.data[e] > 32 && m.data[e] != 0xE5 && m.data[e + 11] == 0x20 && d.below(3) == 0 {
            let size = u32::from_le_bytes([m.data[e + 28], m.data[e + 29], m.data[e + 30], m.data[e + 31]]) as i64;
            let size = size + [-1i64, 1, -2, 2, -3][d.below(5) as usize] * unit as i64 + d.below(3) as i64 - 1;
            put(&mut m.data, e + 28, size.max(0) as u64, 4);
            many += 1;
        }
    }
    for _ in 0..1 + d.below(12) {
        let near = if d.below(2) == 0 { 2000 } else { 40_000 };
        let at = reserved + d.below(near.min((m.data.len() - reserved) as u64)) as usize;
        m.data[at] = match d.below(4) {
            0 => m.data[at] ^ (1 << d.below(8)),
            1 => 0,
            2 => 0xFF,
            _ => d.next() as u8,
        };
    }
    many
}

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
    fn write_blocks(&mut self, lba: u64, buf: &[u8]) -> Result<(), FsError> {
        self.drive.write_blocks(lba, buf)
    }
}

/// What was made of a worn drive by both readers. The part reads all that the Rust could; and it
/// may read more (it asks only for the sectors that what's wanted is in, where the Rust read
/// whole clusters, and the FAT by the volume's own sectors, up to eight of the drive's), but
/// then nothing that wasn't there before the drive wore. How many things more it read.
fn worn(name: &str, m: &mut Mem, bad: Vec<u64>, was: &str) -> Result<usize, String> {
    let old = survey_old(&mut Worn { drive: m, bad: bad.clone() }, 0);
    let new = survey_new(&mut Worn { drive: m, bad: bad.clone() }, 0);
    // (Each thing said, with the file it's said of.)
    fn said(s: &str) -> Vec<(&str, &str)> {
        let mut of = "";
        s.lines()
            .map(|l| {
                if !l.starts_with("  ") {
                    of = "";
                }
                let r = (of, l);
                if l.starts_with("DirEntry") {
                    of = l;
                }
                r
            })
            .collect()
    }
    let could = |l: &str| !l.ends_with(": Io");
    let set = |s: &[(&str, &str)]| s.iter().filter(|x| could(x.1)).map(|x| (x.0.to_string(), x.1.to_string())).collect::<std::collections::HashSet<_>>();
    let (o, n, w) = (said(&old), said(&new), said(was));
    let (had, has, were) = (set(&o), set(&n), set(&w));
    if let Some((of, l)) = had.iter().find(|x| !has.contains(*x)) {
        return Err(format!("{} with sectors {:?} gone: the Rust could say this, and the part doesn't: {} {}", name, bad, of, l));
    }
    if let Some((of, l)) = has.iter().find(|x| !had.contains(*x) && !were.contains(*x)) {
        return Err(format!("{} with sectors {:?} gone: the part says this, which neither the Rust did nor was so before: {} {}", name, bad, of, l));
    }
    Ok(has.len() - had.len())
}

/// A FAT12 volume with one file through nearly all of it, so that its chain's entries are in every
/// sector of the FAT and over the edges between them (a FAT12 entry is a byte and a half), on a
/// drive that can't read a sector somewhere after the FAT: the part, which reads the FAT many
/// sectors at a time, must find its way with less. The file and the free space, each way.
fn worn_fat12() -> Result<usize, String> {
    let mut tried = 0;
    let mut d = Dice(0xfa712);
    let mut volumes = 0;
    while volumes < 6 {
        let (what, mut m) = fat_any(&mut d);
        if !what.starts_with("FAT12 with 3") || m.bs != 512 {
            continue;
        }
        volumes += 1;
        let mut boot = vec![0u8; 4096];
        let _ = m.read_blocks(0, &mut boot);
        let word = |at: usize| u16::from_le_bytes([boot[at], boot[at + 1]]) as usize;
        let (bps, unit) = (word(11), word(11) * boot[13] as usize);
        // (After the FATs and the root folder.)
        let after = (word(14) + boot[16] as usize * word(22) + (word(17) * 32).div_ceil(bps)) * bps / 512;
        macro_rules! look {
            ($m:ident, $dev:expr, $put:expr) => {{
                use crate::$m::fat::Fat;
                let mut dev = $dev;
                match Fat::mount(&mut dev, 0, &boot) {
                    None => String::from("doesn't mount"),
                    Some((mut fs, mut io, _, _)) => {
                        let root = DirEntry::dir(String::new(), fs.root_cluster());
                        if $put {
                            let free = fs.count_free(&mut io, &mut dev).unwrap_or(0) as usize;
                            let bytes: Vec<u8> = (0..free.saturating_sub(unit)).map(|i| (i / unit * 7 + i % 251) as u8).collect();
                            let _ = fs.create(&mut io, &mut dev, &root, "nearly all.bin", Some(&bytes));
                        }
                        let e = fs.list(&mut io, &mut dev, &root).map(|l| l.into_iter().find(|e| e.name == "nearly all.bin"));
                        let e = match e {
                            Ok(Some(e)) => e,
                            other => return Err(format!("{}: {:?}", what, other.map(|_| ()))),
                        };
                        format!("{:?}, {:?} free", fs.read_part(&mut io, &mut dev, &e, e.size - 100, 100).map(|b| hash(&b)), fs.count_free(&mut io, &mut dev))
                    }
                }
            }};
        }
        look!(fs_old, Worn { drive: &mut m, bad: Vec::new() }, true);
        for k in 0..12u64 {
            let bad = vec![after as u64 + k * 5];
            let a = look!(fs_old, Worn { drive: &mut m, bad: bad.clone() }, false);
            let b = look!(fs_new, Worn { drive: &mut m, bad: bad.clone() }, false);
            tried += 1;
            if a != b {
                return Err(format!("{} with sector {} gone: Rust {}, Bravo {}", what, bad[0], a, b));
            }
        }
    }
    Ok(tried)
}

/// Volumes the part has written all over, by the checkers Linux has for them (`fsck.fat`,
/// `fsck.exfat`), where they're on this computer: how many it found nothing wrong with, and
/// what it said of the first it did.
fn by_linux() -> (usize, Option<String>) {
    let mut d = Dice(0x11_ab);
    let mut clean = 0;
    for k in 0..16u32 {
        let exfat = k % 4 == 3;
        let checker = ["/usr/sbin/", "/sbin/"].into_iter().map(|p| format!("{}{}", p, if exfat { "fsck.exfat" } else { "fsck.fat" })).find(|p| std::path::Path::new(p).exists());
        let Some(checker) = checker else { continue };
        let base = if exfat {
            let mut m = Mem { data: vec![0u8; 24 << 20], bs: 512 };
            if crate::fs_new::exfat::format(&mut m, 0, (24 << 20) / 512, "For Linux", k).is_err() {
                return (clean, Some(String::from("a volume that isn't formatted")));
            }
            m
        } else {
            // (Its name the same in both the places a FAT volume keeps one: the checker minds.)
            let mut m = fat_volume([12, 16, 32][k as usize % 4], &mut d);
            let word = |at: usize| u16::from_le_bytes([m.data[at], m.data[at + 1]]) as usize;
            let fat_size = if word(22) != 0 { word(22) } else { word(36) };
            let (root, name) = ((word(14) + 2 * fat_size) * 512, if word(22) != 0 { 43 } else { 71 });
            m.data[name..name + 11].copy_from_slice(b"ROOT LABEL ");
            m.data[root..root + 12].copy_from_slice(b"ROOT LABEL \x08");
            if k % 4 == 2 {
                // (FAT32's spare of its first two sectors, in the sixth and seventh.)
                put(&mut m.data, 50, 6, 2);
                m.data.copy_within(0..1024, 6 * 512);
            }
            m
        };
        let dice = Dice(d.next());
        let what = format!("volume {}, {}", k, ["FAT12", "FAT16", "FAT32", "exFAT"][k as usize % 4]);
        let (_, m) = if exfat { exfat_all!(fs_new, base, dice, k % 8 == 7) } else { fat_all!(fs_new, base, dice) };
        let file = std::path::Path::new(if std::path::Path::new("/dev/shm").is_dir() { "/dev/shm" } else { "/tmp" }).join(format!("bravotest-fat-{}.img", std::process::id()));
        if std::fs::write(&file, &m.data).is_err() {
            continue;
        }
        let out = std::process::Command::new(&checker).arg("-n").arg(&file).output();
        let _ = std::fs::remove_file(&file);
        let Ok(out) = out else { continue };
        if out.status.code() != Some(0) {
            let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
            return (clean, Some(format!("{}: {}", what, said.lines().take(14).collect::<Vec<_>>().join(" | "))));
        }
        clean += 1;
    }
    (clean, None)
}

/// A long file on FAT32 on a drive that can't read a sector of the FAT its chain goes through (the
/// Rust then read none of it): its beginning is read, its end can't be.
fn as_far_as_it_goes() -> Result<(), String> {
    use crate::fs_new::fat::Fat;
    let mut d = Dice(0xfa9);
    let mut m = loop {
        let (what, m) = fat_any(&mut d);
        let clusters: usize = what.split(' ').nth(2).and_then(|n| n.parse().ok()).unwrap_or(0);
        if what.starts_with("FAT32") && clusters > 2000 && what.contains("x0 scattered") && m.bs == 512 {
            break m;
        }
    };
    let mut boot = vec![0u8; 4096];
    let _ = m.read_blocks(0, &mut boot);
    let word = |at: usize| u16::from_le_bytes([boot[at], boot[at + 1]]) as usize;
    let (bps, unit) = (word(11), word(11) * boot[13] as usize);
    let (mut fs, mut io, _, _) = Fat::mount(&mut m, 0, &boot).ok_or("the volume doesn't open")?;
    let root = DirEntry::dir(String::new(), fs.root_cluster());
    let bytes: Vec<u8> = (0..1000 * unit).map(|i| (i / unit) as u8 ^ (i % 253) as u8).collect();
    let e = fs.create(&mut io, &mut m, &root, "long.bin", Some(&bytes)).map_err(|e| format!("the file isn't made: {:?}", e))?;
    // (The entry of its 700th cluster.)
    let bad = (word(14) * bps + (e.first_cluster as usize + 700) * 4) / 512;
    let mut drive = Worn { drive: &mut m, bad: vec![bad as u64] };
    let (mut fs, mut io, _, _) = Fat::mount(&mut drive, 0, &boot).ok_or("the volume doesn't open on a worn drive")?;
    let (first, last) = (fs.read_part(&mut io, &mut drive, &e, 5 * unit as u64 + 1, 3000), fs.read_part(&mut io, &mut drive, &e, 990 * unit as u64, 1000));
    if first.as_deref() != Ok(&bytes[5 * unit + 1..5 * unit + 3001]) || last != Err(FsError::Io) {
        return Err(format!("its beginning {:?}, its end {:?}", first.map(|b| b.len()), last.map(|b| b.len())));
    }
    Ok(())
}

/// The search for free clusters, asked of the part by itself: a mistake in it writes over what's
/// somebody's. Maps of what's in use made every way (one by one, in rows, whole bytes in use or
/// free), searched from anywhere for any number in a row, and for a file's clusters as it would
/// be (in a row wherever there's room, from where the last were found, going round once; else
/// the first there are), held to the plainest way of looking.
fn free_rows() -> Result<usize, String> {
    use bravotest::bravo::run::{Items, Packed};
    use bravotest::bravo::share::Counted;
    use crate::host_parts::{ask_with, record_of, Value};
    struct Nobody;
    impl bravotest::bravo::run::Host for Nobody {
        fn show(&mut self, _: &str) {}
    }
    let (Some(volume), Some(geometry)) = (record_of("exfat", "Volume"), record_of("exfat", "ExGeometry")) else { return Err(String::from("the part has no such records")) };
    let record = |k: u32, items: Vec<Value>| Value::Record(k, Counted::new(Items(items)));
    let whole = |n: usize| Value::Whole(n as i64);
    let mut d = Dice(0xf4ee);
    let mut tried = 0;
    for _ in 0..40_000 {
        let clusters = 1 + d.below(400) as usize;
        let mut used = vec![false; clusters];
        match d.below(4) {
            0 => {
                let tenths = d.below(11);
                used.iter_mut().for_each(|u| *u = d.below(10) < tenths);
            }
            1 => {
                // (Whole bytes, for the most part.)
                for k in 0..clusters.div_ceil(8) {
                    let what = d.below(4);
                    for c in 8 * k..(8 * k + 8).min(clusters) {
                        used[c] = match what {
                            0 | 1 => true,
                            2 => false,
                            _ => d.below(2) == 0,
                        };
                    }
                }
            }
            _ => {
                let (mut taken, mut left) = (false, 0);
                let (a, b) = (1 + d.below(40), 1 + d.below(40));
                for u in &mut used {
                    if left == 0 {
                        taken = !taken;
                        left = 1 + d.below(if taken { a } else { b });
                    }
                    left -= 1;
                    *u = taken;
                }
            }
        }
        let mut bits = vec![0u8; clusters.div_ceil(8)];
        used.iter().enumerate().filter(|(_, u)| **u).for_each(|(c, _)| bits[c / 8] |= 1 << (c % 8));
        // (Bits past the last cluster say nothing.)
        if clusters % 8 != 0 && d.below(2) == 0 {
            bits[clusters / 8] |= !0u8 << (clusters % 8);
        }
        let free = used.iter().filter(|u| !**u).count();
        let hint = 2 + d.below(clusters as u64 + 1) as usize;
        let int32s = || Value::Int32s(Counted::new(Packed(Vec::new())));
        let geo = record(geometry, vec![whole(9), whole(3), whole(24), whole(100), whole(clusters), whole(2), whole(9999)]);
        let v = record(volume, vec![geo, Value::Truth(true), Value::of_bytes(bits), Value::of_items(Vec::new()), int32s(), int32s(), int32s(), Value::of_items(Vec::new()), whole(free), whole(hint)]);
        let row = |from: usize, upto: usize, n: usize| (from..upto.saturating_sub(n - 1)).find(|&c| (c..c + n).all(|c| !used[c - 2])).unwrap_or(0);
        for _ in 0..3 {
            let (a, b) = (2 + d.below(clusters as u64 + 1) as usize, 2 + d.below(clusters as u64 + 1) as usize);
            let (from, upto, n) = (a.min(b), a.max(b), 1 + d.below([4u64, 12, 60][tried % 3]) as usize);
            tried += 1;
            let want = row(from, upto, n);
            let got = ask_with("exfat", "row_free", vec![v.clone(), whole(from), whole(upto), whole(n)], &mut Nobody).map(|v| v.whole());
            if got != Ok(want as i64) {
                return Err(format!("{} in a row from {} to before {} of {:?}: {}, and the part says {:?}", n, from, upto, used, want, got));
            }
            // A file's clusters.
            let end = clusters + 2;
            let begins = [row(hint, end, n), row(2, hint, n)].into_iter().find(|&c| c != 0);
            let want: Option<Vec<usize>> = match begins {
                _ if n > free => None,
                Some(c) => Some((c..c + n).collect()),
                None => Some((2..end).filter(|c| !used[c - 2]).take(n).collect()),
            };
            let got = ask_with("exfat", "find_free", vec![v.clone(), whole(n)], &mut Nobody).ok().map(|v| v.items().chunks_exact(2).flat_map(|r| (0..r[1].whole()).map(|k| (r[0].whole() + k) as usize).collect::<Vec<_>>()).collect::<Vec<_>>());
            if got != want {
                return Err(format!("{} clusters from {} of {:?}: {:?}, and the part says {:?}", n, hint, used, want, got));
            }
        }
    }
    Ok(tried)
}

/// What the Rust got wrong, or never came back from, asked of the part by itself (and that a
/// volume that hasn't been made ready to be written to isn't): a file in pieces written over with nothing is left alone; and a volume with a folder that has itself
/// in it has its health looked at, and the folder isn't deleted with all that's in it (there's no
/// end to that), nor anything else.
fn by_itself() -> Result<(), String> {
    use crate::fs_new::exfat::{format, ExFat};
    let mut dev = Mem { data: vec![0u8; 8 << 20], bs: 512 };
    let bad = |what: &str| format!("{}: the part couldn't", what);
    format(&mut dev, 0, (8 << 20) / 512, "By itself", 1).map_err(|_| bad("format"))?;
    let mut boot = vec![0u8; 512];
    let _ = dev.read_blocks(0, &mut boot);
    let (mut fs, mut io, _, _) = ExFat::mount(&mut dev, 0, &boot).ok_or_else(|| bad("open it"))?;
    let root = DirEntry::dir(String::new(), fs.root_cluster());
    // Before it's been made ready, nothing's written to it.
    let before = hash(&dev.data);
    let e = DirEntry { loc: vec![4096, 4128, 4160], ..root.clone() };
    let refused = [
        fs.create(&mut io, &mut dev, &root, "too soon", Some(b"x")).map(|_| ()),
        fs.begin(&mut io, &mut dev, &root, "too soon", 5000).map(|_| ()),
        fs.relink(&mut io, &mut dev, &e, &root, "too soon").map(|_| ()),
        fs.delete(&mut io, &mut dev, &e),
        fs.check(&mut io, &mut dev, true).map(|_| ()),
    ];
    if refused.iter().any(|r| *r != Err(FsError::ReadOnly)) || hash(&dev.data) != before {
        return Err(format!("written to before it was made ready: {:?}", refused));
    }
    fs.enable_writes(&mut io, &mut dev).map_err(|_| bad("make it ready"))?;
    // One-cluster files, every other one deleted: what's added after lies in pieces.
    let mut small = Vec::new();
    while let Ok(e) = fs.create(&mut io, &mut dev, &root, &format!("small {}", small.len()), Some(&[7; 4096])) {
        small.push(e);
    }
    for e in small.iter().step_by(2) {
        fs.delete(&mut io, &mut dev, e).map_err(|_| bad("delete"))?;
    }
    let bytes: Vec<u8> = (0..40_000usize).map(|i| (i / 3) as u8).collect();
    let e = fs.create(&mut io, &mut dev, &root, "in pieces", Some(&bytes)).map_err(|_| bad("add a file"))?;
    if e.contiguous {
        return Err(String::from("a file meant to be in pieces lies in a row"));
    }
    let before = hash(&dev.data);
    let r = fs.overwrite_part(&mut io, &mut dev, &e, 4096, &[]);
    if r.is_err() || hash(&dev.data) != before {
        return Err(format!("a file written over with nothing: {:?}, and the volume is {}", r, if hash(&dev.data) == before { "as it was" } else { "changed" }));
    }
    // Its chain where the drive can't read: what comes before is read. (Its entries lie in the
    // FAT's first sector and the ones after; the volume's beginning is needed to open it.)
    let fat_at = u32::from_le_bytes([boot[80], boot[81], boot[82], boot[83]]) as u64;
    let far = fs.create(&mut io, &mut dev, &root, "far in pieces", Some(&bytes[..20_000])).map_err(|_| bad("add another"))?;
    let bad_sector = fat_at + (far.first_cluster as u64 + 4) * 4 / 512;
    if bad_sector > fat_at + (root.first_cluster as u64 * 4) / 512 {
        let mut drive = Worn { drive: &mut dev, bad: vec![bad_sector] };
        let (mut fs, mut io, _, _) = ExFat::mount(&mut drive, 0, &boot).ok_or_else(|| bad("open it on a worn drive"))?;
        let (first, last) = (fs.read_part(&mut io, &mut drive, &far, 0, 3000), fs.read_part(&mut io, &mut drive, &far, 19_000, 1000));
        if first.as_deref() != Ok(&bytes[..3000]) || last != Err(FsError::Io) {
            return Err(format!("a file whose chain the drive can't read all of: its beginning {:?}, its end {:?}", first.map(|b| b.len()), last.map(|b| b.len())));
        }
    }
    // A folder, in it a file and a folder, and that folder's cluster made the first's.
    let outer = fs.create(&mut io, &mut dev, &root, "Outer", None).map_err(|_| bad("add a folder"))?;
    fs.create(&mut io, &mut dev, &outer, "a note.txt", Some(b"note")).map_err(|_| bad("add a file"))?;
    let inner = fs.create(&mut io, &mut dev, &outer, "Inner", None).map_err(|_| bad("add a folder"))?;
    put(&mut dev.data, inner.loc[1] as usize + 20, outer.first_cluster as u64, 4);
    let (mut fs, mut io, _, _) = ExFat::mount(&mut dev, 0, &boot).ok_or_else(|| bad("open it again"))?;
    fs.enable_writes(&mut io, &mut dev).map_err(|_| bad("make it ready again"))?;
    let looked = fs.check(&mut io, &mut dev, false);
    // (Said: what Inner says it has is Outer's; and Inner's own cluster is lost.)
    match &looked {
        Ok(h) if h.folders == 2 && h.files == small.len() / 2 + 3 && h.leaked_bytes == 4096 && h.problems == ["Inner shares space with another item"] => {}
        other => return Err(format!("the health of a volume with a folder that has itself in it: {:?}", other)),
    }
    let before = hash(&dev.data);
    let r = fs.delete_tree(&mut io, &mut dev, &outer);
    if r.is_ok() || hash(&dev.data) != before {
        return Err(format!("a folder that has itself in it, deleted with all in it: {:?}, and the volume is {}", r, if hash(&dev.data) == before { "as it was" } else { "changed" }));
    }
    Ok(())
}

// ---- as big as real ones ---------------------------------------------------------------------------

/// A drive as long as real ones: only what's been written to it is kept, and the rest reads as
/// `was` throughout.
#[derive(Clone)]
struct Thin {
    /// (None: noughts, which is most of what a fresh volume is given.)
    kept: std::collections::HashMap<u64, Option<Box<[u8]>>>,
    blocks: u64,
    bs: usize,
    was: u8,
}

impl Thin {
    fn new(bytes: u64, bs: usize, was: u8) -> Thin {
        Thin { kept: Default::default(), blocks: bytes / bs as u64, bs, was }
    }
    /// Bytes put somewhere on it, whatever its sectors.
    fn poke(&mut self, at: u64, b: &[u8]) {
        let bs = self.bs as u64;
        let (first, end) = (at / bs, (at + b.len() as u64).div_ceil(bs));
        let mut buf = vec![0u8; ((end - first) * bs) as usize];
        let _ = self.read_blocks(first, &mut buf);
        buf[(at - first * bs) as usize..][..b.len()].copy_from_slice(b);
        let _ = self.write_blocks(first, &buf);
    }
}

impl BlockDev for Thin {
    fn block_size(&self) -> usize {
        self.bs
    }
    fn read_blocks(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), FsError> {
        if !lba.checked_add((buf.len() / self.bs) as u64).is_some_and(|e| e <= self.blocks) {
            return Err(FsError::Io);
        }
        for (k, b) in buf.chunks_mut(self.bs).enumerate() {
            match self.kept.get(&(lba + k as u64)) {
                None => b.fill(self.was),
                Some(None) => b.fill(0),
                Some(Some(had)) => b.copy_from_slice(had),
            }
        }
        Ok(())
    }
    fn write_blocks(&mut self, lba: u64, buf: &[u8]) -> Result<(), FsError> {
        let mut was = vec![0u8; buf.len()];
        self.read_blocks(lba, &mut was)?;
        note_written(lba * self.bs as u64, buf, &was);
        for (k, b) in buf.chunks(self.bs).enumerate() {
            self.kept.insert(lba + k as u64, b.iter().any(|&x| x != 0).then(|| b.into()));
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<(), FsError> {
        note_finished();
        Ok(())
    }
}

/// A FAT32 volume of so many bytes, its first clusters in use up to `used` of a hundred.
fn fat32_real(bytes: u64, spc: u64, used: u64) -> Thin {
    let mut m = Thin::new(bytes, 512, 0);
    let (total, reserved) = (m.blocks, 32);
    let mut fat_size = 1;
    while ((total - reserved - 2 * fat_size) / spc + 2) * 4 > fat_size * 512 {
        fat_size += ((total - reserved - 2 * fat_size) / spc * 4 / 512).saturating_sub(fat_size).max(1);
    }
    let clusters = (total - reserved - 2 * fat_size) / spc;
    let mut boot = vec![0u8; 512];
    boot[..3].copy_from_slice(&[0xEB, 0x58, 0x90]);
    boot[3..11].copy_from_slice(b"MSDOS5.0");
    for (at, v, n) in [(11, 512, 2), (13, spc, 1), (14, reserved, 2), (16, 2, 1), (21, 0xF8, 1), (32, total, 4), (36, fat_size, 4), (44, 2, 4), (48, 1, 2), (50, 6, 2), (66, 0x29, 1), (510, 0xAA55, 2)] {
        put(&mut boot, at, v, n);
    }
    boot[71..82].copy_from_slice(b"BIG CARD   ");
    boot[82..90].copy_from_slice(b"FAT32   ");
    let mut info = vec![0u8; 512];
    for (at, v) in [(0, 0x4161_5252), (484, 0x6141_7272), (488, 0xFFFF_FFFF), (492, 0xFFFF_FFFF), (508, 0xAA55_0000)] {
        put(&mut info, at, v, 4);
    }
    m.poke(0, &boot);
    m.poke(512, &info);
    let mut fat = vec![0xF8, 0xFF, 0xFF, 0x0F];
    for _ in 1..clusters / 100 * used {
        fat.extend([0xFF, 0xFF, 0xFF, 0x0F]);
    }
    for k in 0..2 {
        m.poke((reserved + k * fat_size) * 512, &fat);
    }
    m
}

/// What's done on a volume as big as real ones, and how long some of it takes (its map or its FAT
/// read, forty files added, its health looked at).
macro_rules! real {
    ($m:ident, $dev:expr, exfat) => {{
        real!(@ $m, $dev, exfat, ExFat, |fs: &mut crate::$m::exfat::ExFat, io: &mut crate::fsshim::VolumeIo, dev: &mut Thin| fs.enable_writes(io, dev).map(|_| fs.free_bytes()),
            |fs: &mut crate::$m::exfat::ExFat, io: &mut crate::fsshim::VolumeIo, dev: &mut Thin, log: &mut Vec<String>, root: &DirEntry, folder: &DirEntry, one: &DirEntry| {
                let unit = fs.cluster_bytes() as usize;
                let two: Vec<Vec<u8>> = (0..2).map(|k| (0..3_000_000usize).map(|i| (i / 9 + k) as u8).collect()).collect();
                let going: Vec<_> = (0..2).filter_map(|k| fs.begin(io, dev, folder, &format!("in pieces {}", k), two[k].len() as u64).ok()).collect();
                for at in (0..two[0].len()).step_by(1 << 20) {
                    for (p, b) in going.iter().zip(&two) {
                        log.push(format!("{:?}", fs.write_part(io, dev, p, at as u64, &b[at..(at + (1 << 20)).min(b.len())])));
                    }
                }
                for p in going {
                    let r = fs.finish(io, dev, p);
                    log.push(format!("{:?} {:?}", r, r.as_ref().map(|e| fs.read_file(io, dev, e).map(|b| hash(&b)))));
                }
                log.push(format!("over: {:?} {:?}", fs.overwrite_part(io, dev, one, unit as u64, &vec![0xE7; unit]), fs.read_file(io, dev, one).map(|b| hash(&b))));
                let moved = fs.relink(io, dev, one, folder, "Moved here");
                log.push(format!("{:?}", moved));
                if let Ok(e) = moved {
                    log.push(format!("{:?}, {} free", fs.delete(io, dev, &e), fs.free_bytes()));
                }
                let t = std::time::Instant::now();
                log.push(format!("health: {:?}", fs.check(io, dev, false)));
                let took = t.elapsed().as_secs_f64() * 1000.0;
                // (Not on the largest: the Rust wrote down each cluster it freed, a gigabyte of them.)
                if dev.blocks * (dev.bs as u64) < 1 << 40 {
                    log.push(format!("put right: {:?}, {} free", fs.check(io, dev, true), fs.free_bytes()));
                }
                let after = fs.create(io, dev, root, "after", Some(&two[1]));
                log.push(format!("{:?} {:?}", after, after.as_ref().map(|e| fs.read_file(io, dev, e).map(|b| hash(&b)))));
                took
            })
    }};
    ($m:ident, $dev:expr, fat) => {{
        real!(@ $m, $dev, fat, Fat, |fs: &mut crate::$m::fat::Fat, io: &mut crate::fsshim::VolumeIo, dev: &mut Thin| fs.count_free(io, dev),
            |fs: &mut crate::$m::fat::Fat, io: &mut crate::fsshim::VolumeIo, dev: &mut Thin, log: &mut Vec<String>, root: &DirEntry, _: &DirEntry, _: &DirEntry| {
                log.push(format!("{:?}", fs.create(io, dev, root, "kernel", Some(b"the old one"))));
                log.push(format!("{:?}", fs.create(io, dev, root, "kernel.new", Some(&[9; 70_000]))));
                log.push(format!("{:?}", fs.swap_in(io, dev, root, "kernel", "kernel.new")));
                log.push(format!("{:?}", fs.delete_file(io, dev, root, "one.bin")));
                log.push(format!("{:?} free", fs.count_free(io, dev)));
                0.0
            })
    }};
    (@ $m:ident, $dev:expr, $file:ident, $fs:ident, $free:expr, $more:expr) => {{
        let mut dev = $dev;
        let mut log: Vec<String> = Vec::new();
        let mut took = [0.0f64; 3];
        let mut boot = vec![0u8; dev.bs];
        let _ = dev.read_blocks(0, &mut boot);
        if let Some((mut fs, mut io, label, size)) = crate::$m::$file::$fs::mount(&mut dev, 0, &boot) {
            let t = std::time::Instant::now();
            log.push(format!("{:?}, {} bytes, {:?} free", label, size, $free(&mut fs, &mut io, &mut dev)));
            took[0] = t.elapsed().as_secs_f64() * 1000.0;
            let root = DirEntry::dir(String::new(), fs.root_cluster());
            let bytes: Vec<u8> = (0..100_000usize).map(|i| (i / 5) as u8).collect();
            let t = std::time::Instant::now();
            let one = fs.create(&mut io, &mut dev, &root, "one.bin", Some(&bytes));
            log.push(format!("{:?}", one));
            let folder = fs.create(&mut io, &mut dev, &root, "A folder of many", None);
            log.push(format!("{:?}", folder));
            if let (Ok(one), Ok(folder)) = (one, folder) {
                for k in 0..40usize {
                    step_begins(log.len());
                    log.push(format!("{:?}", fs.create(&mut io, &mut dev, &folder, &format!("The holiday, picture {}.jpg", k), Some(&bytes[..k * 2500]))));
                }
                took[1] = t.elapsed().as_secs_f64() * 1000.0;
                took[2] = $more(&mut fs, &mut io, &mut dev, &mut log, &root, &folder, &one);
                for dir in [&root, &folder] {
                    let list = fs.list(&mut io, &mut dev, dir).unwrap_or_default();
                    for e in &list {
                        log.push(format!("{:?} {:?}", e, if e.is_dir { Ok(0) } else { fs.read_file(&mut io, &mut dev, e).map(|b| hash(&b)) }));
                    }
                }
            }
        } else {
            log.push(String::from("didn't mount"));
        }
        (log, dev, took)
    }};
}

/// Volumes as big as the drives people have (cards of 20 GB to drives of 3 TB, most of each in use,
/// so that what's added lies far along): formatted and written to each way.
fn real_sizes() -> Result<(usize, usize), String> {
    let (mut volumes, mut changed) = (0, 0);
    let same = |what: &str, a: &Thin, b: &Thin| -> Result<(), String> {
        match a.kept.iter().find(|(k, v)| b.kept.get(k) != Some(v)) {
            Some((k, _)) => Err(format!("{}: sector {} of the drive differs", what, k)),
            None if a.kept.len() != b.kept.len() => Err(format!("{}: the part wrote to more of the drive", what)),
            None => Ok(()),
        }
    };
    for (gigabytes, bs, exfat) in [(20u64, 512usize, true), (130, 512, true), (3000, 512, true), (3000, 4096, true), (30, 512, false), (128, 512, false), (2000, 512, false)] {
        let what = format!("{} of {} GB ({}-byte sectors)", if exfat { "exFAT" } else { "FAT32" }, gigabytes, bs);
        let bytes = gigabytes * 1_000_000_000 / 4096 * 4096;
        let base = if exfat {
            let (mut a, mut b) = (Thin::new(bytes, bs, 0xA5), Thin::new(bytes, bs, 0xA5));
            let blocks = a.blocks;
            let (ra, ca) = changes(|| crate::fs_old::exfat::format(&mut a, 0, blocks, "Theos", 77));
            let (rb, cb) = changes(|| crate::fs_new::exfat::format(&mut b, 0, blocks, "Theos", 77));
            if format!("{:?}", ra) != format!("{:?}", rb) {
                return Err(format!("{}: formatted {:?} by the Rust and {:?} by the part", what, ra, rb));
            }
            changed += same_changes(&format!("{}, formatted", what), &ca, &cb)?;
            same(&what, &a, &b)?;
            let mut boot = vec![0u8; bs];
            let _ = a.read_blocks(0, &mut boot);
            let said = |at: usize| u32::from_le_bytes([boot[at], boot[at + 1], boot[at + 2], boot[at + 3]]) as u64;
            let (heap, clusters, root) = (said(88), said(92), said(96));
            let from = (root - 1).div_ceil(8);
            a.poke(heap * bs as u64 + from, &vec![0xFF; (clusters / 80 * 9 - from) as usize]);
            a
        } else {
            fat32_real(bytes, if gigabytes > 1000 { 128 } else { 64 }, 90)
        };
        volumes += 1;
        let run = |old: bool| {
            let m = base.clone();
            changes(|| match (old, exfat) {
                (true, true) => real!(fs_old, m, exfat),
                (false, true) => real!(fs_new, m, exfat),
                (true, false) => real!(fs_old, m, fat),
                (false, false) => real!(fs_new, m, fat),
            })
        };
        let ((la, da, ta), ca) = run(true);
        let ((lb, db, tb), cb) = run(false);
        println!("      {}: its space read, Rust {:.0} ms, the part {:.0}; 40 files added, {:.0} and {:.0}{}", what, ta[0], tb[0], ta[1], tb[1], if exfat { format!("; its health looked at, {:.0} and {:.0}", ta[2], tb[2]) } else { String::new() });
        if let Some(k) = (0..la.len().max(lb.len())).find(|&k| la.get(k) != lb.get(k)) {
            return Err(format!("{}: step {}\nRust:  {}\nBravo: {}", what, k, la.get(k).map_or("", |s| s.as_str()), lb.get(k).map_or("", |s| s.as_str())));
        }
        if la.len() < 50 || !la[0].contains("Ok(") || la.iter().filter(|s| s.contains("Err(")).count() > 0 {
            return Err(format!("{}: not all of it could be done, by the Rust either: {:?}", what, la.iter().find(|s| s.contains("Err(")).or(la.first())));
        }
        changed += same_changes(&what, &ca, &cb)?;
        same(&what, &da, &db)?;
    }
    Ok((volumes, changed))
}

pub fn more(score: &mut Score) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    // (`FAT_FIRST=1`: stop at the first difference. `FAT_ONLY=fat` or `exfat`: only those.
    // `FAT_ROUNDS=n`: so many volumes of each. `FAT_SHOW=1`: how long each took, each way.)
    let show = std::env::var_os("FAT_SHOW").is_some();
    let first_only = std::env::var_os("FAT_FIRST").is_some();
    let only = std::env::var("FAT_ONLY").unwrap_or_default();
    let rounds: usize = std::env::var("FAT_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(120);
    let mut d = Dice(0x0fa7_a11);
    // (Every volume's own dice, so that leaving some out doesn't change the others.)
    let mut wrong: Vec<String> = Vec::new();
    let (mut steps, mut changed, mut volumes, mut stopped, mut both_stopped) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut took = (0.0f64, 0.0f64);
    let mut wrote = (0u64, 0u64);
    let (mut surveys, mut worn_drives, mut read_more, mut hurts) = (0usize, 0usize, 0usize, 0usize);
    for k in 0..rounds {
        let seed = d.next();
        for exfat in [false, true] {
            if (only == "fat" && exfat) || (only == "exfat" && !exfat) || (first_only && !wrong.is_empty()) {
                continue;
            }
            let mut d = Dice(seed ^ exfat as u64);
            let (mut what, mut base) = if exfat { exfat_any(&mut d) } else { fat_any(&mut d) };
            // Half of them filled by the Rust first, and half of those hurt.
            if k % 2 == 1 {
                let fill = Dice(d.next());
                let m = Mem { data: base.data.clone(), bs: base.bs };
                let filled = within(20, || std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || if exfat { exfat_all!(fs_old, m, fill, false) } else { fat_all!(fs_old, m, fill) })));
                if let Ok((_, m)) = filled {
                    base = m;
                }
                if k % 4 == 3 {
                    let n = if exfat {
                        let names = if d.below(3) == 0 { damage_exfat_names(&mut base, &mut d).len() } else { 0 };
                        names + hurt(&mut base, &mut d)
                    } else {
                        hurt_fat(&mut base, &mut d)
                    };
                    hurts += n;
                    what = format!("{}, hurt in {} places", what, n);
                }
            }
            what = format!("volume {}: {}", k, what);
            volumes += 1;
            // Read, each way.
            let mut look = Mem { data: base.data.clone(), bs: base.bs };
            let old = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| survey_old(&mut look, 0)));
            let new = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| survey_new(&mut look, 0)));
            surveys += 1;
            match (old, new) {
                (Ok(o), Ok(n)) if o != n => {
                    let line = o.lines().zip(n.lines()).position(|(x, y)| x != y).unwrap_or(o.lines().count().min(n.lines().count()));
                    wrong.push(format!("{}: read, first difference at line {}\nRust:  {}\nBravo: {}", what, line, o.lines().nth(line).unwrap_or("(nothing)"), n.lines().nth(line).unwrap_or("(nothing)")));
                    continue;
                }
                (Ok(o), Ok(_)) => {
                    // The same with a few sectors gone, most of them near the start, where the FAT
                    // and the folders are.
                    if k % 4 != 3 {
                        for _ in 0..3 {
                            let sectors = (look.data.len() / look.bs) as u64;
                            let bad = (0..1 + d.below(5))
                                .map(|_| {
                                    let near = d.below(3) != 0;
                                    8 + d.below(if near { (sectors - 8).min(400) } else { sectors - 8 })
                                })
                                .collect();
                            worn_drives += 1;
                            match worn(&what, &mut look, bad, &o) {
                                Ok(n) => read_more += n,
                                Err(e) => wrong.push(e),
                            }
                        }
                    }
                }
                (Ok(_), Err(_)) => wrong.push(format!("{}: the part's reader stopped where the Rust didn't", what)),
                (Err(_), n) => {
                    stopped += 1;
                    both_stopped += n.is_err() as usize;
                }
            }
            // And written to, each way.
            let (a, b) = (Mem { data: base.data.clone(), bs: base.bs }, Mem { data: base.data, bs: base.bs });
            let seed = d.next();
            let repairs = d.below(3) != 0;
            let run = |old: bool, m: Mem| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || match (old, exfat) {
                    (true, true) => exfat_all!(fs_old, m, Dice(seed), repairs),
                    (false, true) => exfat_all!(fs_new, m, Dice(seed), repairs),
                    (true, false) => fat_all!(fs_old, m, Dice(seed)),
                    (false, false) => fat_all!(fs_new, m, Dice(seed)),
                }))
            };
            if show {
                println!("      {}...", what);
            }
            let t = std::time::Instant::now();
            // (A folder that has itself in it kept the Rust's look at a volume's health going for
            // ever, and its deleting of a folder with all that's in it.)
            let ((ra, ca), old_wrote) = sectors_written(|| changes(|| within(10, || run(true, a))));
            let old_ms = t.elapsed().as_secs_f64() * 1000.0;
            if show {
                println!("        the Rust {:.0} ms", old_ms);
            }
            let t = std::time::Instant::now();
            let ((rb, cb), new_wrote) = sectors_written(|| changes(|| within(60, || run(false, b))));
            let new_ms = t.elapsed().as_secs_f64() * 1000.0;
            if show {
                println!("        the part {:.0} ms", new_ms);
            }
            took = (took.0 + old_ms, took.1 + new_ms);
            match (ra, rb) {
                (Ok((la, da)), Ok((lb, db))) => match same_logs(&what, &la, &lb, &da, &db).and_then(|n| same_changes(&what, &ca, &cb).map(|_| n)) {
                    // (And no more of the drive written than the Rust wrote.)
                    Ok(_) if new_wrote > old_wrote => wrong.push(format!("{}: the part writes {} sectors where the Rust wrote {}", what, new_wrote, old_wrote)),
                    Ok(n) => {
                        steps += n;
                        changed += ca.len();
                        wrote = (wrote.0 + old_wrote, wrote.1 + new_wrote);
                    }
                    Err(e) => wrong.push(match same_changes("and", &ca, &cb) {
                        Err(first) => {
                            let step = first.split("in step ").nth(1).and_then(|s| s.split(',').next()).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                            let said = |l: &[String]| l.get(step).map_or(String::new(), |s| s.chars().take(500).collect());
                            format!("{}\n{}\nRust:  {}\nBravo: {}", e, first, said(&la), said(&lb))
                        }
                        _ => e,
                    }),
                },
                (Ok(_), Err(_)) => wrong.push(format!("{}: the part's writer stopped where the Rust didn't", what)),
                (Err(_), n) => {
                    stopped += 1;
                    both_stopped += n.is_err() as usize;
                }
            }
        }
    }
    let alone = std::panic::catch_unwind(|| within(60, by_itself)).unwrap_or_else(|_| Err(String::from("the part stopped, or never came back")));
    let rows = std::panic::catch_unwind(free_rows).unwrap_or_else(|_| Err(String::from("the part stopped")));
    let linux = std::panic::catch_unwind(by_linux).unwrap_or_else(|_| (0, Some(String::from("the part stopped"))));
    let far = std::panic::catch_unwind(as_far_as_it_goes).unwrap_or_else(|_| Err(String::from("the part stopped")));
    let real = std::panic::catch_unwind(real_sizes).unwrap_or_else(|_| Err(String::from("one of them stopped")));
    let long = std::panic::catch_unwind(worn_fat12).unwrap_or_else(|_| Err(String::from("one of them stopped")));
    std::panic::set_hook(quiet);
    println!("      all the steps: the Rust {:.0} ms and {} sectors written, the part {:.0} ms and {}", took.0, wrote.0, took.1, wrote.1);
    score.check(
        &format!(
            "parts: FAT and exFAT volumes of every shape are read and written as the Rust did ({} volumes, every other one filled first and half of those hurt, in {} places; {} read, {} times with sectors that can't be read, where the part reads all the Rust could and {} things more; {} steps on them and {} changes to the drives, in the same order; the Rust stopped on {}, the part on {} of those)",
            volumes, hurts, surveys, worn_drives, read_more, steps, changed, stopped, both_stopped
        ),
        wrong.is_empty() && both_stopped == 0,
        || wrong.iter().take(4).cloned().collect::<Vec<_>>().join("\n"),
    );
    score.check(
        &format!("parts: exFAT's free clusters are found as the plainest way of looking finds them ({} searches of made-up maps, for a row and for a file)", rows.as_ref().unwrap_or(&0)),
        rows.is_ok(),
        || rows.clone().err().unwrap_or_default(),
    );
    score.check(
        &format!("parts: FAT and exFAT volumes the part has written all over are clean by Linux's own checkers ({} volumes)", linux.0),
        linux.1.is_none(),
        || linux.1.clone().unwrap_or_default(),
    );
    score.check(
        &format!("parts: FAT32 and exFAT volumes as big as the drives people have, up to 3 TB, are formatted, read and written as the Rust did ({} volumes, {} changes to the drives, in the same order)", real.as_ref().unwrap_or(&(0, 0)).0, real.as_ref().unwrap_or(&(0, 0)).1),
        real.is_ok(),
        || real.clone().err().unwrap_or_default(),
    );
    score.check(
        "parts: a file on FAT32 whose chain the drive can't read all of is read as far as it can be followed",
        far.is_ok(),
        || far.clone().err().unwrap_or_default(),
    );
    score.check(
        &format!("parts: a FAT12 file through nearly all of its volume is read where a sector after the FAT can't be, as with the Rust ({} drives)", long.as_ref().unwrap_or(&0)),
        long.is_ok(),
        || long.clone().err().unwrap_or_default(),
    );
    score.check(
        "parts: exFAT does right by itself what the Rust got wrong (a file in pieces written over with nothing is left alone; a folder that has itself in it is gone into once, and not deleted with all that's in it)",
        alone.is_ok(),
        || alone.clone().err().unwrap_or_default(),
    );
}
