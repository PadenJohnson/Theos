//! A key that only this computer has, for what's built on it.
//!
//! With Secure Boot on, this loader starts a kernel only if it's signed with Theos's key. What
//! a person builds on the computer itself (`build` in the Terminal) can't be signed with that:
//! the key isn't there. So the kernel seals it with one of this computer's own. It's made
//! here, from the firmware's and the processor's own random numbers, and kept in the firmware:
//! in a variable that can be read only until an operating system has been started, so nothing
//! that runs on the computer later, Theos's apps or another system, can read it. The kernel is
//! handed it if it asks; one that's older than this doesn't ask, and nobody else is told.
//!
//! Only with Secure Boot on: without it a file nobody vouches for is no weaker than the rest,
//! and the firmware's memory is better written to too seldom than too often.

use core::ffi::c_void;

use crate::efi;
use crate::sha512::Sha512;
use crate::uefi::*;

/// Theos's own variables.
const THEOS: Guid = Guid(0x7e1b90c4, 0x52ad, 0x4f0e, [0x9c, 0x37, 0x1d, 0x64, 0xb8, 0x0f, 0x2a, 0xe5]);
const NAME: &[u16] = &[b'O' as u16, b'w' as u16, b'n' as u16, b'P' as u16, b'a' as u16, b'r' as u16, b't' as u16, b's' as u16, b'K' as u16, b'e' as u16, b'y' as u16, 0];
/// Kept across restarts, and seen by nothing once an operating system runs.
const KEPT_AND_HIDDEN: u32 = 0x3;
const LONG: usize = 32;

/// What the processor's own random numbers are, if it has them.
#[cfg(target_arch = "x86_64")]
fn processors(s: &mut Sha512) -> bool {
    use core::arch::asm;
    // (Leaf 1, bit 30 of ecx.)
    if core::arch::x86_64::__cpuid(1).ecx >> 30 & 1 == 0 {
        return false;
    }
    let mut got = 0;
    for _ in 0..64 {
        let (v, there): (u64, u8);
        // SAFETY: the processor has the instruction; it changes only what it gives back.
        unsafe { asm!("rdrand {}", "setc {}", out(reg) v, out(reg_byte) there, options(nomem, nostack)) };
        // (A few processors give the same number for ever once they've slept.)
        if there == 1 && v != 0 && v != u64::MAX {
            s.update(&v.to_le_bytes());
            got += 1;
        }
    }
    got >= 32
}

#[cfg(not(target_arch = "x86_64"))]
fn processors(_s: &mut Sha512) -> bool {
    false
}

/// The firmware's.
fn firmwares(s: &mut Sha512) -> bool {
    let Some(rng) = efi().locate::<Rng>(&RNG) else { return false };
    let mut b = [0u8; 64];
    // SAFETY: a protocol the firmware gave, asked for as many bytes as there's room for.
    let ok = unsafe { ((*rng).get_rng)(rng, core::ptr::null(), b.len(), b.as_mut_ptr()) } == SUCCESS && b.iter().any(|x| *x != b[0]);
    if ok {
        s.update(&b);
    }
    ok
}

fn made() -> Option<[u8; LONG]> {
    let mut s = Sha512::new();
    let (a, b) = (firmwares(&mut s), processors(&mut s));
    // (Nothing really random to make it from: better none than one that could be guessed.)
    if !a && !b {
        return None;
    }
    let mut t = Time::default();
    if (efi().rt().get_time)(&mut t, core::ptr::null_mut()) == SUCCESS {
        s.update(&[t.month, t.day, t.hour, t.minute, t.second]);
        s.update(&t.nanosecond.to_le_bytes());
    }
    s.finish()[..LONG].try_into().ok()
}

/// What's kept, if it's a key of ours. One that an operating system could have put there isn't:
/// those can't be hidden from it, so how it's kept tells.
fn kept() -> Option<[u8; LONG]> {
    let (mut b, mut size, mut how) = ([0u8; LONG], LONG, 0u32);
    let st = (efi().rt().get_variable)(NAME.as_ptr(), &THEOS, &mut how, &mut size, b.as_mut_ptr() as *mut c_void);
    (st == SUCCESS && size == LONG && how == KEPT_AND_HIDDEN).then_some(b)
}

/// The key, made now if there's none. None: it can't be made or kept here.
pub fn key() -> Option<[u8; LONG]> {
    if let Some(k) = kept() {
        return Some(k);
    }
    let k = made()?;
    let set = |how: u32, b: &[u8]| (efi().rt().set_variable)(NAME.as_ptr(), &THEOS, how, b.len(), b.as_ptr() as *const c_void);
    // (Whatever else has that name goes first: how a variable is kept can't be changed.)
    set(KEPT_AND_HIDDEN, &[]);
    set(KEPT_AND_HIDDEN | 0x4, &[]);
    set(KEPT_AND_HIDDEN, &k);
    // (Read back: it's only any good if it's there the next time.)
    kept().filter(|b| *b == k)
}
