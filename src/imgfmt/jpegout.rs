//! JPEG photos, written by Theos itself (until December 2026, by the `jpeg-encoder` library).
//!
//! The picture is turned from red, green and blue into brightness and two of colour (Y, Cb,
//! Cr); below quality 90 the colour is kept at half the detail each way, which the eye
//! doesn't miss. Each 8-by-8 block of each is turned into 64 numbers that say how much of
//! each of 64 wave patterns is in it (the forward transform), each number is divided by
//! its entry in a table (the lower the quality, the bigger the entries, and the more of the
//! numbers come to nothing), and what's left is written with short codes for what's common.
//! `jpeg.rs` says more about the format, from the reading side.
//!
//! **The same file as everyone's.** Every step is done the reference encoder's way (libjpeg:
//! the same sums in the same order, the same edges, the same layout of the file), so a
//! picture saved by Theos is, byte for byte, the file the encoder nearly every other program
//! uses writes at the same settings. That makes it checkable to the last byte
//! (`tools/codectest jpegout`) rather than by eye.
//!
//! Two settings are Theos's own choice: the codes are made to fit each picture (smaller
//! files, the very same pixels), and a picture with no colour in it is written as brightness
//! alone (a third smaller again: scans of black-and-white prints).
//!
//! The picture is gone over twice, a few rows of blocks at a time, the rows shared out over
//! the cores: once to count what's common, once to write. Nothing the size of the picture is
//! kept but the file itself.

use alloc::vec;
use alloc::vec::Vec;

use super::jpeg::ZIGZAG;
use crate::image::Image;
use crate::math::par;

/// The format's own two tables of what each of a block's 64 numbers is divided by at quality
/// 50: for brightness, and for colour.
const LUMA: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72,
    92, 95, 98, 112, 100, 103, 99,
];
const CHROMA: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99,
];

/// Rows of units worked at a time.
const GROUP: usize = 16;

/// A table as the transform's numbers are divided by it. An entry counts times 8 (the
/// transform's numbers come out 8 times too big): `half` is half of that (added first, to
/// round to the nearest), and `times` what to multiply by so that the upper 32 bits of the
/// product are the quotient (dividing itself is slow, and can't be done eight at a time).
#[derive(Clone, Copy)]
struct Divide {
    half: [u32; 64],
    times: [u32; 64],
}

/// How a picture is to be written.
struct Plan<'a> {
    img: &'a Image,
    /// Brightness alone.
    grey: bool,
    /// Blocks of brightness across (and down) one unit: 2 with the colour at half the detail.
    sub: usize,
    units_x: usize,
    units_y: usize,
    /// Blocks to a unit, and which part of the picture each is (0 Y, 1 Cb, 2 Cr).
    parts: &'a [usize],
    tables: [[u8; 64]; 2],
    divide: [Divide; 2],
}

/// The picture as a JPEG at `quality` (1 to 100; how solid a pixel is isn't kept).
pub fn encode(img: &Image, quality: u8) -> Result<Vec<u8>, &'static str> {
    let (w, h) = (img.w, img.h);
    if w == 0 || h == 0 || img.px.len() < w * h {
        return Err("Couldn't encode the photo");
    }
    if w > 65_535 || h > 65_535 {
        return Err("Image too large to save");
    }
    // (Red = green and green = blue: the pixel's lower three bytes read the same shifted by one.)
    let grey = img.px[..w * h].iter().all(|&p| (p >> 8) & 0xFFFF == p & 0xFFFF);
    let sub = if grey || quality >= 90 { 1 } else { 2 };
    let parts: &[usize] = match (grey, sub) {
        (true, _) => &[0],
        (_, 1) => &[0, 1, 2],
        _ => &[0, 0, 0, 0, 1, 2],
    };
    // The tables at this quality, the reference encoder's way.
    let q = quality.clamp(1, 100) as u32;
    let scale = if q < 50 { 5000 / q } else { 200 - q * 2 };
    let mut tables = [[0u8; 64]; 2];
    let mut divide = [Divide { half: [0; 64], times: [0; 64] }; 2];
    for (t, base) in [LUMA, CHROMA].iter().enumerate() {
        for i in 0..64 {
            let v = ((base[i] as u32 * scale + 50) / 100).clamp(1, 255);
            tables[t][i] = v as u8;
            divide[t].half[i] = v * 4;
            divide[t].times[i] = ((1u64 << 32) / (v as u64 * 8) + 1) as u32;
        }
    }
    let plan = Plan { img, grey, sub, units_x: w.div_ceil(8 * sub), units_y: h.div_ceil(8 * sub), parts, tables, divide };

    // Twice over the picture: counting how often each thing to be written comes, then
    // writing, with the shortest codes for the commonest.
    let per_row = plan.units_x * parts.len() * 64;
    let mut numbers = vec![0i16; GROUP.min(plan.units_y) * per_row];
    let mut counts = [[0u32; 257]; 4];
    plan.sweep(&mut numbers, per_row, &mut |table, value, _, _| counts[table][value as usize] += 1);
    let kinds = if grey { 2 } else { 4 };
    let codes: Vec<Codes> = counts[..kinds].iter_mut().map(Codes::fitted).collect();

    let mut out = Bits { bytes: Vec::with_capacity(w * h / 4 + 1024), hold: 0, n: 0 };
    plan.headers(&mut out.bytes, &codes);
    plan.sweep(&mut numbers, per_row, &mut |table, value, more, size| {
        let (code, len) = codes[table].code[value as usize];
        out.put((code as u32) << size | more, len as u32 + size);
    });
    out.end();
    out.bytes.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out.bytes)
}

impl Plan<'_> {
    /// Everything before the picture's bits: what kind of file it is, the two tables, the
    /// picture's size and parts, and the codes.
    fn headers(&self, out: &mut Vec<u8>, codes: &[Codes]) {
        let segment = |out: &mut Vec<u8>, mark: u8, body: &[u8]| {
            out.extend_from_slice(&[0xFF, mark]);
            out.extend_from_slice(&(body.len() as u16 + 2).to_be_bytes());
            out.extend_from_slice(body);
        };
        out.extend_from_slice(&[0xFF, 0xD8]);
        // "JFIF", version 1.01, square pixels of no stated size, no small picture inside.
        segment(out, 0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
        for t in 0..if self.grey { 1 } else { 2 } {
            let mut body = vec![t as u8];
            body.extend(ZIGZAG.iter().map(|&at| self.tables[t][at as usize]));
            segment(out, 0xDB, &body);
        }
        let (w, h) = (self.img.w as u16, self.img.h as u16);
        let mut body = vec![8, (h >> 8) as u8, h as u8, (w >> 8) as u8, w as u8];
        if self.grey {
            body.extend_from_slice(&[1, 1, 0x11, 0]);
        } else {
            let y = (self.sub << 4 | self.sub) as u8;
            body.extend_from_slice(&[3, 1, y, 0, 2, 0x11, 1, 3, 0x11, 1]);
        }
        segment(out, 0xC0, &body);
        for (k, c) in codes.iter().enumerate() {
            // (First the codes for a block's first number, then for the rest: brightness's, then colour's.)
            let mut body = vec![((k & 1) << 4 | k >> 1) as u8];
            body.extend_from_slice(&c.lengths[1..]);
            body.extend_from_slice(&c.values);
            segment(out, 0xC4, &body);
        }
        if self.grey {
            segment(out, 0xDA, &[1, 1, 0x00, 0, 63, 0]);
        } else {
            segment(out, 0xDA, &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);
        }
    }

    /// Once over the whole picture, block by block in the file's order: `each` is given, for
    /// everything to be written, which table of codes it's written by (0 and 1 brightness's
    /// first number and the rest, 2 and 3 colour's), its value, and the bits that follow the
    /// value's code and how many.
    fn sweep(&self, numbers: &mut [i16], per_row: usize, each: &mut impl FnMut(usize, u8, u32, u32)) {
        // A block's first number is written as its difference from the one before it in
        // the same part of the picture.
        let mut before = [0i32; 3];
        for first in (0..self.units_y).step_by(GROUP) {
            let rows = GROUP.min(self.units_y - first);
            let shared = par::Shared(numbers.as_mut_ptr());
            par::run(rows, &|i| {
                let shared = &shared;
                // SAFETY: each row of units has its own stretch of the numbers.
                let out = unsafe { core::slice::from_raw_parts_mut(shared.0.add(i * per_row), per_row) };
                self.unit_row(first + i, out);
            });
            for (k, block) in numbers[..rows * per_row].chunks_exact(64).enumerate() {
                let part = self.parts[k % self.parts.len()];
                let table = if part == 0 { 0 } else { 2 };
                let level = block[0] as i32;
                let (size, more) = sized(level - before[part]);
                before[part] = level;
                each(table, size as u8, more, size);
                // The rest, from the coarsest pattern to the finest (the order they're kept
                // in already), straight from one that isn't nothing to the next.
                let mut left = 0u64;
                for (k, &v) in block.iter().enumerate().skip(1) {
                    left |= ((v != 0) as u64) << k;
                }
                let mut last = 0;
                while left != 0 {
                    let k = left.trailing_zeros() as usize;
                    left &= left - 1;
                    let mut zeros = (k - last - 1) as u32;
                    // (Sixteen zeros have a value of their own.)
                    while zeros > 15 {
                        each(table + 1, 0xF0, 0, 0);
                        zeros -= 16;
                    }
                    let (size, more) = sized(block[k] as i32);
                    each(table + 1, (zeros << 4 | size) as u8, more, size);
                    last = k;
                }
                if last < 63 {
                    // (The rest of the block is zeros.)
                    each(table + 1, 0, 0, 0);
                }
            }
        }
    }

    /// One row of units: its samples made from the pixels, and every block's 64 numbers
    /// (transformed, divided, in the order they're written) into `out`, unit after unit.
    fn unit_row(&self, uy: usize, out: &mut [i16]) {
        let (w, h, sub) = (self.img.w, self.img.h, self.sub);
        // The picture's width made up to whole units: its last pixel repeated.
        let wide = self.units_x * 8 * sub;
        let tall = 8 * sub;
        let y0 = uy * tall;
        let parts = if self.grey { 1 } else { 3 };
        // Full-detail rows of each part (below the picture's last row: that row again).
        let mut full = vec![0u8; parts * tall * wide];
        {
            let (ys, rest) = full.split_at_mut(tall * wide);
            let (cbs, crs) = rest.split_at_mut(rest.len() / 2);
            for r in 0..tall {
                let sy = (y0 + r).min(h - 1);
                let px = &self.img.px[sy * w..sy * w + w];
                let y = &mut ys[r * wide..(r + 1) * wide];
                if self.grey {
                    for (y, &p) in y[..w].iter_mut().zip(px) {
                        *y = p as u8;
                    }
                } else {
                    let cb = &mut cbs[r * wide..(r + 1) * wide];
                    let cr = &mut crs[r * wide..(r + 1) * wide];
                    // (The reference encoder's fixed-point sums, 16 bits after the point.)
                    for (((y, cb), cr), &p) in y[..w].iter_mut().zip(cb[..w].iter_mut()).zip(cr[..w].iter_mut()).zip(px) {
                        let (r, g, b) = (p >> 16 & 255, p >> 8 & 255, p & 255);
                        *y = ((19595 * r + 38470 * g + 7471 * b + 32768) >> 16) as u8;
                        // (The two of colour are about 128; what's taken away can't come to more.)
                        *cb = (((128 << 16) + 32767 + 32768 * b - 11059 * r - 21709 * g) >> 16) as u8;
                        *cr = (((128 << 16) + 32767 + 32768 * r - 27439 * g - 5329 * b) >> 16) as u8;
                    }
                    let last = cb[w - 1];
                    cb[w..].fill(last);
                    let last = cr[w - 1];
                    cr[w..].fill(last);
                }
                let last = y[w - 1];
                y[w..].fill(last);
            }
        }
        // The colour at half the detail: each sample the mean of four, rounded down and up
        // by turns. (Below the last pair of the picture's rows: that pair's row again.)
        let mut half = Vec::new();
        if sub == 2 {
            half = vec![0u8; 2 * 8 * (wide / 2)];
            let last = h.div_ceil(2) - 1;
            for part in 0..2 {
                let from = &full[(1 + part) * tall * wide..(2 + part) * tall * wide];
                for j in 0..8 {
                    let pair = (uy * 8 + j).min(last);
                    let (a, b) = ((pair * 2).min(h - 1) - y0, (pair * 2 + 1).min(h - 1) - y0);
                    let (a, b) = (&from[a * wide..(a + 1) * wide], &from[b * wide..(b + 1) * wide]);
                    let to = &mut half[(part * 8 + j) * (wide / 2)..(part * 8 + j + 1) * (wide / 2)];
                    for ((o, a), b) in to.chunks_exact_mut(2).zip(a.chunks_exact(4)).zip(b.chunks_exact(4)) {
                        o[0] = ((a[0] as u16 + a[1] as u16 + b[0] as u16 + b[1] as u16 + 1) >> 2) as u8;
                        o[1] = ((a[2] as u16 + a[3] as u16 + b[2] as u16 + b[3] as u16 + 2) >> 2) as u8;
                    }
                }
            }
        }
        // Blocks of brightness the picture really has, across and down (the rest of a unit
        // at the right or bottom edge is made up, as the reference encoder makes it up:
        // flat, at the level of the block written before it).
        let (real_x, real_y) = (w.div_ceil(8), h.div_ceil(8));
        let per_unit = self.parts.len();
        for ux in 0..self.units_x {
            let unit = &mut out[ux * per_unit * 64..(ux + 1) * per_unit * 64];
            for k in 0..sub * sub {
                let (bx, by) = (ux * sub + k % sub, uy * sub + k / sub);
                if by >= real_y || bx >= real_x {
                    // (Below the picture: the level of the last block of the row above in
                    // this unit. Right of it: of the block to the left.)
                    let like = if by >= real_y { (k / sub) * sub - 1 } else { k - 1 };
                    let level = unit[like * 64];
                    let block = &mut unit[k * 64..(k + 1) * 64];
                    block.fill(0);
                    block[0] = level;
                } else {
                    forward(&full, wide, (k / sub) * 8 * wide + bx * 8, &self.divide[0], &mut unit[k * 64..(k + 1) * 64]);
                }
            }
            for part in 0..per_unit - sub * sub {
                let block = &mut unit[(sub * sub + part) * 64..(sub * sub + part + 1) * 64];
                if sub == 2 {
                    forward(&half, wide / 2, part * 8 * (wide / 2) + ux * 8, &self.divide[1], block);
                } else {
                    forward(&full, wide, (1 + part) * tall * wide + ux * 8, &self.divide[1], block);
                }
            }
        }
    }
}

/// How a number is written: how many bits it takes (which is what gets a code), and those
/// bits (a negative number as one less, the format's way).
#[inline(always)]
fn sized(v: i32) -> (u32, u32) {
    let size = 32 - v.unsigned_abs().leading_zeros();
    let bits = if v < 0 { (v - 1) as u32 & ((1 << size) - 1) } else { v as u32 };
    (size, bits)
}

/// One 8-by-8 block of samples (at `at` in `samples`, rows `stride` apart) into its 64
/// numbers: the reference encoder's accurate whole-number transform (along the rows, then
/// down the columns, eight side by side each time, so the processor's wide registers can
/// take them together), each then divided by its table entry and rounded to the nearest.
fn forward(samples: &[u8], stride: usize, at: usize, divide: &Divide, out: &mut [i16]) {
    // (Sums written as ones that may wrap round: none can, with samples of 8 bits, but
    // sums that are checked for it can't be done eight at a time.)
    use core::num::Wrapping as W;
    type N = W<i32>;
    const BITS: usize = 13;
    const PASS1: usize = 2;
    const F_0_298: N = W(2446);
    const F_0_390: N = W(3196);
    const F_0_541: N = W(4433);
    const F_0_765: N = W(6270);
    const F_0_899: N = W(7373);
    const F_1_175: N = W(9633);
    const F_1_501: N = W(12299);
    const F_1_847: N = W(15137);
    const F_1_961: N = W(16069);
    const F_2_053: N = W(16819);
    const F_2_562: N = W(20995);
    const F_3_072: N = W(25172);
    #[inline(always)]
    fn cut(x: N, n: usize) -> N {
        (x + W(1 << (n - 1))) >> n
    }
    // Eight samples in a line into how much of each of eight patterns they hold.
    #[inline(always)]
    fn eight(d: [N; 8], second: bool) -> [N; 8] {
        let (t0, t7, t1, t6) = (d[0] + d[7], d[0] - d[7], d[1] + d[6], d[1] - d[6]);
        let (t2, t5, t3, t4) = (d[2] + d[5], d[2] - d[5], d[3] + d[4], d[3] - d[4]);
        let (t10, t13, t11, t12) = (t0 + t3, t0 - t3, t1 + t2, t1 - t2);
        let rest = if second { BITS + PASS1 } else { BITS - PASS1 };
        let (o0, o4) = if second { (cut(t10 + t11, PASS1), cut(t10 - t11, PASS1)) } else { ((t10 + t11) << PASS1, (t10 - t11) << PASS1) };
        let z1 = (t12 + t13) * F_0_541;
        let o2 = cut(z1 + t13 * F_0_765, rest);
        let o6 = cut(z1 - t12 * F_1_847, rest);
        let (z1, z2, z3, z4) = (t4 + t7, t5 + t6, t4 + t6, t5 + t7);
        let z5 = (z3 + z4) * F_1_175;
        let (t4, t5, t6, t7) = (t4 * F_0_298, t5 * F_2_053, t6 * F_3_072, t7 * F_1_501);
        let (z1, z2, z3, z4) = (z1 * -F_0_899, z2 * -F_2_562, z3 * -F_1_961 + z5, z4 * -F_0_390 + z5);
        [o0, cut(t7 + z1 + z4, rest), o2, cut(t6 + z2 + z3, rest), o4, cut(t5 + z2 + z4, rest), o6, cut(t4 + z1 + z3, rest)]
    }
    // `line[k][r]`: the sample at k in row r, about zero.
    let mut line = [[W(0i32); 8]; 8];
    for r in 0..8 {
        let row: &[u8; 8] = samples[at + r * stride..at + r * stride + 8].try_into().unwrap();
        for k in 0..8 {
            line[k][r] = W(row[k] as i32 - 128);
        }
    }
    // Along the rows, the eight rows side by side; kept turned over for the columns.
    let mut work = [[W(0i32); 8]; 8];
    {
        let mut along = [[W(0i32); 8]; 8];
        for r in 0..8 {
            let o = eight([line[0][r], line[1][r], line[2][r], line[3][r], line[4][r], line[5][r], line[6][r], line[7][r]], false);
            for k in 0..8 {
                along[k][r] = o[k];
            }
        }
        for r in 0..8 {
            for k in 0..8 {
                work[r][k] = along[k][r];
            }
        }
    }
    // Down the columns, the eight columns side by side.
    let mut down = [W(0i32); 64];
    for k in 0..8 {
        let o = eight([work[0][k], work[1][k], work[2][k], work[3][k], work[4][k], work[5][k], work[6][k], work[7][k]], true);
        for r in 0..8 {
            down[r * 8 + k] = o[r];
        }
    }
    // Each divided by its table entry, to the nearest (halves away from nothing); then put
    // in the order they're written, from the coarsest pattern to the finest.
    let mut divided = [0i16; 64];
    for i in 0..64 {
        let v = down[i].0;
        let q = ((v.unsigned_abs().wrapping_add(divide.half[i]) as u64 * divide.times[i] as u64) >> 32) as i32;
        divided[i] = if v < 0 { q.wrapping_neg() } else { q } as i16;
    }
    for (o, &at) in out[..64].iter_mut().zip(&ZIGZAG) {
        *o = divided[at as usize];
    }
}

/// A table of codes fitted to how often each value comes.
struct Codes {
    /// How many codes there are of each length (1 to 16), and the values in the order of
    /// their codes: what the file says.
    lengths: [u8; 17],
    values: Vec<u8>,
    /// Each value's code and its length.
    code: [(u16, u8); 256],
}

impl Codes {
    /// The shortest codes for the commonest values, none longer than 16 bits: Huffman's
    /// way, with ties settled and the long codes shortened exactly as the reference encoder
    /// does it, so the file is the same as its file.
    fn fitted(count: &mut [u32; 257]) -> Codes {
        // (A value that never comes, counted once: it takes the one code that's all ones,
        // which the format doesn't allow a real value to have.)
        count[256] = 1;
        let mut size = [0usize; 257];
        let mut others = [usize::MAX; 257];
        loop {
            // The two rarest (of equals, the later one).
            let rarest = |but: usize| (0..257).filter(|&i| count[i] != 0 && i != but).fold((usize::MAX, u32::MAX), |best, i| if count[i] <= best.1 { (i, count[i]) } else { best }).0;
            let mut a = rarest(usize::MAX);
            let mut b = rarest(a);
            if b == usize::MAX {
                break;
            }
            // Joined into one: every value under either gets a bit longer.
            count[a] += count[b];
            count[b] = 0;
            size[a] += 1;
            while others[a] != usize::MAX {
                a = others[a];
                size[a] += 1;
            }
            others[a] = b;
            size[b] += 1;
            while others[b] != usize::MAX {
                b = others[b];
                size[b] += 1;
            }
        }
        let mut of_length = [0i32; 33];
        for &s in size.iter().filter(|&&s| s > 0) {
            of_length[s.min(32)] += 1;
        }
        // Codes longer than 16 bits: a pair of the longest made one shorter, by lengthening
        // a shorter code beside them (the format's own recipe).
        for i in (17..=32).rev() {
            while of_length[i] > 0 {
                let mut j = i - 2;
                while of_length[j] == 0 {
                    j -= 1;
                }
                of_length[i] -= 2;
                of_length[i - 1] += 1;
                of_length[j + 1] += 2;
                of_length[j] -= 1;
            }
        }
        // (The value that never comes gives up its code: the longest.)
        let mut longest = 16;
        while of_length[longest] == 0 {
            longest -= 1;
        }
        of_length[longest] -= 1;
        let mut c = Codes { lengths: [0; 17], values: Vec::new(), code: [(0, 0); 256] };
        for len in 1..=16 {
            c.lengths[len] = of_length[len] as u8;
        }
        // The values by how long their codes came out at first, then by value.
        for len in 1..=32 {
            c.values.extend((0..256).filter(|&v| size[v] == len).map(|v| v as u8));
        }
        let (mut next, mut at) = (0u16, 0);
        for len in 1..=16 {
            for _ in 0..c.lengths[len] {
                c.code[c.values[at] as usize] = (next, len as u8);
                next += 1;
                at += 1;
            }
            next <<= 1;
        }
        c
    }
}

/// The picture's bits as they're written: the first bit the highest of the first byte, and
/// after any byte that comes out 0xFF a 0 that isn't part of them.
struct Bits {
    bytes: Vec<u8>,
    hold: u64,
    n: u32,
}

impl Bits {
    /// `len` more bits (up to 27).
    #[inline(always)]
    fn put(&mut self, bits: u32, len: u32) {
        self.hold = self.hold << len | bits as u64;
        self.n += len;
        if self.n >= 32 {
            self.n -= 32;
            let four = (self.hold >> self.n) as u32;
            // (No byte of the four is 0xFF: all four at once.)
            if (!four).wrapping_sub(0x0101_0101) & four & 0x8080_8080 == 0 {
                self.bytes.extend_from_slice(&four.to_be_bytes());
            } else {
                for b in four.to_be_bytes() {
                    self.byte(b);
                }
            }
        }
    }

    fn byte(&mut self, b: u8) {
        self.bytes.push(b);
        if b == 0xFF {
            self.bytes.push(0);
        }
    }

    /// The last bits, made up to a whole byte with ones.
    fn end(&mut self) {
        self.put(0x7F, 7);
        while self.n >= 8 {
            self.n -= 8;
            self.byte((self.hold >> self.n) as u8);
        }
        self.n = 0;
    }
}
