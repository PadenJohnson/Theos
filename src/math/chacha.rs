//! ChaCha20 and Poly1305, and the two together: a way to lock bytes with a key so that
//! nobody without it can read them, or change them without it showing.
//!
//! These are the ciphers of RFC 8439, with the longer nonce of XChaCha20 (twenty-four
//! bytes, which can simply be drawn at random each time without fear of drawing the same
//! twice). They need nothing of the processor but sums, turns and exclusive-ors of 32-bit
//! numbers, so they're quick on every computer Theos runs on, with or without AES built
//! in, and take the same time whatever the key or the bytes are.
//!
//! ChaCha20 is done four blocks at a time in the processor's vector registers (NEON on
//! 64-bit ARM, SSE2 on a PC), Poly1305 on 64-bit numbers and two blocks at a time.
//!
//! Checked against the RFC's own examples, the four-at-once path against the one at a
//! time, and against another implementation (`tools/mathtest`).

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

/// Four numbers side by side, one from each of four blocks, in one of the processor's
/// vector registers: NEON on 64-bit ARM, SSE2 on a PC (every 64-bit PC has it), four plain
/// numbers anywhere else. (As `f4` is for fractions.)
#[cfg(target_arch = "aarch64")]
mod four {
    use core::arch::aarch64::*;
    pub type Four = uint32x4_t;
    #[inline(always)]
    pub fn all(v: u32) -> Four {
        // SAFETY (here and below): NEON is part of every 64-bit ARM processor.
        unsafe { vdupq_n_u32(v) }
    }
    #[inline(always)]
    pub fn each(v: [u32; 4]) -> Four {
        unsafe { vld1q_u32(v.as_ptr()) }
    }
    /// Four rows of four turned into four columns: what was the first number of each
    /// becomes the first four, and so on.
    #[inline(always)]
    pub fn turned(a: Four, b: Four, c: Four, d: Four) -> [Four; 4] {
        unsafe {
            let (t0, t1, t2, t3) = (vtrn1q_u32(a, b), vtrn2q_u32(a, b), vtrn1q_u32(c, d), vtrn2q_u32(c, d));
            let wide = |x: Four, y: Four, low: bool| {
                let (x, y) = (vreinterpretq_u64_u32(x), vreinterpretq_u64_u32(y));
                vreinterpretq_u32_u64(if low { vtrn1q_u64(x, y) } else { vtrn2q_u64(x, y) })
            };
            [wide(t0, t2, true), wide(t1, t3, true), wide(t0, t2, false), wide(t1, t3, false)]
        }
    }
    /// Sixteen bytes exclusive-ored with four numbers (as bytes, low byte first).
    #[inline(always)]
    pub fn xor_into(v: Four, bytes: &mut [u8; 16]) {
        unsafe { vst1q_u8(bytes.as_mut_ptr(), veorq_u8(vld1q_u8(bytes.as_ptr()), vreinterpretq_u8_u32(v))) }
    }
    #[inline(always)]
    pub fn add(a: Four, b: Four) -> Four {
        unsafe { vaddq_u32(a, b) }
    }
    /// The two exclusive-ored, and each number turned left by 16, 12, 8 or 7 bits.
    #[inline(always)]
    pub fn mix16(a: Four, b: Four) -> Four {
        unsafe { vreinterpretq_u32_u16(vrev32q_u16(vreinterpretq_u16_u32(veorq_u32(a, b)))) }
    }
    #[inline(always)]
    pub fn mix12(a: Four, b: Four) -> Four {
        unsafe {
            let x = veorq_u32(a, b);
            vsriq_n_u32::<20>(vshlq_n_u32::<12>(x), x)
        }
    }
    #[inline(always)]
    pub fn mix8(a: Four, b: Four) -> Four {
        unsafe {
            let x = veorq_u32(a, b);
            vsriq_n_u32::<24>(vshlq_n_u32::<8>(x), x)
        }
    }
    #[inline(always)]
    pub fn mix7(a: Four, b: Four) -> Four {
        unsafe {
            let x = veorq_u32(a, b);
            vsriq_n_u32::<25>(vshlq_n_u32::<7>(x), x)
        }
    }
}

#[cfg(target_arch = "x86_64")]
mod four {
    use core::arch::x86_64::*;
    pub type Four = __m128i;
    #[inline(always)]
    pub fn all(v: u32) -> Four {
        // SAFETY (here and below): SSE2 is part of every 64-bit PC processor.
        unsafe { _mm_set1_epi32(v as i32) }
    }
    #[inline(always)]
    pub fn each(v: [u32; 4]) -> Four {
        unsafe { _mm_loadu_si128(v.as_ptr() as *const __m128i) }
    }
    #[inline(always)]
    pub fn turned(a: Four, b: Four, c: Four, d: Four) -> [Four; 4] {
        unsafe {
            let (t0, t1, t2, t3) = (_mm_unpacklo_epi32(a, b), _mm_unpackhi_epi32(a, b), _mm_unpacklo_epi32(c, d), _mm_unpackhi_epi32(c, d));
            [_mm_unpacklo_epi64(t0, t2), _mm_unpackhi_epi64(t0, t2), _mm_unpacklo_epi64(t1, t3), _mm_unpackhi_epi64(t1, t3)]
        }
    }
    #[inline(always)]
    pub fn xor_into(v: Four, bytes: &mut [u8; 16]) {
        unsafe {
            let p = bytes.as_mut_ptr() as *mut __m128i;
            _mm_storeu_si128(p, _mm_xor_si128(_mm_loadu_si128(p), v))
        }
    }
    #[inline(always)]
    pub fn add(a: Four, b: Four) -> Four {
        unsafe { _mm_add_epi32(a, b) }
    }
    #[inline(always)]
    pub fn mix16(a: Four, b: Four) -> Four {
        unsafe {
            let x = _mm_xor_si128(a, b);
            _mm_or_si128(_mm_slli_epi32::<16>(x), _mm_srli_epi32::<16>(x))
        }
    }
    #[inline(always)]
    pub fn mix12(a: Four, b: Four) -> Four {
        unsafe {
            let x = _mm_xor_si128(a, b);
            _mm_or_si128(_mm_slli_epi32::<12>(x), _mm_srli_epi32::<20>(x))
        }
    }
    #[inline(always)]
    pub fn mix8(a: Four, b: Four) -> Four {
        unsafe {
            let x = _mm_xor_si128(a, b);
            _mm_or_si128(_mm_slli_epi32::<8>(x), _mm_srli_epi32::<24>(x))
        }
    }
    #[inline(always)]
    pub fn mix7(a: Four, b: Four) -> Four {
        unsafe {
            let x = _mm_xor_si128(a, b);
            _mm_or_si128(_mm_slli_epi32::<7>(x), _mm_srli_epi32::<25>(x))
        }
    }
}

#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
mod four {
    pub type Four = [u32; 4];
    pub fn all(v: u32) -> Four {
        [v; 4]
    }
    pub fn each(v: [u32; 4]) -> Four {
        v
    }
    pub fn turned(a: Four, b: Four, c: Four, d: Four) -> [Four; 4] {
        core::array::from_fn(|k| [a[k], b[k], c[k], d[k]])
    }
    pub fn xor_into(v: Four, bytes: &mut [u8; 16]) {
        for k in 0..4 {
            for (b, x) in bytes[4 * k..4 * k + 4].iter_mut().zip(v[k].to_le_bytes()) {
                *b ^= x;
            }
        }
    }
    pub fn add(a: Four, b: Four) -> Four {
        core::array::from_fn(|k| a[k].wrapping_add(b[k]))
    }
    pub fn mix16(a: Four, b: Four) -> Four {
        core::array::from_fn(|k| (a[k] ^ b[k]).rotate_left(16))
    }
    pub fn mix12(a: Four, b: Four) -> Four {
        core::array::from_fn(|k| (a[k] ^ b[k]).rotate_left(12))
    }
    pub fn mix8(a: Four, b: Four) -> Four {
        core::array::from_fn(|k| (a[k] ^ b[k]).rotate_left(8))
    }
    pub fn mix7(a: Four, b: Four) -> Four {
        core::array::from_fn(|k| (a[k] ^ b[k]).rotate_left(7))
    }
}

use four::Four;

#[inline(always)]
fn quarter4(a: &mut Four, b: &mut Four, c: &mut Four, d: &mut Four) {
    *a = four::add(*a, *b);
    *d = four::mix16(*d, *a);
    *c = four::add(*c, *d);
    *b = four::mix12(*b, *c);
    *a = four::add(*a, *b);
    *d = four::mix8(*d, *a);
    *c = four::add(*c, *d);
    *b = four::mix7(*b, *c);
}

/// Four blocks of the stream at once (the block `from` is for and the three after it),
/// exclusive-ored into 256 bytes.
fn block4(from: &[u32; 16], data: &mut [u8; 256]) {
    let first: [Four; 16] = core::array::from_fn(|k| if k == 12 { four::each([from[12], from[12].wrapping_add(1), from[12].wrapping_add(2), from[12].wrapping_add(3)]) } else { four::all(from[k]) });
    // (Each of the sixteen in a register of its own name, so none is kept in memory.)
    let [mut s0, mut s1, mut s2, mut s3, mut s4, mut s5, mut s6, mut s7, mut s8, mut s9, mut s10, mut s11, mut s12, mut s13, mut s14, mut s15] = first;
    for _ in 0..10 {
        quarter4(&mut s0, &mut s4, &mut s8, &mut s12);
        quarter4(&mut s1, &mut s5, &mut s9, &mut s13);
        quarter4(&mut s2, &mut s6, &mut s10, &mut s14);
        quarter4(&mut s3, &mut s7, &mut s11, &mut s15);
        quarter4(&mut s0, &mut s5, &mut s10, &mut s15);
        quarter4(&mut s1, &mut s6, &mut s11, &mut s12);
        quarter4(&mut s2, &mut s7, &mut s8, &mut s13);
        quarter4(&mut s3, &mut s4, &mut s9, &mut s14);
    }
    let s = [s0, s1, s2, s3, s4, s5, s6, s7, s8, s9, s10, s11, s12, s13, s14, s15];
    // Each register holds one of the sixteen numbers for all four blocks; a block wants
    // its own sixteen in a row. Four registers at a time are turned round, and each of
    // the four that come out is sixteen bytes of one block.
    for g in 0..4 {
        let k = 4 * g;
        let rows = four::turned(four::add(s[k], first[k]), four::add(s[k + 1], first[k + 1]), four::add(s[k + 2], first[k + 2]), four::add(s[k + 3], first[k + 3]));
        for (j, row) in rows.into_iter().enumerate() {
            let at = 64 * j + 16 * g;
            four::xor_into(row, (&mut data[at..at + 16]).try_into().unwrap());
        }
    }
}

/// Bytes locked or unlocked in place (the two are the same) with ChaCha20, from a block's
/// number on.
pub fn chacha20(key: &[u8; KEY], nonce: &[u8; NONCE], counter: u32, data: &mut [u8]) {
    let mut s = start(key, counter, nonce);
    // Four blocks at a time while there are four to do.
    let whole = data.len() / 256 * 256;
    let (many, data) = data.split_at_mut(whole);
    for piece in many.chunks_exact_mut(256) {
        block4(&s, piece.try_into().unwrap());
        s[12] = s[12].wrapping_add(4);
    }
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
///
/// The sum is kept as three numbers of 44, 44 and 42 bits (so nine multiplications a
/// block, each of two 64-bit numbers into 128 bits, where five pieces of 26 bits take
/// twenty-five): the arrangement of Andrew Moon's "poly1305-donna" for 64-bit processors.
pub struct Poly1305 {
    r: [u64; 3],
    /// r times r, for taking two blocks at a time.
    rr: [u64; 3],
    h: [u64; 3],
    pad: [u64; 2],
    buf: [u8; 16],
    held: usize,
}

const M44: u64 = 0xfff_ffff_ffff;
const M42: u64 = 0x3ff_ffff_ffff;

fn wide(b: &[u8]) -> u64 {
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

/// The three sums of one number (as three pieces) times another, before anything is
/// carried: what's over 2^130 comes round to the bottom times five (which, the pieces
/// being 44, 44 and 42 bits, is times twenty where it lands).
#[inline(always)]
fn sums(h: [u64; 3], r: [u64; 3]) -> [u128; 3] {
    let (s1, s2) = (r[1] * 20, r[2] * 20);
    [
        h[0] as u128 * r[0] as u128 + h[1] as u128 * s2 as u128 + h[2] as u128 * s1 as u128,
        h[0] as u128 * r[1] as u128 + h[1] as u128 * r[0] as u128 + h[2] as u128 * s2 as u128,
        h[0] as u128 * r[2] as u128 + h[1] as u128 * r[1] as u128 + h[2] as u128 * r[0] as u128,
    ]
}

/// Three sums carried into three pieces again (kept below 2^130 - 5, near enough).
#[inline(always)]
fn carried(d: [u128; 3]) -> [u64; 3] {
    let mut c = (d[0] >> 44) as u64;
    let mut h0 = d[0] as u64 & M44;
    let d1 = d[1] + c as u128;
    c = (d1 >> 44) as u64;
    let mut h1 = d1 as u64 & M44;
    let d2 = d[2] + c as u128;
    c = (d2 >> 42) as u64;
    let h2 = d2 as u64 & M42;
    h0 += c * 5;
    c = h0 >> 44;
    h0 &= M44;
    h1 += c;
    [h0, h1, h2]
}

fn times(a: [u64; 3], b: [u64; 3]) -> [u64; 3] {
    carried(sums(a, b))
}

/// Sixteen bytes as three pieces, with the mark above them (or without, for a short last
/// piece that has its own).
#[inline(always)]
fn pieces(block: &[u8], hibit: u64) -> [u64; 3] {
    let (t0, t1) = (wide(&block[0..]), wide(&block[8..]));
    [t0 & M44, ((t0 >> 44) | (t1 << 20)) & M44, ((t1 >> 24) & M42) | hibit]
}

impl Poly1305 {
    pub fn new(key: &[u8; 32]) -> Poly1305 {
        // (r, with the bits the RFC says to clear cleared.)
        let (t0, t1) = (wide(&key[0..]), wide(&key[8..]));
        let r = [t0 & 0xffc_0fff_ffff, ((t0 >> 44) | (t1 << 20)) & 0xfff_ffc0_ffff, (t1 >> 24) & 0x00f_ffff_fc0f];
        Poly1305 { r, rr: times(r, r), h: [0; 3], pad: [wide(&key[16..]), wide(&key[24..])], buf: [0; 16], held: 0 }
    }

    /// Whole sixteen-byte blocks into the sum (`last`: a short last piece, which has had
    /// its own end mark put in already). Two at a time while there are two: the sum so
    /// far and the first go round twice (times r times r), the second once, and the two
    /// multiplications don't wait for each other.
    fn blocks(&mut self, m: &[u8], last: bool) {
        let hibit: u64 = if last { 0 } else { 1 << 40 };
        let (r, rr) = (self.r, self.rr);
        let mut h = self.h;
        let mut pairs = m.chunks_exact(32);
        for two in &mut pairs {
            let (a, b) = (pieces(&two[..16], hibit), pieces(&two[16..], hibit));
            let x = sums([h[0] + a[0], h[1] + a[1], h[2] + a[2]], rr);
            let y = sums(b, r);
            h = carried([x[0] + y[0], x[1] + y[1], x[2] + y[2]]);
        }
        for block in pairs.remainder().chunks_exact(16) {
            let a = pieces(block, hibit);
            h = carried(sums([h[0] + a[0], h[1] + a[1], h[2] + a[2]], r));
        }
        self.h = h;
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
        let whole = data.len() / 16 * 16;
        self.blocks(&data[..whole], false);
        data = &data[whole..];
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
        let [mut h0, mut h1, mut h2] = self.h;
        let mut c = h1 >> 44;
        h1 &= M44;
        h2 += c;
        c = h2 >> 42;
        h2 &= M42;
        h0 += c * 5;
        c = h0 >> 44;
        h0 &= M44;
        h1 += c;
        c = h1 >> 44;
        h1 &= M44;
        h2 += c;
        c = h2 >> 42;
        h2 &= M42;
        h0 += c * 5;
        c = h0 >> 44;
        h0 &= M44;
        h1 += c;
        let mut g0 = h0.wrapping_add(5);
        c = g0 >> 44;
        g0 &= M44;
        let mut g1 = h1.wrapping_add(c);
        c = g1 >> 44;
        g1 &= M44;
        let g2 = h2.wrapping_add(c).wrapping_sub(1 << 42);
        // (All ones if h is the one to keep, none if g is.)
        let keep_h = (g2 >> 63).wrapping_neg();
        let keep_g = !keep_h;
        h0 = (h0 & keep_h) | (g0 & keep_g);
        h1 = (h1 & keep_h) | (g1 & keep_g);
        h2 = (h2 & keep_h) | (g2 & keep_g);
        // Plus the key's second half, and the low 128 bits of that.
        let (t0, t1) = (self.pad[0], self.pad[1]);
        h0 += t0 & M44;
        c = h0 >> 44;
        h0 &= M44;
        h1 += (((t0 >> 44) | (t1 << 20)) & M44) + c;
        c = h1 >> 44;
        h1 &= M44;
        h2 += ((t1 >> 24) & M42) + c;
        h2 &= M42;
        let mut out = [0u8; TAG];
        out[..8].copy_from_slice(&(h0 | (h1 << 44)).to_le_bytes());
        out[8..].copy_from_slice(&((h1 >> 20) | (h2 << 24)).to_le_bytes());
        self.r = [0; 3];
        self.rr = [0; 3];
        self.h = [0; 3];
        self.pad = [0; 2];
        out
    }
}

/// Whether this build, on this processor, gives the standards' answers: RFC 8439's own
/// examples for ChaCha20 and Poly1305, four blocks at once against one at a time (where
/// the block's number runs out and starts again, too), and Poly1305 two blocks at a time
/// against one. The kernel asks once at start, as it does of AES, and locks nothing with
/// a cipher that fails.
pub fn check() -> bool {
    let key: [u8; KEY] = core::array::from_fn(|k| k as u8);
    // RFC 8439, 2.4.2 (its first sixteen bytes and its last two).
    let mut text = *b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
    chacha20(&key, &[0, 0, 0, 0, 0, 0, 0, 0x4a, 0, 0, 0, 0], 1, &mut text);
    let stream = text[..16] == [0x6e, 0x2e, 0x35, 0x9a, 0x25, 0x68, 0xf9, 0x80, 0x41, 0xba, 0x07, 0x28, 0xdd, 0x0d, 0x69, 0x81] && text[112..] == [0x87, 0x4d];
    // RFC 8439, 2.5.2.
    let mut mac = Poly1305::new(&[
        0x85, 0xd6, 0xbe, 0x78, 0x57, 0x55, 0x6d, 0x33, 0x7f, 0x44, 0x52, 0xfe, 0x42, 0xd5, 0x06, 0xa8, 0x01, 0x03, 0x80, 0x8a, 0xfb, 0x0d, 0xb2, 0xfd, 0x4a, 0xbf, 0xf6, 0xaf, 0x41, 0x49, 0xf5, 0x1b,
    ]);
    mac.update(b"Cryptographic Forum Research Group");
    let tag = mac.finish() == [0xa8, 0x06, 0x1d, 0xc1, 0x30, 0x51, 0x36, 0xc6, 0xc2, 0x2b, 0x8b, 0xaf, 0x0c, 0x01, 0x27, 0xa9];
    // Seven hundred bytes: four blocks at once against one at a time, and the sum over
    // them two blocks at a time against one.
    let plain: [u8; 700] = core::array::from_fn(|k| (k * 7 + 3) as u8);
    let mut four = true;
    for from in [3u32, u32::MAX - 1] {
        let (mut whole, mut pieces) = (plain, plain);
        chacha20(&key, &[9; NONCE], from, &mut whole);
        for (k, piece) in pieces.chunks_mut(64).enumerate() {
            chacha20(&key, &[9; NONCE], from.wrapping_add(k as u32), piece);
        }
        four &= whole == pieces;
    }
    let (mut at_once, mut one_by_one) = (Poly1305::new(&key), Poly1305::new(&key));
    at_once.update(&plain);
    plain.chunks(16).for_each(|piece| one_by_one.update(piece));
    let pairs = at_once.finish() == one_by_one.finish();
    stream && tag && four && pairs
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
