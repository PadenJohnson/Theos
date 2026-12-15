//! Random numbers nobody can guess: what keys, salts and nonces are drawn from.
//!
//! (`rand` is for games and shuffles: quick, the same on every core, and guessable by
//! anyone who has seen a few of its numbers. Nothing that's kept secret is drawn from it.)
//!
//! Three parts, free of the kernel so that they're checked on the host (`tools/mathtest`);
//! the kernel's `random.rs` joins them to the computer.
//!
//! - `Pool`: everything unpredictable that's been gathered, hashed together (BLAKE2b), with
//!   a careful count of how many bits of it nobody could have guessed.
//! - `Generator`: ChaCha20 under a key drawn from the pool. Every draw first replaces the
//!   key with part of what the cipher gave, and only then hands the rest over, so what was
//!   handed over can't be worked out later from the generator's memory (Bernstein's "fast
//!   key erasure", which Linux and the BSDs use too).
//! - `Jitter`: unpredictability from the time the processor takes over a little work, for
//!   computers with no source of their own (a Raspberry Pi 4 in the test machine, a PC from
//!   before 2012). The time something takes differs each time in its last few counts,
//!   because of everything else the processor and its memory are doing; each time is
//!   tested before it's counted (a clock that stands still, steps evenly, or goes round
//!   the same few steps counts for nothing), and four are asked for every bit claimed.
//!   This follows Stephan Müller's
//!   "CPU Time Jitter" generator and the tests of NIST SP 800-90B, in a small way.

use alloc::vec;
use alloc::vec::Vec;

use super::blake2::Blake2b;
use super::chacha::chacha20;

/// How many unguessable bits a generator needs before it gives anything.
pub const ENOUGH: u32 = 256;

/// Where something that's mixed in came from (hashed in with it, so the same bytes from
/// two sources aren't the same thing).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum From {
    /// The processor's own generator (RDSEED, RDRAND, RNDR).
    Processor = 1,
    /// A generator on the board (a Raspberry Pi's).
    Board = 2,
    /// What the firmware's generator gave the loader.
    Firmware = 3,
    /// The time work took (`Jitter`).
    Jitter = 4,
    /// When things happened: keys, the pointer, drives, the network.
    Events = 5,
    /// What was kept from the last time Theos ran.
    Kept = 6,
    /// The clock and whatever else was to hand when Theos started.
    Start = 7,
}

pub struct Pool {
    state: [u8; 32],
    /// Unguessable bits gathered since the last draw (never counted past `ENOUGH * 2`).
    gathered: u32,
    /// Which sources have given anything, as bits by `From`'s numbers.
    sources: u32,
}

impl Pool {
    pub const fn new() -> Pool {
        Pool { state: [0; 32], gathered: 0, sources: 0 }
    }

    /// Mix bytes in. `bits` is how many of them nobody could have guessed, and it's the
    /// caller's to be careful with: nothing for what's merely hard to know (the time of
    /// day), the full count only for a source made for this.
    pub fn mix(&mut self, from: From, bytes: &[u8], bits: u32) {
        let mut h = Blake2b::new(32);
        h.update(b"theos pool");
        h.update(&self.state);
        h.update(&[from as u8]);
        h.update(&(bytes.len() as u64).to_le_bytes());
        h.update(bytes);
        let (out, _) = h.finish();
        self.state.copy_from_slice(&out[..32]);
        self.gathered = (self.gathered + bits.min(bytes.len() as u32 * 8)).min(ENOUGH * 2);
        self.sources |= 1 << from as u32;
    }

    pub fn gathered(&self) -> u32 {
        self.gathered
    }

    /// Whether a source has given anything yet.
    pub fn has(&self, from: From) -> bool {
        self.sources & 1 << from as u32 != 0
    }

    /// Thirty-two bytes for a generator's key. The pool moves on as it gives them, so the
    /// next draw is nothing like this one and this one can't be had from the pool again.
    pub fn draw(&mut self) -> [u8; 32] {
        let mut out = [0u8; 32];
        let mut h = Blake2b::new(64);
        h.update(b"theos draw");
        h.update(&self.state);
        let (both, _) = h.finish();
        out.copy_from_slice(&both[..32]);
        self.state.copy_from_slice(&both[32..64]);
        self.gathered = 0;
        out
    }
}

pub struct Generator {
    key: [u8; 32],
    seeded: bool,
    /// Bytes given since the key last came from the pool.
    given: u64,
}

/// The most a generator gives under one key before it makes itself another (it would be
/// safe for far longer; this keeps any one key's life short).
const STRETCH: usize = 64 * 1024;

impl Generator {
    pub const fn new() -> Generator {
        Generator { key: [0; 32], seeded: false, given: 0 }
    }

    /// Whether it has ever been given a key from a pool with enough in it.
    pub fn seeded(&self) -> bool {
        self.seeded
    }

    /// Bytes given since the last `reseed`.
    pub fn given(&self) -> u64 {
        self.given
    }

    /// A new key from the old one and thirty-two bytes drawn from the pool (the old one
    /// stays in, so a poor draw never makes the generator worse than it was).
    pub fn reseed(&mut self, drawn: &[u8; 32]) {
        let mut h = Blake2b::new(32);
        h.update(b"theos reseed");
        h.update(&self.key);
        h.update(drawn);
        let (out, _) = h.finish();
        self.key.copy_from_slice(&out[..32]);
        self.seeded = true;
        self.given = 0;
    }

    /// Fill `out` with random bytes. (Before `reseed` has been called this gives the same
    /// bytes every time, so the kernel never calls it then: `seeded`.)
    pub fn fill(&mut self, out: &mut [u8]) {
        for piece in out.chunks_mut(STRETCH) {
            piece.iter_mut().for_each(|b| *b = 0);
            // The stream's first block is the next key; the bytes handed over start at the
            // second, and the key they were made under is gone before they're given.
            let mut next = [0u8; 64];
            chacha20(&self.key, &[0; 12], 0, &mut next);
            chacha20(&self.key, &[0; 12], 1, piece);
            self.key.copy_from_slice(&next[..32]);
            next.iter_mut().for_each(|b| *b = 0);
            self.given += piece.len() as u64;
        }
    }
}

/// What a `Jitter` found a clock to be when it couldn't use it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unfit {
    /// It didn't move between one reading and the next, most of the time.
    Still,
    /// It moved, but by the same amount (or evenly changing amounts) too often.
    Even,
}

/// The table the work walks: bigger than a processor's nearest memory, so where each read
/// is answered from (and how long that takes) depends on what else has been going on.
const TABLE: usize = 128 * 1024;
/// Readings asked for every bit claimed.
const PER_BIT: u32 = 4;
/// How many times running the same time may come before the clock is called even (for a
/// source claimed at one bit in four readings, SP 800-90B's cutoff is 1 + 20 / 0.25).
const REPEATS: u32 = 81;
/// How far back a time is looked for again: a clock whose steps come round in a pattern
/// this short or shorter is foretold by it (jitterentropy's "lag predictor", in small).
const LAGS: usize = 8;
/// The share of times, in a hundred, that may be the same as the one some fixed number of
/// readings before (2 to the power of minus a quarter is 84 in a hundred: more than that
/// and a reading can't be worth the quarter of a bit claimed for it).
const FORETOLD: u32 = 85;

pub struct Jitter {
    table: Vec<u8>,
    at: usize,
    last: u64,
    delta: u64,
    delta2: u64,
    /// Readings that passed, and that didn't.
    good: u32,
    stuck: u32,
    run: u32,
    mixed: u64,
}

impl Jitter {
    pub fn new() -> Jitter {
        Jitter { table: vec![0u8; TABLE], at: 0, last: 0, delta: 0, delta2: 0, good: 0, stuck: 0, run: 0, mixed: 0 }
    }

    /// A little work whose time is worth reading: a walk through the table in steps that
    /// miss the processor's nearest memory, changing what it reads, and some arithmetic
    /// that depends on the last reading.
    fn work(&mut self, turn: u64) {
        let rounds = 64 + (turn & 63) as usize;
        let mut x = self.mixed ^ turn;
        for _ in 0..rounds {
            self.at = (self.at + 4099 + (x as usize & 0xff)) % TABLE;
            let b = &mut self.table[self.at];
            *b = b.wrapping_add(1) ^ x as u8;
            x = (x ^ *b as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23);
        }
        self.mixed = x;
    }

    /// One reading of the clock after a little work: the time it took, if it's one that
    /// counts. `now` is the finest clock there is (the processor's cycle counter).
    fn read(&mut self, now: &mut dyn FnMut() -> u64) -> (u64, bool) {
        self.work(self.last);
        let t = now();
        let delta = t.wrapping_sub(self.last);
        let delta2 = delta.wrapping_sub(self.delta);
        let delta3 = delta2.wrapping_sub(self.delta2);
        // (A clock that stands still, steps evenly, or whose steps change evenly tells
        // nothing: jitterentropy's "stuck" test.)
        let ok = delta != 0 && delta2 != 0 && delta3 != 0;
        self.run = if delta == self.delta { self.run + 1 } else { 0 };
        self.last = t;
        self.delta = delta;
        self.delta2 = delta2;
        (delta, ok)
    }

    /// Gather `bits` unguessable bits into `pool` (four good readings for each), or say why
    /// this computer's clock can't give them. Takes some milliseconds for 256.
    pub fn gather(&mut self, pool: &mut Pool, bits: u32, now: &mut dyn FnMut() -> u64) -> Result<(), Unfit> {
        // (The first three readings only set the differences up.)
        self.last = now();
        for _ in 0..3 {
            self.read(now);
        }
        let want = bits * PER_BIT;
        let (mut good, mut stuck) = (0u32, 0u32);
        self.run = 0;
        let mut h = Blake2b::new(32);
        // The last few times, and how often each reading was the same as the one so many
        // before it.
        let mut before = [0u64; LAGS];
        let mut foretold = [0u32; LAGS];
        let mut read = 0u32;
        while good < want {
            let (delta, ok) = self.read(now);
            // (Every reading goes in; only the good ones are counted.)
            h.update(&delta.to_le_bytes());
            if ok {
                good += 1;
            } else {
                stuck += 1;
            }
            for lag in 0..LAGS.min(read as usize) {
                foretold[lag] += (before[(read as usize - 1 - lag) % LAGS] == delta) as u32;
            }
            before[read as usize % LAGS] = delta;
            read += 1;
            if read >= 256 && foretold.iter().any(|f| *f * 100 > read * FORETOLD) {
                self.stuck += stuck + good;
                return Err(Unfit::Even);
            }
            if self.run >= REPEATS {
                self.stuck += stuck;
                return Err(Unfit::Even);
            }
            // (Too many that tell nothing, once there are enough to judge by.)
            if stuck > 64 && stuck > good * 2 {
                self.stuck += stuck;
                return Err(if self.delta == 0 { Unfit::Still } else { Unfit::Even });
            }
        }
        if read >= 16 && foretold.iter().any(|f| *f * 100 > read * FORETOLD) {
            self.stuck += stuck + good;
            return Err(Unfit::Even);
        }
        self.good += good;
        self.stuck += stuck;
        let (out, _) = h.finish();
        pool.mix(From::Jitter, &out[..32], bits.min(256));
        Ok(())
    }

    /// Readings that counted and that didn't, so far (for the log).
    pub fn readings(&self) -> (u32, u32) {
        (self.good, self.stuck)
    }
}

/// Whether what a processor's generator gave looks like a generator's: some have answered
/// with all ones (AMD, after sleep) or the same number over and over when broken.
pub fn plausible(words: &[u64]) -> bool {
    if words.len() < 4 {
        return false;
    }
    for (k, w) in words.iter().enumerate() {
        if *w == 0 || *w == u64::MAX || *w as u32 == u32::MAX || (*w >> 32) as u32 == u32::MAX {
            return false;
        }
        if words[..k].contains(w) {
            return false;
        }
    }
    true
}
