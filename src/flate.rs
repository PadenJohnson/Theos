//! Packing and unpacking the "deflate" way (RFC 1951), and its "zlib" wrapping (RFC 1950):
//! what's inside ZIP files, Word and Excel documents, e-books, PDFs and PNG pictures, and
//! how Theos's own spelling dictionary is kept.
//!
//! Until December 2026 this was the `miniz_oxide` library. It's Theos's own now.
//!
//! **Unpacking** has one right answer for any packed bytes, so it's checked byte for byte
//! against that library and against others (`tools/codectest`). It never trusts what it
//! reads: a damaged or cut-short stream is an error (or, for whoever asks with `some`, as
//! much as came out before the damage), never a panic and never more memory than it was
//! allowed.
//!
//! **Packing** has many right answers. This one looks for repeats the way zlib does at its
//! usual setting (the last 32,768 bytes, the longest of up to 128 earlier places that
//! start the same, and a look one byte further on before settling), and writes each stretch
//! with codes made for it, with the fixed codes, or as it is, whichever is shortest. It's
//! checked by unpacking what it packed, here and with another program, and by how small
//! the result is beside the library's.
//!
//! How deflate works, for whoever reads on: the bytes are told as a run of *literals* (a
//! byte as it is) and *matches* ("the next 37 bytes are the same as the 37 that began 1,204
//! bytes back"), and those are written with Huffman codes: short codes for what comes
//! often. A stream is a row of blocks; each says whether it's the last and which codes it
//! uses.

use alloc::vec;
use alloc::vec::Vec;

/// Why packed bytes couldn't be unpacked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrong {
    /// Something in them can't be deflate.
    Damaged,
    /// They stop before the end.
    CutShort,
    /// What they unpack to is more than was allowed.
    TooBig,
    /// It all unpacked, but its check sum (zlib's Adler-32) isn't what it says.
    BadSum,
}

/// Unpack plain deflate. `limit`: the most bytes it may come to.
pub fn inflate(data: &[u8], limit: usize) -> Result<Vec<u8>, Wrong> {
    let mut out = Vec::new();
    run(data, false, limit, &mut out).map(|()| out)
}

/// Unpack deflate in its zlib wrapping (two bytes before, a check sum after).
pub fn inflate_zlib(data: &[u8], limit: usize) -> Result<Vec<u8>, Wrong> {
    let mut out = Vec::new();
    run(data, true, limit, &mut out).map(|()| out)
}

/// As much as can be unpacked, from bytes that may be damaged or cut short (a PDF's
/// streams are read this way: most of a page is better than none). `zlib`: whether they're
/// wrapped. The second answer says whether everything was as it should be.
pub fn inflate_some(data: &[u8], zlib: bool, limit: usize) -> (Vec<u8>, bool) {
    let mut out = Vec::new();
    let whole = run(data, zlib, limit, &mut out).is_ok();
    (out, whole)
}

/// Whether bytes start as zlib-wrapped deflate does (the method "deflate", and the two
/// bytes dividing by 31, as the wrapping makes them).
pub fn is_zlib(data: &[u8]) -> bool {
    data.len() >= 2 && data[0] & 0x0F == 8 && data[0] >> 4 <= 7 && ((data[0] as u16) << 8 | data[1] as u16) % 31 == 0
}

/// zlib's check sum of bytes.
pub fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // (5,552 bytes is the most that can be added before the sums could pass 32 bits.)
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += byte as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    b << 16 | a
}

// ---- unpacking ------------------------------------------------------------------------------

/// The packed bytes, read a few bits at a time (the first bit of the stream is the lowest
/// bit of the first byte).
struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    /// The next `n` bits, lowest first. (Bits above `n` may be set: they're the stream's
    /// too, just not counted yet.)
    buf: u64,
    n: u32,
}

impl Bits<'_> {
    /// At least 56 bits in hand, unless the bytes are running out.
    #[inline(always)]
    fn fill(&mut self) {
        if self.pos + 8 <= self.data.len() {
            let mut w = [0u8; 8];
            w.copy_from_slice(&self.data[self.pos..self.pos + 8]);
            self.buf |= u64::from_le_bytes(w) << self.n;
            self.pos += ((63 - self.n) >> 3) as usize;
            self.n |= 56;
        } else {
            while self.n <= 56 && self.pos < self.data.len() {
                self.buf |= (self.data[self.pos] as u64) << self.n;
                self.pos += 1;
                self.n += 8;
            }
        }
    }

    #[inline(always)]
    fn peek(&self, k: u32) -> u32 {
        (self.buf & ((1u64 << k) - 1)) as u32
    }

    #[inline(always)]
    fn skip(&mut self, k: u32) {
        self.buf >>= k;
        self.n -= k;
    }

    /// The next `k` bits (up to 32), which must be in hand already (`fill`).
    #[inline(always)]
    fn take(&mut self, k: u32) -> Result<u32, Wrong> {
        if k > self.n {
            return Err(Wrong::CutShort);
        }
        let v = self.peek(k);
        self.skip(k);
        Ok(v)
    }

    /// On to the next whole byte, and the bytes in hand given back: what's left to read
    /// starts at `pos` again.
    fn to_byte(&mut self) {
        self.skip(self.n % 8);
        self.pos -= (self.n / 8) as usize;
        self.buf = 0;
        self.n = 0;
    }
}

/// Codes up to this long are looked up in one step.
const QUICK: u32 = 10;

/// One set of Huffman codes, for reading: which symbol each code stands for.
struct Codes {
    /// By the next `QUICK` bits: the code's length times 4096 plus its symbol; 0 where the
    /// code is longer than that (or there is none).
    quick: [u16; 1 << QUICK],
    /// For the longer ones, the usual way with canonical codes: for each length, the first
    /// code of that length, one past the last (moved up to 16 bits), and where its symbols
    /// start in `symbols`.
    first: [u16; 16],
    past: [u32; 17],
    start: [u16; 16],
    symbols: [u16; 320],
    lengths: [u8; 320],
}

fn reversed(code: u32, bits: u32) -> u32 {
    code.reverse_bits() >> (32 - bits)
}

impl Codes {
    /// From each symbol's code length (0: it has no code), as the format gives them.
    fn new(lens: &[u8]) -> Result<Codes, Wrong> {
        let mut c = Codes { quick: [0; 1 << QUICK], first: [0; 16], past: [0; 17], start: [0; 16], symbols: [0; 320], lengths: [0; 320] };
        let mut count = [0u32; 16];
        for &l in lens {
            count[l as usize] += 1;
        }
        count[0] = 0;
        // A set of codes must use up all the room there is, no more and no less. (Less is
        // let pass only where at most one symbol has a code at all: a block with a single
        // distance, say, or none. Any other gap means the lengths aren't what was written.)
        let room: u32 = (1..16).map(|i| count[i] << (15 - i)).sum();
        let used: u32 = count.iter().sum();
        if room > 1 << 15 || (room < 1 << 15 && used > 1) {
            return Err(Wrong::Damaged);
        }
        let mut next = [0u32; 16];
        let (mut code, mut k) = (0u32, 0u32);
        for i in 1..16 {
            next[i] = code;
            c.first[i] = code as u16;
            c.start[i] = k as u16;
            code += count[i];
            // (More codes of this length than there's room for.)
            if count[i] != 0 && code - 1 >= 1 << i {
                return Err(Wrong::Damaged);
            }
            c.past[i] = code << (16 - i);
            code <<= 1;
            k += count[i];
        }
        c.past[16] = 0x10000;
        for (symbol, &l) in lens.iter().enumerate() {
            let l = l as usize;
            if l == 0 {
                continue;
            }
            let at = (next[l] - c.first[l] as u32 + c.start[l] as u32) as usize;
            c.symbols[at] = symbol as u16;
            c.lengths[at] = l as u8;
            if l as u32 <= QUICK {
                let mut j = reversed(next[l], l as u32) as usize;
                while j < 1 << QUICK {
                    c.quick[j] = (l as u16) << 12 | symbol as u16;
                    j += 1 << l;
                }
            }
            next[l] += 1;
        }
        Ok(c)
    }

    /// The next symbol (the bits for it must be in hand: `fill`).
    #[inline(always)]
    fn read(&self, bits: &mut Bits) -> Result<u32, Wrong> {
        let q = self.quick[bits.peek(QUICK) as usize];
        if q != 0 {
            let l = (q >> 12) as u32;
            if l > bits.n {
                return Err(Wrong::CutShort);
            }
            bits.skip(l);
            return Ok(q as u32 & 0xFFF);
        }
        // A longer code: its bits the other way round are a number that's below `past`
        // for its own length and no shorter one.
        let k = reversed(bits.peek(16), 16);
        let mut l = QUICK + 1;
        while k >= self.past[l as usize] {
            l += 1;
        }
        if l >= 16 {
            return Err(Wrong::Damaged);
        }
        let at = ((k >> (16 - l)) as usize).wrapping_sub(self.first[l as usize] as usize).wrapping_add(self.start[l as usize] as usize);
        if at >= 320 || self.lengths[at] as u32 != l {
            return Err(Wrong::Damaged);
        }
        if l > bits.n {
            return Err(Wrong::CutShort);
        }
        bits.skip(l);
        Ok(self.symbols[at] as u32)
    }
}

/// What a length symbol (257 and up) starts at, and how many more bits say how much to add;
/// the same for distances.
const LEN_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_MORE: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DIST_MORE: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
/// The order the lengths of the code-length codes come in.
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// The fixed codes' lengths: for literals and lengths, and for distances (the last two
/// of each are codes nothing may use, there to fill the room).
fn fixed_lengths() -> ([u8; 288], [u8; 32]) {
    let mut l = [8u8; 288];
    l[144..256].fill(9);
    l[256..280].fill(7);
    (l, [5; 32])
}

fn run(data: &[u8], zlib: bool, limit: usize, out: &mut Vec<u8>) -> Result<(), Wrong> {
    let mut bits = Bits { data, pos: 0, buf: 0, n: 0 };
    if zlib {
        if data.len() < 2 {
            return Err(Wrong::CutShort);
        }
        // (The method must be deflate, the two bytes must divide by 31, and a dictionary
        // agreed beforehand isn't something anything Theos reads uses.)
        if !is_zlib(data) || data[1] & 0x20 != 0 {
            return Err(Wrong::Damaged);
        }
        bits.pos = 2;
    }
    out.reserve(data.len().saturating_mul(3).min(limit).min(64 << 20));
    loop {
        bits.fill();
        let last = bits.take(1)? == 1;
        match bits.take(2)? {
            0 => stored(&mut bits, limit, out)?,
            1 => {
                let (l, d) = fixed_lengths();
                block(&mut bits, &Codes::new(&l)?, &Codes::new(&d)?, limit, out)?;
            }
            2 => {
                let (l, d) = dynamic(&mut bits)?;
                block(&mut bits, &l, &d, limit, out)?;
            }
            _ => return Err(Wrong::Damaged),
        }
        if last {
            break;
        }
    }
    if zlib {
        bits.to_byte();
        let Some(sum) = data.get(bits.pos..bits.pos + 4) else { return Err(Wrong::CutShort) };
        if u32::from_be_bytes([sum[0], sum[1], sum[2], sum[3]]) != adler32(out) {
            return Err(Wrong::BadSum);
        }
    }
    Ok(())
}

/// A block of bytes as they are: how many (twice, the second time upside down), then them.
fn stored(bits: &mut Bits, limit: usize, out: &mut Vec<u8>) -> Result<(), Wrong> {
    bits.to_byte();
    let Some(head) = bits.data.get(bits.pos..bits.pos + 4) else { return Err(Wrong::CutShort) };
    let (len, not) = (u16::from_le_bytes([head[0], head[1]]), u16::from_le_bytes([head[2], head[3]]));
    if len != !not {
        return Err(Wrong::Damaged);
    }
    bits.pos += 4;
    let len = len as usize;
    if out.len() + len > limit {
        return Err(Wrong::TooBig);
    }
    let Some(bytes) = bits.data.get(bits.pos..bits.pos + len) else {
        // (What there is of it, for whoever wants as much as can be had.)
        out.extend_from_slice(&bits.data[bits.pos.min(bits.data.len())..]);
        bits.pos = bits.data.len();
        return Err(Wrong::CutShort);
    };
    out.extend_from_slice(bytes);
    bits.pos += len;
    Ok(())
}

/// A block's own codes, which it begins by describing: the code lengths, themselves
/// written with a small set of codes whose lengths come first.
fn dynamic(bits: &mut Bits) -> Result<(Codes, Codes), Wrong> {
    bits.fill();
    let literals = bits.take(5)? as usize + 257;
    let distances = bits.take(5)? as usize + 1;
    let count = bits.take(4)? as usize + 4;
    if literals > 286 || distances > 30 {
        return Err(Wrong::Damaged);
    }
    let mut small = [0u8; 19];
    for &place in ORDER.iter().take(count) {
        bits.fill();
        small[place] = bits.take(3)? as u8;
    }
    let small = Codes::new(&small)?;
    let mut lens = [0u8; 286 + 30];
    let mut i = 0;
    while i < literals + distances {
        bits.fill();
        let s = small.read(bits)?;
        let (what, times) = match s {
            0..=15 => (s as u8, 1),
            // (The one before, 3 to 6 times; nothing, 3 to 10 times; nothing, 11 to 138.)
            16 if i > 0 => (lens[i - 1], 3 + bits.take(2)? as usize),
            17 => (0, 3 + bits.take(3)? as usize),
            18 => (0, 11 + bits.take(7)? as usize),
            _ => return Err(Wrong::Damaged),
        };
        if i + times > literals + distances {
            return Err(Wrong::Damaged);
        }
        lens[i..i + times].fill(what);
        i += times;
    }
    // (A block with no way to say it has ended can't be right.)
    if lens[256] == 0 {
        return Err(Wrong::Damaged);
    }
    Ok((Codes::new(&lens[..literals])?, Codes::new(&lens[literals..literals + distances])?))
}

/// A block's literals and matches, until its end mark.
fn block(bits: &mut Bits, literal: &Codes, distance: &Codes, limit: usize, out: &mut Vec<u8>) -> Result<(), Wrong> {
    loop {
        // (Enough for the longest literal-or-length code with its extra bits and the
        // longest distance code with its: 15 + 5 + 15 + 13.)
        if bits.n < 48 {
            bits.fill();
        }
        let s = literal.read(bits)?;
        if s < 256 {
            if out.len() >= limit {
                return Err(Wrong::TooBig);
            }
            out.push(s as u8);
            continue;
        }
        if s == 256 {
            return Ok(());
        }
        let s = (s - 257) as usize;
        if s >= 29 {
            return Err(Wrong::Damaged);
        }
        let len = LEN_BASE[s] as usize + bits.take(LEN_MORE[s] as u32)? as usize;
        let d = distance.read(bits)? as usize;
        if d >= 30 {
            return Err(Wrong::Damaged);
        }
        let back = DIST_BASE[d] as usize + bits.take(DIST_MORE[d] as u32)? as usize;
        if back > out.len() {
            return Err(Wrong::Damaged);
        }
        if out.len() + len > limit {
            return Err(Wrong::TooBig);
        }
        let from = out.len() - back;
        if back >= len {
            out.extend_from_within(from..from + len);
        } else {
            // (The match runs into itself: what it copies is partly what it's writing, so
            // the same few bytes over and over.)
            for i in 0..len {
                let byte = out[from + i];
                out.push(byte);
            }
        }
    }
}

// ---- packing ----------------------------------------------------------------------------------

/// Pack bytes as plain deflate.
pub fn deflate(data: &[u8]) -> Vec<u8> {
    let mut w = Writer { out: Vec::with_capacity(data.len() / 2 + 64), buf: 0, n: 0 };
    pack(data, &mut w);
    w.finish()
}

/// Pack bytes as deflate in its zlib wrapping.
pub fn deflate_zlib(data: &[u8]) -> Vec<u8> {
    let mut w = Writer { out: Vec::with_capacity(data.len() / 2 + 64), buf: 0, n: 0 };
    // ("Deflate, a window of 32,768 bytes; the usual effort": the two bytes divide by 31.)
    w.out.extend_from_slice(&[0x78, 0x9C]);
    pack(data, &mut w);
    let mut out = w.finish();
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// The packed bytes, written a few bits at a time.
struct Writer {
    out: Vec<u8>,
    buf: u64,
    n: u32,
}

impl Writer {
    /// `k` bits (up to 32), lowest first.
    #[inline(always)]
    fn put(&mut self, value: u32, k: u32) {
        self.buf |= (value as u64) << self.n;
        self.n += k;
        while self.n >= 8 {
            self.out.push(self.buf as u8);
            self.buf >>= 8;
            self.n -= 8;
        }
    }

    fn to_byte(&mut self) {
        if self.n > 0 {
            self.out.push(self.buf as u8);
            self.buf = 0;
            self.n = 0;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        self.to_byte();
        self.out
    }
}

const WINDOW: usize = 32768;
const LONGEST: usize = 258;
/// How many earlier places are tried for each position; a match this long is taken at once;
/// a match this long isn't second-guessed by looking a byte further on; with a match this
/// long in hand already, a quarter as many places are tried. (zlib's usual setting, 6.)
const TRIES: usize = 128;
const GOOD_ENOUGH: usize = 128;
const SETTLE: usize = 16;
const EASE_OFF: usize = 8;
/// A match of only three bytes from further back than this costs more to say than the
/// three bytes do.
const TOO_FAR: usize = 4096;
/// A block is closed after this many literals and matches.
const BLOCK: usize = 1 << 15;

/// Where each three bytes were last seen (`head`, by a hash of them), and for each place
/// the one before it with the same hash (`prev`, by place within the window). Places are
/// kept plus one, so 0 means none.
struct Seen {
    head: Vec<u32>,
    prev: Vec<u32>,
}

#[inline(always)]
fn hash(d: &[u8], i: usize) -> usize {
    ((d[i] as u32) << 16 | (d[i + 1] as u32) << 8 | d[i + 2] as u32).wrapping_mul(0x9E37_79B1) as usize >> 17
}

impl Seen {
    #[inline(always)]
    fn note(&mut self, d: &[u8], i: usize) {
        if i + 3 <= d.len() {
            let h = hash(d, i);
            self.prev[i % WINDOW] = self.head[h];
            self.head[h] = i as u32 + 1;
        }
    }

    /// The longest match for what starts at `i`, longer than `better_than`: (length, how
    /// far back), or (0, 0).
    fn longest(&self, d: &[u8], i: usize, better_than: usize) -> (usize, usize) {
        let most = LONGEST.min(d.len() - i);
        if most < 3 {
            return (0, 0);
        }
        let mut best = better_than.max(2);
        if best >= most {
            return (0, 0);
        }
        let mut found = (0, 0);
        let mut tries = if better_than >= EASE_OFF { TRIES / 4 } else { TRIES };
        let mut at = self.head[hash(d, i)] as usize;
        while at != 0 && tries > 0 {
            let c = at - 1;
            if c >= i || i - c > WINDOW {
                break;
            }
            // (Only worth counting if it's longer than the best so far: its byte there first.)
            if d[c + best] == d[i + best] && d[c] == d[i] {
                let mut l = 0;
                while l < most && d[c + l] == d[i + l] {
                    l += 1;
                }
                if l > best {
                    best = l;
                    found = (l, i - c);
                    if l >= GOOD_ENOUGH.min(most) {
                        break;
                    }
                }
            }
            at = self.prev[c % WINDOW] as usize;
            tries -= 1;
        }
        if found.0 == 3 && found.1 > TOO_FAR {
            return (0, 0);
        }
        found
    }
}

/// The symbol for a match's length and for its distance (which `LEN_BASE` and `DIST_BASE`
/// entry it falls in).
fn length_symbol(len: usize) -> usize {
    LEN_BASE.iter().rposition(|&b| b as usize <= len).unwrap_or(0)
}

fn distance_symbol(back: usize) -> usize {
    DIST_BASE.iter().rposition(|&b| b as usize <= back).unwrap_or(0)
}

fn pack(data: &[u8], w: &mut Writer) {
    let mut seen = Seen { head: vec![0; 1 << 15], prev: vec![0; WINDOW] };
    // (A literal is its byte; a match is its length plus 256 times its distance plus a
    // mark in the top bit.)
    let mut tokens: Vec<u32> = Vec::with_capacity(BLOCK);
    let mut block_start = 0;
    let mut i = 0;
    // A match found at the place before, waiting to see whether this place has a longer one.
    let mut waiting = (0usize, 0usize);
    let n = data.len();
    while i < n {
        let here = if waiting.0 < SETTLE { seen.longest(data, i, waiting.0) } else { (0, 0) };
        seen.note(data, i);
        if waiting.0 >= 3 {
            if here.0 > waiting.0 {
                // The one here is longer: the byte before goes as it is, and this waits.
                tokens.push(data[i - 1] as u32);
                waiting = here;
                i += 1;
            } else {
                // The one before stands: it began at i - 1.
                tokens.push(1 << 31 | (waiting.1 as u32) << 9 | waiting.0 as u32);
                let end = i - 1 + waiting.0;
                for j in i + 1..end {
                    seen.note(data, j);
                }
                i = end;
                waiting = (0, 0);
            }
        } else if here.0 >= 3 {
            waiting = here;
            i += 1;
        } else {
            tokens.push(data[i] as u32);
            i += 1;
        }
        // (A block is closed between a match and what follows, never while one waits.)
        if tokens.len() >= BLOCK && waiting.0 < 3 {
            write_block(w, &tokens, &data[block_start..i], false);
            tokens.clear();
            block_start = i;
        }
    }
    if waiting.0 >= 3 {
        tokens.push(1 << 31 | (waiting.1 as u32) << 9 | waiting.0 as u32);
    }
    write_block(w, &tokens, &data[block_start..], true);
}

/// Code lengths for symbols that come `freq` times each, none longer than `limit` bits:
/// the Huffman way (the two rarest joined, over and over), and then, if that made codes
/// too long, the longest shortened and others lengthened until they fit.
fn code_lengths(freq: &[u32], limit: usize, lens: &mut [u8]) {
    lens.fill(0);
    let mut used: Vec<(u32, u16)> = freq.iter().enumerate().filter(|f| *f.1 > 0).map(|(s, &f)| (f, s as u16)).collect();
    // (Every decoder is happy with at least two codes, and some with nothing less.)
    let mut spare = 0;
    while used.len() < 2 {
        if !used.iter().any(|u| u.1 == spare) {
            used.push((1, spare));
        }
        spare += 1;
    }
    used.sort();
    let n = used.len();
    // Joining: the leaves in order of how rare they are, and the joined ones, which come
    // out in order too, so the two rarest are always at the front of one line or the other.
    let mut weight: Vec<u64> = used.iter().map(|u| u.0 as u64).collect();
    let mut parent = vec![0usize; 2 * n - 1];
    let (mut leaf, mut joined) = (0, n);
    for made in n..2 * n - 1 {
        let mut pick = |weight: &Vec<u64>| {
            let take_leaf = leaf < n && (joined >= made || weight[leaf] <= weight[joined]);
            if take_leaf {
                leaf += 1;
                leaf - 1
            } else {
                joined += 1;
                joined - 1
            }
        };
        let (a, b) = (pick(&weight), pick(&weight));
        weight.push(weight[a] + weight[b]);
        parent[a] = made;
        parent[b] = made;
    }
    // How deep each leaf is; how many codes of each length that makes.
    let mut depth = vec![0u8; 2 * n - 1];
    for node in (0..2 * n - 2).rev() {
        depth[node] = depth[parent[node]] + 1;
    }
    let mut count = [0u32; 64];
    for &d in &depth[..n] {
        count[d as usize] += 1;
    }
    // Too long: everything past the limit is called the limit, which is more codes of
    // that length than there's room for; then, until they fit, one of the longest gives
    // up its place and a shorter one is split in two.
    let over: u32 = count[limit + 1..].iter().sum();
    if over > 0 {
        count[limit] += over;
        count[limit + 1..].fill(0);
        let mut total: u64 = (1..=limit).map(|l| (count[l] as u64) << (limit - l)).sum();
        while total > 1 << limit {
            count[limit] -= 1;
            for l in (1..limit).rev() {
                if count[l] > 0 {
                    count[l] -= 1;
                    count[l + 1] += 2;
                    break;
                }
            }
            total -= 1;
        }
    }
    // The rarest symbols get the longest codes.
    let mut at = 0;
    for l in (1..=limit).rev() {
        for _ in 0..count[l] {
            lens[used[at].1 as usize] = l as u8;
            at += 1;
        }
    }
}

/// The codes themselves, from their lengths (the canonical way, as a reader works them
/// out), each already turned round for writing lowest bit first.
fn codes_for(lens: &[u8], codes: &mut [u16]) {
    let mut count = [0u32; 16];
    for &l in lens {
        count[l as usize] += 1;
    }
    count[0] = 0;
    let mut next = [0u32; 16];
    let mut code = 0;
    for l in 1..16 {
        code = (code + count[l - 1]) << 1;
        next[l] = code;
    }
    for (s, &l) in lens.iter().enumerate() {
        if l > 0 {
            codes[s] = reversed(next[l as usize], l as u32) as u16;
            next[l as usize] += 1;
        }
    }
}

/// One block: its literals and matches (`tokens`), which are the bytes `raw`. Written
/// with codes made for it, with the fixed codes, or as the bytes themselves, whichever
/// comes out shortest.
fn write_block(w: &mut Writer, tokens: &[u32], raw: &[u8], last: bool) {
    // How often each symbol comes.
    let mut lit_freq = [0u32; 286];
    let mut dist_freq = [0u32; 30];
    let mut extra_bits = 0u64;
    for &t in tokens {
        if t >> 31 == 0 {
            lit_freq[t as usize] += 1;
        } else {
            let (len, back) = ((t & 511) as usize, (t >> 9 & 0xFFFF) as usize);
            let (ls, ds) = (length_symbol(len), distance_symbol(back));
            lit_freq[257 + ls] += 1;
            dist_freq[ds] += 1;
            extra_bits += LEN_MORE[ls] as u64 + DIST_MORE[ds] as u64;
        }
    }
    lit_freq[256] = 1;
    // Codes made for this block, and how to say them: the two sets of lengths in a row,
    // runs of the same told as runs, and that written with a third set of codes.
    let mut lit_len = [0u8; 286];
    let mut dist_len = [0u8; 30];
    code_lengths(&lit_freq, 15, &mut lit_len);
    code_lengths(&dist_freq, 15, &mut dist_len);
    let literals = (257..=286).rev().find(|&k| lit_len[k - 1] != 0).unwrap_or(257);
    let distances = (1..=30).rev().find(|&k| dist_len[k - 1] != 0).unwrap_or(1);
    let mut all = [0u8; 286 + 30];
    all[..literals].copy_from_slice(&lit_len[..literals]);
    all[literals..literals + distances].copy_from_slice(&dist_len[..distances]);
    let all = &all[..literals + distances];
    // (symbol, extra bits' value, how many extra bits)
    let mut told: Vec<(u8, u8, u8)> = Vec::with_capacity(all.len());
    let mut i = 0;
    while i < all.len() {
        let mut run = 1;
        while i + run < all.len() && all[i + run] == all[i] {
            run += 1;
        }
        let mut left = run;
        if all[i] == 0 {
            while left >= 11 {
                let take = left.min(138);
                told.push((18, (take - 11) as u8, 7));
                left -= take;
            }
            if left >= 3 {
                told.push((17, (left - 3) as u8, 3));
                left = 0;
            }
        } else {
            told.push((all[i], 0, 0));
            left -= 1;
            while left >= 3 {
                let take = left.min(6);
                told.push((16, (take - 3) as u8, 2));
                left -= take;
            }
        }
        for _ in 0..left {
            told.push((all[i], 0, 0));
        }
        i += run;
    }
    let mut small_freq = [0u32; 19];
    for t in &told {
        small_freq[t.0 as usize] += 1;
    }
    let mut small_len = [0u8; 19];
    code_lengths(&small_freq, 7, &mut small_len);
    let small_count = (4..=19).rev().find(|&k| small_len[ORDER[k - 1]] != 0).unwrap_or(4);

    // What each way would come to, in bits.
    let (fixed_lit, fixed_dist) = fixed_lengths();
    let cost = |ll: &[u8], dl: &[u8]| -> u64 { lit_freq.iter().zip(ll).map(|(&f, &l)| f as u64 * l as u64).sum::<u64>() + dist_freq.iter().zip(dl).map(|(&f, &l)| f as u64 * l as u64).sum::<u64>() + extra_bits };
    let own = 3 + 14 + 3 * small_count as u64 + told.iter().map(|t| small_len[t.0 as usize] as u64 + t.2 as u64).sum::<u64>() + cost(&lit_len, &dist_len);
    let fixed = 3 + cost(&fixed_lit, &fixed_dist);
    // (As they are: up to 65,535 bytes a block, each with five bytes before it, after
    // going on to a whole byte.)
    let plain = (raw.len() as u64 + 5 * (raw.len() as u64).div_ceil(65535).max(1)) * 8 + 7;

    if plain < own && plain < fixed {
        let mut pieces = raw.chunks(65535).peekable();
        if pieces.peek().is_none() {
            w.put(last as u32, 3);
            w.to_byte();
            w.out.extend_from_slice(&[0, 0, 0xFF, 0xFF]);
        }
        while let Some(piece) = pieces.next() {
            w.put((last && pieces.peek().is_none()) as u32, 3);
            w.to_byte();
            w.out.extend_from_slice(&(piece.len() as u16).to_le_bytes());
            w.out.extend_from_slice(&(!(piece.len() as u16)).to_le_bytes());
            w.out.extend_from_slice(piece);
        }
        return;
    }
    let mut lit_code = [0u16; 288];
    let mut dist_code = [0u16; 32];
    let (ll, dl): (&[u8], &[u8]) = if fixed <= own {
        w.put(last as u32 | 1 << 1, 3);
        (&fixed_lit, &fixed_dist)
    } else {
        w.put(last as u32 | 2 << 1, 3);
        w.put(literals as u32 - 257, 5);
        w.put(distances as u32 - 1, 5);
        w.put(small_count as u32 - 4, 4);
        for &place in ORDER.iter().take(small_count) {
            w.put(small_len[place] as u32, 3);
        }
        let mut small_code = [0u16; 19];
        codes_for(&small_len, &mut small_code);
        for t in &told {
            w.put(small_code[t.0 as usize] as u32, small_len[t.0 as usize] as u32);
            w.put(t.1 as u32, t.2 as u32);
        }
        (&lit_len, &dist_len)
    };
    codes_for(ll, &mut lit_code);
    codes_for(dl, &mut dist_code);
    for &t in tokens {
        if t >> 31 == 0 {
            w.put(lit_code[t as usize] as u32, ll[t as usize] as u32);
        } else {
            let (len, back) = ((t & 511) as usize, (t >> 9 & 0xFFFF) as usize);
            let (ls, ds) = (length_symbol(len), distance_symbol(back));
            w.put(lit_code[257 + ls] as u32, ll[257 + ls] as u32);
            w.put((len - LEN_BASE[ls] as usize) as u32, LEN_MORE[ls] as u32);
            w.put(dist_code[ds] as u32, dl[ds] as u32);
            w.put((back - DIST_BASE[ds] as usize) as u32, DIST_MORE[ds] as u32);
        }
    }
    w.put(lit_code[256] as u32, ll[256] as u32);
}
