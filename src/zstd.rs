//! zstd, unpacked by Theos itself (until December 2026, by the `ruzstd` library): how
//! Wikipedia, Vikidia and the other offline encyclopedias (Kiwix's ZIM files) keep their
//! articles and pictures since 2021.
//!
//! A zstd frame is blocks, each kept as it is, as one byte repeated, or packed. A packed
//! block has two parts. Its literals, the bytes that don't repeat anything, are kept as
//! they are or with Huffman codes (in one stream or four, read at once). Its sequences say,
//! one after another: so many literals, then a copy of so many bytes from so far back (the
//! last three distances are kept and can be named for less). The three numbers of each
//! sequence are coded with tANS ("FSE"): a table that turns a state into a code and the
//! next state, which packs as tight as arithmetic coding and reads as fast as a look-up.
//! Both kinds of code are read from the end of their stream backwards.
//!
//! Unpacking has one right answer, so it's checked byte for byte: every cluster of the
//! encyclopedias at hand, and files `zstd` packed every way it can (`tools/zimtest zstd`).
//! Not read (nor were they): dictionaries (ZIM files don't use them).

use alloc::vec;
use alloc::vec::Vec;

/// Why packed bytes couldn't be unpacked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrong {
    /// Not zstd (or a kind this doesn't read: a dictionary's).
    NotZstd,
    /// Something in it can't be right.
    Damaged,
    /// It stops before the end.
    CutShort,
    /// It unpacks to more than was allowed.
    TooBig,
    /// It unpacked, but its check sum isn't what it says.
    BadSum,
}

use Wrong::*;

const MAGIC: u32 = 0xFD2F_B528;
/// The most a block unpacks to.
const BLOCK_MOST: usize = 128 << 10;

/// Unpack every frame in `data` (skipping the frames meant to be skipped), up to `limit`
/// bytes.
pub fn decompress(data: &[u8], limit: usize) -> Result<Vec<u8>, Wrong> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let magic = le32(data, at).ok_or(CutShort)?;
        if magic & 0xFFFF_FFF0 == 0x184D_2A50 {
            let size = le32(data, at + 4).ok_or(CutShort)? as usize;
            at = at.checked_add(8 + size).filter(|&e| e <= data.len()).ok_or(CutShort)?;
            continue;
        }
        if magic != MAGIC {
            // (Anything after the frames, as some writers leave, is left alone.)
            if at > 0 {
                break;
            }
            return Err(NotZstd);
        }
        at = frame(data, at + 4, &mut out, limit)?;
    }
    if at == 0 {
        return Err(NotZstd);
    }
    Ok(out)
}

fn le32(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

// ---- frames and blocks ------------------------------------------------------------------------

/// What carries over from block to block in a frame: the last Huffman codes and FSE tables
/// (a block may say "as before"), and the last three distances.
struct Carry {
    huffman: Option<Huffman>,
    tables: [Option<Fse>; 3],
    reps: [usize; 3],
}

/// One frame, from just after its magic number: unpacked onto the end of `out`. Answers
/// where it ends.
fn frame(data: &[u8], mut at: usize, out: &mut Vec<u8>, limit: usize) -> Result<usize, Wrong> {
    let start = out.len();
    let desc = *data.get(at).ok_or(CutShort)?;
    at += 1;
    let (size_flag, single, checksum, dict_flag) = (desc >> 6, desc & 0x20 != 0, desc & 0x04 != 0, desc & 3);
    if desc & 0x08 != 0 {
        return Err(Damaged);
    }
    // (The window the writer kept: every distance is checked against what the frame has
    // made so far instead, which is all kept.)
    if !single {
        data.get(at).ok_or(CutShort)?;
        at += 1;
    }
    let dict_len = [0, 1, 2, 4][dict_flag as usize];
    let dict = data.get(at..at + dict_len).ok_or(CutShort)?.iter().rev().fold(0u32, |v, &b| v << 8 | b as u32);
    if dict != 0 {
        return Err(NotZstd);
    }
    at += dict_len;
    let size_len = match (size_flag, single) {
        (0, false) => 0,
        (0, true) => 1,
        (1, _) => 2,
        (2, _) => 4,
        _ => 8,
    };
    let mut content = None;
    if size_len > 0 {
        let b = data.get(at..at + size_len).ok_or(CutShort)?;
        let v = b.iter().rev().fold(0u64, |v, &x| v << 8 | x as u64);
        content = Some(if size_len == 2 { v + 256 } else { v });
        at += size_len;
    }
    if let Some(n) = content {
        if n > (limit - out.len().min(limit)) as u64 {
            return Err(TooBig);
        }
        out.reserve(n as usize);
    }
    let mut carry = Carry { huffman: None, tables: [None, None, None], reps: [1, 4, 8] };
    let mut literals = Vec::new();
    loop {
        let h = data.get(at..at + 3).ok_or(CutShort)?;
        let h = h[0] as u32 | (h[1] as u32) << 8 | (h[2] as u32) << 16;
        at += 3;
        let (last, kind, size) = (h & 1 != 0, (h >> 1) & 3, (h >> 3) as usize);
        if size > BLOCK_MOST {
            return Err(Damaged);
        }
        let body = data.get(at..at + if kind == 1 { 1 } else { size }).ok_or(CutShort)?;
        if kind < 2 && out.len() + size > limit {
            return Err(TooBig);
        }
        match kind {
            0 => out.extend_from_slice(body),
            1 => out.resize(out.len() + size, body[0]),
            2 => block(body, out, start, limit, &mut carry, &mut literals)?,
            _ => return Err(Damaged),
        }
        at += body.len();
        if last {
            break;
        }
    }
    if let Some(n) = content {
        if (out.len() - start) as u64 != n {
            return Err(Damaged);
        }
    }
    if checksum {
        let want = le32(data, at).ok_or(CutShort)?;
        if crate::math::check::xxh64(&out[start..], 0) as u32 != want {
            return Err(BadSum);
        }
        at += 4;
    }
    Ok(at)
}

/// One packed block: its literals, then its sequences, played onto `out`.
fn block(data: &[u8], out: &mut Vec<u8>, frame_start: usize, limit: usize, carry: &mut Carry, lit: &mut Vec<u8>) -> Result<(), Wrong> {
    let used = literals(data, carry, lit)?;
    let data = &data[used..];
    // How many sequences.
    let b0 = *data.first().ok_or(CutShort)? as usize;
    let (count, mut at) = match b0 {
        0 => (0, 1),
        1..=127 => (b0, 1),
        128..=254 => (((b0 - 128) << 8) + *data.get(1).ok_or(CutShort)? as usize, 2),
        _ => (*data.get(1).ok_or(CutShort)? as usize + ((*data.get(2).ok_or(CutShort)? as usize) << 8) + 0x7F00, 3),
    };
    if count == 0 {
        if out.len() + lit.len() > limit {
            return Err(TooBig);
        }
        out.extend_from_slice(lit);
        return Ok(());
    }
    // How each of the three numbers is coded: the format's own table, one value, a table
    // given here, or the table before.
    let modes = *data.get(at).ok_or(CutShort)?;
    at += 1;
    if modes & 3 != 0 {
        return Err(Damaged);
    }
    for (k, kind) in [Kind::Literals, Kind::Offsets, Kind::Matches].into_iter().enumerate() {
        let mode = modes >> (6 - 2 * k) & 3;
        match mode {
            0 => carry.tables[k] = Some(Fse::build(kind.default_counts(), kind.default_log(), kind)?),
            1 => {
                let s = *data.get(at).ok_or(CutShort)?;
                at += 1;
                if s as usize > kind.most() {
                    return Err(Damaged);
                }
                carry.tables[k] = Some(Fse::single(s, kind));
            }
            2 => {
                let (counts, log, used) = read_counts(&data[at..], kind.most(), kind.max_log())?;
                at += used;
                carry.tables[k] = Some(Fse::build(&counts, log, kind)?);
            }
            _ => {
                if carry.tables[k].is_none() {
                    return Err(Damaged);
                }
            }
        }
    }
    let [Some(ll), Some(of), Some(ml)] = &carry.tables else { return Err(Damaged) };
    let mut bits = Back::new(&data[at..])?;
    let mut s_ll = bits.read(ll.log) as usize;
    let mut s_of = bits.read(of.log) as usize;
    let mut s_ml = bits.read(ml.log) as usize;
    let mut lit_at = 0;
    let reps = &mut carry.reps;
    for n in 0..count {
        let (eo, em, el) = (of.cells[s_of], ml.cells[s_ml], ll.cells[s_ll]);
        // The distance (its extra bits first), the match's length, the literals' length.
        let code = eo.base;
        let value = if eo.extra == 0 { code as usize } else { code as usize + bits.read(eo.extra as u32) as usize };
        if eo.extra + em.extra + el.extra > 30 {
            bits.refill();
        }
        let matched = em.base as usize + if em.extra > 0 { bits.read(em.extra as u32) as usize } else { 0 };
        let lits = el.base as usize + if el.extra > 0 { bits.read(el.extra as u32) as usize } else { 0 };
        bits.refill();
        let offset = if value > 3 {
            let o = value - 3;
            *reps = [o, reps[0], reps[1]];
            o
        } else {
            match value + (lits == 0) as usize {
                1 => reps[0],
                2 => {
                    let o = reps[1];
                    *reps = [o, reps[0], reps[2]];
                    o
                }
                3 => {
                    let o = reps[2];
                    *reps = [o, reps[0], reps[1]];
                    o
                }
                _ => {
                    // (The first distance less one; none would be no distance at all.)
                    let o = reps[0].saturating_sub(1).max(1);
                    *reps = [o, reps[0], reps[1]];
                    o
                }
            }
        };
        // Play it: the literals, then the copy.
        let lit_end = lit_at + lits;
        if lit_end > lit.len() || out.len() + lits + matched > limit {
            return Err(if lit_end > lit.len() { Damaged } else { TooBig });
        }
        out.extend_from_slice(&lit[lit_at..lit_end]);
        lit_at = lit_end;
        let have = out.len() - frame_start;
        if offset > have {
            return Err(Damaged);
        }
        copy_back(out, offset, matched);
        // The next states (not after the last).
        if n + 1 < count {
            s_ll = el.next as usize + bits.read(el.bits as u32) as usize;
            s_ml = em.next as usize + bits.read(em.bits as u32) as usize;
            s_of = eo.next as usize + bits.read(eo.bits as u32) as usize;
            bits.refill();
        }
    }
    if !bits.all_read() {
        return Err(Damaged);
    }
    if out.len() + lit.len() - lit_at > limit {
        return Err(TooBig);
    }
    out.extend_from_slice(&lit[lit_at..]);
    Ok(())
}

/// `len` bytes copied from `offset` back: byte by byte in effect, so a copy may run into
/// what it's making (a short pattern repeated).
fn copy_back(out: &mut Vec<u8>, offset: usize, len: usize) {
    let start = out.len() - offset;
    if offset >= len {
        out.extend_from_within(start..start + len);
        return;
    }
    if offset == 1 {
        let b = out[start];
        out.resize(out.len() + len, b);
        return;
    }
    let mut left = len;
    while left > 0 {
        // (Each pass doubles what can be copied at once.)
        let n = left.min(out.len() - start);
        out.extend_from_within(start..start + n);
        left -= n;
    }
}

// ---- literals ---------------------------------------------------------------------------------

/// The block's literals into `lit`; answers how many bytes they took.
fn literals(data: &[u8], carry: &mut Carry, lit: &mut Vec<u8>) -> Result<usize, Wrong> {
    let b0 = *data.first().ok_or(CutShort)?;
    let (kind, format) = (b0 & 3, (b0 >> 2) & 3);
    let byte = |i: usize| data.get(i).copied().map(|b| b as usize).ok_or(CutShort);
    lit.clear();
    if kind < 2 {
        // As they are (0), or one byte repeated (1).
        let (size, head) = match format {
            0 | 2 => ((b0 >> 3) as usize, 1),
            1 => ((b0 >> 4) as usize + (byte(1)? << 4), 2),
            _ => ((b0 >> 4) as usize + (byte(1)? << 4) + (byte(2)? << 12), 3),
        };
        if size > BLOCK_MOST {
            return Err(Damaged);
        }
        if kind == 0 {
            lit.extend_from_slice(data.get(head..head + size).ok_or(CutShort)?);
            return Ok(head + size);
        }
        lit.resize(size, byte(head)? as u8);
        return Ok(head + 1);
    }
    // Huffman-coded, with its codes (2) or the block before's (3).
    let (regen, packed, head, streams) = match format {
        0 | 1 => {
            let v = b0 as usize | byte(1)? << 8 | byte(2)? << 16;
            ((v >> 4) & 0x3FF, (v >> 14) & 0x3FF, 3, if format == 0 { 1 } else { 4 })
        }
        2 => {
            let v = b0 as usize | byte(1)? << 8 | byte(2)? << 16 | byte(3)? << 24;
            ((v >> 4) & 0x3FFF, (v >> 18) & 0x3FFF, 4, 4)
        }
        _ => {
            let v = b0 as usize | byte(1)? << 8 | byte(2)? << 16 | byte(3)? << 24 | byte(4)? << 32;
            ((v >> 4) & 0x3FFFF, (v >> 22) & 0x3FFFF, 5, 4)
        }
    };
    if regen > BLOCK_MOST {
        return Err(Damaged);
    }
    let mut body = data.get(head..head + packed).ok_or(CutShort)?;
    if kind == 2 {
        let (h, used) = Huffman::read(body)?;
        carry.huffman = Some(h);
        body = &body[used..];
    }
    let h = carry.huffman.as_ref().ok_or(Damaged)?;
    lit.resize(regen, 0);
    if streams == 1 {
        h.decode(body, lit)?;
    } else {
        if body.len() < 6 {
            return Err(CutShort);
        }
        let s = [u16::from_le_bytes([body[0], body[1]]) as usize, u16::from_le_bytes([body[2], body[3]]) as usize, u16::from_le_bytes([body[4], body[5]]) as usize];
        let rest = body.len() - 6;
        if s[0] + s[1] + s[2] > rest {
            return Err(Damaged);
        }
        let (a, b, c) = (6 + s[0], 6 + s[0] + s[1], 6 + s[0] + s[1] + s[2]);
        let quarter = regen.div_ceil(4);
        if quarter * 3 > regen {
            return Err(Damaged);
        }
        h.decode4([&body[6..a], &body[a..b], &body[b..c], &body[c..]], lit, quarter)?;
    }
    Ok(head + packed)
}

/// Huffman codes for literals: a table looked up by the next `bits` bits, each cell the
/// byte and how many bits its code takes.
struct Huffman {
    bits: u32,
    cells: Vec<u16>,
}

impl Huffman {
    /// The codes from their description: each byte's weight (its code is that much shorter
    /// than the longest; 0: not used), four bits each or packed with FSE, the last byte's
    /// weight left for the rest to imply.
    fn read(data: &[u8]) -> Result<(Huffman, usize), Wrong> {
        let h = *data.first().ok_or(CutShort)? as usize;
        let mut weights = [0u8; 256];
        let (count, used) = if h >= 128 {
            let n = h - 127;
            let bytes = data.get(1..1 + n.div_ceil(2)).ok_or(CutShort)?;
            for i in 0..n {
                weights[i] = if i % 2 == 0 { bytes[i / 2] >> 4 } else { bytes[i / 2] & 15 };
            }
            (n, 1 + n.div_ceil(2))
        } else {
            let body = data.get(1..1 + h).ok_or(CutShort)?;
            let (counts, log, used) = read_counts(body, 255, 6)?;
            let table = Fse::build(&counts, log, Kind::Weights)?;
            let mut b = Back::new(&body[used..])?;
            let (mut s1, mut s2) = (b.read(log) as usize, b.read(log) as usize);
            // Two states taking turns, until the bits run out.
            let mut n = 0;
            loop {
                if n >= 255 {
                    return Err(Damaged);
                }
                weights[n] = table.cells[s1].base as u8;
                n += 1;
                s1 = table.cells[s1].next as usize + b.read(table.cells[s1].bits as u32) as usize;
                b.refill();
                if b.overrun() {
                    weights[n] = table.cells[s2].base as u8;
                    n += 1;
                    break;
                }
                if n >= 255 {
                    return Err(Damaged);
                }
                weights[n] = table.cells[s2].base as u8;
                n += 1;
                s2 = table.cells[s2].next as usize + b.read(table.cells[s2].bits as u32) as usize;
                b.refill();
                if b.overrun() {
                    weights[n] = table.cells[s1].base as u8;
                    n += 1;
                    break;
                }
            }
            (n, 1 + h)
        };
        // The last weight: what makes the total a power of two.
        let mut total = 0u32;
        for &w in &weights[..count] {
            if w > 11 {
                return Err(Damaged);
            }
            if w > 0 {
                total += 1 << (w - 1);
            }
        }
        if total == 0 || count >= 256 {
            return Err(Damaged);
        }
        let bits = 32 - total.leading_zeros();
        let left = (1u32 << bits) - total;
        if !left.is_power_of_two() || bits > 11 {
            return Err(Damaged);
        }
        weights[count] = left.trailing_zeros() as u8 + 1;
        let symbols = count + 1;
        // Cells: by weight from the lightest, each byte in order, 2^(weight - 1) cells each.
        let mut cells = vec![0u16; 1 << bits];
        let mut at = 0usize;
        for w in 1..=bits as u8 {
            let span = 1usize << (w - 1);
            let len = (bits + 1 - w as u32) as u16;
            for (s, _) in weights[..symbols].iter().enumerate().filter(|(_, &x)| x == w) {
                cells[at..at + span].fill(len << 8 | s as u16);
                at += span;
            }
        }
        if at != cells.len() {
            return Err(Damaged);
        }
        Ok((Huffman { bits, cells }, used))
    }

    /// One stream into `out`, every byte of it.
    fn decode(&self, data: &[u8], out: &mut [u8]) -> Result<(), Wrong> {
        let mut b = Back::new(data)?;
        let shift = 64 - self.bits;
        for o in out.iter_mut() {
            let c = self.cells[(b.peek() >> shift) as usize];
            *o = c as u8;
            b.skip((c >> 8) as u32);
            b.refill();
        }
        if !b.all_read() {
            return Err(Damaged);
        }
        Ok(())
    }

    /// Four streams, each a quarter of `out` (the last the rest), read side by side.
    fn decode4(&self, data: [&[u8]; 4], out: &mut [u8], quarter: usize) -> Result<(), Wrong> {
        let mut b = [Back::new(data[0])?, Back::new(data[1])?, Back::new(data[2])?, Back::new(data[3])?];
        let shift = 64 - self.bits;
        let (head, last) = out.split_at_mut(quarter * 3);
        let (q0, rest) = head.split_at_mut(quarter);
        let (q1, q2) = rest.split_at_mut(quarter);
        // Side by side for as long as all four have bytes to make.
        let both = quarter.min(last.len());
        for i in 0..both {
            for (k, q) in [&mut *q0, &mut *q1, &mut *q2, &mut *last].into_iter().enumerate() {
                let c = self.cells[(b[k].peek() >> shift) as usize];
                q[i] = c as u8;
                b[k].skip((c >> 8) as u32);
            }
            for s in b.iter_mut() {
                s.refill();
            }
        }
        for (k, q) in [q0, q1, q2, last].into_iter().enumerate() {
            for o in q[both..].iter_mut() {
                let c = self.cells[(b[k].peek() >> shift) as usize];
                *o = c as u8;
                b[k].skip((c >> 8) as u32);
                b[k].refill();
            }
        }
        if b.iter().any(|s| !s.all_read()) {
            return Err(Damaged);
        }
        Ok(())
    }
}

// ---- bits read backwards ----------------------------------------------------------------------

/// A stream read from its end backwards: its last byte's highest set bit marks where it
/// starts; from there on, the highest bits first. Past the start, zeros (and `overrun`).
struct Back<'a> {
    data: &'a [u8],
    /// The next bits, at the top of `held`.
    held: u64,
    /// How many of `held`'s bits are real.
    have: u32,
    /// Bytes not yet taken (from the front of `data`).
    left: usize,
    /// Bits asked for beyond the start.
    over: u32,
}

impl<'a> Back<'a> {
    fn new(data: &'a [u8]) -> Result<Self, Wrong> {
        let last = *data.last().ok_or(CutShort)?;
        if last == 0 {
            return Err(Damaged);
        }
        let mut b = Back { data, held: 0, have: 0, left: data.len(), over: 0 };
        b.refill();
        // (The marker and the zeros above it aren't data.)
        let pad = last.leading_zeros() + 1;
        b.skip(pad);
        Ok(b)
    }

    /// As many bytes as fit, taken from the end.
    #[inline(always)]
    fn refill(&mut self) {
        if self.have > 56 || self.left == 0 {
            return;
        }
        if self.left >= 8 {
            let take = ((64 - self.have) / 8).min(self.left as u32) as usize;
            let at = self.left - 8;
            let word = u64::from_le_bytes(self.data[at..at + 8].try_into().unwrap());
            // (The `take` bytes nearest the end come next.)
            self.held |= word >> (8 * (8 - take)) << (64 - 8 * take) >> self.have;
            self.left -= take;
            self.have += take as u32 * 8;
            return;
        }
        while self.have <= 56 && self.left > 0 {
            self.left -= 1;
            self.held |= (self.data[self.left] as u64) << (56 - self.have);
            self.have += 8;
        }
    }

    #[inline(always)]
    fn peek(&self) -> u64 {
        self.held
    }

    #[inline(always)]
    fn skip(&mut self, n: u32) {
        if n > self.have {
            self.over += n - self.have;
            self.held = 0;
            self.have = 0;
            return;
        }
        self.held = if n >= 64 { 0 } else { self.held << n };
        self.have -= n;
    }

    /// The next `n` bits (up to 32) as a number.
    #[inline(always)]
    fn read(&mut self, n: u32) -> u64 {
        if n == 0 {
            return 0;
        }
        if self.have < n {
            self.refill();
        }
        let v = self.held >> (64 - n);
        self.skip(n);
        v
    }

    /// Whether bits were asked for beyond the start.
    fn overrun(&self) -> bool {
        self.over > 0
    }

    /// Whether every bit was read, and none beyond.
    fn all_read(&self) -> bool {
        self.over == 0 && self.have == 0 && self.left == 0
    }
}

// ---- FSE --------------------------------------------------------------------------------------

/// What a table codes, and the format's limits and default tables for each.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Literals,
    Offsets,
    Matches,
    Weights,
}

/// Literal lengths: each code's first value and its extra bits.
const LL_BASE: [u32; 36] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28, 32, 40, 48, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536];
const LL_EXTRA: [u8; 36] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
/// Match lengths.
const ML_BASE: [u32; 53] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 37, 39, 41, 43, 47, 51, 59, 67, 83, 99, 131, 259, 515, 1027, 2051, 4099, 8195, 16387, 32771, 65539,
];
const ML_EXTRA: [u8; 53] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
/// The default tables' counts (-1: less than one).
const LL_DEFAULT: [i16; 36] = [4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1, -1, -1, -1, -1];
const ML_DEFAULT: [i16; 53] = [1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1];
const OF_DEFAULT: [i16; 29] = [1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1];

impl Kind {
    fn most(self) -> usize {
        match self {
            Kind::Literals => 35,
            Kind::Matches => 52,
            Kind::Offsets => 31,
            Kind::Weights => 255,
        }
    }
    fn max_log(self) -> u32 {
        match self {
            Kind::Literals | Kind::Matches => 9,
            Kind::Offsets => 8,
            Kind::Weights => 6,
        }
    }
    fn default_counts(self) -> &'static [i16] {
        match self {
            Kind::Literals => &LL_DEFAULT,
            Kind::Matches => &ML_DEFAULT,
            _ => &OF_DEFAULT,
        }
    }
    fn default_log(self) -> u32 {
        if self == Kind::Offsets {
            5
        } else {
            6
        }
    }
    /// A code's first value and how many extra bits follow it.
    fn value(self, code: u8) -> (u32, u8) {
        match self {
            Kind::Literals => (LL_BASE[code as usize], LL_EXTRA[code as usize]),
            Kind::Matches => (ML_BASE[code as usize], ML_EXTRA[code as usize]),
            // (An offset code is its number of extra bits: the value is 2^code plus them.)
            Kind::Offsets => (1 << code, code),
            Kind::Weights => (code as u32, 0),
        }
    }
}

/// One cell of a decoding table: the value it stands for (the code's first value), its
/// extra bits, and the next state (`next` plus the next `bits` bits).
#[derive(Clone, Copy, Default)]
struct Cell {
    base: u32,
    extra: u8,
    bits: u8,
    next: u16,
}

#[derive(Clone)]
struct Fse {
    log: u32,
    cells: Vec<Cell>,
}

impl Fse {
    /// A table that is one value only.
    fn single(code: u8, kind: Kind) -> Fse {
        let (base, extra) = kind.value(code);
        Fse { log: 0, cells: vec![Cell { base, extra, bits: 0, next: 0 }] }
    }

    /// The table from each code's count (out of 2^log; -1: less than one).
    fn build(counts: &[i16], log: u32, kind: Kind) -> Result<Fse, Wrong> {
        let size = 1usize << log;
        let mut code_of = vec![0u8; size];
        let mut next = [0u32; 256];
        let mut high = size;
        for (s, &c) in counts.iter().enumerate() {
            if c == -1 {
                high = high.checked_sub(1).ok_or(Damaged)?;
                code_of[high] = s as u8;
                next[s] = 1;
            } else {
                next[s] = c.max(0) as u32;
            }
        }
        // The codes spread through the table with a step that visits every cell.
        let step = (size >> 1) + (size >> 3) + 3;
        let mask = size - 1;
        let mut at = 0usize;
        for (s, &c) in counts.iter().enumerate() {
            for _ in 0..c.max(0) {
                code_of[at] = s as u8;
                loop {
                    at = (at + step) & mask;
                    if at < high {
                        break;
                    }
                }
            }
        }
        if at != 0 {
            return Err(Damaged);
        }
        let mut cells = vec![Cell::default(); size];
        for (u, cell) in cells.iter_mut().enumerate() {
            let s = code_of[u];
            let n = next[s as usize];
            next[s as usize] += 1;
            if n == 0 {
                return Err(Damaged);
            }
            let bits = log - (31 - n.leading_zeros());
            let (base, extra) = kind.value(s);
            *cell = Cell { base, extra, bits: bits as u8, next: ((n << bits) - size as u32) as u16 };
        }
        Ok(Fse { log, cells })
    }
}

/// A table's counts as a block gives them (read forwards, a few bits each): the counts, the
/// table's size (its log), and how many bytes they took.
fn read_counts(data: &[u8], most: usize, max_log: u32) -> Result<(Vec<i16>, u32, usize), Wrong> {
    let mut held = 0u64;
    let mut have = 0u32;
    let mut at = 0usize;
    let mut used_bits = 0usize;
    let fill = |held: &mut u64, have: &mut u32, at: &mut usize| {
        while *have <= 56 {
            let b = data.get(*at).copied().unwrap_or(0);
            *held |= (b as u64) << *have;
            *have += 8;
            *at += 1;
        }
    };
    fill(&mut held, &mut have, &mut at);
    let log = (held & 15) as u32 + 5;
    held >>= 4;
    have -= 4;
    used_bits += 4;
    if log > max_log {
        return Err(Damaged);
    }
    let mut remaining = (1i32 << log) + 1;
    let mut threshold = 1i32 << log;
    let mut nbits = log + 1;
    let mut counts = Vec::new();
    let mut zero_before = false;
    while remaining > 1 {
        if have < 32 {
            fill(&mut held, &mut have, &mut at);
        }
        if zero_before {
            // Zeros after a zero: two bits at a time, 3 meaning "three more, and go on".
            loop {
                let r = (held & 3) as usize;
                held >>= 2;
                have -= 2;
                used_bits += 2;
                counts.extend(core::iter::repeat_n(0, r));
                if counts.len() > most + 1 {
                    return Err(Damaged);
                }
                if have < 32 {
                    fill(&mut held, &mut have, &mut at);
                }
                if r != 3 {
                    break;
                }
            }
        }
        let max = 2 * threshold - 1 - remaining;
        let low = (held as i32) & (threshold - 1);
        let mut c;
        if low < max {
            c = low;
            held >>= nbits - 1;
            have -= nbits - 1;
            used_bits += (nbits - 1) as usize;
        } else {
            c = (held as i32) & (2 * threshold - 1);
            if c >= threshold {
                c -= max;
            }
            held >>= nbits;
            have -= nbits;
            used_bits += nbits as usize;
        }
        c -= 1;
        remaining -= c.abs();
        counts.push(c as i16);
        zero_before = c == 0;
        if counts.len() > most + 1 || remaining < 1 {
            return Err(Damaged);
        }
        while remaining < threshold {
            nbits -= 1;
            threshold >>= 1;
        }
    }
    if remaining != 1 || counts.len() > most + 1 {
        return Err(Damaged);
    }
    let bytes = used_bits.div_ceil(8);
    if bytes > data.len() {
        return Err(CutShort);
    }
    Ok((counts, log, bytes))
}
