//! realtest: checks Theos's own functions of a real number (src/math/real, the `real` crate)
//! against the libm library they replaced, and with mpmath (check.py) where the library's
//! double-precision answer can't settle what the correctly rounded f32 is.
//!
//!   realtest f32 NAME|all      every one of the 2^32 inputs of a single-precision function:
//!                              wrong ones shown, unclear ones written to amb/NAME.txt
//!   realtest two NAME [COUNT]  powf, atan2f, hypotf on random pairs (100 million)
//!   realtest f64 NAME|all [N]  differences from libm over 2 million inputs, and N inputs with
//!                              Theos's answers written to f64/NAME.txt for check.py
//!   realtest f64two NAME [N]   the same for pow, atan2, hypot, fmod
//!   realtest rounding64        the PC's rounding of doubles (on the bits), 124 million cases
//!   realtest edges             every function at noughts, infinities, NaN, the extremes
//!   realtest same              a fingerprint of every function's answers: the same when
//!                              built with RUSTFLAGS="--cfg real_dekker" (the PC's way)
//!   realtest at NAME X         one double-precision answer, Theos's and the library's
//!   realtest speed             nanoseconds a call, Theos's and the library's
//!
//! Then `check.py f32|two|f64 NAME...` (mpmath) from the same folder. Run it in a folder of
//! its own: the files it writes are big for the unclear cases of `two`.
#![allow(clippy::type_complexity)]

use std::hint::black_box;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

type F1 = fn(f32) -> f32;
type O1 = fn(f64) -> f64;

fn ones() -> Vec<(&'static str, F1, O1)> {
    vec![
        ("sinf", real::sinf, libm::sin),
        ("cosf", real::cosf, libm::cos),
        ("tanf", real::tanf, libm::tan),
        ("expf", real::expf, libm::exp),
        ("exp2f", real::exp2f, libm::exp2),
        ("logf", real::logf, libm::log),
        ("log2f", real::log2f, libm::log2),
        ("log10f", real::log10f, libm::log10),
        ("log1pf", real::log1pf, libm::log1p),
        ("asinf", real::asinf, libm::asin),
        ("acosf", real::acosf, libm::acos),
        ("tanhf", real::tanhf, libm::tanh),
        ("cbrtf", real::cbrtf, libm::cbrt),
        ("erff", real::erff, libm::erf),
        ("erfcf", real::erfcf, libm::erfc),
        ("sqrtf", real::sqrtf, libm::sqrt),
        ("floorf", real::floorf, libm::floor),
        ("ceilf", real::ceilf, libm::ceil),
        ("truncf", real::truncf, libm::trunc),
        ("roundf", real::roundf, libm::round),
        ("rintf", real::rintf, libm::rint),
        ("sincosf.s", |x| real::sincosf(x).0, libm::sin),
        ("sincosf.c", |x| real::sincosf(x).1, libm::cos),
        // (The PC's rounding, done on the bits, checked here on any processor.)
        ("bits.floorf", real::bits::floorf, libm::floor),
        ("bits.ceilf", real::bits::ceilf, libm::ceil),
        ("bits.truncf", real::bits::truncf, libm::trunc),
        ("bits.roundf", real::bits::roundf, libm::round),
        ("bits.rintf", real::bits::rintf, libm::rint),
    ]
}

fn up(x: f64) -> f64 {
    if x.is_nan() || x == f64::INFINITY {
        return x;
    }
    if x == 0.0 {
        return f64::from_bits(1);
    }
    let b = x.to_bits();
    f64::from_bits(if x > 0.0 { b + 1 } else { b - 1 })
}
fn down(x: f64) -> f64 {
    -up(-x)
}

/// What the f32 must be, from a double-precision answer within `n` units: None when unclear.
fn expect(o: f64, n: u32) -> Option<f32> {
    if o.is_nan() || o.is_infinite() || o == 0.0 {
        return Some(o as f32);
    }
    let (mut lo, mut hi) = (o, o);
    for _ in 0..n {
        lo = down(lo);
        hi = up(hi);
    }
    let (a, b) = (lo as f32, hi as f32);
    (a.to_bits() == b.to_bits()).then_some(a)
}

fn same(a: f32, b: f32) -> bool {
    (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
}

fn exhaustive(name: &str, f: F1, o: O1) {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) as u64;
    let t0 = Instant::now();
    let bad = AtomicU64::new(0);
    let amb = std::sync::Mutex::new(Vec::new());
    let shown = AtomicU64::new(0);
    // (Integer-valued functions are exact in the library: no unclear cases.)
    let n = if ["sqrtf", "floorf", "ceilf", "truncf", "roundf", "rintf"].contains(&name.trim_start_matches("bits.")) { 0 } else { 2 };
    std::thread::scope(|s| {
        for t in 0..threads {
            let (bad, amb, shown) = (&bad, &amb, &shown);
            s.spawn(move || {
                let span = (1u64 << 32) / threads;
                let (a, b) = (t * span, if t == threads - 1 { 1u64 << 32 } else { (t + 1) * span });
                let mut mine = Vec::new();
                for u in a..b {
                    let x = f32::from_bits(u as u32);
                    let r = f(x);
                    match expect(o(x as f64), n) {
                        Some(e) => {
                            if !same(r, e) {
                                bad.fetch_add(1, Ordering::Relaxed);
                                if shown.fetch_add(1, Ordering::Relaxed) < 8 {
                                    eprintln!("  {name}({x:e} = {:08x}) gave {r:e} ({:08x}), not {e:e} ({:08x})", u, r.to_bits(), e.to_bits());
                                }
                            }
                        }
                        None => mine.push((u as u32, r.to_bits())),
                    }
                }
                amb.lock().unwrap().extend(mine);
            });
        }
    });
    let mut amb = amb.into_inner().unwrap();
    amb.sort();
    std::fs::create_dir_all("amb").unwrap();
    let mut out = std::fs::File::create(format!("amb/{name}.txt")).unwrap();
    for (u, r) in &amb {
        writeln!(out, "{u:08x} {r:08x}").unwrap();
    }
    println!("{name}: {} wrong, {} unclear (to check.py), {:.0} s", bad.load(Ordering::Relaxed), amb.len(), t0.elapsed().as_secs_f64());
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn two(name: &str, count: u64) {
    let (f, o): (fn(f32, f32) -> f32, fn(f64, f64) -> f64) = match name {
        "powf" => (real::powf, libm::pow),
        "atan2f" => (real::atan2f, libm::atan2),
        "hypotf" => (real::hypotf, libm::hypot),
        _ => panic!("no such"),
    };
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) as u64;
    let bad = AtomicU64::new(0);
    let amb = std::sync::Mutex::new(Vec::new());
    let shown = AtomicU64::new(0);
    let t0 = Instant::now();
    std::thread::scope(|s| {
        for t in 0..threads {
            let (bad, amb, shown) = (&bad, &amb, &shown);
            s.spawn(move || {
                let mut g = Rng(0x9e3779b97f4a7c15 ^ (t + 1) * 0x2545f4914f6cdd1d);
                let mut mine = Vec::new();
                for i in 0..count / threads {
                    // Half any bits at all; half ordinary sizes (for pow: x near 1 and y large
                    // sometimes; whole and half-whole powers).
                    let (x, y) = match i % 4 {
                        0 => (f32::from_bits(g.next() as u32), f32::from_bits((g.next() >> 32) as u32)),
                        1 => ((g.unit() * 8.0) as f32, ((g.unit() - 0.5) * 40.0) as f32),
                        2 => ((1.0 + (g.unit() - 0.5) * 1e-3) as f32, ((g.unit() - 0.5) * 2e5) as f32),
                        _ => (((g.next() % 70000) as f32), ((g.next() % 64) as f32 - 20.0) * 0.5),
                    };
                    let r = f(x, y);
                    match expect(o(x as f64, y as f64), 2) {
                        Some(e) => {
                            if !same(r, e) {
                                bad.fetch_add(1, Ordering::Relaxed);
                                if shown.fetch_add(1, Ordering::Relaxed) < 8 {
                                    eprintln!("  {name}({x:e}, {y:e}) gave {r:e}, not {e:e}");
                                }
                            }
                        }
                        None => mine.push((x.to_bits(), y.to_bits(), r.to_bits())),
                    }
                }
                amb.lock().unwrap().extend(mine);
            });
        }
    });
    let amb = amb.into_inner().unwrap();
    std::fs::create_dir_all("amb").unwrap();
    let mut out = std::fs::File::create(format!("amb/{name}.txt")).unwrap();
    for (x, y, r) in &amb {
        writeln!(out, "{x:08x} {y:08x} {r:08x}").unwrap();
    }
    println!("{name}: {count} pairs, {} wrong, {} unclear (to check.py), {:.0} s", bad.load(Ordering::Relaxed), amb.len(), t0.elapsed().as_secs_f64());
}

type F64 = fn(f64) -> f64;

fn f64s() -> Vec<(&'static str, F64, F64, (f64, f64))> {
    vec![
        ("sin", real::sin, libm::sin, (-10.0, 10.0)),
        ("cos", real::cos, libm::cos, (-10.0, 10.0)),
        ("tan", real::tan, libm::tan, (-10.0, 10.0)),
        ("sinbig", real::sin, libm::sin, (1e6, 1e300)),
        ("cosbig", real::cos, libm::cos, (1e6, 1e300)),
        ("exp", real::exp, libm::exp, (-745.0, 709.0)),
        ("exp2", real::exp2, libm::exp2, (-1075.0, 1023.0)),
        ("expm1", real::expm1, libm::expm1, (-5.0, 5.0)),
        ("log", real::log, libm::log, (1e-300, 1e300)),
        ("log2", real::log2, libm::log2, (1e-300, 1e300)),
        ("log10", real::log10, libm::log10, (1e-300, 1e300)),
        ("log1p", real::log1p, libm::log1p, (-0.9, 10.0)),
        ("asin", real::asin, libm::asin, (-1.0, 1.0)),
        ("acos", real::acos, libm::acos, (-1.0, 1.0)),
        ("atan", real::atan, libm::atan, (-100.0, 100.0)),
        ("sinh", real::sinh, libm::sinh, (-20.0, 20.0)),
        ("cosh", real::cosh, libm::cosh, (-20.0, 20.0)),
        ("tanh", real::tanh, libm::tanh, (-5.0, 5.0)),
        ("asinh", real::asinh, libm::asinh, (-100.0, 100.0)),
        ("acosh", real::acosh, libm::acosh, (1.0, 100.0)),
        ("atanh", real::atanh, libm::atanh, (-1.0, 1.0)),
        ("erf", real::erf, libm::erf, (-7.0, 7.0)),
        ("erfc", real::erfc, libm::erfc, (-7.0, 28.0)),
        ("lgamma", real::lgamma, libm::lgamma, (-20.0, 200.0)),
        ("lgammasmall", real::lgamma, libm::lgamma, (0.0, 3.0)),
        ("lgammabig", real::lgamma, libm::lgamma, (10.0, 1e10)),
    ]
}

fn pick(g: &mut Rng, (a, b): (f64, f64)) -> f64 {
    if a > 0.0 && b / a > 1e3 {
        // Spread over the powers of ten.
        (a.ln() + g.unit() * (b.ln() - a.ln())).exp()
    } else {
        a + g.unit() * (b - a)
    }
}

fn ulps(a: f64, b: f64) -> f64 {
    if a == b || (a.is_nan() && b.is_nan()) {
        return 0.0;
    }
    let u = (up(b.abs()) - b.abs()).max(f64::from_bits(1));
    (a - b).abs() / u
}

fn f64_test(name: &str, count: usize) {
    let list = f64s();
    let (_, f, o, range) = *list.iter().find(|e| e.0 == name).expect("no such");
    let mut g = Rng(0x1234_5678_9abc_def1);
    let mut worst = 0.0f64;
    let mut differ = 0usize;
    let many = 2_000_000;
    for _ in 0..many {
        let x = pick(&mut g, range);
        let d = ulps(f(x), o(x));
        if d > 0.0 {
            differ += 1;
        }
        worst = worst.max(d);
    }
    println!("{name}: differs from libm on {:.2}% of {many}, by at most {worst:.2} units", differ as f64 * 100.0 / many as f64);
    std::fs::create_dir_all("f64").unwrap();
    let mut out = std::fs::File::create(format!("f64/{name}.txt")).unwrap();
    for _ in 0..count {
        let x = pick(&mut g, range);
        writeln!(out, "{:016x} {:016x}", x.to_bits(), f(x).to_bits()).unwrap();
    }
}

type F64x2 = fn(f64, f64) -> f64;

fn f64twos() -> Vec<(&'static str, F64x2, F64x2)> {
    vec![("pow", real::pow, libm::pow), ("atan2", real::atan2, libm::atan2), ("hypot", real::hypot, libm::hypot), ("fmod", real::fmod, libm::fmod)]
}

/// Two-argument double precision: differences from libm, and inputs for check.py.
fn f64_two(name: &str, count: usize) {
    let list = f64twos();
    let (_, f, o) = *list.iter().find(|e| e.0 == name).expect("no such");
    let mut g = Rng(0x5eed_1234_abcd_0001);
    let pair = |g: &mut Rng, i: usize| -> (f64, f64) {
        match (name, i % 3) {
            ("pow", 0) => (g.unit() * 10.0, (g.unit() - 0.5) * 60.0),
            ("pow", 1) => (1.0 + (g.unit() - 0.5) * 1e-6, (g.unit() - 0.5) * 1e8),
            ("pow", _) => (pick(g, (1e-300, 1e300)), (g.unit() - 0.5) * 2.0),
            ("fmod", _) => (pick(g, (1e-10, 1e300)), pick(g, (1e-10, 1e10))),
            (_, 0) => ((g.unit() - 0.5) * 20.0, (g.unit() - 0.5) * 20.0),
            (_, _) => (pick(g, (1e-300, 1e300)) * if g.next() & 1 == 0 { 1.0 } else { -1.0 }, pick(g, (1e-300, 1e300)) * if g.next() & 1 == 0 { 1.0 } else { -1.0 }),
        }
    };
    let (mut worst, mut differ, many) = (0.0f64, 0usize, 2_000_000);
    for i in 0..many {
        let (x, y) = pair(&mut g, i);
        let d = ulps(f(x, y), o(x, y));
        if d > 0.0 {
            differ += 1;
        }
        worst = worst.max(d);
    }
    println!("{name}: differs from libm on {:.2}% of {many}, by at most {worst:.2} units", differ as f64 * 100.0 / many as f64);
    std::fs::create_dir_all("f64").unwrap();
    let mut out = std::fs::File::create(format!("f64/{name}.txt")).unwrap();
    for i in 0..count {
        let (x, y) = pair(&mut g, i);
        writeln!(out, "{:016x} {:016x} {:016x}", x.to_bits(), y.to_bits(), f(x, y).to_bits()).unwrap();
    }
}

/// The PC's rounding of doubles (done on the bits) against libm's, where it's hardest: any
/// bits at all, ordinary sizes, and every multiple of a quarter and its two neighbours.
fn rounding64() {
    let fs: [(&str, F64, F64); 5] = [
        ("floor", real::bits::floor, libm::floor),
        ("ceil", real::bits::ceil, libm::ceil),
        ("trunc", real::bits::trunc, libm::trunc),
        ("round", real::bits::round, libm::round),
        ("rint", real::bits::rint, libm::rint),
    ];
    for (name, f, o) in fs {
        let mut g = Rng(99);
        let mut bad = 0u64;
        let mut n = 0u64;
        let mut try_one = |x: f64| {
            n += 1;
            let (a, b) = (f(x), o(x));
            if !(a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())) {
                bad += 1;
            }
        };
        for _ in 0..50_000_000 {
            try_one(f64::from_bits(g.next()));
            try_one((g.unit() - 0.5) * 2e6);
        }
        for k in -4_000_000i64..=4_000_000 {
            let x = k as f64 * 0.25;
            try_one(x);
            try_one(up(x));
            try_one(down(x));
        }
        for e in 0..1100 {
            let x = f64::from_bits((e as u64) << 52 | 0x8_0000_0000_0000);
            try_one(x);
            try_one(-x);
        }
        println!("bits.{name}: {bad} wrong of {n}");
    }
}

/// Same kind of answer as libm: NaN for NaN, the same infinity, the same signed nothing, and
/// otherwise within two units.
fn alike(a: f64, b: f64) -> bool {
    if a.is_nan() || b.is_nan() {
        return a.is_nan() && b.is_nan();
    }
    if a == 0.0 || b == 0.0 || a.is_infinite() || b.is_infinite() {
        return a.to_bits() == b.to_bits();
    }
    ulps(a, b) <= 2.0
}

/// Every function at the edges: signed noughts, infinities, NaN, the smallest and largest
/// numbers, and the whole numbers and halves near them, against libm.
fn edges() {
    let mut vals = vec![0.0, -0.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, f64::MIN_POSITIVE, f64::from_bits(1), f64::MAX, 1.0, 0.5, 2.0, 3.0, 1.5, 1e-300, 1e300, 709.78, 710.0, -745.2, 88.7, -103.9, 1e-8, 0.999999999, 1.000000001, 27.0, 1e22, 6.0, 0.25, 64.0];
    for v in vals.clone() {
        vals.push(-v);
    }
    let mut bad = 0;
    for (name, f, o, _) in f64s() {
        for &x in &vals {
            let (a, b) = (f(x), o(x));
            if !alike(a, b) {
                bad += 1;
                println!("  {name}({x:e}) = {a:e}, libm {b:e}");
            }
        }
    }
    for (name, f, o) in ones() {
        for &x in &vals {
            let x = x as f32;
            let (a, b) = (f(x) as f64, o(x as f64) as f32 as f64);
            if !alike(a, b) {
                bad += 1;
                println!("  {name}({x:e}) = {a:e}, libm {b:e}");
            }
        }
    }
    for (name, f, o) in f64twos() {
        for &x in &vals {
            for &y in &vals {
                let (a, b) = (f(x, y), o(x, y));
                if !alike(a, b) {
                    bad += 1;
                    if bad < 400 {
                        println!("  {name}({x:e}, {y:e}) = {a:e}, libm {b:e}");
                    }
                }
            }
        }
    }
    // (Against libm's double precision rounded: its own single-precision ones are often a
    // unit off.)
    let two32: [(&str, fn(f32, f32) -> f32, F64x2); 3] = [("powf", real::powf, libm::pow), ("atan2f", real::atan2f, libm::atan2), ("hypotf", real::hypotf, libm::hypot)];
    for (name, f, o) in two32 {
        for &x in &vals {
            for &y in &vals {
                let (x, y) = (x as f32, y as f32);
                let (a, b) = (f(x, y) as f64, o(x as f64, y as f64) as f32 as f64);
                if !alike(a, b) {
                    bad += 1;
                    if bad < 400 {
                        println!("  {name}({x:e}, {y:e}) = {a:e}, libm {b:e}");
                    }
                }
            }
        }
    }
    println!("edges: {bad} unlike libm");
}

/// A fingerprint of every function's answers: every 61st f32 input of each
/// single-precision function, 4 million doubles each, 8 million pairs each. Built twice, once with
/// RUSTFLAGS="--cfg real_dekker", the two lists must be the same: Dekker's product (the PC's
/// way) and the fused multiply-add (the Pi's) give the very same bits.
fn fingerprint() {
    let mix = |h: u64, v: u64| (h ^ v).wrapping_mul(0x100000001b3).rotate_left(17);
    for (name, f, _) in ones() {
        let mut h = 0xcbf29ce484222325u64;
        let mut u = 0u64;
        while u < 1 << 32 {
            h = mix(h, f(f32::from_bits(u as u32)).to_bits() as u64);
            u += 61;
        }
        println!("{name} {h:016x}");
    }
    let mut g = Rng(4242);
    for (name, f, _, range) in f64s() {
        let mut h = 0xcbf29ce484222325u64;
        for _ in 0..4_000_000 {
            h = mix(h, f(pick(&mut g, range)).to_bits());
        }
        println!("{name} {h:016x}");
    }
    for (name, f, _) in f64twos() {
        let mut h = 0xcbf29ce484222325u64;
        for _ in 0..4_000_000 {
            let (x, y) = (f64::from_bits(g.next()), (g.unit() - 0.5) * 50.0);
            h = mix(h, f(x, y).to_bits());
            h = mix(h, f((g.unit() - 0.5) * 20.0, y).to_bits());
        }
        println!("{name} {h:016x}");
    }
    let two32: [(&str, fn(f32, f32) -> f32); 3] = [("powf", real::powf), ("atan2f", real::atan2f), ("hypotf", real::hypotf)];
    for (name, f) in two32 {
        let mut h = 0xcbf29ce484222325u64;
        for _ in 0..4_000_000 {
            let (x, y) = (f32::from_bits(g.next() as u32), ((g.unit() - 0.5) * 50.0) as f32);
            h = mix(h, f(x, y).to_bits() as u64);
            h = mix(h, f((g.unit() * 20.0) as f32, y).to_bits() as u64);
        }
        println!("{name} {h:016x}");
    }
}

fn time<T: Copy>(xs: &[T], f: impl Fn(T) -> f64) -> f64 {
    let rounds = 200;
    let t0 = Instant::now();
    let mut acc = 0.0;
    for _ in 0..rounds {
        for &x in xs {
            acc += f(black_box(x));
        }
    }
    black_box(acc);
    t0.elapsed().as_nanos() as f64 / (rounds * xs.len()) as f64
}

fn speed() {
    let mut g = Rng(77);
    let n = 4096;
    let angles32: Vec<f32> = (0..n).map(|_| ((g.unit() - 0.5) * 20.0) as f32).collect();
    let pos32: Vec<f32> = (0..n).map(|_| (g.unit() * 100.0) as f32 + 1e-3).collect();
    let unit32: Vec<f32> = (0..n).map(|_| ((g.unit() - 0.5) * 2.0) as f32).collect();
    let exps32: Vec<f32> = (0..n).map(|_| ((g.unit() - 0.5) * 40.0) as f32).collect();
    let angles: Vec<f64> = (0..n).map(|_| (g.unit() - 0.5) * 20.0).collect();
    let pos: Vec<f64> = (0..n).map(|_| g.unit() * 100.0 + 1e-3).collect();
    let unit: Vec<f64> = (0..n).map(|_| (g.unit() - 0.5) * 2.0).collect();
    let exps: Vec<f64> = (0..n).map(|_| (g.unit() - 0.5) * 40.0).collect();
    let pairs32: Vec<(f32, f32)> = (0..n).map(|_| ((g.unit() * 10.0) as f32, ((g.unit() - 0.5) * 6.0) as f32)).collect();
    let pairs: Vec<(f64, f64)> = (0..n).map(|_| (g.unit() * 10.0, (g.unit() - 0.5) * 6.0)).collect();
    macro_rules! row {
        ($name:expr, $xs:expr, $ours:expr, $theirs:expr) => {{
            let a = time($xs, |x| $ours(x) as f64);
            let b = time($xs, |x| $theirs(x) as f64);
            println!("{:<10} {:>6.1} ns  libm {:>6.1} ns  ({:.2}x)", $name, a, b, b / a);
        }};
    }
    row!("sinf", &angles32, real::sinf, libm::sinf);
    row!("cosf", &angles32, real::cosf, libm::cosf);
    row!("sincosf", &angles32, |x| { let (s, c) = real::sincosf(x); s + c }, |x| { let (s, c) = libm::sincosf(x); s + c });
    row!("tanf", &angles32, real::tanf, libm::tanf);
    row!("expf", &exps32, real::expf, libm::expf);
    row!("exp2f", &exps32, real::exp2f, libm::exp2f);
    row!("logf", &pos32, real::logf, libm::logf);
    row!("log2f", &pos32, real::log2f, libm::log2f);
    row!("log10f", &pos32, real::log10f, libm::log10f);
    row!("powf", &pairs32, |(x, y)| real::powf(x, y), |(x, y)| libm::powf(x, y));
    row!("atan2f", &pairs32, |(x, y)| real::atan2f(y, x), |(x, y)| libm::atan2f(y, x));
    row!("hypotf", &pairs32, |(x, y)| real::hypotf(x, y), |(x, y)| libm::hypotf(x, y));
    row!("asinf", &unit32, real::asinf, libm::asinf);
    row!("acosf", &unit32, real::acosf, libm::acosf);
    row!("tanhf", &unit32, real::tanhf, libm::tanhf);
    row!("cbrtf", &pos32, real::cbrtf, libm::cbrtf);
    row!("erff", &unit32, real::erff, libm::erff);
    row!("sqrtf", &pos32, real::sqrtf, libm::sqrtf);
    row!("floorf", &angles32, real::floorf, libm::floorf);
    row!("roundf", &angles32, real::roundf, libm::roundf);
    row!("sin", &angles, real::sin, libm::sin);
    row!("cos", &angles, real::cos, libm::cos);
    row!("sincos", &angles, |x| { let (s, c) = real::sincos(x); s + c }, |x| { let (s, c) = libm::sincos(x); s + c });
    row!("tan", &angles, real::tan, libm::tan);
    row!("exp", &exps, real::exp, libm::exp);
    row!("log", &pos, real::log, libm::log);
    row!("log10", &pos, real::log10, libm::log10);
    row!("pow", &pairs, |(x, y)| real::pow(x, y), |(x, y)| libm::pow(x, y));
    row!("atan2", &pairs, |(x, y)| real::atan2(y, x), |(x, y)| libm::atan2(y, x));
    row!("hypot", &pairs, |(x, y)| real::hypot(x, y), |(x, y)| libm::hypot(x, y));
    row!("asin", &unit, real::asin, libm::asin);
    row!("atan", &angles, real::atan, libm::atan);
    row!("erf", &unit, real::erf, libm::erf);
    row!("sqrt", &pos, real::sqrt, libm::sqrt);
    row!("floor", &angles, real::floor, libm::floor);
    row!("round", &angles, real::round, libm::round);
    row!("trunc", &angles, real::trunc, libm::trunc);
    row!("fmod", &pairs, |(x, y)| real::fmod(x, y + 3.5), |(x, y)| libm::fmod(x, y + 3.5));
    row!("lgamma", &pos, real::lgamma, libm::lgamma);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(|s| s.as_str()) {
        Some("f32") => {
            for (name, f, o) in ones() {
                if a[2] == "all" || a[2] == name {
                    exhaustive(name, f, o);
                }
            }
        }
        Some("two") => two(&a[2], a.get(3).and_then(|s| s.parse().ok()).unwrap_or(100_000_000)),
        Some("f64") => {
            let n = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(20000);
            if a[2] == "all" {
                for e in f64s() {
                    f64_test(e.0, n);
                }
            } else {
                f64_test(&a[2], n);
            }
        }
        Some("speed") => speed(),
        Some("rounding64") => rounding64(),
        Some("edges") => edges(),
        Some("same") => fingerprint(),
        Some("f64two") => f64_two(&a[2], a.get(3).and_then(|s| s.parse().ok()).unwrap_or(20000)),
        Some("at") => {
            let x: f64 = a[3].parse().unwrap();
            let list = f64s();
            let e = list.iter().find(|e| e.0 == a[2]).unwrap();
            let (r, o) = ((e.1)(x), (e.2)(x));
            println!("ours {r:e} ({:016x})  libm {o:e} ({:016x})", r.to_bits(), o.to_bits());
        }
        _ => eprintln!("realdev f32 NAME|all | two NAME [COUNT] | f64 NAME|all [COUNT] | speed"),
    }
}
