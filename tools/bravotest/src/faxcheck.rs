//! Fax pictures (25 December 2026): `src/pdf/fax.bravo` beside the Rust that unpacked them
//! (`reference/pdf/ccitt.rs`). Pictures of every kind are packed all three ways by an encoder
//! here (Group 3 in one dimension and in two, Group 4), with and without end-of-line codes'
//! padding, then unpacked by both, told the right width and height and wrong ones; then the
//! same damaged, and bytes that are no fax at all. Every byte that comes out must be the same.

use std::path::Path;

use crate::host_parts::{ask_values, given, Value};
use crate::reference::pdf::ccitt as old;
use crate::six::Dice;
use crate::Score;

/// The codes as the Rust has them (`reference/pdf/ccitt.rs` keeps them to itself): looked up
/// by trying, which an encoder may.
struct Packer {
    out: Vec<u8>,
    bits: usize,
}

impl Packer {
    fn put(&mut self, code: u32, long: u8) {
        for k in (0..long).rev() {
            if self.bits % 8 == 0 {
                self.out.push(0);
            }
            if code >> k & 1 == 1 {
                *self.out.last_mut().unwrap() |= 0x80 >> (self.bits % 8);
            }
            self.bits += 1;
        }
    }
    fn to_byte(&mut self) {
        self.bits = self.bits.div_ceil(8) * 8;
    }
    /// A run of one colour: the long runs' codes, then one that ends it.
    fn run(&mut self, mut long: usize, black: bool) {
        let table = old::codes(black);
        let code_of = |run: usize| table.iter().find(|c| c.2 as usize == run).copied().expect("a code for every run");
        while long >= 2560 {
            let c = code_of(2560);
            self.put(c.0 as u32, c.1);
            long -= 2560;
        }
        if long >= 64 {
            let c = code_of(long / 64 * 64);
            self.put(c.0 as u32, c.1);
            long %= 64;
        }
        let c = code_of(long);
        self.put(c.0 as u32, c.1);
    }
}

/// Where a row of dots changes colour (it begins white), with the row's width at the end.
fn changes(row: &[bool]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut black = false;
    for (x, dot) in row.iter().enumerate() {
        if *dot != black {
            out.push(x);
            black = *dot;
        }
    }
    out.push(row.len());
    out
}

/// A row in one dimension: runs of white and black in turn.
fn one_way(p: &mut Packer, row: &[bool]) {
    let (mut x, mut black) = (0, false);
    for c in changes(row) {
        p.run(c - x, black);
        (x, black) = (c, !black);
    }
    // (A row that ends in black has said all its dots already; one that ends in white too.)
}

/// A row in two dimensions, against the row above.
fn two_way(p: &mut Packer, row: &[bool], above: &[bool]) {
    let wide = row.len();
    let (cur, refl) = (changes(row), changes(above));
    let colour_at = |line: &[bool], x: isize| x >= 0 && (x as usize) < wide && line[x as usize];
    let next = |list: &[usize], after: isize| list.iter().copied().find(|c| *c as isize > after).unwrap_or(wide);
    let mut a0: isize = -1;
    while (a0 as i64) < wide as i64 {
        let black = colour_at(row, a0);
        let a1 = next(&cur, a0);
        let a2 = next(&cur, a1 as isize);
        // b1: the next change above right of a0 to the other colour than a0's.
        let mut b1 = next(&refl, a0);
        if b1 < wide && colour_at(above, b1 as isize) == black {
            b1 = next(&refl, b1 as isize);
        }
        let b2 = next(&refl, b1 as isize);
        if b2 < a1 {
            p.put(0b0001, 4);
            a0 = b2 as isize;
        } else if (a1 as i64 - b1 as i64).abs() <= 3 {
            match a1 as i64 - b1 as i64 {
                0 => p.put(0b1, 1),
                1 => p.put(0b011, 3),
                -1 => p.put(0b010, 3),
                2 => p.put(0b000011, 6),
                -2 => p.put(0b000010, 6),
                3 => p.put(0b0000011, 7),
                _ => p.put(0b0000010, 7),
            }
            a0 = a1 as isize;
        } else {
            p.put(0b001, 3);
            p.run(a1 - a0.max(0) as usize, black);
            p.run(a2 - a1, !black);
            a0 = a2 as isize;
        }
    }
}

/// A picture packed: `k` under 0 Group 4, 0 Group 3 in one dimension, over 0 in two (a row in
/// one dimension every `k`); `to_bytes`: each row begins at a byte.
fn packed(rows: &[Vec<bool>], k: i64, to_bytes: bool, d: &mut Dice) -> Vec<u8> {
    let mut p = Packer { out: Vec::new(), bits: 0 };
    let white = vec![false; rows.first().map_or(0, |r| r.len())];
    for (n, row) in rows.iter().enumerate() {
        let above = if n == 0 { &white } else { &rows[n - 1] };
        if k < 0 {
            if to_bytes {
                p.to_byte();
            }
            two_way(&mut p, row, above);
        } else {
            // (An end-of-line code, now and then with more noughts before it.)
            if to_bytes {
                while (p.bits + 12) % 8 != 0 {
                    p.put(0, 1);
                }
            }
            p.put(1, 12 + d.below(3) as u8 * (d.below(4) == 0) as u8);
            if k > 0 {
                let one = n as i64 % k == 0;
                p.put(one as u32, 1);
                if one {
                    one_way(&mut p, row);
                } else {
                    two_way(&mut p, row, above);
                }
            } else {
                one_way(&mut p, row);
            }
        }
    }
    // The end: two end-of-line codes for Group 4, six for Group 3 (now and then none).
    if d.below(3) != 0 {
        for _ in 0..if k < 0 { 2 } else { 6 } {
            p.put(1, 12);
            if k > 0 {
                p.put(1, 1);
            }
        }
    }
    p.out
}

/// A picture of some kind: writing-like strokes, noise, blank, all black, long runs.
fn picture(d: &mut Dice) -> Vec<Vec<bool>> {
    // (Every width now and then, so that runs of every length are written: each has a code.)
    let wide = if d.below(4) == 0 { 1 + d.below(2700) as usize } else { *d.pick(&[1usize, 2, 7, 8, 9, 31, 64, 65, 200, 1000, 1728, 2600, 5300]) + d.below(3) as usize * (d.below(3) == 0) as usize };
    let tall = 1 + d.below(if wide > 1000 { 6 } else { 40 }) as usize;
    let kind = d.below(6);
    let mut rows: Vec<Vec<bool>> = Vec::new();
    for y in 0..tall {
        let row: Vec<bool> = match kind {
            0 => vec![false; wide],
            1 => vec![true; wide],
            2 => (0..wide).map(|_| d.below(2) == 0).collect(),
            // (Strokes that carry on from the row above, moved a little: what writing is.)
            3 if y > 0 && d.below(5) != 0 => {
                let above = &rows[y - 1];
                let shift = d.below(7) as isize - 3;
                (0..wide as isize).map(|x| above.get((x - shift).clamp(0, wide as isize - 1) as usize).copied().unwrap_or(false) ^ (d.below(60) == 0)).collect()
            }
            _ => {
                let mut row = Vec::with_capacity(wide);
                let mut black = d.below(2) == 0;
                while row.len() < wide {
                    let most = *d.pick(&[3u64, 20, 70, 300, 3000]);
                    let long = 1 + d.below(most) as usize;
                    row.extend(std::iter::repeat(black).take(long.min(wide - row.len())));
                    black = !black;
                }
                row
            }
        };
        rows.push(row);
    }
    rows
}

fn asked(d: &[u8], k: i64, across: usize, down: usize, black_is_one: bool, byte_rows: bool) -> Option<Vec<u8>> {
    let args = vec![Value::Bytes(crate::host_parts::Counted::new(bravotest::bravo::run::Packed(d.to_vec()))), Value::Whole(k), Value::Whole(across as i64), Value::Whole(down as i64), Value::Truth(black_is_one), Value::Truth(byte_rows)];
    ask_values("faxes", "fax", args).map(|v| match &v {
        Value::Bytes(b) => b.0.clone(),
        v => v.items().iter().map(|i| i.whole() as u8).collect(),
    })
}

/// How many pictures and unpackings were the same, or the first that weren't.
fn same(rounds: usize) -> Result<(usize, usize, usize), String> {
    let mut d = Dice(0xfa_c5_1b11e);
    let (mut pictures, mut unpacked, mut right) = (0, 0, 0);
    for round in 0..rounds {
        let rows = picture(&mut d);
        let (wide, tall) = (rows[0].len(), rows.len());
        for k in [-1i64, 0, 1 + d.below(4) as i64] {
            let to_bytes = d.below(3) == 0;
            let whole = packed(&rows, k, to_bytes, &mut d);
            // As it is, then damaged four ways, then no fax at all.
            for damage in 0..6 {
                let mut bytes = whole.clone();
                match damage {
                    0 => {}
                    1 if !bytes.is_empty() => {
                        for _ in 0..1 + d.below(3) {
                            let at = d.below(bytes.len() as u64) as usize;
                            bytes[at] ^= 1 << d.below(8);
                        }
                    }
                    2 => bytes.truncate(d.below(bytes.len() as u64 + 1) as usize),
                    3 if !bytes.is_empty() => {
                        let at = d.below(bytes.len() as u64) as usize;
                        bytes.insert(at, d.next() as u8);
                    }
                    4 if !bytes.is_empty() => {
                        let at = d.below(bytes.len() as u64) as usize;
                        bytes.remove(at);
                    }
                    5 => bytes = (0..d.below(200)).map(|_| if d.below(3) == 0 { 0 } else { d.next() as u8 }).collect(),
                    _ => {}
                }
                // Told the picture's width and height, and others.
                for told in 0..3 {
                    let across = match told {
                        0 => wide,
                        1 => (wide as i64 + d.below(5) as i64 - 2).max(0) as usize,
                        _ => *d.pick(&[0usize, 1, 8, 1728, 20000, 20001, 70000]),
                    };
                    let down = match told {
                        0 => *d.pick(&[0, tall]),
                        _ => *d.pick(&[0usize, 1, tall, tall + 3, tall.saturating_sub(1)]),
                    };
                    let (black_is_one, byte_rows) = (d.below(2) == 0, if told == 0 { to_bytes } else { d.below(2) == 0 });
                    let was = old::decode(&bytes, k, across, down, black_is_one, byte_rows);
                    let is = asked(&bytes, k, across, down, black_is_one, byte_rows);
                    if is.as_ref() != Some(&was) {
                        let first = is.as_ref().map_or(0, |i| i.iter().zip(&was).position(|(a, b)| a != b).unwrap_or(i.len().min(was.len())));
                        return Err(format!(
                            "round {}, a picture {} by {} packed with K {}{}, damaged the {}th way ({} bytes: {:?}), told {} across and {} down, black is {}, rows at bytes {}: {} bytes by the Rust, {} by Bravo, the first other at {}",
                            round,
                            wide,
                            tall,
                            k,
                            if to_bytes { " and rows at bytes" } else { "" },
                            damage,
                            bytes.len(),
                            &bytes[..bytes.len().min(60)],
                            across,
                            down,
                            black_is_one as u8,
                            byte_rows,
                            was.len(),
                            is.map_or(String::from("nothing"), |i| format!("{}", i.len())),
                            first
                        ));
                    }
                    unpacked += 1;
                    // (And the encoder here is a fax's: whole, and told right, the picture comes back.)
                    if damage == 0 && told == 0 && down == tall {
                        let stride = wide.div_ceil(8);
                        let back: Vec<Vec<bool>> = (0..tall).map(|y| (0..wide).map(|x| (was[y * stride + x / 8] >> (7 - x % 8) & 1 == 1) == black_is_one).collect()).collect();
                        if back != rows {
                            return Err(format!("round {}: a picture {} by {} packed with K {} doesn't come back as it was (the encoder here, or both decoders)", round, wide, tall, k));
                        }
                        right += 1;
                    }
                }
            }
        }
        pictures += 1;
    }
    Ok((pictures, unpacked, right))
}

fn ready() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    // (`FAX_FROM=FOLDER`: the PDF reader's files read from there, for a mistake planted in a copy.)
    let folder = std::env::var_os("FAX_FROM").map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/pdf"), std::path::PathBuf::from);
    given("faxes", "use \"fax\"\n", &folder);
}

pub fn exact(score: &mut Score) {
    ready();
    let rounds = std::env::var("FAX_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(1500);
    let quiet = std::panic::take_hook();
    if std::env::var("FAX_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(|| same(rounds)).unwrap_or_else(|e| Err(format!("something stopped the program: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (pictures, unpacked, right) = *done.as_ref().unwrap_or(&(0, 0, 0));
    score.check(
        &format!("fax pictures: {} pictures packed three ways, whole and damaged, unpacked {} times as the Rust unpacked them ({} of them whole and told right: the picture itself came back)", pictures, unpacked, right),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}

/// How long a scanned page takes: `bravotest fax speed`.
pub fn speed() {
    ready();
    let mut d = Dice(0xfa_c5_1b11e);
    // A page of writing-like strokes, 1,728 dots by 2,200 (a fax's fine page).
    let mut rows: Vec<Vec<bool>> = Vec::new();
    for y in 0..2200usize {
        let row: Vec<bool> = if y % 40 < 14 || y == 0 {
            vec![false; 1728]
        } else if y % 40 == 14 {
            let mut row = Vec::with_capacity(1728);
            let mut black = false;
            while row.len() < 1728 {
                let long = if black { 2 + d.below(5) } else { 3 + d.below(30) } as usize;
                row.extend(std::iter::repeat(black).take(long.min(1728 - row.len())));
                black = !black;
            }
            row
        } else {
            let above = &rows[y - 1];
            let shift = d.below(3) as isize - 1;
            (0..1728isize).map(|x| above[(x - shift).clamp(0, 1727) as usize] ^ (d.below(400) == 0)).collect()
        };
        rows.push(row);
    }
    for (what, k) in [("Group 4", -1i64), ("Group 3, one dimension", 0), ("Group 3, two dimensions", 4)] {
        let bytes = packed(&rows, k, false, &mut d);
        let timed = |work: &mut dyn FnMut() -> usize| {
            let mut best = f64::MAX;
            let mut n = 0;
            for _ in 0..5 {
                let t = std::time::Instant::now();
                n = std::hint::black_box(work());
                best = best.min(t.elapsed().as_secs_f64());
            }
            (best * 1000.0, n)
        };
        let (was, n) = timed(&mut || old::decode(&bytes, k, 1728, 2200, false, false).len());
        let (is, m) = timed(&mut || asked(&bytes, k, 1728, 2200, false, false).map_or(0, |v| v.len()));
        println!("      a page of 1728 by 2200 dots, {} ({} bytes packed, {} unpacked): the Rust {:.1} ms, the part {:.1} ms{}", what, bytes.len(), n, was, is, if n == m { "" } else { " (NOT the same length)" });
    }
}
