//! ChaCha20 and Poly1305, and the two together: a way to lock bytes with a key so that
//! nobody without it can read them, or change them without it showing.
//!
//! These are the ciphers of RFC 8439, with the longer nonce of XChaCha20 (twenty-four
//! bytes, which can simply be drawn at random each time without fear of drawing the same
//! twice). They need nothing of the processor but sums, turns and exclusive-ors of 32-bit
//! numbers, so they're quick on every computer Theos runs on, with or without AES built
//! in, and take the same time whatever the key or the bytes are.
//!
//! Checked against the RFC's own examples and against another implementation
//! (`tools/mathtest`).

use alloc::vec::Vec;

/// A key's length, a tag's, and the two nonces'.
pub const KEY: usize = 32;
pub const TAG: usize = 16;
pub const NONCE: usize = 12;
pub const XNONCE: usize = 24;

const SIGMA: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];

#[inline(always)]
fn quarter(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(7);
}

/// Twenty rounds over sixteen numbers.
#[inline(always)]
fn rounds(s: &mut [u32; 16]) {
    for _ in 0..10 {
        quarter(s, 0, 4, 8, 12);
        quarter(s, 1, 5, 9, 13);
        quarter(s, 2, 6, 10, 14);
        quarter(s, 3, 7, 11, 15);
        quarter(s, 0, 5, 10, 15);
        quarter(s, 1, 6, 11, 12);
        quarter(s, 2, 7, 8, 13);
        quarter(s, 3, 4, 9, 14);
    }
}

fn word(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// ChaCha20's sixteen numbers for a key, a block's number and a twelve-byte nonce.
fn start(key: &[u8; KEY], counter: u32, nonce: &[u8; NONCE]) -> [u32; 16] {
    let mut s = [0u32; 16];
    s[..4].copy_from_slice(&SIGMA);
    for k in 0..8 {
        s[4 + k] = word(&key[4 * k..]);
    }
    s[12] = counter;
    for k in 0..3 {
        s[13 + k] = word(&nonce[4 * k..]);
    }
    s
}

/// One block of the stream: sixty-four bytes.
fn block(from: &[u32; 16], out: &mut [u8; 64]) {
    let mut s = *from;
    rounds(&mut s);
    for k in 0..16 {
        out[4 * k..4 * k + 4].copy_from_slice(&s[k].wrapping_add(from[k]).to_le_bytes());
    }
}

/// Bytes locked or unlocked in place (the two are the same) with ChaCha20, from a block's
/// number on.
pub fn chacha20(key: &[u8; KEY], nonce: &[u8; NONCE], counter: u32, data: &mut [u8]) {
    let mut s = start(key, counter, nonce);
    let mut stream = [0u8; 64];
    for piece in data.chunks_mut(64) {
        block(&s, &mut stream);
        for (d, k) in piece.iter_mut().zip(stream.iter()) {
            *d ^= k;
        }
        s[12] = s[12].wrapping_add(1);
    }
    stream.iter_mut().for_each(|b| *b = 0);
}

/// HChaCha20: a key for one use made from a key and sixteen bytes of nonce.
pub fn hchacha20(key: &[u8; KEY], nonce: &[u8; 16]) -> [u8; KEY] {
    let mut s = [0u32; 16];
    s[..4].copy_from_slice(&SIGMA);
    for k in 0..8 {
        s[4 + k] = word(&key[4 * k..]);
    }
    for k in 0..4 {
        s[12 + k] = word(&nonce[4 * k..]);
    }
    rounds(&mut s);
    let mut out = [0u8; KEY];
    for k in 0..4 {
        out[4 * k..4 * k + 4].copy_from_slice(&s[k].to_le_bytes());
        out[16 + 4 * k..20 + 4 * k].copy_from_slice(&s[12 + k].to_le_bytes());
    }
    out
}

/// XChaCha20's key and twelve-byte nonce for a twenty-four-byte one.
fn extended(key: &[u8; KEY], nonce: &[u8; XNONCE]) -> ([u8; KEY], [u8; NONCE]) {
    let mut first = [0u8; 16];
    first.copy_from_slice(&nonce[..16]);
    let mut rest = [0u8; NONCE];
    rest[4..].copy_from_slice(&nonce[16..]);
    (hchacha20(key, &first), rest)
}

/// Poly1305: sixteen bytes that fit a message and a one-use key and nothing else.
pub struct Poly1305 {
    r: [u32; 5],
    h: [u32; 5],
    pad: [u32; 4],
    buf: [u8; 16],
    held: usize,
}

impl Poly1305 {
    pub fn new(key: &[u8; 32]) -> Poly1305 {
        // (r, with the bits the RFC says to clear cleared, in five 26-bit pieces.)
        let r = [word(&key[0..]) & 0x3ff_ffff, (word(&key[3..]) >> 2) & 0x3ff_ff03, (word(&key[6..]) >> 4) & 0x3ff_c0ff, (word(&key[9..]) >> 6) & 0x3f0_3fff, (word(&key[12..]) >> 8) & 0x00f_ffff];
        let pad = [word(&key[16..]), word(&key[20..]), word(&key[24..]), word(&key[28..])];
        Poly1305 { r, h: [0; 5], pad, buf: [0; 16], held: 0 }
    }

    /// Sixteen bytes into the sum (`last`: a short last piece, which has had its own end
    /// mark put in already).
    fn blocks(&mut self, m: &[u8; 16], last: bool) {
        let hibit: u32 = if last { 0 } else { 1 << 24 };
        let (r0, r1, r2, r3, r4) = (self.r[0] as u64, self.r[1] as u64, self.r[2] as u64, self.r[3] as u64, self.r[4] as u64);
        let (s1, s2, s3, s4) = (r1 * 5, r2 * 5, r3 * 5, r4 * 5);
        let mut h0 = self.h[0] as u64 + (word(&m[0..]) & 0x3ff_ffff) as u64;
        let mut h1 = self.h[1] as u64 + ((word(&m[3..]) >> 2) & 0x3ff_ffff) as u64;
        let mut h2 = self.h[2] as u64 + ((word(&m[6..]) >> 4) & 0x3ff_ffff) as u64;
        let mut h3 = self.h[3] as u64 + ((word(&m[9..]) >> 6) & 0x3ff_ffff) as u64;
        let mut h4 = self.h[4] as u64 + ((word(&m[12..]) >> 8) | hibit) as u64;
        let d0 = h0 * r0 + h1 * s4 + h2 * s3 + h3 * s2 + h4 * s1;
        let mut d1 = h0 * r1 + h1 * r0 + h2 * s4 + h3 * s3 + h4 * s2;
        let mut d2 = h0 * r2 + h1 * r1 + h2 * r0 + h3 * s4 + h4 * s3;
        let mut d3 = h0 * r3 + h1 * r2 + h2 * r1 + h3 * r0 + h4 * s4;
        let mut d4 = h0 * r4 + h1 * r3 + h2 * r2 + h3 * r1 + h4 * r0;
        // (What's over twenty-six bits carried along, and round from the top to the bottom
        // times five: the sums are kept below 2^130 - 5.)
        let mut c = d0 >> 26;
        h0 = d0 & 0x3ff_ffff;
        d1 += c;
        c = d1 >> 26;
        h1 = d1 & 0x3ff_ffff;
        d2 += c;
        c = d2 >> 26;
        h2 = d2 & 0x3ff_ffff;
        d3 += c;
        c = d3 >> 26;
        h3 = d3 & 0x3ff_ffff;
        d4 += c;
        c = d4 >> 26;
        h4 = d4 & 0x3ff_ffff;
        h0 += c * 5;
        c = h0 >> 26;
        h0 &= 0x3ff_ffff;
        h1 += c;
        self.h = [h0 as u32, h1 as u32, h2 as u32, h3 as u32, h4 as u32];
    }

    pub fn update(&mut self, mut data: &[u8]) {
        if self.held > 0 {
            let want = (16 - self.held).min(data.len());
            self.buf[self.held..self.held + want].copy_from_slice(&data[..want]);
            self.held += want;
            data = &data[want..];
            if self.held < 16 {
                return;
            }
            let b = self.buf;
            self.blocks(&b, false);
            self.held = 0;
        }
        while data.len() >= 16 {
            let mut b = [0u8; 16];
            b.copy_from_slice(&data[..16]);
            self.blocks(&b, false);
            data = &data[16..];
        }
        self.buf[..data.len()].copy_from_slice(data);
        self.held = data.len();
    }

    pub fn finish(mut self) -> [u8; TAG] {
        if self.held > 0 {
            let mut b = [0u8; 16];
            b[..self.held].copy_from_slice(&self.buf[..self.held]);
            b[self.held] = 1;
            self.blocks(&b, true);
        }
        // Carried fully, then less 2^130 - 5 if it's that or more (found without a
        // branch, so the time taken says nothing).
        let [mut h0, mut h1, mut h2, mut h3, mut h4] = self.h;
        let mut c = h1 >> 26;
        h1 &= 0x3ff_ffff;
        h2 += c;
        c = h2 >> 26;
        h2 &= 0x3ff_ffff;
        h3 += c;
        c = h3 >> 26;
        h3 &= 0x3ff_ffff;
        h4 += c;
        c = h4 >> 26;
        h4 &= 0x3ff_ffff;
        h0 += c * 5;
        c = h0 >> 26;
        h0 &= 0x3ff_ffff;
        h1 += c;
        let mut g0 = h0.wrapping_add(5);
        c = g0 >> 26;
        g0 &= 0x3ff_ffff;
        let mut g1 = h1.wrapping_add(c);
        c = g1 >> 26;
        g1 &= 0x3ff_ffff;
        let mut g2 = h2.wrapping_add(c);
        c = g2 >> 26;
        g2 &= 0x3ff_ffff;
        let mut g3 = h3.wrapping_add(c);
        c = g3 >> 26;
        g3 &= 0x3ff_ffff;
        let g4 = h4.wrapping_add(c).wrapping_sub(1 << 26);
        // (All ones if h is the one to keep, none if g is.)
        let keep_h = (g4 >> 31).wrapping_neg();
        let keep_g = !keep_h;
        h0 = (h0 & keep_h) | (g0 & keep_g);
        h1 = (h1 & keep_h) | (g1 & keep_g);
        h2 = (h2 & keep_h) | (g2 & keep_g);
        h3 = (h3 & keep_h) | (g3 & keep_g);
        h4 = (h4 & keep_h) | (g4 & keep_g);
        // As four 32-bit numbers, plus the key's second half.
        let w0 = h0 | (h1 << 26);
        let w1 = (h1 >> 6) | (h2 << 20);
        let w2 = (h2 >> 12) | (h3 << 14);
        let w3 = (h3 >> 18) | (h4 << 8);
        let mut out = [0u8; TAG];
        let mut carry = 0u64;
        for (k, (w, p)) in [w0, w1, w2, w3].iter().zip(self.pad.iter()).enumerate() {
            let sum = *w as u64 + *p as u64 + carry;
            out[4 * k..4 * k + 4].copy_from_slice(&(sum as u32).to_le_bytes());
            carry = sum >> 32;
        }
        self.r = [0; 5];
        self.h = [0; 5];
        self.pad = [0; 4];
        out
    }
}

/// The tag for what's locked and what goes with it unlocked, as RFC 8439 puts them
/// together.
fn tag(key: &[u8; KEY], nonce: &[u8; NONCE], with: &[u8], locked: &[u8]) -> [u8; TAG] {
    let mut once = [0u8; 64];
    block(&start(key, 0, nonce), &mut once);
    let mut one_use = [0u8; 32];
    one_use.copy_from_slice(&once[..32]);
    let mut mac = Poly1305::new(&one_use);
    let zeros = [0u8; 16];
    mac.update(with);
    mac.update(&zeros[..(16 - with.len() % 16) % 16]);
    mac.update(locked);
    mac.update(&zeros[..(16 - locked.len() % 16) % 16]);
    mac.update(&(with.len() as u64).to_le_bytes());
    mac.update(&(locked.len() as u64).to_le_bytes());
    once.iter_mut().for_each(|b| *b = 0);
    one_use.iter_mut().for_each(|b| *b = 0);
    mac.finish()
}

/// Are two tags the same? (Every byte is looked at whatever the others were, so the time
/// taken doesn't say where they differ.)
pub fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// Bytes locked in place with a key and a twelve-byte nonce (never the same nonce twice
/// with one key): the tag that goes with them. `with`: bytes that aren't locked but are
/// covered by the tag (a header).
pub fn seal(key: &[u8; KEY], nonce: &[u8; NONCE], with: &[u8], data: &mut [u8]) -> [u8; TAG] {
    chacha20(key, nonce, 1, data);
    tag(key, nonce, with, data)
}

/// Bytes unlocked in place, if the tag fits them (false, and the bytes left locked, if
/// it doesn't: they've been changed, or the key is wrong).
pub fn open(key: &[u8; KEY], nonce: &[u8; NONCE], with: &[u8], data: &mut [u8], given: &[u8; TAG]) -> bool {
    if !same(&tag(key, nonce, with, data), given) {
        return false;
    }
    chacha20(key, nonce, 1, data);
    true
}

/// The same with a twenty-four-byte nonce (XChaCha20-Poly1305), which may be drawn at
/// random each time.
pub fn xseal(key: &[u8; KEY], nonce: &[u8; XNONCE], with: &[u8], data: &mut [u8]) -> [u8; TAG] {
    let (mut k, n) = extended(key, nonce);
    let tag = seal(&k, &n, with, data);
    k.iter_mut().for_each(|b| *b = 0);
    tag
}

pub fn xopen(key: &[u8; KEY], nonce: &[u8; XNONCE], with: &[u8], data: &mut [u8], given: &[u8; TAG]) -> bool {
    let (mut k, n) = extended(key, nonce);
    let ok = open(&k, &n, with, data, given);
    k.iter_mut().for_each(|b| *b = 0);
    ok
}

/// What's locked followed by its tag, for the two together in one row of bytes.
pub fn xseal_to(key: &[u8; KEY], nonce: &[u8; XNONCE], with: &[u8], plain: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(plain.len() + TAG);
    out.extend_from_slice(plain);
    let tag = xseal(key, nonce, with, &mut out);
    out.extend_from_slice(&tag);
    out
}

/// The other way: `None` if the tag doesn't fit.
pub fn xopen_from(key: &[u8; KEY], nonce: &[u8; XNONCE], with: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    let cut = sealed.len().checked_sub(TAG)?;
    let mut out = sealed[..cut].to_vec();
    let mut given = [0u8; TAG];
    given.copy_from_slice(&sealed[cut..]);
    xopen(key, nonce, with, &mut out, &given).then_some(out)
}
