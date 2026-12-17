//! JPEG pictures, read by Theos itself (until December 2026, by the `zune-jpeg` library).
//!
//! What a JPEG is, for whoever reads on. The picture is kept not as red, green and blue but
//! as brightness and two colour differences (Y, Cb, Cr), the colour often at half the
//! detail across or down or both. Each of the three is cut into blocks of 8 by 8 samples;
//! a block is kept as 64 numbers that say how much of each of 64 wave patterns it has (the
//! discrete cosine transform), each divided by a number from a table (coarser for the fine
//! patterns: that's where the saving is) and rounded. Those numbers are packed with Huffman
//! codes, block after block ("baseline"), or in several sweeps over the whole picture, a
//! few bits or a few patterns at a time ("progressive").
//!
//! Reading one is that backwards: the codes, the numbers times their table, the transform
//! turned back into samples, the colour brought up to full detail, and Y, Cb, Cr made red,
//! green and blue.
//!
//! **The same pixels as everyone's.** There's more than one way to do the last three steps,
//! and the ways differ by a unit here and there. This does them exactly as the reference
//! decoder nearly every other program uses (libjpeg, at its usual settings: the accurate
//! integer transform, colour brought up with a triangle filter, its fixed-point colour
//! sums), so a photo is the same picture in Theos as anywhere, to the last unit, and that
//! can be checked pixel for pixel (`tools/codectest jpeg`).
//!
//! Read: baseline and progressive, 8 bits a sample; grey, colour (as YCbCr or as RGB) and
//! four-colour print pictures (CMYK, YCCK); any detail for the colour the format allows;
//! restart marks. Not read (nor were they): 12 bits a sample, arithmetic coding, lossless.
//!
//! The last steps are shared out over the cores, a band of rows each.

use alloc::vec;
use alloc::vec::Vec;

use super::argb;
use crate::image::Image;

const DAMAGED: &str = "Damaged JPEG file";
const NOT_ONE: &str = "Not a valid JPEG";

/// Where each of a block's 64 numbers goes: they're kept from the coarsest pattern to the
/// finest, which zigzags through the 8 by 8.
pub(super) const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55,
    62, 63,
];

/// What a JPEG says about itself before its picture.
pub struct Info {
    pub w: usize,
    pub h: usize,
    /// 1 grey, 3 colour, 4 print colours.
    pub components: usize,
    pub progressive: bool,
}

/// A JPEG's size and kind, from its headers.
pub fn info(bytes: &[u8]) -> Option<Info> {
    let d = Decoder::headers(bytes).ok()?;
    Some(Info { w: d.w, h: d.h, components: d.comps.len(), progressive: d.progressive })
}

/// The picture.
pub fn decode(bytes: &[u8]) -> Result<Image, &'static str> {
    decode_scaled(bytes, 8)
}

/// The picture at `eighths` eighths of its size (1, 2, 4 or 8), each side rounded up: the
/// smaller sizes for little more than reading the file, as each block of 8 by 8 is turned
/// straight into 1, 2 or 4 samples across (libjpeg's reduced transforms, so the pixels are
/// its pixels at that size too). The colour, kept at half the detail, is made at twice the
/// size where that saves bringing it up afterwards, as libjpeg does.
pub fn decode_scaled(bytes: &[u8], eighths: usize) -> Result<Image, &'static str> {
    let mut d = Decoder::headers(bytes)?;
    crate::image::check_size(d.w, d.h)?;
    d.size = match eighths {
        1 | 2 | 4 => eighths,
        _ => 8,
    };
    d.scans()?;
    Ok(d.picture())
}

// ---- Huffman codes ----------------------------------------------------------------------------

/// One table of codes: which value each code stands for.
struct Codes {
    /// By the next 9 bits: the code's length times 256 plus its value; 0 where the code is
    /// longer.
    quick: [u16; 512],
    /// For the longer ones (the format's own way): for each length, the largest code of
    /// that length (-1: none), and what to add to a code to find its value's place.
    largest: [i32; 18],
    offset: [i32; 17],
    values: [u8; 256],
    /// Where a code and the small number after it fit in 9 bits together: the number times
    /// 256, plus 16 times how many zeros come before it, plus how many bits both took; 0
    /// where they don't fit. (Most of a photo's numbers are small ones like these.)
    both: [i16; 512],
}

impl Codes {
    /// From how many codes there are of each length (1 to 16) and their values in order.
    fn new(counts: &[u8], values: &[u8]) -> Option<Codes> {
        let mut c = Codes { quick: [0; 512], largest: [-1; 18], offset: [0; 17], values: [0; 256], both: [0; 512] };
        let total: usize = counts.iter().map(|&n| n as usize).sum();
        if total > 256 || values.len() < total {
            return None;
        }
        c.values[..total].copy_from_slice(&values[..total]);
        let (mut code, mut at) = (0i32, 0usize);
        for len in 1..=16usize {
            let n = counts[len - 1] as usize;
            c.offset[len] = at as i32 - code;
            for k in 0..n {
                if len <= 9 {
                    // Every 9 bits that begin with this code.
                    let first = ((code as usize + k) << (9 - len)) & 511;
                    for q in &mut c.quick[first..first + (1 << (9 - len))] {
                        *q = (len as u16) << 8 | values[at + k] as u16;
                    }
                }
            }
            at += n;
            code += n as i32;
            // (More codes of this length than there's room for.)
            if code > 1 << len {
                return None;
            }
            c.largest[len] = if n > 0 { code - 1 } else { -1 };
            code <<= 1;
        }
        c.largest[17] = i32::MAX;
        for i in 0..512usize {
            let q = c.quick[i];
            let (len, zeros, size) = ((q >> 8) as usize, (q >> 4) as i16 & 15, (q & 15) as usize);
            if q != 0 && size != 0 && len + size <= 9 {
                // (The bits after the code are the number, kept the format's way.)
                let v = (((i << len) & 511) >> (9 - size)) as i16;
                let v = if v < 1 << (size - 1) { v - (1 << size) + 1 } else { v };
                c.both[i] = v << 8 | zeros << 4 | (len + size) as i16;
            }
        }
        Some(c)
    }
}

/// The packed picture, read a few bits at a time (the first bit is the highest of the first
/// byte). In it a byte 0xFF is followed by a 0 that isn't part of it; 0xFF and anything
/// else is a mark, which ends what can be read: from there on the bits are zeros.
struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    /// The next `n` bits, at the top.
    buf: u64,
    n: u32,
    /// How many of those (the last of them) are zeros put there because the bytes had run
    /// out or a mark was reached.
    made_up: u32,
}

impl Bits<'_> {
    #[inline(always)]
    fn fill(&mut self) {
        // Eight bytes at once where none of them is 0xFF (so none is a mark or needs its
        // 0 taken out): as many of them as there's room for.
        if let Some(eight) = self.data.get(self.pos..self.pos + 8) {
            let v = u64::from_be_bytes([eight[0], eight[1], eight[2], eight[3], eight[4], eight[5], eight[6], eight[7]]);
            if (!v).wrapping_sub(0x0101_0101_0101_0101) & v & 0x8080_8080_8080_8080 == 0 && self.n <= 56 {
                let bytes = (64 - self.n) / 8;
                let kept = if bytes == 8 { v } else { v >> (64 - bytes * 8) << (64 - bytes * 8) };
                self.buf |= kept >> self.n;
                self.pos += bytes as usize;
                self.n += bytes * 8;
                return;
            }
        }
        while self.n <= 56 {
            let byte = match self.data.get(self.pos) {
                Some(&0xFF) => match self.data.get(self.pos + 1) {
                    Some(&0) => {
                        self.pos += 2;
                        0xFF
                    }
                    _ => {
                        self.made_up += 8;
                        0
                    }
                },
                Some(&b) => {
                    self.pos += 1;
                    b
                }
                None => {
                    self.made_up += 8;
                    0
                }
            };
            self.buf |= (byte as u64) << (56 - self.n);
            self.n += 8;
        }
    }

    /// The next `k` bits (1 to 16).
    #[inline(always)]
    fn take(&mut self, k: u32) -> i32 {
        if self.n < k {
            self.fill();
        }
        let v = (self.buf >> (64 - k)) as i32;
        self.buf <<= k;
        self.n -= k;
        v
    }

    /// The next value by a table of codes.
    #[inline(always)]
    fn value(&mut self, codes: &Codes) -> Result<u8, &'static str> {
        if self.n < 16 {
            self.fill();
        }
        let q = codes.quick[(self.buf >> 55) as usize];
        if q != 0 {
            let len = (q >> 8) as u32;
            self.buf <<= len;
            self.n -= len;
            return Ok(q as u8);
        }
        let mut len = 10;
        let mut code = (self.buf >> 54) as i32;
        while code > codes.largest[len] {
            len += 1;
            code = (self.buf >> (64 - len)) as i32;
        }
        if len > 16 {
            return Err(DAMAGED);
        }
        self.buf <<= len;
        self.n -= len as u32;
        Ok(codes.values[((code + codes.offset[len]) & 255) as usize])
    }

    /// A number of `size` bits as the format keeps signed numbers: the upper half of what
    /// fits is itself, the lower half stands for the negative ones.
    #[inline(always)]
    fn number(&mut self, size: u32) -> i32 {
        if size == 0 {
            return 0;
        }
        let v = self.take(size);
        if v < 1 << (size - 1) {
            v - (1 << size) + 1
        } else {
            v
        }
    }

    /// Whether more bits have been taken than there really were (some of the made-up ones).
    fn overdrawn(&self) -> bool {
        self.made_up > self.n
    }

    /// Past the bits in hand to the next mark, which is given (0 if there's none where
    /// one should be).
    fn mark(&mut self) -> u8 {
        self.buf = 0;
        self.n = 0;
        self.made_up = 0;
        // (Bytes in hand that weren't used are gone already; a mark may have fill bytes
        // of 0xFF before it.)
        while self.pos + 1 < self.data.len() {
            if self.data[self.pos] == 0xFF && self.data[self.pos + 1] != 0 && self.data[self.pos + 1] != 0xFF {
                self.pos += 2;
                return self.data[self.pos - 1];
            }
            self.pos += 1;
        }
        0
    }
}

// ---- the picture's parts ------------------------------------------------------------------------

/// One of the picture's components (Y, Cb, Cr; or grey; or four print colours).
struct Component {
    id: u8,
    /// How many of its blocks go in one unit across and down (its detail beside the others').
    h: usize,
    v: usize,
    /// Which table its numbers are divided by.
    table: usize,
    /// Its samples: `across` blocks by `down` blocks of 8 by 8, a row after another.
    across: usize,
    down: usize,
    plane: Vec<u8>,
    /// How many of those samples are the picture's own (the rest pads out whole units).
    wide: usize,
    tall: usize,
    /// For a progressive picture: its blocks' numbers as they build up over the sweeps.
    numbers: Vec<i16>,
    /// How many samples across (and down) each block is made: 8, or fewer for a smaller
    /// picture (`decode_scaled`).
    size: usize,
}

struct Decoder<'a> {
    data: &'a [u8],
    /// Where the first sweep's mark is.
    first_scan: usize,
    w: usize,
    h: usize,
    progressive: bool,
    comps: Vec<Component>,
    hmax: usize,
    vmax: usize,
    /// The picture's size in eighths (8: whole).
    size: usize,
    tables: [[u16; 64]; 4],
    dc: [Option<Codes>; 4],
    ac: [Option<Codes>; 4],
    /// A restart mark comes after this many units (0: none).
    restart: usize,
    /// What an Adobe program's mark says of the colours (0: as they are; 1: YCbCr; 2: YCCK).
    adobe: Option<u8>,
    jfif: bool,
}

fn be16(d: &[u8], at: usize) -> usize {
    (d[at] as usize) << 8 | d[at + 1] as usize
}

impl<'a> Decoder<'a> {
    /// Everything before the first sweep: the size, the components, the tables.
    fn headers(data: &'a [u8]) -> Result<Decoder<'a>, &'static str> {
        if !data.starts_with(&[0xFF, 0xD8]) {
            return Err(NOT_ONE);
        }
        let mut d = Decoder { data, first_scan: 0, w: 0, h: 0, progressive: false, comps: Vec::new(), hmax: 1, vmax: 1, size: 8, tables: [[1; 64]; 4], dc: [None, None, None, None], ac: [None, None, None, None], restart: 0, adobe: None, jfif: false };
        let mut at = 2;
        loop {
            let (mark, body, next) = d.segment(at).ok_or(NOT_ONE)?;
            match mark {
                // The picture's size and components: baseline, its 8-bit extension, progressive.
                0xC0 | 0xC1 | 0xC2 => {
                    if !d.comps.is_empty() || body.len() < 6 || body[0] != 8 {
                        return Err(if body.first().is_some_and(|&p| p != 8) { "Unsupported JPEG (not 8 bits a sample)" } else { NOT_ONE });
                    }
                    d.progressive = mark == 0xC2;
                    (d.h, d.w) = (be16(body, 1), be16(body, 3));
                    let n = body[5] as usize;
                    if !matches!(n, 1 | 3 | 4) || body.len() < 6 + 3 * n || d.w == 0 || d.h == 0 {
                        return Err(NOT_ONE);
                    }
                    for c in body[6..6 + 3 * n].chunks_exact(3) {
                        let (h, v) = ((c[1] >> 4) as usize, (c[1] & 15) as usize);
                        if !(1..=4).contains(&h) || !(1..=4).contains(&v) || c[2] > 3 {
                            return Err(NOT_ONE);
                        }
                        d.comps.push(Component { id: c[0], h, v, table: c[2] as usize, across: 0, down: 0, plane: Vec::new(), wide: 0, tall: 0, numbers: Vec::new(), size: 8 });
                    }
                    d.hmax = d.comps.iter().map(|c| c.h).max().unwrap_or(1);
                    d.vmax = d.comps.iter().map(|c| c.v).max().unwrap_or(1);
                }
                // The other ways of keeping a picture, which this doesn't read.
                0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return Err("Unsupported JPEG (a rare kind)"),
                0xDA => {
                    if d.comps.is_empty() {
                        return Err(NOT_ONE);
                    }
                    d.first_scan = at;
                    return Ok(d);
                }
                0xD9 => return Err(NOT_ONE),
                _ => d.table_segment(mark, body)?,
            }
            at = next;
        }
    }

    /// The segment at `at`: its mark, its body, and where the next one starts.
    fn segment(&self, mut at: usize) -> Option<(u8, &'a [u8], usize)> {
        let d = self.data;
        // (Anything before a mark is skipped, and a mark may have 0xFF fill bytes before it.)
        while at + 1 < d.len() && !(d[at] == 0xFF && d[at + 1] != 0 && d[at + 1] != 0xFF) {
            at += 1;
        }
        let mark = *d.get(at + 1)?;
        // (Marks with nothing after them.)
        if matches!(mark, 0xD0..=0xD9 | 0x01) {
            return Some((mark, &[], at + 2));
        }
        let len = be16(d.get(at + 2..at + 4)?, 0);
        let body = d.get(at + 4..at + 2 + len)?;
        Some((mark, body, at + 2 + len))
    }

    /// A segment that sets something for what follows: a dividing table, a table of codes,
    /// how often restart marks come, what kind of colours.
    fn table_segment(&mut self, mark: u8, body: &[u8]) -> Result<(), &'static str> {
        match mark {
            0xDB => {
                let mut b = body;
                while let Some(&first) = b.first() {
                    let (wide, which) = (first >> 4 != 0, (first & 15) as usize);
                    let need = 1 + if wide { 128 } else { 64 };
                    if which > 3 || b.len() < need {
                        return Err(DAMAGED);
                    }
                    for k in 0..64 {
                        self.tables[which][k] = if wide { be16(b, 1 + 2 * k) as u16 } else { b[1 + k] as u16 };
                    }
                    b = &b[need..];
                }
            }
            0xC4 => {
                let mut b = body;
                while b.len() >= 17 {
                    let (ac, which) = (b[0] >> 4 != 0, (b[0] & 15) as usize);
                    let total: usize = b[1..17].iter().map(|&n| n as usize).sum();
                    if which > 3 || b.len() < 17 + total {
                        return Err(DAMAGED);
                    }
                    let codes = Codes::new(&b[1..17], &b[17..17 + total]).ok_or(DAMAGED)?;
                    if ac {
                        self.ac[which] = Some(codes);
                    } else {
                        self.dc[which] = Some(codes);
                    }
                    b = &b[17 + total..];
                }
            }
            0xDD if body.len() >= 2 => self.restart = be16(body, 0),
            0xE0 if body.starts_with(b"JFIF\0") => self.jfif = true,
            0xEE if body.len() >= 12 && body.starts_with(b"Adobe") => self.adobe = Some(body[11]),
            _ => {}
        }
        Ok(())
    }

    /// Every sweep, until the picture's end mark (or the bytes run out: what there is of a
    /// picture cut short is shown, the rest grey, as other programs show it).
    fn scans(&mut self) -> Result<(), &'static str> {
        let (w, h, hmax, vmax, progressive) = (self.w, self.h, self.hmax, self.vmax, self.progressive);
        // Whole units across and down (a unit: one block of the coarsest component, more of
        // the finer ones).
        let (units_x, units_y) = (w.div_ceil(8 * hmax), h.div_ceil(8 * vmax));
        let least = self.size;
        for c in &mut self.comps {
            (c.across, c.down) = (units_x * c.h, units_y * c.v);
            // A component kept at less detail is made bigger by the transform where that
            // brings it to the picture's size, instead of being brought up afterwards.
            c.size = least;
            while c.size < 8 && (hmax * least) % (c.h * c.size * 2) == 0 && (vmax * least) % (c.v * c.size * 2) == 0 {
                c.size *= 2;
            }
            (c.wide, c.tall) = ((w * c.h * c.size).div_ceil(hmax * 8), (h * c.v * c.size).div_ceil(vmax * 8));
            c.plane = vec![128; c.across * c.size * c.down * c.size];
            if progressive {
                c.numbers = vec![0; c.across * c.down * 64];
            }
        }
        let mut at = self.first_scan;
        let mut sweeps = 0;
        loop {
            let Some((mark, body, next)) = self.segment(at) else { break };
            match mark {
                0xDA => {
                    at = self.scan(body, next)?;
                    sweeps += 1;
                }
                0xD9 => break,
                _ => {
                    self.table_segment(mark, body)?;
                    at = next;
                }
            }
        }
        if sweeps == 0 {
            return Err(DAMAGED);
        }
        if progressive {
            // The numbers are all in: each block times its table, and turned back into samples.
            for c in &mut self.comps {
                let table = &self.tables[c.table];
                let (n, stride) = (c.size, c.across * c.size);
                for b in 0..c.across * c.down {
                    let mut block = [0i32; 64];
                    for k in 0..64 {
                        block[ZIGZAG[k] as usize] = c.numbers[b * 64 + ZIGZAG[k] as usize] as i32 * table[k] as i32;
                    }
                    let (bx, by) = (b % c.across, b / c.across);
                    turn_back(&block, &mut c.plane[by * n * stride + bx * n..], stride, n);
                }
                c.numbers = Vec::new();
            }
        }
        Ok(())
    }

    /// One sweep: its header (`body`) and then its packed bits from `at` on. Answers where
    /// the next segment starts.
    fn scan(&mut self, body: &[u8], at: usize) -> Result<usize, &'static str> {
        let n = *body.first().ok_or(DAMAGED)? as usize;
        if n == 0 || n > 4 || body.len() < 4 + 2 * n {
            return Err(DAMAGED);
        }
        // Which components, and which tables of codes each uses.
        let mut which = [(0usize, 0usize, 0usize); 4];
        for (k, c) in body[1..1 + 2 * n].chunks_exact(2).enumerate() {
            let index = self.comps.iter().position(|comp| comp.id == c[0]).ok_or(DAMAGED)?;
            which[k] = (index, (c[1] >> 4) as usize & 3, (c[1] & 15) as usize & 3);
        }
        let which = &which[..n];
        let (first, last, high, low) = (body[1 + 2 * n] as usize, body[2 + 2 * n] as usize, (body[3 + 2 * n] >> 4) as u32, (body[3 + 2 * n] & 15) as u32);
        if self.progressive && (first > last || last > 63 || (first == 0 && last != 0) || (first > 0 && n != 1) || low > 13) {
            return Err(DAMAGED);
        }
        let mut bits = Bits { data: self.data, pos: at, buf: 0, n: 0, made_up: 0 };
        // A sweep over one component goes block by block over that component's own blocks;
        // over several, unit by unit, each unit so many blocks of each.
        let alone = n == 1;
        let (units_x, units_y) = if alone {
            // (Its own blocks, counted at the picture's whole size whatever size it's made.)
            let c = &self.comps[which[0].0];
            ((self.w * c.h).div_ceil(self.hmax).div_ceil(8), (self.h * c.v).div_ceil(self.vmax).div_ceil(8))
        } else {
            (self.w.div_ceil(8 * self.hmax), self.h.div_ceil(8 * self.vmax))
        };
        let mut before = [0i32; 4];
        let mut skip = 0u32;
        let mut until_restart = self.restart;
        for uy in 0..units_y {
            for ux in 0..units_x {
                if self.restart != 0 && until_restart == 0 {
                    // A restart mark: everything carried from block to block starts afresh.
                    // (One that's missing or out of turn: carry on from wherever the next is.)
                    let mark = bits.mark();
                    if !(0xD0..=0xD7).contains(&mark) {
                        bits.pos = bits.pos.saturating_sub(2);
                        return Ok(bits.pos);
                    }
                    before = [0; 4];
                    skip = 0;
                    until_restart = self.restart;
                }
                until_restart = until_restart.wrapping_sub(1);
                for (k, &(index, dc, ac)) in which.iter().enumerate() {
                    let c = &mut self.comps[index];
                    let (bw, bh) = if alone { (1, 1) } else { (c.h, c.v) };
                    for j in 0..bh {
                        for i in 0..bw {
                            let (bx, by) = (ux * bw + i, uy * bh + j);
                            if bx >= c.across || by >= c.down {
                                return Err(DAMAGED);
                            }
                            if self.progressive {
                                let block = &mut c.numbers[(by * c.across + bx) * 64..][..64];
                                if first == 0 {
                                    let codes = if high == 0 { Some(self.dc[dc].as_ref().ok_or(DAMAGED)?) } else { None };
                                    coarsest(&mut bits, codes, block, &mut before[k], low)?;
                                } else {
                                    let codes = self.ac[ac].as_ref().ok_or(DAMAGED)?;
                                    if high == 0 {
                                        finer_first(&mut bits, codes, block, first, last, low, &mut skip)?;
                                    } else {
                                        finer_more(&mut bits, codes, block, first, last, low, &mut skip)?;
                                    }
                                }
                            } else {
                                let (dc, ac) = (self.dc[dc].as_ref().ok_or(DAMAGED)?, self.ac[ac].as_ref().ok_or(DAMAGED)?);
                                let (n, stride) = (c.size, c.across * c.size);
                                whole_block(&mut bits, dc, ac, &self.tables[c.table], &mut before[k], &mut c.plane[by * n * stride + bx * n..], stride, n)?;
                            }
                        }
                    }
                }
                // (The sweep's bits ran out before its blocks did, in a file cut short or
                // damaged: what's been read stays, the rest is left as it was.)
                if bits.overdrawn() {
                    return Ok(bits.pos);
                }
            }
        }
        Ok(bits.pos)
    }

    /// The samples made the picture: the colour brought up to full detail and turned into
    /// red, green and blue, a band of rows on each core.
    fn picture(&self) -> Image {
        let (w, h) = self.out_size();
        let mut px = vec![0u32; w * h];
        let kind = self.colours();
        const BAND: usize = 16;
        let out = crate::math::par::Shared(px.as_mut_ptr());
        crate::math::par::run(h.div_ceil(BAND), &|band| {
            let out = &out;
            let mut made: [Vec<u8>; 4] = [vec![0; w + 8], vec![0; w + 8], vec![0; w + 8], vec![0; w + 8]];
            let mut work = vec![0u16; w + 8];
            for y in band * BAND..((band + 1) * BAND).min(h) {
                let mut rows: [&[u8]; 4] = [&[]; 4];
                for ((c, row), made) in self.comps.iter().zip(rows.iter_mut()).zip(made.iter_mut()) {
                    *row = self.full_row(c, y, made, &mut work);
                }
                // SAFETY: each band writes its own rows.
                let line = unsafe { core::slice::from_raw_parts_mut(out.0.add(y * w), w) };
                colour_row(kind, &rows, line);
            }
        });
        Image { w, h, px, opaque: true }
    }

    /// What the components are, as the reference decoder decides it.
    fn colours(&self) -> Colours {
        match self.comps.len() {
            1 => Colours::Grey,
            3 => {
                let ids = [self.comps[0].id, self.comps[1].id, self.comps[2].id];
                if self.jfif || matches!(self.adobe, Some(a) if a != 0) {
                    Colours::YCbCr
                } else if self.adobe == Some(0) || ids == [b'R', b'G', b'B'] {
                    Colours::Rgb
                } else {
                    Colours::YCbCr
                }
            }
            _ => {
                if self.adobe == Some(2) {
                    Colours::Ycck
                } else {
                    Colours::Cmyk
                }
            }
        }
    }

    /// Row `y` of the picture in one component, at the picture's full detail: as it is, or
    /// brought up from the component's coarser samples the reference decoder's way (the
    /// nearer sample three parts to the farther one's one, across and down; for other
    /// ratios, each sample repeated). Made in `out` where it has to be made.
    fn full_row<'s>(&'s self, c: &'s Component, y: usize, out: &'s mut [u8], work: &mut [u16]) -> &'s [u8] {
        let w = self.out_size().0;
        let stride = c.across * c.size;
        let row = |r: usize| &c.plane[r * stride..r * stride + stride];
        // The component's detail beside the picture's, counting what the transform made.
        let (h_in, v_in) = (c.h * c.size / self.size, c.v * c.size / self.size);
        let (fh, fv) = (self.hmax / h_in, self.vmax / v_in);
        let exact = self.hmax % h_in == 0 && self.vmax % v_in == 0;
        // (At an eighth of the size, colour is only ever repeated, as libjpeg repeats it.)
        let smooth = self.size > 1;
        let n = c.wide;
        if exact && fh == 1 && fv == 1 {
            return &row(y)[..w];
        } else if exact && fh == 2 && fv == 1 && smooth && n > 2 && out.len() >= 2 * n {
            let s = &row(y)[..n];
            let o = &mut out[..2 * n];
            o[0] = s[0];
            o[1] = ((s[0] as u16 * 3 + s[1] as u16 + 2) >> 2) as u8;
            for (pair, near) in o[2..2 * n - 2].chunks_exact_mut(2).zip(s.windows(3)) {
                let v = near[1] as u16 * 3;
                pair[0] = ((v + near[0] as u16 + 1) >> 2) as u8;
                pair[1] = ((v + near[2] as u16 + 2) >> 2) as u8;
            }
            o[2 * n - 2] = ((s[n - 1] as u16 * 3 + s[n - 2] as u16 + 1) >> 2) as u8;
            o[2 * n - 1] = s[n - 1];
        } else if exact && fh == 1 && fv == 2 && smooth {
            let (near, far, bias) = self.two_rows(c, y);
            for ((o, &near), &far) in out[..w].iter_mut().zip(&row(near)[..w]).zip(&row(far)[..w]) {
                *o = ((near as u16 * 3 + far as u16 + bias) >> 2) as u8;
            }
        } else if exact && fh == 2 && fv == 2 && smooth && n > 2 && out.len() >= 2 * n {
            let (near, far, _) = self.two_rows(c, y);
            let work = &mut work[..n];
            for ((k, &near), &far) in work.iter_mut().zip(&row(near)[..n]).zip(&row(far)[..n]) {
                *k = near as u16 * 3 + far as u16;
            }
            let o = &mut out[..2 * n];
            o[0] = ((work[0] * 4 + 8) >> 4) as u8;
            o[1] = ((work[0] * 3 + work[1] + 7) >> 4) as u8;
            for (pair, near) in o[2..2 * n - 2].chunks_exact_mut(2).zip(work.windows(3)) {
                pair[0] = ((near[1] * 3 + near[0] + 8) >> 4) as u8;
                pair[1] = ((near[1] * 3 + near[2] + 7) >> 4) as u8;
            }
            o[2 * n - 2] = ((work[n - 1] * 3 + work[n - 2] + 8) >> 4) as u8;
            o[2 * n - 1] = ((work[n - 1] * 4 + 7) >> 4) as u8;
        } else {
            // (Each sample repeated: any other ratio, and pictures too narrow for the rest.)
            let s = row((y * v_in / self.vmax).min(c.down * c.size - 1));
            for x in 0..w {
                out[x] = s[(x * h_in / self.hmax).min(stride - 1)];
            }
        }
        &out[..w]
    }

    /// The picture's size as it's made (a whole one, or `size` eighths of it).
    fn out_size(&self) -> (usize, usize) {
        ((self.w * self.size).div_ceil(8), (self.h * self.size).div_ceil(8))
    }

    /// For a component with half the rows: the row of its samples nearest to picture row
    /// `y`, the next nearest (the one above for an even row, below for an odd; at the
    /// picture's edge, the same again), and what's added before the sum is cut down.
    fn two_rows(&self, c: &Component, y: usize) -> (usize, usize, u16) {
        let near = (y / 2).min(c.tall - 1);
        if y % 2 == 0 {
            (near, near.saturating_sub(1), 1)
        } else {
            (near, (near + 1).min(c.tall - 1), 2)
        }
    }
}

// ---- a block's numbers ----------------------------------------------------------------------

/// A whole block of a baseline picture: its 64 numbers read, each times its table's, and
/// turned straight into samples. `before`: the block before's first number, which this
/// one's is told as a difference from.
fn whole_block(bits: &mut Bits, dc: &Codes, ac: &Codes, table: &[u16; 64], before: &mut i32, out: &mut [u8], stride: usize, n: usize) -> Result<(), &'static str> {
    let mut block = [0i32; 64];
    let size = bits.value(dc)? as u32;
    if size > 11 {
        return Err(DAMAGED);
    }
    *before = before.wrapping_add(bits.number(size));
    block[0] = before.wrapping_mul(table[0] as i32);
    let mut k = 1;
    let mut plain = true;
    while k < 64 {
        if bits.n < 16 {
            bits.fill();
        }
        let both = ac.both[(bits.buf >> 55) as usize] as i32;
        if both != 0 {
            k += (both >> 4 & 15) as usize;
            if k > 63 {
                return Err(DAMAGED);
            }
            bits.buf <<= both & 15;
            bits.n -= (both & 15) as u32;
            block[ZIGZAG[k] as usize] = (both >> 8) * table[k] as i32;
            plain = false;
            k += 1;
            continue;
        }
        let v = bits.value(ac)?;
        let (zeros, size) = ((v >> 4) as usize, (v & 15) as u32);
        if size == 0 {
            // (Sixteen zeros, or the rest of the block is zeros.)
            if zeros != 15 {
                break;
            }
            k += 16;
            continue;
        }
        k += zeros;
        if k > 63 {
            return Err(DAMAGED);
        }
        block[ZIGZAG[k] as usize] = bits.number(size) * table[k] as i32;
        plain = false;
        k += 1;
    }
    if plain {
        // Nothing but the first number: the whole block is one flat value (at any size).
        let v = ((block[0] as i64 + 4) >> 3) + 128;
        let v = v.clamp(0, 255) as u8;
        for r in 0..n {
            out[r * stride..r * stride + n].fill(v);
        }
    } else {
        turn_back(&block, out, stride, n);
    }
    Ok(())
}

/// A progressive picture's sweep over the first number of each block: its upper bits (with
/// codes, as a difference from the block before), or one more bit of it.
fn coarsest(bits: &mut Bits, codes: Option<&Codes>, block: &mut [i16], before: &mut i32, low: u32) -> Result<(), &'static str> {
    match codes {
        Some(codes) => {
            let size = bits.value(codes)? as u32;
            if size > 11 {
                return Err(DAMAGED);
            }
            *before = before.wrapping_add(bits.number(size));
            block[0] = before.wrapping_shl(low) as i16;
        }
        None => {
            if bits.take(1) == 1 {
                block[0] |= 1 << low;
            }
        }
    }
    Ok(())
}

/// A sweep that gives the numbers `first` to `last` of a block their upper bits. `skip`:
/// how many blocks to come have none of them.
fn finer_first(bits: &mut Bits, codes: &Codes, block: &mut [i16], first: usize, last: usize, low: u32, skip: &mut u32) -> Result<(), &'static str> {
    if *skip > 0 {
        *skip -= 1;
        return Ok(());
    }
    let mut k = first;
    while k <= last {
        let v = bits.value(codes)?;
        let (zeros, size) = ((v >> 4) as usize, (v & 15) as u32);
        if size != 0 {
            k += zeros;
            if k > 63 {
                return Err(DAMAGED);
            }
            block[ZIGZAG[k] as usize] = (bits.number(size) << low) as i16;
            k += 1;
        } else if zeros == 15 {
            k += 16;
        } else {
            // (This block is done, and so are the next so many.)
            *skip = (1 << zeros) - 1;
            if zeros > 0 {
                *skip += bits.take(zeros as u32) as u32;
            }
            break;
        }
    }
    Ok(())
}

/// A sweep that gives the numbers `first` to `last` one more bit each: those that are
/// something already get a bit that says whether to grow, and new ones (plus or minus the
/// bit's worth) appear among them.
fn finer_more(bits: &mut Bits, codes: &Codes, block: &mut [i16], first: usize, last: usize, low: u32, skip: &mut u32) -> Result<(), &'static str> {
    let (plus, minus) = (1i16 << low, (-1i16) << low);
    // One more bit for a number that's something already.
    let grow = |bits: &mut Bits, n: &mut i16| {
        if bits.take(1) == 1 && *n & plus == 0 {
            *n += if *n >= 0 { plus } else { minus };
        }
    };
    let mut k = first;
    if *skip == 0 {
        while k <= last {
            let v = bits.value(codes)?;
            let (mut zeros, size) = ((v >> 4) as i32, v & 15);
            let mut new = 0i16;
            if size != 0 {
                // (A new number is always the bit's worth, up or down.)
                new = if bits.take(1) == 1 { plus } else { minus };
            } else if zeros != 15 {
                *skip = 1 << zeros;
                if zeros > 0 {
                    *skip += bits.take(zeros as u32) as u32;
                }
                break;
            }
            // Past the numbers that are something (each given its bit) and `zeros` that
            // are nothing, to where the new one goes.
            while k <= last {
                let n = &mut block[ZIGZAG[k] as usize];
                if *n != 0 {
                    grow(bits, n);
                } else {
                    zeros -= 1;
                    if zeros < 0 {
                        break;
                    }
                }
                k += 1;
            }
            if new != 0 && k <= 63 {
                block[ZIGZAG[k] as usize] = new;
            }
            k += 1;
        }
    }
    if *skip > 0 {
        // The rest of this block has no new numbers: only bits for those that are something.
        while k <= last {
            let n = &mut block[ZIGZAG[k] as usize];
            if *n != 0 {
                grow(bits, n);
            }
            k += 1;
        }
        *skip -= 1;
    }
    Ok(())
}

// ---- numbers into samples -----------------------------------------------------------------------

/// The transform turned back: a block's 64 numbers (each already times its table's) into 8
/// rows of 8 samples at `out`, `stride` apart. The reference decoder's accurate integer
/// way, sum for sum (its `jidctint`), so the samples are the same as its to the last unit.
/// A block's numbers turned back into `n` by `n` samples (8, or 4, 2 or 1 for a smaller
/// picture).
fn turn_back(block: &[i32; 64], out: &mut [u8], stride: usize, n: usize) {
    match n {
        8 => samples(block, out, stride),
        4 => samples4(block, out, stride),
        2 => samples2(block, out, stride),
        _ => {
            // (Only the first number: the block's mean.)
            let v = (block[0].wrapping_add(4) >> 3).wrapping_add(128);
            out[0] = v.clamp(0, 255) as u8;
        }
    }
}

/// A block into 4 by 4 samples: libjpeg's reduced transform (`jpeg_idct_4x4`), which uses
/// only the numbers that a picture half as wide has room for.
fn samples4(block: &[i32; 64], out: &mut [u8], stride: usize) {
    use core::num::Wrapping as W;
    type N = W<i32>;
    const BITS: usize = 13;
    const PASS1: usize = 2;
    const F_0_211: N = W(1730);
    const F_0_509: N = W(4176);
    const F_0_601: N = W(4926);
    const F_0_765: N = W(6270);
    const F_0_899: N = W(7373);
    const F_1_061: N = W(8697);
    const F_1_451: N = W(11893);
    const F_1_847: N = W(15137);
    const F_2_172: N = W(17799);
    const F_2_562: N = W(20995);
    #[inline(always)]
    fn cut(x: N, n: usize) -> N {
        (x + W(1 << (n - 1))) >> n
    }
    // Four numbers out of eight (0, 2, 6 for the even part, 1, 3, 5, 7 for the odd).
    #[inline(always)]
    fn four(v: [N; 8], shift: usize) -> [N; 4] {
        let t0 = v[0] << (BITS + 1);
        let t2 = v[2] * F_1_847 - v[6] * F_0_765;
        let (t10, t12) = (t0 + t2, t0 - t2);
        let (z1, z2, z3, z4) = (v[7], v[5], v[3], v[1]);
        let o0 = -(z1 * F_0_211) + z2 * F_1_451 - z3 * F_2_172 + z4 * F_1_061;
        let o2 = -(z1 * F_0_509) - z2 * F_0_601 + z3 * F_0_899 + z4 * F_2_562;
        [cut(t10 + o2, shift), cut(t12 + o0, shift), cut(t12 - o0, shift), cut(t10 - o2, shift)]
    }
    let b = |i: usize| W(block[i]);
    let mut work = [[W(0i32); 8]; 4];
    for x in 0..8 {
        if x == 4 {
            continue;
        }
        let col = [b(x), b(8 + x), b(16 + x), b(24 + x), b(32 + x), b(40 + x), b(48 + x), b(56 + x)];
        let o = four(col, BITS - PASS1 + 1);
        for r in 0..4 {
            work[r][x] = o[r];
        }
    }
    for r in 0..4 {
        let o = four(work[r], BITS + PASS1 + 3 + 1);
        let line = &mut out[r * stride..r * stride + 4];
        for x in 0..4 {
            line[x] = (o[x] + W(128)).0.clamp(0, 255) as u8;
        }
    }
}

/// A block into 2 by 2 samples (`jpeg_idct_2x2`).
fn samples2(block: &[i32; 64], out: &mut [u8], stride: usize) {
    use core::num::Wrapping as W;
    type N = W<i32>;
    const BITS: usize = 13;
    const PASS1: usize = 2;
    const F_0_720: N = W(5906);
    const F_0_850: N = W(6967);
    const F_1_272: N = W(10426);
    const F_3_624: N = W(29692);
    #[inline(always)]
    fn cut(x: N, n: usize) -> N {
        (x + W(1 << (n - 1))) >> n
    }
    #[inline(always)]
    fn two(v: [N; 8], shift: usize) -> [N; 2] {
        let t10 = v[0] << (BITS + 2);
        let t0 = -(v[7] * F_0_720) + v[5] * F_0_850 - v[3] * F_1_272 + v[1] * F_3_624;
        [cut(t10 + t0, shift), cut(t10 - t0, shift)]
    }
    let b = |i: usize| W(block[i]);
    let mut work = [[W(0i32); 8]; 2];
    for x in [0, 1, 3, 5, 7] {
        let col = [b(x), b(8 + x), b(16 + x), b(24 + x), b(32 + x), b(40 + x), b(48 + x), b(56 + x)];
        let o = two(col, BITS - PASS1 + 2);
        work[0][x] = o[0];
        work[1][x] = o[1];
    }
    for r in 0..2 {
        let o = two(work[r], BITS + PASS1 + 3 + 2);
        out[r * stride] = (o[0] + W(128)).0.clamp(0, 255) as u8;
        out[r * stride + 1] = (o[1] + W(128)).0.clamp(0, 255) as u8;
    }
}

fn samples(block: &[i32; 64], out: &mut [u8], stride: usize) {
    // (Sums that wrap round rather than overflow: a damaged file's numbers can be anything.
    // In 32 bits, which a sound file's numbers never fill, so that eight columns or rows
    // can be worked at once by the processor's wide registers.)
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
    // Eight numbers that are a column (or a row) of the block, into the two halves their
    // eight samples are sums and differences of, before cutting down.
    #[inline(always)]
    fn eight(v: [N; 8]) -> ([N; 4], [N; 4]) {
        let z1 = (v[2] + v[6]) * F_0_541;
        let tmp2 = z1 - v[6] * F_1_847;
        let tmp3 = z1 + v[2] * F_0_765;
        let tmp0 = (v[0] + v[4]) << BITS;
        let tmp1 = (v[0] - v[4]) << BITS;
        let even = [tmp0 + tmp3, tmp1 + tmp2, tmp1 - tmp2, tmp0 - tmp3];
        let (mut t0, mut t1, mut t2, mut t3) = (v[7], v[5], v[3], v[1]);
        let (mut z1, mut z2, mut z3, mut z4) = (t0 + t3, t1 + t2, t0 + t2, t1 + t3);
        let z5 = (z3 + z4) * F_1_175;
        t0 *= F_0_298;
        t1 *= F_2_053;
        t2 *= F_3_072;
        t3 *= F_1_501;
        z1 *= -F_0_899;
        z2 *= -F_2_562;
        z3 *= -F_1_961;
        z4 *= -F_0_390;
        z3 += z5;
        z4 += z5;
        (even, [t0 + z1 + z3, t1 + z2 + z4, t2 + z2 + z3, t3 + z1 + z4])
    }
    // Down the columns, all eight side by side. What comes out is kept turned over (a
    // column of the block along a row of `work`), so that the rows can be worked side by
    // side as well.
    let mut work = [[W(0i32); 8]; 8];
    {
        let mut down = [[W(0i32); 8]; 8];
        for x in 0..8 {
            let col = [W(block[x]), W(block[8 + x]), W(block[16 + x]), W(block[24 + x]), W(block[32 + x]), W(block[40 + x]), W(block[48 + x]), W(block[56 + x])];
            let (e, o) = eight(col);
            for r in 0..4 {
                down[r][x] = cut(e[r] + o[3 - r], BITS - PASS1);
                down[7 - r][x] = cut(e[r] - o[3 - r], BITS - PASS1);
            }
        }
        for r in 0..8 {
            for x in 0..8 {
                work[x][r] = down[r][x];
            }
        }
    }
    // Along the rows, all eight side by side: `across[x][r]` is the sample at x in row r.
    let mut across = [[0u8; 8]; 8];
    for r in 0..8 {
        let row = [work[0][r], work[1][r], work[2][r], work[3][r], work[4][r], work[5][r], work[6][r], work[7][r]];
        let (e, o) = eight(row);
        for x in 0..4 {
            across[x][r] = (cut(e[x] + o[3 - x], BITS + PASS1 + 3) + W(128)).0.clamp(0, 255) as u8;
            across[7 - x][r] = (cut(e[x] - o[3 - x], BITS + PASS1 + 3) + W(128)).0.clamp(0, 255) as u8;
        }
    }
    for r in 0..8 {
        let line = &mut out[r * stride..r * stride + 8];
        for x in 0..8 {
            line[x] = across[x][r];
        }
    }
}

// ---- samples into colours ---------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Colours {
    Grey,
    YCbCr,
    Rgb,
    Cmyk,
    Ycck,
}

/// A row of pixels from a row of each component.
fn colour_row(kind: Colours, rows: &[&[u8]; 4], out: &mut [u32]) {
    // Y, Cb, Cr into red, green and blue, with the reference decoder's fixed-point sums
    // (16 bits after the point).
    #[inline(always)]
    fn rgb(y: u8, cb: u8, cr: u8) -> (u8, u8, u8) {
        let (y, cb, cr) = (y as i32, cb as i32 - 128, cr as i32 - 128);
        let r = y + ((91881 * cr + 32768) >> 16);
        let g = y + ((-22554 * cb - 46802 * cr + 32768) >> 16);
        let b = y + ((116130 * cb + 32768) >> 16);
        (r.clamp(0, 255) as u8, g.clamp(0, 255) as u8, b.clamp(0, 255) as u8)
    }
    // (One print colour's ink under the black's: both are kept as "how much paper shows".)
    #[inline(always)]
    fn under(c: u8, k: u8) -> u8 {
        let t = c as u32 * k as u32 + 128;
        ((t + (t >> 8)) >> 8) as u8
    }
    match kind {
        Colours::Grey => {
            for (o, &y) in out.iter_mut().zip(rows[0]) {
                *o = argb(255, y, y, y);
            }
        }
        Colours::YCbCr => {
            for (((o, &y), &cb), &cr) in out.iter_mut().zip(rows[0]).zip(rows[1]).zip(rows[2]) {
                let (r, g, b) = rgb(y, cb, cr);
                *o = argb(255, r, g, b);
            }
        }
        Colours::Rgb => {
            for (((o, &r), &g), &b) in out.iter_mut().zip(rows[0]).zip(rows[1]).zip(rows[2]) {
                *o = argb(255, r, g, b);
            }
        }
        Colours::Cmyk => {
            for (x, o) in out.iter_mut().enumerate() {
                let k = rows[3][x];
                *o = argb(255, under(rows[0][x], k), under(rows[1][x], k), under(rows[2][x], k));
            }
        }
        Colours::Ycck => {
            for (x, o) in out.iter_mut().enumerate() {
                let (r, g, b) = rgb(rows[0][x], rows[1][x], rows[2][x]);
                let k = rows[3][x];
                *o = argb(255, under(255 - r, k), under(255 - g, k), under(255 - b, k));
            }
        }
    }
}
