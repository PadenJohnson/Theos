//! Random numbers nobody can guess, for keys, salts and nonces: the mathematics core's
//! pool and generator (`math::strongrand`) joined to this computer.
//!
//! What's gathered, each time the generator is given a key:
//!
//! - **The processor's own generator**, where it has one: RDSEED or RDRAND on PCs (Intel's
//!   from 2012, AMD's from 2015), RNDR on the newest ARM cores. What it gives is looked
//!   over first (`strongrand::plausible`): some have answered with all ones when broken.
//! - **The board's generator** on a Raspberry Pi 4 or 5 (written from Linux's driver for
//!   it; not yet tried on a real Pi).
//! - **The time work takes** (`strongrand::Jitter`), read from the processor's cycle
//!   counter: always, whatever else there is, so that no one source has to be trusted.
//! - **When things happen** (keys, the pointer, each turn of the desktop), mixed in for
//!   what it's worth and counted as nothing.
//!
//! Nothing is given until at least 256 bits nobody could have guessed are in the pool
//! (`fill` says no if this computer can't gather them, which would take a processor with
//! no generator and no clock fine enough to time work by). After that the generator is
//! given a fresh key from the pool every minute it's in use, and every megabyte.
//!
//! (`math::rand` stays for games and shuffles; it's seeded from here too, so a game's
//! deal can't be foretold from the time of day.)

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

use crate::math::strongrand::{plausible, From, Generator, Jitter, Pool, ENOUGH};

struct State {
    pool: Pool,
    generator: Generator,
    jitter: Option<Jitter>,
    /// When the generator was last given a key (microseconds since start).
    keyed: u64,
    /// Whether the processor's and the board's generators gave anything usable, and how
    /// the timing went: for `describe`.
    processor: Option<&'static str>,
    board: bool,
    timing: Timing,
}

#[derive(Clone, Copy, PartialEq)]
enum Timing {
    Untried,
    Good,
    /// This computer's clock is too coarse or too even to time work by.
    Unfit,
}

static STATE: crate::sync::Mutex<State> = crate::sync::Mutex::new(State { pool: Pool::new(), generator: Generator::new(), jitter: None, keyed: 0, processor: None, board: false, timing: Timing::Untried });

/// Whether the cipher gave the standards' answers when it was asked at start
/// (`math::chacha::check`): the generator is made of it, and so is every lock.
static SOUND: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(true);

/// When things happened, folded together until the generator next takes a key.
static EVENTS: AtomicU64 = AtomicU64::new(0);
static EVENT_COUNT: AtomicU32 = AtomicU32::new(0);

/// A new key after this long in use, or this many bytes given.
const KEY_LIFE_US: u64 = 60_000_000;
const KEY_BYTES: u64 = 1 << 20;

/// Something happened just now (a key, the pointer, a turn of the desktop): its moment,
/// by the processor's counter, goes into the pool at the next key. Safe from anywhere,
/// interrupt handlers included.
pub fn event(what: u32) {
    let t = crate::cpu::timestamp();
    let old = EVENTS.load(Relaxed);
    EVENTS.store(old.rotate_left(13) ^ t.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ what as u64, Relaxed);
    EVENT_COUNT.fetch_add(1, Relaxed);
}

#[cfg(target_arch = "x86_64")]
mod processor {
    use core::arch::asm;
    use core::arch::x86_64::__cpuid;

    /// One number from RDSEED (the processor's true source) or RDRAND (its generator on
    /// that), tried a few times as Intel says to: `None` if it has neither or they say no.
    fn draw(seed: bool) -> Option<u64> {
        for _ in 0..if seed { 64 } else { 10 } {
            let (v, ok): (u64, u8);
            // SAFETY: only run when CPUID says the instruction is there.
            unsafe {
                if seed {
                    asm!("rdseed {v}", "setc {ok}", v = out(reg) v, ok = out(reg_byte) ok, options(nomem, nostack));
                } else {
                    asm!("rdrand {v}", "setc {ok}", v = out(reg) v, ok = out(reg_byte) ok, options(nomem, nostack));
                }
            }
            if ok != 0 {
                return Some(v);
            }
            core::hint::spin_loop();
        }
        None
    }

    /// Eight numbers from the processor's generator and which one gave them.
    pub fn gather() -> Option<([u64; 8], &'static str)> {
        let (max, one) = (__cpuid(0).eax, __cpuid(1).ecx);
        let seven = if max >= 7 { core::arch::x86_64::__cpuid_count(7, 0).ebx } else { 0 };
        let (has_seed, has_rand) = (seven & (1 << 18) != 0, one & (1 << 30) != 0);
        let mut out = [0u64; 8];
        if has_seed && out.iter_mut().all(|w| draw(true).map(|v| *w = v).is_some()) {
            return Some((out, "RDSEED"));
        }
        if has_rand && out.iter_mut().all(|w| draw(false).map(|v| *w = v).is_some()) {
            return Some((out, "RDRAND"));
        }
        None
    }

    pub fn board(_out: &mut [u32; 16]) -> bool {
        false
    }
}

#[cfg(target_arch = "aarch64")]
mod processor {
    use core::arch::asm;

    /// Eight numbers from RNDR, on the cores that have it (ARMv8.5's; a Raspberry Pi's
    /// don't).
    pub fn gather() -> Option<([u64; 8], &'static str)> {
        let isar0: u64;
        // SAFETY: reading an identification register.
        unsafe { asm!("mrs {}, id_aa64isar0_el1", out(reg) isar0, options(nomem, nostack, preserves_flags)) };
        if isar0 >> 60 == 0 {
            return None;
        }
        let mut out = [0u64; 8];
        for w in out.iter_mut() {
            let mut got = false;
            for _ in 0..10 {
                let (v, failed): (u64, u64);
                // SAFETY: the register is there (checked above). RNDR sets Z when it has
                // nothing to give.
                unsafe { asm!("mrs {v}, s3_3_c2_c4_0", "cset {f}, eq", v = out(reg) v, f = out(reg) failed, options(nomem, nostack)) };
                if failed == 0 {
                    *w = v;
                    got = true;
                    break;
                }
            }
            if !got {
                return None;
            }
        }
        Some((out, "RNDR"))
    }

    /// Sixteen numbers from a Raspberry Pi 4's or 5's generator (Broadcom's RNG200, as
    /// Linux's iproc-rng200 driver uses it): false if this isn't one or it gives nothing
    /// in a twentieth of a second.
    pub fn board(out: &mut [u32; 16]) -> bool {
        let phys = if crate::firmware::raspberry_pi4() {
            0xFE10_4000u64
        } else if crate::firmware::raspberry_pi5() {
            0x10_7D20_8000
        } else {
            return false;
        };
        let base = crate::memory::map_mmio(phys, 0x1000);
        let rd = |o: u64| unsafe { core::ptr::read_volatile((base + o) as *const u32) };
        let wr = |o: u64, v: u32| unsafe { core::ptr::write_volatile((base + o) as *mut u32, v) };
        const CTRL: u64 = 0x00;
        const RNG_RESET: u64 = 0x04;
        const RBG_RESET: u64 = 0x08;
        const STATUS: u64 = 0x18;
        const DATA: u64 = 0x20;
        const COUNT: u64 = 0x24;
        const FAILED: u32 = 1 << 31 | 1 << 5;
        // (On: the generator's enable field is the low thirteen bits.)
        if rd(CTRL) & 0x1FFF != 1 {
            wr(CTRL, (rd(CTRL) & !0x1FFF) | 1);
        }
        let end = crate::cpu::now_us() + 50_000;
        let mut got = 0;
        while got < out.len() {
            if crate::cpu::now_us() > end {
                return false;
            }
            let status = rd(STATUS);
            if status & FAILED != 0 {
                // (Its own tests failed: started again, as the Linux driver does.)
                wr(CTRL, rd(CTRL) & !0x1FFF);
                wr(RBG_RESET, 1);
                wr(RNG_RESET, 1);
                wr(RNG_RESET, 0);
                wr(RBG_RESET, 0);
                wr(STATUS, 0xFFFF_FFFF);
                wr(CTRL, (rd(CTRL) & !0x1FFF) | 1);
                continue;
            }
            if rd(COUNT) & 0xFF == 0 {
                core::hint::spin_loop();
                continue;
            }
            out[got] = rd(DATA);
            got += 1;
        }
        true
    }
}

impl State {
    /// Everything this computer has, into the pool: `bits` of timing asked for.
    fn gather(&mut self, bits: u32) {
        if let Some((words, name)) = processor::gather() {
            if plausible(&words) {
                let mut bytes = [0u8; 64];
                for (k, w) in words.iter().enumerate() {
                    bytes[8 * k..8 * k + 8].copy_from_slice(&w.to_le_bytes());
                }
                // (Counted at half: 256 bits for 512 given.)
                self.pool.mix(From::Processor, &bytes, 256);
                self.processor = Some(name);
            } else if self.processor.is_none() {
                kprintln!("random: the processor's generator gave numbers that can't be right ({:#x}, {:#x}, ...); left out", words[0], words[1]);
            }
        }
        let mut board = [0u32; 16];
        if processor::board(&mut board) {
            let wide: Vec<u64> = board.chunks(2).map(|p| (p[0] as u64) << 32 | p[1] as u64).collect();
            if plausible(&wide) {
                let mut bytes = [0u8; 64];
                for (k, w) in board.iter().enumerate() {
                    bytes[4 * k..4 * k + 4].copy_from_slice(&w.to_le_bytes());
                }
                // (Not tried on a real Pi yet: mixed in, and counted as nothing until
                // it has been.)
                self.pool.mix(From::Board, &bytes, 0);
                self.board = true;
            }
        }
        if self.timing != Timing::Unfit {
            let jitter = self.jitter.get_or_insert_with(Jitter::new);
            let mut now = crate::cpu::timestamp;
            match jitter.gather(&mut self.pool, bits, &mut now) {
                Ok(()) => self.timing = Timing::Good,
                Err(why) => {
                    kprintln!("random: this computer's counter can't be used to time work ({:?})", why);
                    self.timing = Timing::Unfit;
                    self.jitter = None;
                }
            }
        }
        let mut moments = [0u8; 24];
        moments[..8].copy_from_slice(&EVENTS.swap(0, Relaxed).to_le_bytes());
        moments[8..16].copy_from_slice(&crate::cpu::timestamp().to_le_bytes());
        moments[16..20].copy_from_slice(&crate::rtc::fat_timestamp().to_le_bytes());
        moments[20..24].copy_from_slice(&EVENT_COUNT.swap(0, Relaxed).to_le_bytes());
        self.pool.mix(From::Events, &moments, 0);
    }

    /// The generator given a key if it's time (or it has none): false if this computer
    /// can't gather enough for a first one.
    fn keyed(&mut self) -> bool {
        let now = crate::cpu::now_us();
        if !self.generator.seeded() {
            // The cipher first (the generator is made of it, and so is every lock): asked
            // for the standards' own answers on this processor, as AES is.
            if !crate::math::chacha::check() {
                SOUND.store(false, Relaxed);
                kprintln!("random: ChaCha20-Poly1305 does NOT give the standards' answers on this processor; nothing will be locked, and no random numbers are drawn for keys");
                return false;
            }
            self.gather(ENOUGH);
            if self.pool.gathered() < ENOUGH {
                return false;
            }
            let mut drawn = self.pool.draw();
            self.generator.reseed(&drawn);
            drawn.iter_mut().for_each(|b| *b = 0);
            self.keyed = now;
            let (good, stuck) = self.jitter.as_ref().map(|j| j.readings()).unwrap_or((0, 0));
            kprintln!("random: ready ({}; {} timings counted, {} not; the cipher gave the standards' answers)", self.describe(), good, stuck);
        } else if now.saturating_sub(self.keyed) > KEY_LIFE_US || self.generator.given() > KEY_BYTES {
            // (A little of everything again; what was there stays in.)
            self.gather(32);
            let mut drawn = self.pool.draw();
            self.generator.reseed(&drawn);
            drawn.iter_mut().for_each(|b| *b = 0);
            self.keyed = now;
        }
        true
    }

    fn describe(&self) -> String {
        let mut from: Vec<&str> = Vec::new();
        if let Some(name) = self.processor {
            from.push(match name {
                "RDSEED" => "the processor's generator (RDSEED)",
                "RDRAND" => "the processor's generator (RDRAND)",
                _ => "the processor's generator (RNDR)",
            });
        }
        if self.board {
            from.push("the board's generator");
        }
        if self.timing == Timing::Good {
            from.push("the time work takes");
        }
        if from.is_empty() {
            return String::from("nothing this computer has can be used");
        }
        alloc::format!("from {}", from.join(", "))
    }
}

/// Fill `out` with bytes nobody can guess. False (and `out` left as it was) only if this
/// computer has no way to gather any.
pub fn fill(out: &mut [u8]) -> bool {
    if !SOUND.load(Relaxed) {
        return false;
    }
    let mut s = STATE.lock();
    if !s.keyed() {
        return false;
    }
    s.generator.fill(out);
    true
}

/// Thirty-two bytes for a key (`None`: see `fill`).
pub fn key() -> Option<[u8; 32]> {
    let mut k = [0u8; 32];
    fill(&mut k).then_some(k)
}

/// A number for seeding something that needn't be secret but shouldn't be foretold.
pub fn number() -> Option<u64> {
    let mut b = [0u8; 8];
    fill(&mut b).then(|| u64::from_le_bytes(b))
}

/// Made ready at start, so the first key isn't kept waiting and the log says where this
/// computer's random numbers come from.
pub fn init() {
    let mut b = [0u8; 8];
    if !fill(&mut b) && SOUND.load(Relaxed) {
        kprintln!("random: this computer has no generator and no clock fine enough to time work by; nothing can be locked on it");
    }
}

/// Back from sleep or hibernation: the generator takes a key from everything gathered
/// afresh before it gives anything more. (A computer whose memory was put away and brought
/// back twice from the same saved copy must not give the same numbers twice.)
pub fn woke() {
    let mut s = STATE.lock();
    if s.generator.seeded() {
        s.gather(ENOUGH);
        let mut drawn = s.pool.draw();
        s.generator.reseed(&drawn);
        drawn.iter_mut().for_each(|b| *b = 0);
        s.keyed = crate::cpu::now_us();
    }
}

/// Where this computer's random numbers come from, in words.
pub fn describe() -> String {
    STATE.lock().describe()
}

/// A check of the whole path at start-up (`selftest=random`): what's drawn differs each
/// time, has about as many ones as noughts, and the sources are named in the log.
pub fn self_test() -> bool {
    let (mut a, mut b) = ([0u8; 4096], [0u8; 4096]);
    if !fill(&mut a) || !fill(&mut b) {
        kprintln!("random selftest: FAILED (nothing to draw from)");
        return false;
    }
    let ones: u32 = a.iter().chain(b.iter()).map(|x| x.count_ones()).sum();
    let ok = a != b && (ones as i64 - 32768).abs() < 1000;
    let t = crate::cpu::now_us();
    let mut big = alloc::vec![0u8; 1 << 20];
    let filled = fill(&mut big);
    let us = (crate::cpu::now_us() - t).max(1);
    kprintln!("random selftest: {} ({}; {} ones in 65,536 bits; a megabyte in {} ms)", if ok && filled { "ok" } else { "FAILED" }, describe(), ones, us / 1000);
    ok && filled
}
