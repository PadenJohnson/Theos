//! 16-bit floating-point numbers ("half precision", IEEE 754 binary16): a sign, five bits of
//! exponent and ten of fraction, so about three significant figures from 6e-8 to 65,504.
//! Half the memory of a 32-bit float, for numbers that are worked on as 32-bit floats but
//! kept, between one pass and the next, where three figures are plenty: the 3D core's grain
//! filter's planes, so far (`g3d::post`).
//!
//! The conversions round to the nearest (ties to even), exactly as the processors' own
//! instructions do, so a number comes out the same whichever way it went: in software here,
//! or four at a time by F16C on a PC (Intel since Ivy Bridge, 2012; AMD since 2012) and by
//! the NEON unit every 64-bit ARM processor has (`load4`, `store4`). `available` says
//! whether this processor has them; nothing here is used where it hasn't.

use super::f4::F4;

/// The nearest half to `v` (ties to even); past 65,504 it's infinity, as the instructions give.
pub fn to_f16(v: f32) -> u16 {
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xFF) as i32;
    let man = b & 0x7F_FFFF;
    if exp == 0xFF {
        return sign | 0x7C00 | if man != 0 { 0x200 | (man >> 13) as u16 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1F {
        return sign | 0x7C00;
    }
    if e <= 0 {
        // Too small for a normal half: a subnormal one (or nothing).
        if e < -10 {
            return sign;
        }
        let m = man | 0x80_0000;
        let shift = (14 - e) as u32;
        let mut h = m >> shift;
        let rem = m & ((1 << shift) - 1);
        let half = 1 << (shift - 1);
        if rem > half || (rem == half && h & 1 != 0) {
            h += 1;
        }
        return sign | h as u16;
    }
    let mut h = ((e as u32) << 10) | (man >> 13);
    let rem = man & 0x1FFF;
    if rem > 0x1000 || (rem == 0x1000 && h & 1 != 0) {
        // (A carry out of the fraction goes into the exponent, as it should, up to infinity.)
        h += 1;
    }
    sign | h as u16
}

/// The float a half stands for (exactly).
pub fn from_f16(h: u16) -> f32 {
    let sign = ((h & 0x8000) as u32) << 16;
    let exp = ((h >> 10) & 0x1F) as u32;
    let man = (h & 0x3FF) as u32;
    let bits = if exp == 0 {
        if man == 0 {
            sign
        } else {
            let (mut e, mut m) = (113u32, man);
            while m & 0x400 == 0 {
                m <<= 1;
                e -= 1;
            }
            sign | (e << 23) | ((m & 0x3FF) << 13)
        }
    } else if exp == 0x1F {
        sign | 0x7F80_0000 | (man << 13)
    } else {
        sign | ((exp + 112) << 23) | (man << 13)
    };
    f32::from_bits(bits)
}

/// Whether this processor converts four at a time itself (and the system has switched on what
/// that needs: on a PC, F16C and the AVX state it lives in).
pub fn available() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        use core::sync::atomic::{AtomicU8, Ordering::Relaxed};
        static KNOWN: AtomicU8 = AtomicU8::new(0);
        match KNOWN.load(Relaxed) {
            1 => return false,
            2 => return true,
            _ => {}
        }
        let c = core::arch::x86_64::__cpuid(1).ecx;
        let (f16c, avx, osxsave) = (c & (1 << 29) != 0, c & (1 << 28) != 0, c & (1 << 27) != 0);
        let state = osxsave && {
            let (lo, _hi): (u32, u32);
            unsafe { core::arch::asm!("xgetbv", in("ecx") 0, out("eax") lo, out("edx") _hi, options(nomem, nostack, preserves_flags)) };
            lo & 6 == 6
        };
        let yes = f16c && avx && state;
        KNOWN.store(if yes { 2 } else { 1 }, Relaxed);
        yes
    }
    #[cfg(target_arch = "aarch64")]
    {
        true
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        false
    }
}

/// Four halves from `p` as four floats. Only where `available()` (on other processors, the
/// software conversion).
///
/// # Safety
/// `p` must point at four halves.
#[inline(always)]
pub unsafe fn load4(p: *const u16) -> F4 {
    #[cfg(target_arch = "x86_64")]
    {
        let r: F4;
        unsafe { core::arch::asm!("vcvtph2ps {0}, qword ptr [{1}]", out(xmm_reg) r, in(reg) p, options(pure, readonly, nostack, preserves_flags)) };
        r
    }
    #[cfg(target_arch = "aarch64")]
    {
        let r: F4;
        unsafe { core::arch::asm!("ldr {0:d}, [{1}]", "fcvtl {0:v}.4s, {0:v}.4h", out(vreg) r, in(reg) p, options(pure, readonly, nostack, preserves_flags)) };
        r
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        let v: [f32; 4] = core::array::from_fn(|i| from_f16(unsafe { *p.add(i) }));
        super::f4::load(&v, 0)
    }
}

/// Eight halves from `p` as two sets of four floats (the first four, the next four). Only
/// where `available()`.
///
/// # Safety
/// `p` must point at eight halves.
#[inline(always)]
pub unsafe fn load8(p: *const u16) -> (F4, F4) {
    #[cfg(target_arch = "aarch64")]
    {
        let (lo, hi): (F4, F4);
        unsafe { core::arch::asm!("ldr {h:q}, [{p}]", "fcvtl {lo:v}.4s, {h:v}.4h", "fcvtl2 {hi:v}.4s, {h:v}.8h", h = out(vreg) _, lo = out(vreg) lo, hi = out(vreg) hi, p = in(reg) p, options(pure, readonly, nostack, preserves_flags)) };
        (lo, hi)
    }
    #[cfg(not(target_arch = "aarch64"))]
    unsafe {
        (load4(p), load4(p.add(4)))
    }
}

/// Four floats into four halves at `p` (to the nearest, ties to even).
///
/// # Safety
/// `p` must have room for four halves; only where `available()`.
#[inline(always)]
pub unsafe fn store4(p: *mut u16, v: F4) {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::asm!("vcvtps2ph qword ptr [{0}], {1}, 0", in(reg) p, in(xmm_reg) v, options(nostack, preserves_flags));
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        core::arch::asm!("fcvtn {t:v}.4h, {v:v}.4s", "str {t:d}, [{p}]", t = out(vreg) _, v = in(vreg) v, p = in(reg) p, options(nostack, preserves_flags));
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        let a = super::f4::store(v);
        for (i, x) in a.iter().enumerate() {
            unsafe { *p.add(i) = to_f16(*x) };
        }
    }
}

/// The software conversions against each other and the processor's own, on every half
/// there is and on floats round each one and between: 0 if all agree, else how many didn't.
///
/// One difference is allowed, and only that one: a processor set to flush numbers too small
/// to be normal to nothing (as Theos sets a PC's, for speed) may give nothing, with the sign,
/// for a number under 2^-14 (about 0.00006), going either way, even one that rounds up to
/// 2^-14 itself. QEMU's PC does.
pub fn check() -> u32 {
    // (`sw` the software's half, `hw` the processor's.)
    let flushed = |sw: u16, hw: u16| sw & 0x7FFF <= 0x0400 && hw == sw & 0x8000;
    let mut bad = 0;
    for h in 0..=u16::MAX {
        let f = from_f16(h);
        // Not-a-numbers keep their sign and top fraction bit, not every bit.
        if f.is_nan() {
            continue;
        }
        if to_f16(f) != h {
            bad += 1;
        }
        // Halfway to the next half up, and just either side of it.
        let next = from_f16(h.wrapping_add(1));
        if h & 0x7FFF < 0x7BFF && !next.is_nan() && (h & 0x8000) == (h.wrapping_add(1) & 0x8000) {
            let mid = (f as f64 + next as f64) / 2.0;
            let want = if h & 1 == 0 { h } else { h + 1 };
            if to_f16(mid as f32) != want {
                bad += 1;
            }
        }
    }
    if available() {
        // Every half through the processor's own conversion to floats, four at a time.
        for h in (0..=u16::MAX).step_by(4) {
            let four: [u16; 4] = core::array::from_fn(|i| h + i as u16);
            let got = super::f4::store(unsafe { load4(four.as_ptr()) });
            for i in 0..4 {
                let want = from_f16(four[i]);
                if want.is_nan() {
                    continue;
                }
                let zero = f32::from_bits(((four[i] & 0x8000) as u32) << 16);
                if got[i].to_bits() != want.to_bits() && !(four[i] & 0x7C00 == 0 && got[i].to_bits() == zero.to_bits()) {
                    bad += 1;
                }
            }
        }
        let mut x = 0x2545_F491u32;
        for _ in 0..100_000 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let v: [f32; 4] = core::array::from_fn(|i| f32::from_bits(x.rotate_left(i as u32 * 7)));
            if v.iter().any(|f| f.is_nan()) {
                continue;
            }
            let mut out = [0u16; 4];
            unsafe { store4(out.as_mut_ptr(), super::f4::load(&v, 0)) };
            let back = super::f4::store(unsafe { load4(out.as_ptr()) });
            for i in 0..4 {
                let sw = to_f16(v[i]);
                if out[i] != sw && !flushed(sw, out[i]) {
                    bad += 1;
                }
                if back[i].to_bits() != from_f16(out[i]).to_bits() && !(out[i] & 0x7C00 == 0 && back[i].to_bits() == ((out[i] & 0x8000) as u32) << 16) {
                    bad += 1;
                }
            }
        }
    }
    bad
}
