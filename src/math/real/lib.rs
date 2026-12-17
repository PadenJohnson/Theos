//! Functions of a real number, Theos's own (until December 2026 they came from the `libm`
//! library).
//!
//! **Single precision is correctly rounded**: `sinf`, `expf`, `powf` and the rest give the f32
//! nearest the exact answer, for every input (the library gave one a unit off now and then).
//! Each is first worked out in double precision, quickly, with a known bound on how far off
//! that can be; if the f32 it rounds to is the same at both ends of the bound, that's the
//! answer, and nearly always it is. The rest (about one in a million) are worked out again in
//! "double-double", a number kept as the sum of two doubles (about 32 digits), which settles
//! them. The one-argument functions are checked on every one of the 4,294,967,296 inputs
//! (`tools/realtest`).
//!
//! **Double precision** is double-double inside for exp, log, pow, the trigonometric
//! functions and their inverses, rounded once at the end: within a hair of half a unit in the
//! last place. The hyperbolic and special functions are within a unit or two (each one's
//! measured error is in `tools/realtest`).
//!
//! Square roots and rounding to whole numbers are the processor's own instructions where it
//! has them (all of them on ARM; square roots on the PC, whose basic instruction set has no
//! rounding instruction: there it's done on the number's bits, exactly). No fused
//! multiply-add is used anywhere, so the PC and the Raspberry Pi give the very same bits.
//!
//! `sincos` and `sincosf` give both for the cost of one angle reduction.
//!
//! The tables and polynomials (`tables.rs`) are made by `tools/realtest/gen.py` with mpmath to
//! 100 digits.

#![no_std]
#![allow(clippy::excessive_precision, clippy::many_single_char_names)]

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
compile_error!("real: square roots and rounding are written for the PC and ARM only");

mod tables;
use tables::*;

// ---- double-double arithmetic -------------------------------------------------------------

/// a + b exactly: the rounded sum and what rounding lost.
#[inline(always)]
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    (s, (a - (s - bb)) + (b - bb))
}

/// The same when |a| >= |b| (or a is nothing).
#[inline(always)]
fn fast_two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    (s, b - (s - a))
}

/// a in two halves of 26 bits (Veltkamp), so that their products are exact.
#[inline(always)]
#[allow(dead_code)]
fn split(a: f64) -> (f64, f64) {
    let c = 134217729.0 * a;
    let hi = c - (c - a);
    (hi, a - hi)
}

/// a times b exactly: the rounded product and what rounding lost. On ARM by one fused
/// multiply-add (a b - p, rounded once, is exact); elsewhere by Dekker's splitting, which is
/// exact too. Both give the very same two numbers (the error of a product is one number),
/// so the PC and the Pi agree to the bit; `tools/realtest same` checks it.
#[inline(always)]
fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    #[cfg(all(target_arch = "aarch64", not(real_dekker)))]
    {
        let e: f64;
        // fnmsub: a b - p.
        unsafe { core::arch::asm!("fnmsub {0:d}, {1:d}, {2:d}, {3:d}", out(vreg) e, in(vreg) a, in(vreg) b, in(vreg) p, options(pure, nomem, nostack, preserves_flags)) };
        (p, e)
    }
    #[cfg(not(all(target_arch = "aarch64", not(real_dekker))))]
    {
        let (ah, al) = split(a);
        let (bh, bl) = split(b);
        (p, ((ah * bh - p) + ah * bl + al * bh) + al * bl)
    }
}

/// (h + l) times a constant kept as hi + lo.
#[inline(always)]
fn dd_mul(h: f64, l: f64, c: (f64, f64)) -> (f64, f64) {
    let (p, pe) = two_prod(h, c.0);
    fast_two_sum(p, pe + h * c.1 + l * c.0)
}

/// (sh + sl) / (ch + cl), with one division: q from the reciprocal, then what's left over
/// (worked out exactly) divided the same way puts it right.
#[inline(always)]
fn dd_div(sh: f64, sl: f64, ch: f64, cl: f64) -> (f64, f64) {
    let inv = 1.0 / ch;
    let q = sh * inv;
    let (p, pe) = two_prod(q, ch);
    let r = ((sh - p) - pe + sl - q * cl) * inv;
    fast_two_sum(q, r)
}

/// c[0] + x c[1] + x^2 c[2] + ..., in pairs: (c0 + c1 x) + x^2 ((c2 + c3 x) + x^2 ...). Half
/// as many steps that wait on each other as Horner's rule, and as accurate for these (each
/// term well below the one before). The sizes are fixed, so it's unrolled.
#[inline(always)]
fn poly2<const N: usize>(x: f64, c: &[f64; N]) -> f64 {
    let x2 = x * x;
    let pair = |i: usize| if i + 1 < N { c[i] + x * c[i + 1] } else { c[i] };
    let mut i = (N - 1) / 2 * 2;
    let mut acc = pair(i);
    while i > 0 {
        i -= 2;
        acc = pair(i) + x2 * acc;
    }
    acc
}

/// 2^k (k within the normal range).
#[inline(always)]
fn pow2(k: i64) -> f64 {
    f64::from_bits(((k + 1023) as u64) << 52)
}

/// x rounded to a whole number, halves to even (|x| below 2^51).
#[inline(always)]
fn nearest(x: f64) -> f64 {
    const SHIFT: f64 = 6755399441055744.0; // 1.5 * 2^52
    (x + SHIFT) - SHIFT
}

#[inline(always)]
fn neg2(v: (f64, f64)) -> (f64, f64) {
    (-v.0, -v.1)
}

// ---- rounding to single precision ---------------------------------------------------------

fn next_up(c: f32) -> f32 {
    if c.is_nan() || c == f32::INFINITY {
        return c;
    }
    if c == 0.0 {
        return f32::from_bits(1);
    }
    let b = c.to_bits();
    f32::from_bits(if c > 0.0 { b + 1 } else { b - 1 })
}

fn next_down(c: f32) -> f32 {
    -next_up(-c)
}

/// Where f32 rounding goes from f32::MAX to infinity.
const F32_EDGE: f64 = 3.4028235677973366e38; // MAX + half its unit

/// The f32 nearest to h + l (a double-double with |l| at most half h's last place): h
/// rounded, unless h is exactly halfway between two f32s, when l's sign settles it.
fn dd_to_f32(h: f64, l: f64) -> f32 {
    let c = h as f32;
    if l == 0.0 || h.is_nan() || c as f64 == h {
        return c;
    }
    let ah = fabs(h);
    // The f32s either side of |h|.
    let a = ah as f32;
    let small = if a as f64 > ah { next_down(a) } else { a };
    let mid = if ah >= f32::MAX as f64 { F32_EDGE } else { 0.5 * (small as f64 + next_up(small) as f64) };
    if ah != mid {
        return c;
    }
    // Exactly halfway: away from nothing if l points that way, else towards it.
    let v = if (l > 0.0) == (h > 0.0) { next_up(small) } else { small };
    if h < 0.0 {
        -v
    } else {
        v
    }
}

/// The f32 that y rounds to, if every number within `e` of it (relative) rounds the same way.
/// Where the answer is an ordinary f32, by y's bits: the 29 that rounding to an f32 drops
/// say how far y is from halfway between two f32s, in units of y's last place, and e|y| is
/// at most e 2^53 of those.
#[inline(always)]
fn sure_f32(y: f64, e: f64) -> Option<f32> {
    let b = y.to_bits();
    let ex = (b >> 52) & 0x7ff;
    if ex.wrapping_sub(1023 - 126) < 253 {
        let low = b & ((1 << 29) - 1);
        let room = (e * 9007199254740992.0) as u64 + 1;
        return if low.abs_diff(1 << 28) > room { Some(y as f32) } else { None };
    }
    let d = e * fabs(y);
    let (a, c) = ((y - d) as f32, (y + d) as f32);
    if a == c {
        Some(a)
    } else {
        None
    }
}

// ---- exact: |x|, signs, whole numbers, square roots, remainders ---------------------------

#[inline]
pub fn fabs(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & !(1u64 << 63))
}

#[inline]
pub fn fabsf(x: f32) -> f32 {
    f32::from_bits(x.to_bits() & 0x7fff_ffff)
}

#[inline]
pub fn copysign(x: f64, s: f64) -> f64 {
    f64::from_bits((x.to_bits() & !(1u64 << 63)) | (s.to_bits() & (1u64 << 63)))
}

#[inline]
pub fn copysignf(x: f32, s: f32) -> f32 {
    f32::from_bits((x.to_bits() & 0x7fff_ffff) | (s.to_bits() & 0x8000_0000))
}

#[cfg(target_arch = "aarch64")]
mod hw {
    macro_rules! one {
        ($name:ident, $t:ty, $ins:literal, $m:literal) => {
            #[inline(always)]
            pub fn $name(x: $t) -> $t {
                let r: $t;
                unsafe {
                    core::arch::asm!(concat!($ins, " {0:", $m, "}, {1:", $m, "}"), out(vreg) r, in(vreg) x,
                        options(pure, nomem, nostack, preserves_flags))
                };
                r
            }
        };
    }
    one!(sqrt, f64, "fsqrt", "d");
    one!(sqrtf, f32, "fsqrt", "s");
    one!(floor, f64, "frintm", "d");
    one!(floorf, f32, "frintm", "s");
    one!(ceil, f64, "frintp", "d");
    one!(ceilf, f32, "frintp", "s");
    one!(trunc, f64, "frintz", "d");
    one!(truncf, f32, "frintz", "s");
    one!(round, f64, "frinta", "d");
    one!(roundf, f32, "frinta", "s");
    one!(rint, f64, "frintn", "d");
    one!(rintf, f32, "frintn", "s");
}

#[cfg(target_arch = "x86_64")]
mod hw {
    use core::arch::x86_64::*;
    #[inline(always)]
    pub fn sqrt(x: f64) -> f64 {
        unsafe { _mm_cvtsd_f64(_mm_sqrt_pd(_mm_set_sd(x))) }
    }
    #[inline(always)]
    pub fn sqrtf(x: f32) -> f32 {
        unsafe { _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(x))) }
    }
    pub use super::bits::{ceil, ceilf, floor, floorf, rint, rintf, round, roundf, trunc, truncf};
}

/// Rounding to whole numbers on the number's bits, exactly: for a processor without the
/// instructions (the PC's basic instruction set has none before SSE4.1).
#[allow(dead_code)]
pub mod bits {
    macro_rules! rounding {
        ($trunc:ident, $floor:ident, $ceil:ident, $round:ident, $rint:ident, $t:ty, $u:ty, $mant:literal,
         $bias:literal, $sign:literal) => {
            #[inline]
            pub fn $trunc(x: $t) -> $t {
                let b = x.to_bits();
                let e = ((b >> $mant) & (2 * $bias + 1)) as i32 - $bias;
                if e >= $mant {
                    return x;
                }
                if e < 0 {
                    return <$t>::from_bits(b & $sign);
                }
                <$t>::from_bits(b & !(((1 as $u) << ($mant - e)) - 1))
            }
            #[inline]
            pub fn $floor(x: $t) -> $t {
                let t = $trunc(x);
                if x < 0.0 && t != x {
                    t - 1.0
                } else {
                    t
                }
            }
            #[inline]
            pub fn $ceil(x: $t) -> $t {
                let t = $trunc(x);
                if x > 0.0 && t != x {
                    t + 1.0
                } else {
                    t
                }
            }
            /// Halves away from nothing.
            #[inline]
            pub fn $round(x: $t) -> $t {
                let t = $trunc(x);
                let d = x - t;
                if d >= 0.5 {
                    t + 1.0
                } else if d <= -0.5 {
                    t - 1.0
                } else {
                    t
                }
            }
            /// Halves to even.
            #[inline]
            pub fn $rint(x: $t) -> $t {
                let big = ((1 as $u) << $mant) as $t;
                let b = x.to_bits();
                if !(<$t>::from_bits(b & !$sign) < big) {
                    return x;
                }
                let s = if x < 0.0 { -big } else { big };
                let r = (x + s) - s;
                <$t>::from_bits(r.to_bits() | (b & $sign))
            }
        };
    }
    rounding!(trunc, floor, ceil, round, rint, f64, u64, 52, 1023, 0x8000_0000_0000_0000u64);
    rounding!(truncf, floorf, ceilf, roundf, rintf, f32, u32, 23, 127, 0x8000_0000u32);
}

pub use hw::{ceil, ceilf, floor, floorf, rint, rintf, round, roundf, sqrt, sqrtf, trunc, truncf};

/// The remainder of x / y with the quotient cut towards nothing, exactly (long division on
/// the significands).
pub fn fmod(x: f64, y: f64) -> f64 {
    let (bx, by) = (x.to_bits(), y.to_bits());
    let sx = bx & (1u64 << 63);
    let (mut ex, mut ey) = (((bx >> 52) & 0x7ff) as i64, ((by >> 52) & 0x7ff) as i64);
    if y == 0.0 || x.is_nan() || y.is_nan() || ex == 0x7ff {
        return (x * y) / (x * y);
    }
    let (ax, ay) = (bx & !(1u64 << 63), by & !(1u64 << 63));
    if ax <= ay {
        return if ax == ay { 0.0 * x } else { x };
    }
    const M: u64 = (1u64 << 52) - 1;
    let norm = |b: u64, e: &mut i64| -> u64 {
        if *e == 0 {
            let m = b & M;
            let z = m.leading_zeros() as i64 - 11;
            *e = 1 - z;
            m << z
        } else {
            (b & M) | (1u64 << 52)
        }
    };
    let mut mx = norm(bx, &mut ex);
    let my = norm(by, &mut ey);
    while ex > ey {
        if mx >= my {
            mx -= my;
        }
        if mx == 0 {
            return 0.0 * x;
        }
        mx <<= 1;
        ex -= 1;
    }
    if mx >= my {
        mx -= my;
    }
    if mx == 0 {
        return 0.0 * x;
    }
    let z = mx.leading_zeros() as i64 - 11;
    mx <<= z;
    ex -= z;
    let r = if ex > 0 { ((ex as u64) << 52) | (mx & M) } else { mx >> (1 - ex) };
    f64::from_bits(r | sx)
}

// ---- exp ----------------------------------------------------------------------------------

/// e^(x + xl) as 2^k (h + l), h + l in about [0.99, 2.01): x = (k 128 + j) ln2/128 + r.
#[inline(always)]
fn exp_parts(x: f64, xl: f64) -> (f64, f64, i64) {
    let kd = nearest(x * INV_LN2_128);
    // (k times the first part is exact; so is x less it.)
    let a = x - kd * LN2_128_HI;
    let (r, re) = two_sum(a, -(kd * LN2_128_LO));
    exp_from(kd as i64, r, re + xl)
}

/// 2^(ki/128) e^(r + rl), |r| at most ln2/256 or so, |rl| small: as 2^k (h + l).
#[inline(always)]
fn exp_from(ki: i64, r: f64, rl: f64) -> (f64, f64, i64) {
    let j = (ki & 127) as usize;
    let k = ki >> 7;
    let t = EXP2_HI[j];
    let lo = EXP2_LO[j];
    // e^r = 1 + r + q, q = r^2 E(r); times 2^(j/128) = t (1 + lo).
    let q = r * r * poly2(r, &EXP_POLY);
    let (pr, pre) = two_prod(t, r);
    let (h, e) = fast_two_sum(t, pr);
    let l = e + pre + t * (lo + q + lo * r + rl * (1.0 + r + q));
    let (h, l) = fast_two_sum(h, l);
    (h, l, k)
}

/// 2^k (h + l), rounded once however small (below the normal range) or large the result.
fn exp_scale(h: f64, l: f64, k: i64) -> f64 {
    if (-1000..=1023).contains(&k) {
        let s = pow2(k);
        return h * s + l * s;
    }
    if k > 1023 {
        return if k > 1024 { f64::INFINITY } else { (h + l) * pow2(k - 1) * 2.0 };
    }
    if k >= -1021 || (k == -1022 && h >= 1.0) {
        // Normal, but l scaled down would lose bits: round at a higher scale, then scale
        // down exactly.
        let s = pow2(k + 200);
        return (h * s + l * s) * pow2(-200);
    }
    // Below the normal range: round once at the grid of the smallest numbers, by adding 1
    // (whose last place is that grid scaled up), then take it away again.
    let s = pow2(k + 1022);
    let (yh, yl) = (h * s, l * s);
    let hi = 1.0 + yh;
    let lo = (1.0 - hi) + yh + yl;
    ((hi + lo) - 1.0) * f64::MIN_POSITIVE
}

pub fn exp(x: f64) -> f64 {
    if !(fabs(x) < 708.0) {
        if x.is_nan() {
            return x + x;
        }
        if x > 709.782712893384 {
            return f64::INFINITY;
        }
        if x < -745.1332191019412 {
            return 0.0;
        }
    }
    let (h, l, k) = exp_parts(x, 0.0);
    exp_scale(h, l, k)
}

pub fn exp2(x: f64) -> f64 {
    if !(fabs(x) < 1022.0) {
        if x.is_nan() {
            return x + x;
        }
        if x >= 1024.0 {
            return f64::INFINITY;
        }
        if x < -1075.0 {
            return 0.0;
        }
    }
    let kd = nearest(x * 128.0);
    // (x less k/128 is exact; times ln 2 as hi + lo.)
    let d = x - kd * (1.0 / 128.0);
    let (r, rl) = two_prod(d, LN2_DD.0);
    let (r, rl2) = fast_two_sum(r, rl + d * LN2_DD.1);
    let (h, l, k) = exp_from(kd as i64, r, rl2);
    exp_scale(h, l, k)
}

/// e^x - 1, exact near nothing.
pub fn expm1(x: f64) -> f64 {
    if fabs(x) < 0.25 {
        if x == 0.0 {
            return x;
        }
        return x + x * x * poly2(x, &EXPM1_POLY);
    }
    if !(fabs(x) < 700.0) {
        if x.is_nan() {
            return x + x;
        }
        return if x > 0.0 { exp(x) } else { -1.0 };
    }
    let (h, l, k) = exp_parts(x, 0.0);
    let s = pow2(k);
    let (a, ae) = two_sum(h * s, -1.0);
    a + (ae + l * s)
}

/// e^x worked out quickly to about 2^-50 (|x| below 709).
#[inline(always)]
fn exp_quick(x: f64) -> f64 {
    let kd = nearest(x * INV_LN2_128);
    let ki = kd as i64;
    let r = (x - kd * LN2_128_HI) - kd * LN2_128_LO;
    let t = EXP2_HI[(ki & 127) as usize];
    let y = t + t * (r + r * r * poly2(r, &EXPF_POLY));
    y * pow2(ki >> 7)
}

const QUICK_EXP: f64 = 1.0 / (1u64 << 48) as f64;

pub fn expf(x: f32) -> f32 {
    if !(fabsf(x) < 87.0) {
        if x.is_nan() {
            return x + x;
        }
        if x > 89.0 {
            return f32::INFINITY;
        }
        if x < -104.0 {
            return 0.0;
        }
    }
    let xd = x as f64;
    if let Some(v) = sure_f32(exp_quick(xd), QUICK_EXP) {
        return v;
    }
    let (h, l, k) = exp_parts(xd, 0.0);
    let s = pow2(k);
    dd_to_f32(h * s, l * s)
}

pub fn exp2f(x: f32) -> f32 {
    if !(fabsf(x) < 126.0) {
        if x.is_nan() {
            return x + x;
        }
        if x >= 128.0 {
            return f32::INFINITY;
        }
        if x < -150.0 {
            return 0.0;
        }
    }
    let xd = x as f64;
    let kd = nearest(xd * 128.0);
    let ki = kd as i64;
    let d = xd - kd * (1.0 / 128.0);
    let r = d * LN2;
    let t = EXP2_HI[(ki & 127) as usize];
    let y = (t + t * (r + r * r * poly2(r, &EXPF_POLY))) * pow2(ki >> 7);
    if let Some(v) = sure_f32(y, QUICK_EXP) {
        return v;
    }
    let (r, rl) = two_prod(d, LN2_DD.0);
    let (r, rl2) = fast_two_sum(r, rl + d * LN2_DD.1);
    let (h, l, k) = exp_from(ki, r, rl2);
    let s = pow2(k);
    dd_to_f32(h * s, l * s)
}

// ---- log ----------------------------------------------------------------------------------

/// The slice and its parts for log: x = 2^k z, z in [0.6875, 1.375), slice i of 128.
#[inline(always)]
fn log_split(ix: u64) -> (usize, i64, u64) {
    let tmp = ix.wrapping_sub(LOG_OFF);
    let i = ((tmp >> 45) & 127) as usize;
    let k = (tmp as i64) >> 52;
    let iz = ix.wrapping_sub(tmp & (0xfffu64 << 52));
    (i, k, iz)
}

/// x's bits made normal: (bits, what to add to the power of two).
#[inline(always)]
fn log_bits(x: f64) -> (u64, i64) {
    let ix = x.to_bits();
    if ix < (1u64 << 52) {
        ((x * 4503599627370496.0).to_bits(), -52)
    } else {
        (ix, 0)
    }
}

/// log(1 + r) for |r| below 1/64, r exact, as hi + lo.
#[inline]
fn log1p_small(r: f64) -> (f64, f64) {
    let (p, pe) = two_prod(r, r);
    let (s, se) = two_sum(r, -0.5 * p);
    let lo = se - 0.5 * pe + r * p * poly2(r, &LOG1_POLY);
    fast_two_sum(s, lo)
}

/// log x as hi + lo (x positive and finite), to about 2^-68 of itself. (Near 1 the slice's
/// c is 1 itself: log x is then r - r^2/2 + ..., with nothing to cancel.)
fn log_dd(x: f64) -> (f64, f64) {
    let (ix, kadj) = log_bits(x);
    let (i, k, iz) = log_split(ix);
    let k = k + kadj;
    let z = f64::from_bits(iz);
    let invc = LOG_INVC[i];
    // z = zh + zl, each times 1/c exact (1/c has 21 bits): r = z/c - 1 = rh + rl exactly.
    let zh = f64::from_bits(iz & !((1u64 << 21) - 1));
    let zl = z - zh;
    let (rh, rl) = two_sum(zh * invc - 1.0, zl * invc);
    let kd = k as f64;
    // log x = k ln2 + log c + log(1 + r), log(1 + r) = r - r^2/2 + r^3 P(r).
    let (a, ae) = two_sum(kd * LN2_HI, LOG_LOGC_HI[i]);
    let (b, be) = two_sum(a, rh);
    let (rr, rre) = two_prod(rh, rh);
    let (c, ce) = two_sum(b, -0.5 * rr);
    let lo = ae + be + ce + (kd * LN2_LO + LOG_LOGC_LO[i]) + rl - rh * rl - 0.5 * rre
        + rh * rr * poly2(rh, &LOG_POLY);
    fast_two_sum(c, lo)
}

/// log x quickly, to about 2^-50 of itself (x positive and finite).
#[inline(always)]
fn log_quick(x: f64) -> f64 {
    let (ix, kadj) = log_bits(x);
    let (i, k, iz) = log_split(ix);
    let r = f64::from_bits(iz) * LOG_INVC[i] - 1.0;
    let kd = (k + kadj) as f64;
    let z = r * r;
    (kd * LN2 + LOG_LOGC_HI[i]) + (r - 0.5 * z + r * z * poly2(r, &LOGF_POLY))
}

const QUICK_LOG: f64 = 1.0 / (1u64 << 46) as f64;

/// What log gives for what isn't a positive finite number (None: x is one).
#[inline(always)]
fn log_special(x: f64) -> Option<f64> {
    if x > 0.0 && x < f64::INFINITY {
        None
    } else if x == 0.0 {
        Some(f64::NEG_INFINITY)
    } else if x == f64::INFINITY {
        Some(x)
    } else {
        Some(f64::NAN)
    }
}

pub fn log(x: f64) -> f64 {
    if let Some(v) = log_special(x) {
        return v;
    }
    let (h, l) = log_dd(x);
    h + l
}

pub fn log2(x: f64) -> f64 {
    if let Some(v) = log_special(x) {
        return v;
    }
    let (h, l) = log_dd(x);
    let (a, b) = dd_mul(h, l, INV_LN2);
    a + b
}

pub fn log10(x: f64) -> f64 {
    if let Some(v) = log_special(x) {
        return v;
    }
    let (h, l) = log_dd(x);
    let (a, b) = dd_mul(h, l, INV_LN10);
    a + b
}

/// log(1 + x) as hi + lo, exact near nothing.
fn log1p_dd(x: f64) -> (f64, f64) {
    if fabs(x) < 1.0 / 64.0 {
        return log1p_small(x);
    }
    let (u, ue) = two_sum(1.0, x);
    let (h, l) = log_dd(u);
    // log(u + ue) = log u + ue/u.
    fast_two_sum(h, l + ue / u)
}

pub fn log1p(x: f64) -> f64 {
    if !(x > -1.0) || x == f64::INFINITY {
        return if x == -1.0 {
            f64::NEG_INFINITY
        } else if x == f64::INFINITY || x.is_nan() {
            x + x
        } else {
            f64::NAN
        };
    }
    if x == 0.0 {
        return x;
    }
    let (h, l) = log1p_dd(x);
    h + l
}

pub fn logf(x: f32) -> f32 {
    let xd = x as f64;
    if let Some(v) = log_special(xd) {
        return v as f32;
    }
    if let Some(v) = sure_f32(log_quick(xd), QUICK_LOG) {
        return v;
    }
    let (h, l) = log_dd(xd);
    dd_to_f32(h, l)
}

pub fn log2f(x: f32) -> f32 {
    let xd = x as f64;
    if let Some(v) = log_special(xd) {
        return v as f32;
    }
    if let Some(v) = sure_f32(log_quick(xd) * INV_LN2.0, QUICK_LOG) {
        return v;
    }
    let (h, l) = log_dd(xd);
    let (a, b) = dd_mul(h, l, INV_LN2);
    dd_to_f32(a, b)
}

pub fn log10f(x: f32) -> f32 {
    let xd = x as f64;
    if let Some(v) = log_special(xd) {
        return v as f32;
    }
    if let Some(v) = sure_f32(log_quick(xd) * INV_LN10.0, QUICK_LOG) {
        return v;
    }
    let (h, l) = log_dd(xd);
    let (a, b) = dd_mul(h, l, INV_LN10);
    dd_to_f32(a, b)
}

pub fn log1pf(x: f32) -> f32 {
    if !(x > -1.0) || x == f32::INFINITY || x == 0.0 {
        return log1p(x as f64) as f32;
    }
    let xd = x as f64;
    let y = if fabs(xd) < 1.0 / 64.0 {
        let z = xd * xd;
        xd - 0.5 * z + xd * z * poly2(xd, &LOG1_POLY)
    } else {
        log_quick(1.0 + xd)
    };
    if let Some(v) = sure_f32(y, QUICK_LOG) {
        return v;
    }
    let (h, l) = log1p_dd(xd);
    dd_to_f32(h, l)
}

// ---- pow ----------------------------------------------------------------------------------

/// Whether y is a whole number, and whether an odd one.
fn whole(y: f64) -> (bool, bool) {
    if trunc(y) != y {
        return (false, false);
    }
    // (Every double from 2^53 up is even.)
    (true, fabs(y) < 9007199254740992.0 && (y as i64) & 1 == 1)
}

/// What pow gives at the edges (None: x and y are ordinary, with x positive or y whole);
/// and whether the answer is to be negative.
fn pow_special(x: f64, y: f64) -> (Option<f64>, bool) {
    if y == 0.0 || x == 1.0 {
        return (Some(1.0), false);
    }
    if x.is_nan() || y.is_nan() {
        return (Some(x + y), false);
    }
    let (int, odd) = whole(y);
    let ax = fabs(x);
    if y.is_infinite() {
        let v = if ax == 1.0 {
            1.0
        } else if (ax < 1.0) == (y < 0.0) {
            f64::INFINITY
        } else {
            0.0
        };
        return (Some(v), false);
    }
    let neg = x.is_sign_negative() && odd;
    if x == 0.0 || ax.is_infinite() {
        let v = if (x == 0.0) == (y < 0.0) { f64::INFINITY } else { 0.0 };
        return (Some(if neg { -v } else { v }), false);
    }
    if x < 0.0 && !int {
        return (Some(f64::NAN), false);
    }
    if ax == 1.0 {
        // (-1 to a whole power.)
        return (Some(if neg { -1.0 } else { 1.0 }), false);
    }
    (None, neg)
}

/// x^y as 2^k (h + l) for x positive and finite; Err(true) if it's sure to overflow,
/// Err(false) if sure to come to nothing.
fn pow_parts(x: f64, y: f64) -> Result<(f64, f64, i64), bool> {
    let (lh, ll) = log_dd(x);
    let guess = y * lh;
    if !(fabs(guess) < 746.0) {
        return Err(guess > 0.0);
    }
    let (ph, pe) = two_prod(y, lh);
    let (ph, pl) = fast_two_sum(ph, pe + y * ll);
    if ph > 709.8 {
        return Err(true);
    }
    if ph < -745.2 {
        return Err(false);
    }
    Ok(exp_parts(ph, pl))
}

pub fn pow(x: f64, y: f64) -> f64 {
    // (The most common, exactly as people expect them.)
    if y == 2.0 {
        return x * x;
    }
    if y == 1.0 {
        return x;
    }
    if y == -1.0 {
        return 1.0 / x;
    }
    if y == 0.5 && x > 0.0 {
        return sqrt(x);
    }
    let (special, neg) = pow_special(x, y);
    if let Some(v) = special {
        return v;
    }
    let v = match pow_parts(fabs(x), y) {
        Ok((h, l, k)) => exp_scale(h, l, k),
        Err(true) => f64::INFINITY,
        Err(false) => 0.0,
    };
    if neg {
        -v
    } else {
        v
    }
}

/// x^y exactly, when it can be an f32 or halfway between two (which the double-double
/// can't tell apart from being a hair either side): y a multiple of 1/8 from 1/8 to 64 and
/// x a perfect power to match. None when it isn't such a case.
fn powf_exact(x: f64, y: f64) -> Option<f32> {
    let y8 = y * 8.0;
    if !(y > 0.0 && y <= 64.0 && trunc(y8) == y8) {
        return None;
    }
    let mut num = y8 as u64;
    let mut k = 3;
    while k > 0 && num % 2 == 0 {
        num /= 2;
        k -= 1;
    }
    // x = m 2^e, m odd.
    let b = x.to_bits();
    let mut m = (b & ((1u64 << 52) - 1)) | (1u64 << 52);
    let mut e = ((b >> 52) & 0x7ff) as i64 - 1075;
    let tz = m.trailing_zeros();
    m >>= tz;
    e += tz as i64;
    // The 2^k-th root of m (whole, or it's not such a case) and of 2^e.
    if e % (1 << k) != 0 {
        return None;
    }
    for _ in 0..k {
        let s = isqrt(m);
        if s * s != m {
            return None;
        }
        m = s;
    }
    // m^num, while it fits in 25 bits (more and it's neither an f32 nor halfway).
    let mut p: u64 = 1;
    for _ in 0..num {
        p = p.checked_mul(m)?;
        if p >= 1 << 25 {
            return None;
        }
    }
    let e2 = (e >> k) * num as i64;
    if !(-1060..=200).contains(&e2) {
        return None;
    }
    // Exact in double precision; then rounded once to an f32 (halves to even).
    let v = p as f64 * if e2 >= -1022 { pow2(e2) } else { pow2(e2 + 100) * pow2(-100) };
    Some(v as f32)
}

fn isqrt(n: u64) -> u64 {
    let mut s = sqrt(n as f64) as u64;
    while s * s > n {
        s -= 1;
    }
    while (s + 1) * (s + 1) <= n {
        s += 1;
    }
    s
}

const QUICK_POW: f64 = 1.0 / (1u64 << 42) as f64;

pub fn powf(x: f32, y: f32) -> f32 {
    let (xd, yd) = (x as f64, y as f64);
    if y == 2.0 {
        return (xd * xd) as f32;
    }
    if y == 1.0 {
        return x;
    }
    if y == -1.0 {
        return (1.0 / xd) as f32;
    }
    if y == 0.5 && x > 0.0 {
        return sqrt(xd) as f32;
    }
    let (special, neg) = pow_special(xd, yd);
    if let Some(v) = special {
        return v as f32;
    }
    let ax = fabs(xd);
    // Quickly: y log x is within about 2^-49 of itself, and e^ of it within 2^-43.
    let e = yd * log_quick(ax);
    let v = if e > 89.0 {
        f32::INFINITY
    } else if e < -105.0 {
        0.0
    } else if let Some(v) = sure_f32(exp_quick(e), QUICK_POW) {
        v
    } else if let Some(v) = powf_exact(ax, yd) {
        v
    } else {
        match pow_parts(ax, yd) {
            Ok((h, l, k)) => {
                let s = pow2(k);
                dd_to_f32(h * s, l * s)
            }
            Err(true) => f32::INFINITY,
            Err(false) => 0.0,
        }
    };
    if neg {
        -v
    } else {
        v
    }
}

// ---- sin, cos, tan ------------------------------------------------------------------------

/// x = n pi/2 + (rh + rl), |rh| at most pi/4 or a hair over: n's last two bits and the rest.
fn reduce(x: f64) -> (i32, f64, f64) {
    let ax = fabs(x);
    if ax <= 0.785398163397448279 {
        return (0, x, 0.0);
    }
    if ax < 1647099.0 {
        // (n is at most 2^20 and the first two parts of pi/2 have 33 bits: their products
        // and x less the first are exact.)
        let f = nearest(x * INV_PIO2);
        let n = f as i64 as i32;
        let r = x - f * PIO2_1;
        let (a, ae) = two_sum(r, -(f * PIO2_2));
        let (b, be) = two_prod(f, PIO2_3);
        let (s, se) = two_sum(a, -b);
        let lo = se + ae - be - f * PIO2_3_LO;
        let (rh, rl) = fast_two_sum(s, lo);
        return (n & 3, rh, rl);
    }
    reduce_big(x)
}

/// 64 of 2/pi's bits from bit `o` after the binary point (bits before it count as nothing).
fn bits_of_2_over_pi(o: i64) -> u64 {
    if o <= -64 {
        return 0;
    }
    if o < 0 {
        return TWO_OVER_PI[0] >> (-o);
    }
    let (q, s) = ((o / 64) as usize, (o % 64) as u32);
    let a = TWO_OVER_PI.get(q).copied().unwrap_or(0);
    if s == 0 {
        return a;
    }
    let b = TWO_OVER_PI.get(q + 1).copied().unwrap_or(0);
    (a << s) | (b >> (64 - s))
}

/// A large angle brought back (Payne and Hanek): x = m 2^e times 2/pi, worked out exactly
/// from just the 192 bits of 2/pi that matter for it (the ones before only add whole turns).
fn reduce_big(x: f64) -> (i32, f64, f64) {
    let b = x.to_bits();
    let e = ((b >> 52) & 0x7ff) as i64 - 1075;
    let m = ((b & ((1u64 << 52) - 1)) | (1u64 << 52)) as u128;
    // Bits of 2/pi from o on: m times them, over 2^190, is x 2/pi less a multiple of 4.
    let o = e - 2;
    let (w0, w1, w2) = (bits_of_2_over_pi(o) as u128, bits_of_2_over_pi(o + 64) as u128, bits_of_2_over_pi(o + 128) as u128);
    let p2 = m * w2;
    let p1 = m * w1 + (p2 >> 64);
    let p0 = m * w0 + (p1 >> 64);
    let (a, b2, c) = (p0 as u64, p1 as u64, p2 as u64);
    let mut n = (a >> 62) as i64;
    // The fraction, 190 bits.
    let mut f0 = (a << 2) | (b2 >> 62);
    let mut f1 = (b2 << 2) | (c >> 62);
    let mut f2 = c << 2;
    let neg = f0 >> 63 == 1;
    if neg {
        // To the nearer whole number: the fraction less 1.
        n += 1;
        f0 = !f0;
        f1 = !f1;
        f2 = !f2;
        let (s2, c2) = f2.overflowing_add(1);
        let (s1, c1) = f1.overflowing_add(c2 as u64);
        f2 = s2;
        f1 = s1;
        f0 = f0.wrapping_add(c1 as u64);
    }
    let mut sh = 0i64;
    for _ in 0..2 {
        if f0 == 0 {
            f0 = f1;
            f1 = f2;
            f2 = 0;
            sh += 64;
        }
    }
    let lz = f0.leading_zeros();
    if lz > 0 {
        f0 = (f0 << lz) | (f1 >> (64 - lz));
        f1 = (f1 << lz) | (f2 >> (64 - lz));
    }
    sh += lz as i64;
    // (f0 + f1/2^64) 2^-(64 + sh) as hi + lo, then times pi/2.
    let hi = f0 as f64;
    let rem = f0 as i128 - hi as u128 as i128;
    let lo = rem as f64 + f1 as f64 * (1.0 / 18446744073709551616.0);
    let s = pow2(-(64 + sh));
    let (h, l) = fast_two_sum(hi * s, lo * s);
    let (mut rh, mut rl) = dd_mul(h, l, PIO2);
    if neg {
        rh = -rh;
        rl = -rl;
    }
    if x < 0.0 {
        ((n.wrapping_neg() & 3) as i32, -rh, -rl)
    } else {
        ((n & 3) as i32, rh, rl)
    }
}

/// sin(rh + rl) as hi + lo, |rh| at most pi/4: r - r^3/6 exactly, the rest to about 2^-62.
#[inline]
fn sin_k(rh: f64, rl: f64) -> (f64, f64) {
    let (zh, zl) = two_prod(rh, rh);
    let (sh, sl0) = two_prod(zh, rh);
    let sl = sl0 + zl * rh;
    let (th, tl0) = two_prod(sh, SIXTH.0);
    let tl = tl0 + sh * SIXTH.1 + sl * SIXTH.0;
    let rest = sh * zh * poly2(zh, &SIN_POLY);
    let (a, ae) = fast_two_sum(rh, -th);
    let lo = ae - tl + rest + rl * (1.0 - 0.5 * zh);
    fast_two_sum(a, lo)
}

/// cos(rh + rl) as hi + lo.
#[inline]
fn cos_k(rh: f64, rl: f64) -> (f64, f64) {
    let (zh, zl) = two_prod(rh, rh);
    let (a, ae) = two_sum(1.0, -0.5 * zh);
    let z2 = zh * (zh + 2.0 * zl);
    let lo = ae - 0.5 * zl + z2 * (TWENTYFOURTH.0 + zh * poly2(zh, &COS_POLY)) - rh * rl;
    fast_two_sum(a, lo)
}

/// sin and cos of n quarter turns and (rh + rl), each as hi + lo.
#[inline]
fn sin_cos_dd(n: i32, rh: f64, rl: f64) -> ((f64, f64), (f64, f64)) {
    let s = sin_k(rh, rl);
    let c = cos_k(rh, rl);
    match n & 3 {
        0 => (s, c),
        1 => (c, neg2(s)),
        2 => (neg2(s), neg2(c)),
        _ => (neg2(c), s),
    }
}

pub fn sin(x: f64) -> f64 {
    if !x.is_finite() {
        return x - x;
    }
    if fabs(x) < 7.450580596923828e-9 {
        return x;
    }
    let (n, rh, rl) = reduce(x);
    let v = match n {
        0 => sin_k(rh, rl),
        1 => cos_k(rh, rl),
        2 => neg2(sin_k(rh, rl)),
        _ => neg2(cos_k(rh, rl)),
    };
    v.0 + v.1
}

pub fn cos(x: f64) -> f64 {
    if !x.is_finite() {
        return x - x;
    }
    let (n, rh, rl) = reduce(x);
    let v = match n {
        0 => cos_k(rh, rl),
        1 => neg2(sin_k(rh, rl)),
        2 => neg2(cos_k(rh, rl)),
        _ => sin_k(rh, rl),
    };
    v.0 + v.1
}

/// sin x and cos x for the cost of one reduction.
pub fn sincos(x: f64) -> (f64, f64) {
    if !x.is_finite() {
        return (x - x, x - x);
    }
    if fabs(x) < 7.450580596923828e-9 {
        return (x, 1.0);
    }
    let (n, rh, rl) = reduce(x);
    let (s, c) = sin_cos_dd(n, rh, rl);
    (s.0 + s.1, c.0 + c.1)
}

pub fn tan(x: f64) -> f64 {
    if !x.is_finite() {
        return x - x;
    }
    if fabs(x) < 7.450580596923828e-9 {
        return x;
    }
    let (n, rh, rl) = reduce(x);
    let (s, c) = sin_cos_dd(n, rh, rl);
    let (h, l) = dd_div(s.0, s.1, c.0, c.1);
    h + l
}

/// The quick reduction for the single-precision functions (|x| below 1647099).
#[inline(always)]
fn reduce_quick(x: f64) -> (i32, f64) {
    // (Within pi/4, f is 0 and r is x itself.)
    let f = nearest(x * INV_PIO2);
    let r = ((x - f * PIO2_1) - f * PIO2_2) - f * PIO2_3;
    ((f as i64 & 3) as i32, r)
}

#[inline(always)]
fn sin_quick(r: f64) -> f64 {
    let z = r * r;
    r + r * z * poly2(z, &SINF_POLY)
}

#[inline(always)]
fn cos_quick(r: f64) -> f64 {
    let z = r * r;
    1.0 + z * poly2(z, &COSF_POLY)
}

/// How far the quick sin, cos and tan can be off, at most (relative): the polynomials are
/// within 2^-45, the reduction and the sums add a few units of 2^-53.
const QUICK_TRIG: f64 = 1.0 / (1u64 << 43) as f64;

/// sin and cos of n quarter turns and r, quickly, without branching on n (which a run of
/// random angles would guess wrong three times in four): both polynomials, then a choice.
#[inline(always)]
fn quarter(n: i32, r: f64) -> (f64, f64) {
    let (s, c) = (sin_quick(r), cos_quick(r));
    let odd = n & 1 != 0;
    let (a, b) = if odd { (c, s) } else { (s, c) };
    // sin: +, +, -, - for n = 0..3; cos: +, -, -, +.
    let ssign = if n & 2 != 0 { -1.0 } else { 1.0 };
    let csign = if (n + 1) & 2 != 0 { -1.0 } else { 1.0 };
    (a * ssign, b * csign)
}

pub fn sinf(x: f32) -> f32 {
    if !x.is_finite() {
        return x - x;
    }
    let xd = x as f64;
    if fabs(xd) < 1.0 / 4096.0 {
        // (x^3/6 is under half a unit of x's: x itself, noughts keeping their sign.)
        return x;
    }
    if fabs(xd) < 1647099.0 {
        let (n, r) = reduce_quick(xd);
        if let Some(v) = sure_f32(quarter(n, r).0, QUICK_TRIG) {
            return v;
        }
    }
    let (n, rh, rl) = reduce(xd);
    let (s, _) = sin_cos_dd(n, rh, rl);
    dd_to_f32(s.0, s.1)
}

pub fn cosf(x: f32) -> f32 {
    if !x.is_finite() {
        return x - x;
    }
    let xd = x as f64;
    if fabs(xd) < 1647099.0 {
        let (n, r) = reduce_quick(xd);
        if let Some(v) = sure_f32(quarter(n, r).1, QUICK_TRIG) {
            return v;
        }
    }
    let (n, rh, rl) = reduce(xd);
    let (_, c) = sin_cos_dd(n, rh, rl);
    dd_to_f32(c.0, c.1)
}

/// sinf and cosf for the cost of one reduction.
pub fn sincosf(x: f32) -> (f32, f32) {
    if !x.is_finite() {
        return (x - x, x - x);
    }
    if x == 0.0 {
        return (x, 1.0);
    }
    let xd = x as f64;
    if fabs(xd) < 1647099.0 {
        let (n, r) = reduce_quick(xd);
        let (s, c) = quarter(n, r);
        if let Some(a) = sure_f32(s, QUICK_TRIG) {
            if let Some(b) = sure_f32(c, QUICK_TRIG) {
                return (a, b);
            }
        }
    }
    let (n, rh, rl) = reduce(xd);
    let (s, c) = sin_cos_dd(n, rh, rl);
    (dd_to_f32(s.0, s.1), dd_to_f32(c.0, c.1))
}

pub fn tanf(x: f32) -> f32 {
    if !x.is_finite() {
        return x - x;
    }
    if x == 0.0 {
        return x;
    }
    let xd = x as f64;
    if fabs(xd) < 1647099.0 {
        let (n, r) = reduce_quick(xd);
        let (s, c) = quarter(n, r);
        let y = s / c;
        if let Some(v) = sure_f32(y, QUICK_TRIG) {
            return v;
        }
    }
    let (n, rh, rl) = reduce(xd);
    let (s, c) = sin_cos_dd(n, rh, rl);
    let (h, l) = dd_div(s.0, s.1, c.0, c.1);
    dd_to_f32(h, l)
}

// ---- atan, atan2, asin, acos --------------------------------------------------------------

/// atan(t + tl) for 0 <= t <= 1, as hi + lo: atan(c), c = i/16 nearest t, plus atan of
/// what's left, (t - c)/(1 + t c), which is under 1/32.
fn atan_dd(t: f64, tl: f64) -> (f64, f64) {
    let i = nearest(t * 16.0) as usize;
    let c = i as f64 * (1.0 / 16.0);
    let num = t - c; // (exact)
    let (p, pe) = two_prod(t, c);
    let (dh, dl) = fast_two_sum(1.0, p);
    let dl = dl + pe;
    // One division: q = num / (1 + t c) as qh + ql, and tl's share, tl / (1 + t^2), from the
    // same reciprocal (1 + t^2 is 1 + t c + t num).
    let inv = 1.0 / dh;
    let qh = num * inv;
    let (m, me) = two_prod(qh, dh);
    let ql = ((num - m) - me - qh * dl) * inv;
    let z = qh * qh;
    let rest = qh * z * poly2(z, &ATAN_POLY);
    let (a, ae) = fast_two_sum(ATAN_HI[i], qh);
    let lo = ae + ql + ATAN_LO[i] + rest + tl * inv * (1.0 - t * num * inv);
    fast_two_sum(a, lo)
}

pub fn atan(x: f64) -> f64 {
    if x.is_nan() {
        return x + x;
    }
    if fabs(x) < 7.450580596923828e-9 {
        return x;
    }
    let ax = fabs(x);
    if ax >= 18014398509481984.0 {
        // (pi/2 less 1/x, and 1/x is under half pi/2's last place.)
        return copysign(PIO2.0, x);
    }
    let (h, l) = if ax <= 1.0 {
        atan_dd(ax, 0.0)
    } else {
        // atan x = pi/2 - atan(1/x).
        let (q, ql) = dd_div(1.0, 0.0, ax, 0.0);
        let (a, al) = atan_dd(q, ql);
        pio2_less(a, al)
    };
    copysign(h + l, x)
}

/// pi/2 - (h + l) and pi - (h + l).
#[inline(always)]
fn pio2_less(h: f64, l: f64) -> (f64, f64) {
    let (s, se) = two_sum(PIO2.0, -h);
    fast_two_sum(s, se + PIO2.1 - l)
}

#[inline(always)]
fn pi_less(h: f64, l: f64) -> (f64, f64) {
    let (s, se) = two_sum(PI.0, -h);
    fast_two_sum(s, se + PI.1 - l)
}

/// atan2 as hi + lo, for finite, non-zero y and x.
fn atan2_dd(y: f64, x: f64) -> (f64, f64) {
    let (ay, ax) = (fabs(y), fabs(x));
    let swap = ay > ax;
    let (mut num, mut den) = if swap { (ax, ay) } else { (ay, ax) };
    // (Exact products need numbers well inside the range: scaled together, exactly.)
    if den > pow2(900) {
        num *= pow2(-200);
        den *= pow2(-200);
    } else if den < pow2(-900) {
        num *= pow2(200);
        den *= pow2(200);
    }
    let (mut h, mut l) = if num < den * 1e-40 {
        // (So small that atan t is t; and the double-double division can't be trusted
        // when t is below the normal range.)
        (num / den, 0.0)
    } else {
        let (t, tl) = dd_div(num, 0.0, den, 0.0);
        atan_dd(t, tl)
    };
    if swap {
        (h, l) = pio2_less(h, l);
    }
    if x < 0.0 {
        (h, l) = pi_less(h, l);
    }
    if y < 0.0 {
        (-h, -l)
    } else {
        (h, l)
    }
}

/// atan2's answers for infinities, noughts and NaNs (None: none of those).
fn atan2_special(y: f64, x: f64) -> Option<f64> {
    if x.is_nan() || y.is_nan() {
        return Some(x + y);
    }
    let (yinf, xinf) = (y.is_infinite(), x.is_infinite());
    if !yinf && !xinf && x != 0.0 && y != 0.0 {
        return None;
    }
    let v = if y == 0.0 {
        if x.is_sign_negative() {
            PI.0
        } else {
            0.0
        }
    } else if yinf && xinf {
        if x > 0.0 {
            PIO4.0
        } else {
            3.0 * PIO4.0
        }
    } else if yinf || x == 0.0 {
        PIO2.0
    } else if x > 0.0 {
        0.0
    } else {
        PI.0
    };
    Some(copysign(v, y))
}

pub fn atan2(y: f64, x: f64) -> f64 {
    if let Some(v) = atan2_special(y, x) {
        return v;
    }
    let (h, l) = atan2_dd(y, x);
    h + l
}

const QUICK_ATAN: f64 = 1.0 / (1u64 << 46) as f64;

pub fn atan2f(y: f32, x: f32) -> f32 {
    let (yd, xd) = (y as f64, x as f64);
    if let Some(v) = atan2_special(yd, xd) {
        return v as f32;
    }
    let (ay, ax) = (fabs(yd), fabs(xd));
    let swap = ay > ax;
    let (num, den) = if swap { (ax, ay) } else { (ay, ax) };
    // atan(num/den) = atan c + atan((num - c den) / (den + c num)), c = i/16 nearest
    // num/den. c has five bits and num and den 24, so that top and bottom are exact (they
    // fit in 53 bits): q is rounded just once.
    let i = nearest(num / den * 16.0) as usize;
    let c = i as f64 * (1.0 / 16.0);
    let q = (num - c * den) / (den + c * num);
    let z = q * q;
    let mut v = ATAN_HI[i] + (q + q * z * poly2(z, &ATANF_POLY));
    if swap {
        v = PIO2.0 - v;
    }
    if xd < 0.0 {
        v = PI.0 - v;
    }
    if let Some(r) = sure_f32(v, QUICK_ATAN) {
        return if yd < 0.0 { -r } else { r };
    }
    let (h, l) = atan2_dd(yd, xd);
    dd_to_f32(h, l)
}

/// asin(xh + xl) as hi + lo, 0 <= x <= 1/2: x + x^3/6 exactly, the rest to about 2^-62.
fn asin_small(xh: f64, xl: f64) -> (f64, f64) {
    let (zh, zl) = two_prod(xh, xh);
    let (sh, sl0) = two_prod(zh, xh);
    let sl = sl0 + zl * xh;
    let (th, tl0) = two_prod(sh, SIXTH.0);
    let tl = tl0 + sh * SIXTH.1 + sl * SIXTH.0;
    let rest = sh * zh * poly2(zh, &ASIN_POLY);
    let (a, ae) = fast_two_sum(xh, th);
    // (xl's share: asin's slope, 1/sqrt(1 - x^2), about 1 + x^2/2.)
    let lo = ae + tl + rest + xl * (1.0 + 0.5 * zh);
    fast_two_sum(a, lo)
}

/// For |x| above 1/2: s = sqrt((1 - |x|)/2) as hi + lo (asin x = pi/2 - 2 asin s).
fn half_angle(ax: f64) -> (f64, f64) {
    let w = (1.0 - ax) * 0.5;
    if w == 0.0 {
        return (0.0, 0.0);
    }
    let s = sqrt(w);
    let (p, pe) = two_prod(s, s);
    (s, ((w - p) - pe) / (2.0 * s))
}

fn asin_dd(x: f64) -> (f64, f64) {
    let ax = fabs(x);
    let (h, l) = if ax <= 0.5 {
        asin_small(ax, 0.0)
    } else {
        let (s, sl) = half_angle(ax);
        let (a, al) = asin_small(s, sl);
        pio2_less(2.0 * a, 2.0 * al)
    };
    if x < 0.0 {
        (-h, -l)
    } else {
        (h, l)
    }
}

fn acos_dd(x: f64) -> (f64, f64) {
    let ax = fabs(x);
    if ax <= 0.5 {
        let a = asin_small(ax, 0.0);
        let a = if x < 0.0 { neg2(a) } else { a };
        return pio2_less(a.0, a.1);
    }
    let (s, sl) = half_angle(ax);
    let (a, al) = asin_small(s, sl);
    if x > 0.0 {
        (2.0 * a, 2.0 * al)
    } else {
        pi_less(2.0 * a, 2.0 * al)
    }
}

/// asin s quickly, to about 2^-51, for 0 <= s <= 1/2.
#[inline(always)]
fn asin_quick_small(s: f64) -> f64 {
    let z = s * s;
    s + s * z * poly2(z, &ASINF_POLY)
}

const QUICK_ASIN: f64 = 1.0 / (1u64 << 46) as f64;

pub fn asin(x: f64) -> f64 {
    if !(fabs(x) <= 1.0) {
        return if x.is_nan() { x + x } else { f64::NAN };
    }
    if fabs(x) < 7.450580596923828e-9 {
        return x;
    }
    let (h, l) = asin_dd(x);
    h + l
}

pub fn acos(x: f64) -> f64 {
    if !(fabs(x) <= 1.0) {
        return if x.is_nan() { x + x } else { f64::NAN };
    }
    let (h, l) = acos_dd(x);
    h + l
}

pub fn asinf(x: f32) -> f32 {
    if !(fabsf(x) <= 1.0) {
        return if x.is_nan() { x + x } else { f32::NAN };
    }
    if x == 0.0 {
        return x;
    }
    let xd = x as f64;
    let ax = fabs(xd);
    let y = if ax <= 0.5 { asin_quick_small(ax) } else { PIO2.0 - 2.0 * asin_quick_small(sqrt((1.0 - ax) * 0.5)) };
    if let Some(v) = sure_f32(y, QUICK_ASIN) {
        return copysignf(v, x);
    }
    let (h, l) = asin_dd(xd);
    dd_to_f32(h, l)
}

pub fn acosf(x: f32) -> f32 {
    if !(fabsf(x) <= 1.0) {
        return if x.is_nan() { x + x } else { f32::NAN };
    }
    let xd = x as f64;
    let ax = fabs(xd);
    let y = if ax <= 0.5 {
        PIO2.0 - copysign(asin_quick_small(ax), xd)
    } else {
        let a = 2.0 * asin_quick_small(sqrt((1.0 - ax) * 0.5));
        if xd > 0.0 {
            a
        } else {
            PI.0 - a
        }
    };
    if let Some(v) = sure_f32(y, QUICK_ASIN) {
        return v;
    }
    let (h, l) = acos_dd(xd);
    dd_to_f32(h, l)
}

// ---- hyperbolic ---------------------------------------------------------------------------

/// Past this, sinh and cosh are too big for a double.
const HYPER_EDGE: f64 = 710.4758600739439;

pub fn sinh(x: f64) -> f64 {
    let ax = fabs(x);
    if !(ax < 709.0) {
        if x.is_nan() {
            return x + x;
        }
        if ax > HYPER_EDGE {
            return copysign(f64::INFINITY, x);
        }
        // e^|x| / 2 = e^(|x| - ln 2), still finite a little past exp's own limit.
        let (a, ae) = two_sum(ax, -LN2_DD.0);
        let (h, l, k) = exp_parts(a, ae - LN2_DD.1);
        return copysign(exp_scale(h, l, k), x);
    }
    if ax < 1.0 {
        if x == 0.0 {
            return x;
        }
        let t = expm1(ax);
        return copysign(0.5 * (t + t / (t + 1.0)), x);
    }
    let e = exp(ax);
    copysign(0.5 * (e - 1.0 / e), x)
}

pub fn cosh(x: f64) -> f64 {
    let ax = fabs(x);
    if !(ax < 709.0) {
        if x.is_nan() {
            return x + x;
        }
        if ax > HYPER_EDGE {
            return f64::INFINITY;
        }
        let (a, ae) = two_sum(ax, -LN2_DD.0);
        let (h, l, k) = exp_parts(a, ae - LN2_DD.1);
        return exp_scale(h, l, k);
    }
    if ax < 1.0 {
        let t = expm1(ax);
        return 1.0 + t * t / (2.0 * (1.0 + t));
    }
    let e = exp(ax);
    0.5 * (e + 1.0 / e)
}

/// tanh |x| as hi + lo: (e - 1)/(e + 1), e = e^(2|x|) as hi + lo (1/4096 <= |x| < 22).
fn tanh_dd(ax: f64) -> (f64, f64) {
    let (h, l, k) = exp_parts(2.0 * ax, 0.0);
    let s = pow2(k);
    let (eh, el) = (h * s, l * s);
    let (nh, ne) = two_sum(eh, -1.0);
    let (dh, de) = two_sum(eh, 1.0);
    dd_div(nh, ne + el, dh, de + el)
}

/// tanh |x| for |x| below 1/4096: x - x^3/3 + 2x^5/15 - 17x^7/315.
#[inline(always)]
fn tanh_small(ax: f64) -> (f64, f64) {
    let z = ax * ax;
    let rest = -ax * z * (1.0 / 3.0 - z * (2.0 / 15.0 - z * (17.0 / 315.0)));
    fast_two_sum(ax, rest)
}

pub fn tanh(x: f64) -> f64 {
    let ax = fabs(x);
    if !(ax < 22.0) {
        if x.is_nan() {
            return x + x;
        }
        return copysign(1.0, x);
    }
    if x == 0.0 {
        return x;
    }
    let (h, l) = if ax < 1.0 / 4096.0 { tanh_small(ax) } else { tanh_dd(ax) };
    copysign(h + l, x)
}

pub fn tanhf(x: f32) -> f32 {
    let ax = fabsf(x) as f64;
    if !(ax < 10.0) {
        if x.is_nan() {
            return x + x;
        }
        return copysignf(1.0, x);
    }
    if x == 0.0 {
        return x;
    }
    let t = expm1(2.0 * ax);
    let v = match sure_f32(t / (t + 2.0), QUICK_EXP) {
        Some(v) => v,
        None => {
            let (h, l) = if ax < 1.0 / 4096.0 { tanh_small(ax) } else { tanh_dd(ax) };
            dd_to_f32(h, l)
        }
    };
    copysignf(v, x)
}

pub fn asinh(x: f64) -> f64 {
    let ax = fabs(x);
    if !(ax < 268435456.0) {
        return if x.is_nan() { x + x } else { copysign(log(ax) + LN2, x) };
    }
    if x == 0.0 {
        return x;
    }
    let v = if ax < 2.0 {
        let z = ax * ax;
        log1p(ax + z / (1.0 + sqrt(1.0 + z)))
    } else {
        log(2.0 * ax + 1.0 / (sqrt(ax * ax + 1.0) + ax))
    };
    copysign(v, x)
}

pub fn acosh(x: f64) -> f64 {
    if !(x >= 1.0) {
        return if x.is_nan() { x + x } else { f64::NAN };
    }
    if x < 2.0 {
        let t = x - 1.0;
        return log1p(t + sqrt(2.0 * t + t * t));
    }
    if x < 268435456.0 {
        return log(2.0 * x - 1.0 / (x + sqrt(x * x - 1.0)));
    }
    log(x) + LN2
}

pub fn atanh(x: f64) -> f64 {
    let ax = fabs(x);
    if !(ax < 1.0) {
        return if ax == 1.0 {
            copysign(f64::INFINITY, x)
        } else if x.is_nan() {
            x + x
        } else {
            f64::NAN
        };
    }
    if x == 0.0 {
        return x;
    }
    copysign(0.5 * log1p(2.0 * ax / (1.0 - ax)), x)
}

// ---- hypot, cbrt --------------------------------------------------------------------------

/// sqrt(a^2 + b^2) as hi + lo from the exact squares (a, b moderate).
#[inline]
fn hypot_core(a: f64, b: f64) -> (f64, f64) {
    let (ah, al) = two_prod(a, a);
    let (bh, bl) = two_prod(b, b);
    let (s, se) = two_sum(ah, bh);
    let sl = se + al + bl;
    let h = sqrt(s);
    let (p, pe) = two_prod(h, h);
    (h, ((s - p) - pe + sl) / (2.0 * h))
}

pub fn hypot(x: f64, y: f64) -> f64 {
    let (mut a, mut b) = (fabs(x), fabs(y));
    if a.is_infinite() || b.is_infinite() {
        return f64::INFINITY;
    }
    if a.is_nan() || b.is_nan() {
        return x + y;
    }
    if a < b {
        core::mem::swap(&mut a, &mut b);
    }
    if b == 0.0 || a > b * 1.3e17 {
        // (Too small to move the larger's last place.)
        return a + b;
    }
    // Scaled so that the squares and what rounding them loses are all normal numbers (b is
    // within 2^57 of a by now).
    let (up, down) = (pow2(600), pow2(-600));
    let (scale, back) = if a > pow2(500) {
        (down, up)
    } else if b < pow2(-450) {
        (up, down)
    } else {
        (1.0, 1.0)
    };
    let (h, c) = hypot_core(a * scale, b * scale);
    (h + c) * back
}

pub fn hypotf(x: f32, y: f32) -> f32 {
    let (a, b) = (x as f64, y as f64);
    // (In double precision an f32's square is exact and can't overflow; one rounding for
    // the sum and one for the square root.)
    let v = sqrt(a * a + b * b);
    if v.is_finite() {
        if let Some(r) = sure_f32(v, 1.0 / (1u64 << 51) as f64) {
            return r;
        }
    }
    let (a, b) = (fabs(a), fabs(b));
    if a.is_infinite() || b.is_infinite() {
        return f32::INFINITY;
    }
    if a.is_nan() || b.is_nan() {
        return x + y;
    }
    let (a, b) = if a < b { (b, a) } else { (a, b) };
    let (h, c) = hypot_core(a, b);
    dd_to_f32(h, c)
}

pub fn cbrtf(x: f32) -> f32 {
    if x == 0.0 || !x.is_finite() {
        return x + x;
    }
    let ax = fabs(x as f64);
    // A first guess from the bits (a third of the power of two), then Halley's method.
    let mut y = f64::from_bits(ax.to_bits() / 3 + 0x2a9f_7893_782d_a1ce);
    // (3% off at first; each step cubes how far off it is: 2e-14 after two.)
    for _ in 0..2 {
        let y3 = y * y * y;
        y *= (y3 + 2.0 * ax) / (2.0 * y3 + ax);
    }
    let v = match sure_f32(y, 1.0 / (1u64 << 42) as f64) {
        Some(v) => v,
        None => {
            // y^3 exactly, and the step that's left: (x - y^3) / (3 y^2).
            let (y2, y2e) = two_prod(y, y);
            let (y3, y3e) = two_prod(y2, y);
            let y3e = y3e + y2e * y;
            let (d, de) = two_sum(ax, -y3);
            let res = (d + de - y3e) / (3.0 * y2);
            let (h, l) = fast_two_sum(y, res);
            dd_to_f32(h, l)
        }
    };
    copysignf(v, x)
}

// ---- erf, erfc ----------------------------------------------------------------------------

/// e^(-x^2) G(x) for x >= 1/2, rounded once (however small).
fn erfc_big(ax: f64) -> f64 {
    if ax >= 27.3 {
        return 0.0;
    }
    let (xx, xxe) = two_prod(ax, ax);
    let (h, l, k) = exp_parts(-xx, -xxe);
    let (g, over) = if ax < 1.25 {
        (poly2(ax - ERFC_MIDS[0], &ERFC_0), 1.0)
    } else if ax < 2.25 {
        (poly2(ax - ERFC_MIDS[1], &ERFC_1), 1.0)
    } else if ax < 3.5 {
        (poly2(ax - ERFC_MIDS[2], &ERFC_2), 1.0)
    } else if ax < 6.0 {
        (poly2(ax - ERFC_MIDS[3], &ERFC_3), 1.0)
    } else {
        (poly2(1.0 / (ax * ax), &ERFC_TAIL), ax)
    };
    let (p, pe) = two_prod(h, g);
    let (p, pl) = fast_two_sum(p, pe + l * g);
    let (p, pl) = if over == 1.0 { (p, pl) } else { dd_div(p, pl, over, 0.0) };
    exp_scale(p, pl, k)
}

pub fn erf(x: f64) -> f64 {
    let ax = fabs(x);
    if ax < 0.5 {
        return x + x * poly2(x * x, &ERF_POLY);
    }
    if x.is_nan() {
        return x + x;
    }
    if ax >= 6.0 {
        return copysign(1.0, x);
    }
    copysign(1.0 - erfc_big(ax), x)
}

pub fn erfc(x: f64) -> f64 {
    if x.is_nan() {
        return x + x;
    }
    if fabs(x) < 0.5 {
        return 1.0 - (x + x * poly2(x * x, &ERF_POLY));
    }
    if x > 0.0 {
        return erfc_big(x);
    }
    if x <= -6.0 {
        return 2.0;
    }
    2.0 - erfc_big(-x)
}

/// erff and erfcf: double precision is within a unit, so a quick check settles nearly all;
/// the few it can't are in tables found by checking every input (`tools/realtest`).
const QUICK_ERF: f64 = 1.0 / (1u64 << 49) as f64;

fn hard_case(table: &[(u32, u32)], x: f32) -> Option<f32> {
    table.binary_search_by_key(&x.to_bits(), |e| e.0).ok().map(|i| f32::from_bits(table[i].1))
}

pub fn erff(x: f32) -> f32 {
    let y = erf(x as f64);
    match sure_f32(y, QUICK_ERF) {
        Some(v) => v,
        None => hard_case(&ERFF_HARD, x).unwrap_or(y as f32),
    }
}

pub fn erfcf(x: f32) -> f32 {
    let y = erfc(x as f64);
    match sure_f32(y, QUICK_ERF) {
        Some(v) => v,
        None => hard_case(&ERFCF_HARD, x).unwrap_or(y as f32),
    }
}

/// (Every f32 input was tried: erff has no such case; erfcf has one, x = -1.41039e-5, whose
/// answer is a hair below halfway between two f32s.)
const ERFF_HARD: [(u32, u32); 0] = [];
const ERFCF_HARD: [(u32, u32); 1] = [(0xb76c_9f62, 0x3f80_0085)];

// ---- lgamma -------------------------------------------------------------------------------

/// |sin(pi a)| for a > 0, not a whole number, as hi + lo: a brought into [0, 1/2] exactly.
fn sinpi_abs(a: f64) -> (f64, f64) {
    let mut r = a - 2.0 * floor(a * 0.5);
    if r >= 1.0 {
        r -= 1.0;
    }
    if r > 0.5 {
        r = 1.0 - r;
    }
    let w = if r <= 0.25 { r } else { 0.5 - r };
    let (ph, pl) = two_prod(PI.0, w);
    let (ph, pl) = fast_two_sum(ph, pl + PI.1 * w);
    if r <= 0.25 {
        sin_k(ph, pl)
    } else {
        cos_k(ph, pl)
    }
}

/// log of a double-double.
#[inline]
fn log_of(h: f64, l: f64) -> (f64, f64) {
    let (a, b) = log_dd(h);
    fast_two_sum(a, b + l / h)
}

/// lgamma for 0.75 <= x < 2.5: t R1(t) near 1 and t R2(t) near 2 (keeping it exact near
/// those noughts), a plain polynomial between.
fn lgamma_mid(x: f64) -> f64 {
    // (+ 0: lgamma 1 is +0, not -0.)
    if x < 1.25 {
        let t = x - 1.0;
        t * poly2(t, &LGAMMA_R1) + 0.0
    } else if x < 1.75 {
        poly2(x - 1.5, &LGAMMA_M)
    } else {
        let t = x - 2.0;
        t * poly2(t, &LGAMMA_R2) + 0.0
    }
}

/// The log of the size of the gamma function.
pub fn lgamma(x: f64) -> f64 {
    if !x.is_finite() {
        return x * x;
    }
    if x <= 0.0 && floor(x) == x {
        return f64::INFINITY;
    }
    if x < 0.0 {
        let a = -x;
        if a < 1e-20 {
            return -log(a);
        }
        // Gamma(x) Gamma(-x) = -pi / (x sin(pi x)).
        let (sh, sl) = sinpi_abs(a);
        let (p, pe) = two_prod(a, sh);
        let (lh, ll) = log_of(p, pe + a * sl);
        let (d, de) = two_sum(LOG_PI.0, -lh);
        let g = lgamma(a);
        let (e, ee) = two_sum(d, -g);
        return e + (ee + de + LOG_PI.1 - ll);
    }
    if x < 0.75 {
        // lgamma(1 + x) - log x (1 + x exact as t below 1/4; rounded above, where it
        // matters little).
        let g = if x < 0.25 { x * poly2(x, &LGAMMA_R1) } else { lgamma_mid(1.0 + x) };
        let (lh, ll) = log_dd(x);
        let (a, ae) = two_sum(g, -lh);
        return a + (ae - ll);
    }
    if x < 2.5 {
        return lgamma_mid(x);
    }
    if x < 12.0 {
        // lgamma(x - n) + log((x - 1)(x - 2)...(x - n)), each factor exact.
        let n = floor(x - 1.5);
        let y = x - n;
        let (mut ph, mut pl) = (x - 1.0, 0.0);
        let mut j = 2.0;
        while j <= n {
            let f = x - j;
            let (a, ae) = two_prod(ph, f);
            (ph, pl) = fast_two_sum(a, ae + pl * f);
            j += 1.0;
        }
        let (lh, ll) = log_of(ph, pl);
        let (a, ae) = two_sum(lh, lgamma_mid(y));
        return a + (ae + ll);
    }
    if x > 1e17 {
        return x * (log(x) - 1.0);
    }
    // Stirling: (x - 1/2) log x - x + log(2 pi)/2 + S(1/x^2)/x.
    let (lh, ll) = log_dd(x);
    let xm = x - 0.5;
    let (p, pe) = two_prod(xm, lh);
    let (a, ae) = two_sum(p, -x);
    let tail = HALF_LOG_2PI.0 + poly2(1.0 / (x * x), &LGAMMA_ST) / x;
    let (b, be) = two_sum(a, tail);
    b + (be + ae + pe + xm * ll + HALF_LOG_2PI.1)
}
