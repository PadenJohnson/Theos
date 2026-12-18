//! A natural voice: a VITS model, as Piper (the open text-to-speech project) trains and
//! publishes them, run by Theos itself.
//!
//! A voice is two files in Theos storage's Voices folder: `name.onnx` (the model: about 15
//! million numbers) and `name.onnx.json` (its sound rate and the numbers of its phonemes).
//! Theos reads the ONNX file's weights by their names (it doesn't run ONNX's graph: it knows
//! the network) and runs, as Piper's `infer` does:
//!
//! 1. the text encoder: each phoneme's embedding, six transformer layers with relative
//!    position attention (two heads, a window of 4) and convolutional feed-forward parts,
//!    then the mean and log spread of each phoneme's sound;
//! 2. the stochastic duration predictor, backwards: noise through three spline flows and
//!    an affine one gives each phoneme's length in frames;
//! 3. each phoneme's mean and spread repeated over its frames, plus noise;
//! 4. the flow, backwards: four coupling layers with WaveNet-like dilated convolutions;
//! 5. the HiFi-GAN decoder: transposed convolutions up to the sound rate, each followed by
//!    residual blocks of dilated convolutions, then a last convolution and tanh.
//!
//! Piper's "low" voices (16 kHz) and "medium" ones (22 kHz) differ only in sizes and in
//! the decoder's residual blocks, which the weights' names and shapes tell apart.
//! Convolutions are spread over the processor's cores, an output channel a part. Like the
//! rest of `speech` this uses only `alloc` and `real`: `tools/speechtest` runs it on another
//! computer and compares it with Piper's own engine.
//!
//! A voice stored with 16-bit weights (Piper's are 32-bit; Theos's copies are converted to
//! 16-bit, half the size) can be kept that way while it runs: the convolutions' weights stay
//! the file's own 16-bit numbers and are widened eight at a time as they're used, by the
//! processor's own instructions. The sound is the same, bit for bit, as with them widened
//! when the voice is read. Whether a computer does it is measured as the voice is read
//! (`set_numbers`, `numbers_found`): it's kept if it's no slower there.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

// ---- spreading work over the cores (as `g3d`) ----------------------------------------------

/// Give the voice something to spread its work with (in the kernel: `smp::run`): the
/// mathematics core's runner, shared with the 3D core.
pub fn set_runner(run: fn(usize, &(dyn Fn(usize) + Sync))) {
    let threads = crate::math::par::threads();
    crate::math::par::set_runner(run, threads);
}

fn par(n: usize, f: &(dyn Fn(usize) + Sync)) {
    crate::math::par::run(n, f);
}

struct Shared(*mut f32);
unsafe impl Sync for Shared {}
unsafe impl Send for Shared {}

// ---- 32-bit or 16-bit weights, for this computer ----------------------------------------------

use core::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};

/// Settings' "Smaller numbers" (0 automatic, 1 on, 2 off), as `g3d::post` has it.
static NUMBERS: AtomicU8 = AtomicU8::new(0);
/// What the last voice read found: 0 nothing (a 32-bit voice, or no quick conversions), 1
/// kept 32-bit, 2 kept 16-bit; and the time of a convolution each way (microseconds).
static FOUND: AtomicU8 = AtomicU8::new(0);
static TIMES: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// A clock in microseconds, to time the two ways (the kernel's, or the host's).
static CLOCK: AtomicU64 = AtomicU64::new(0);

/// Settings' choice, for the next voice read.
pub fn set_numbers(choice: u8) {
    NUMBERS.store(choice.min(2), Relaxed);
}

/// The clock to time the two ways with (microseconds).
pub fn set_clock(f: fn() -> u64) {
    CLOCK.store(f as usize as u64, Relaxed);
}

fn now_us() -> Option<u64> {
    match CLOCK.load(Relaxed) {
        0 => None,
        // SAFETY: only ever a `fn() -> u64`, stored by `set_clock`.
        f => Some(unsafe { core::mem::transmute::<usize, fn() -> u64>(f as usize) }()),
    }
}

/// What the last voice read found: whether its weights are kept in 16 bits, and a test
/// convolution's time each way (32-bit, 16-bit; microseconds; 0 where not timed).
pub fn numbers_found() -> Option<(bool, u64, u64)> {
    match FOUND.load(Relaxed) {
        0 => None,
        f => Some((f == 2, TIMES[0].load(Relaxed), TIMES[1].load(Relaxed))),
    }
}

/// A stretch of a sentence's sound (`Voice::speak_in_parts`): the samples, how many the whole
/// sentence will have, and how long this stretch took to decode (microseconds, its margins
/// included; 0 with no clock).
pub struct Part<'a> {
    pub sound: &'a [f32],
    pub total: usize,
    pub us: u64,
}

/// Speaking a stretch at a time (`Voice::speak_in_parts`): the first stretch's frames (about a
/// quarter of a second at Piper's 62.5 frames a second for its low voices, 86 for the others),
/// each one after twice the last, up to `LATER_PART`.
const FIRST_PART: usize = 16;
const LATER_PART: usize = 128;

/// The smallest weight kept in 16 bits (32,768 numbers, 128 KB as 32-bit floats). Smaller
/// ones stay in the first- and second-level caches whichever way they're kept, so widening
/// them only costs time; bigger ones are read from memory each sentence, and half as much to
/// read pays for the widening. (Found by timing the whole voice on the Pi 4's processor with
/// thresholds from 8,192 to 262,144: below 32,768 it was slower than 32-bit, at 32,768 as
/// quick, with nearly all of the memory saved.)
const KEEP_HALF_FROM: usize = 32_768;

/// The convolution with 16-bit weights against the same weights widened to 32-bit, on
/// made-up numbers (an awkward number of outputs, a dilation, an offset): the largest
/// difference, which should be none at all. None where the processor can't widen halves
/// itself (`selftest=grain` on a PC, `tools/speechtest --check` on ARM).
pub fn check_half() -> Option<f32> {
    if !crate::math::half::available() {
        return None;
    }
    let (co, ci, k, t) = (2 * GW + 3, 24, 5, 77);
    let mut r = 0x9E37_79B9u32;
    let mut next = move || {
        r ^= r << 13;
        r ^= r >> 17;
        r ^= r << 5;
        r as f32 / 4_294_967_296.0 - 0.5
    };
    let h: Vec<u16> = (0..co * ci * k).map(|_| crate::math::half::to_f16(next())).map(|h| if h & 0x7C00 == 0 { h & 0x8000 } else { h }).collect();
    let full = Tensor { dims: vec![co, ci, k], d: h.iter().map(|&v| crate::math::half::from_f16(v)).collect(), h: Vec::new(), packed: Vec::new() };
    let half = Tensor { dims: vec![co, ci, k], d: Vec::new(), h, packed: Vec::new() };
    let x = T2 { c: ci, t, d: (0..ci * t).map(|_| next()).collect() };
    let x2 = T2 { c: co, t, d: (0..co * t).map(|_| next()).collect() };
    let bias: Vec<f32> = (0..co).map(|_| next()).collect();
    let order: Vec<usize> = (0..k).collect();
    let run = |w: &Tensor| conv_core(&x, Pre::Leaky(0.1), &pack(w, co, ci, &order, |o, i, kk| (o * ci + i) * k + kk), co, k, 2, -4, &bias, t, Some(&x2));
    let (a, b) = (run(&full), run(&half));
    Some(a.d.iter().zip(&b.d).map(|(p, q)| (p - q).abs()).fold(0.0, f32::max))
}

/// Whether to keep this voice's convolution weights in 16 bits: only if the file has them so
/// and the processor widens them itself; on automatic, timed on the voice's biggest layer
/// both ways (the best of three each) and kept if it's no slower (it also halves the voice's
/// memory).
fn keep_half(w: &BTreeMap<String, Tensor>) -> bool {
    FOUND.store(0, Relaxed);
    TIMES[0].store(0, Relaxed);
    TIMES[1].store(0, Relaxed);
    let Some((_, big)) = w.iter().filter(|(n, t)| t.dims.len() == 3 && !t.h.is_empty() && !n.contains("emb_rel") && !n.starts_with("dec.ups")).max_by_key(|(_, t)| t.h.len()) else { return false };
    if !crate::math::half::available() {
        return false;
    }
    let choice = NUMBERS.load(Relaxed);
    let half = match (choice, now_us()) {
        (1, _) => true,
        (2, _) => false,
        (_, None) => true,
        (_, Some(_)) => {
            let (co, ci, k) = (big.dims[0], big.dims[1], big.dims[2]);
            let full = Tensor { dims: big.dims.clone(), d: big.h.iter().map(|&h| crate::math::half::from_f16(h)).collect(), h: Vec::new(), packed: Vec::new() };
            let order: Vec<usize> = (0..k).collect();
            let x = T2 { c: ci, t: 512, d: (0..ci * 512).map(|i| (i as u32).wrapping_mul(2654435761) as f32 / 4.3e9 - 0.5).collect() };
            let mut best = [u64::MAX; 2];
            for round in 0..6 {
                let which = round % 2;
                let wp = pack(if which == 0 { &full } else { big }, co, ci, &order, |o, i, kk| (o * ci + i) * k + kk);
                let bias = vec![0.0; co];
                let t0 = now_us().unwrap_or(0);
                let _ = conv_core(&x, Pre::None, &wp, co, k, 1, -((k / 2) as isize), &bias, x.t, None);
                best[which] = best[which].min(now_us().unwrap_or(0) - t0);
            }
            TIMES[0].store(best[0], Relaxed);
            TIMES[1].store(best[1], Relaxed);
            best[1] <= best[0]
        }
    };
    FOUND.store(if half { 2 } else { 1 }, Relaxed);
    half
}

// ---- reading the ONNX file (protocol buffers, the parts needed) -------------------------------

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn varint(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = *self.b.get(self.at)?;
            self.at += 1;
            v |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }

    /// The next field: its number, wire type, and (for length-delimited ones) its bytes, or
    /// its value.
    fn field(&mut self) -> Option<(u32, u8, &'a [u8], u64)> {
        let key = self.varint()?;
        let (num, wt) = ((key >> 3) as u32, (key & 7) as u8);
        match wt {
            0 => Some((num, wt, &[], self.varint()?)),
            1 => {
                let s = self.b.get(self.at..self.at + 8)?;
                self.at += 8;
                Some((num, wt, s, 0))
            }
            2 => {
                let len = self.varint()? as usize;
                let s = self.b.get(self.at..self.at.checked_add(len)?)?;
                self.at += len;
                Some((num, wt, s, 0))
            }
            5 => {
                let s = self.b.get(self.at..self.at + 4)?;
                self.at += 4;
                Some((num, wt, s, 0))
            }
            _ => None,
        }
    }
}

/// A weight: its shape and numbers, as 32-bit floats (`d`) or, for a convolution's weights
/// kept in 16 bits, as the file's halves (`h`; then `d` is empty).
#[derive(Clone)]
pub struct Tensor {
    pub dims: Vec<usize>,
    pub d: Vec<f32>,
    pub h: Vec<u16>,
    /// A convolution's weights packed for its inner loop once, when the voice is read (one
    /// for each phase of a transposed one); then `d` and `h` are emptied.
    packed: Vec<Packed>,
}

impl Tensor {
    /// Number `i`, whichever way it's kept.
    #[inline]
    fn at(&self, i: usize) -> f32 {
        if self.h.is_empty() { self.d[i] } else { crate::math::half::from_f16(self.h[i]) }
    }
}

fn tensor(b: &[u8]) -> Option<(String, Tensor)> {
    let mut r = Reader { b, at: 0 };
    let (mut dims, mut dtype, mut name, mut raw, mut floats) = (Vec::new(), 0u64, String::new(), &[][..], Vec::new());
    while r.at < b.len() {
        let (num, wt, s, v) = r.field()?;
        match (num, wt) {
            (1, 0) => dims.push(v as usize),
            (1, 2) => {
                let mut p = Reader { b: s, at: 0 };
                while p.at < s.len() {
                    dims.push(p.varint()? as usize);
                }
            }
            (2, 0) => dtype = v,
            (4, 2) => floats.extend(s.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))),
            (8, 2) => name = String::from_utf8_lossy(s).into_owned(),
            (9, 2) => raw = s,
            _ => {}
        }
    }
    // (16-bit weights are kept as they are for now: `Voice::load` decides.)
    let (d, h): (Vec<f32>, Vec<u16>) = match dtype {
        1 if !raw.is_empty() => (raw.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(), Vec::new()),
        1 => (floats, Vec::new()),
        // (Halves too small to be normal, under 2^-14, are taken as nothing, with their sign:
        // a PC set for speed widens them to nothing anyway (QEMU's does), so the voice is the
        // same whichever way its weights are kept.)
        10 => (Vec::new(), raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).map(|h| if h & 0x7C00 == 0 { h & 0x8000 } else { h }).collect()),
        _ => (Vec::new(), Vec::new()),
    };
    Some((name, Tensor { dims, d, h, packed: Vec::new() }))
}

/// A node: its kind and the names of its inputs.
fn node(b: &[u8]) -> Option<(String, Vec<String>)> {
    let mut r = Reader { b, at: 0 };
    let (mut op, mut inputs) = (String::new(), Vec::new());
    while r.at < b.len() {
        let (num, wt, s, _) = r.field()?;
        match (num, wt) {
            (1, 2) => inputs.push(String::from_utf8_lossy(s).into_owned()),
            (4, 2) => op = String::from_utf8_lossy(s).into_owned(),
            _ => {}
        }
    }
    Some((op, inputs))
}

/// The weights in an ONNX file, by name. Weights the exporter left unnamed (folded weight
/// norm) are named after the bias their convolution uses; the phoneme embedding after the
/// table the model's input indexes.
pub fn read_onnx(file: &[u8]) -> Result<BTreeMap<String, Tensor>, &'static str> {
    let mut r = Reader { b: file, at: 0 };
    let mut graph = None;
    while r.at < file.len() {
        let (num, wt, s, _) = r.field().ok_or("not an ONNX file")?;
        if num == 7 && wt == 2 {
            graph = Some(s);
        }
    }
    let graph = graph.ok_or("no graph in the ONNX file")?;
    let mut weights = BTreeMap::new();
    let mut nodes = Vec::new();
    let mut g = Reader { b: graph, at: 0 };
    while g.at < graph.len() {
        let (num, wt, s, _) = g.field().ok_or("the ONNX file is damaged")?;
        match (num, wt) {
            (5, 2) => {
                let (name, t) = tensor(s).ok_or("a weight can't be read")?;
                weights.insert(name, t);
            }
            (1, 2) => nodes.push(node(s).ok_or("a node can't be read")?),
            _ => {}
        }
    }
    // (An unnamed weight is moved to its name, not copied: the copies were 6.9 million numbers
    // in Piper's voices, kept for nothing.)
    let mut moved = Vec::new();
    for (op, inputs) in &nodes {
        if op == "Conv" && inputs.len() >= 3 && inputs[2].ends_with(".bias") {
            let want = alloc::format!("{}weight", inputs[2].trim_end_matches("bias"));
            if !weights.contains_key(&want) {
                if let Some(t) = weights.get(&inputs[1]).cloned() {
                    weights.insert(want, t);
                    if inputs[1].starts_with("onnx::") {
                        moved.push(inputs[1].clone());
                    }
                }
            }
        }
        if op == "Gather" && inputs.len() >= 2 && inputs[1] == "input" && !weights.contains_key("enc_p.emb.weight") {
            if let Some(t) = weights.get(&inputs[0]).cloned() {
                weights.insert(String::from("enc_p.emb.weight"), t);
            }
        }
    }
    for name in moved {
        weights.remove(&name);
    }
    Ok(weights)
}

// ---- arithmetic ---------------------------------------------------------------------------------

/// Channels by time, time contiguous (PyTorch's [C, T] for one sentence).
#[derive(Clone)]
struct T2 {
    c: usize,
    t: usize,
    d: Vec<f32>,
}

impl T2 {
    fn zeros(c: usize, t: usize) -> T2 {
        T2 { c, t, d: vec![0.0; c * t] }
    }
    fn row(&self, c: usize) -> &[f32] {
        &self.d[c * self.t..(c + 1) * self.t]
    }
    fn rows(&self, from: usize, n: usize) -> T2 {
        T2 { c: n, t: self.t, d: self.d[from * self.t..(from + n) * self.t].to_vec() }
    }
    /// `c` by `t` numbers not yet set: for a result every number of which is written before
    /// anything reads it (a convolution's), so it isn't first filled with zeros for nothing.
    #[allow(clippy::uninit_vec)]
    fn unset(c: usize, t: usize) -> T2 {
        let mut d = Vec::with_capacity(c * t);
        // SAFETY: f32 has no invalid values, and the caller writes every one before reading.
        unsafe { d.set_len(c * t) };
        T2 { c, t, d }
    }
    fn add(&mut self, o: &T2) {
        let b = &o.d;
        each(&mut self.d, &|k, a| *a += b[k]);
    }
}

/// `f(k, &mut v[k])` for every `k`, a stretch of the numbers on each core. (The voice's
/// steps between the convolutions were each done on one core: a long sentence's decoder
/// works on signals of several megabytes.)
fn each(v: &mut [f32], f: &(dyn Fn(usize, &mut f32) + Sync)) {
    const PART: usize = 1 << 14;
    let n = v.len();
    // (A short one isn't worth waking the other cores for.)
    if n <= 2 * PART {
        for (k, x) in v.iter_mut().enumerate() {
            f(k, x);
        }
        return;
    }
    let p = Shared(v.as_mut_ptr());
    par(n.div_ceil(PART), &|part| {
        let p = &p;
        for k in part * PART..((part + 1) * PART).min(n) {
            // SAFETY: each part has its own stretch.
            f(k, unsafe { &mut *p.0.add(k) });
        }
    });
}

/// What's done to a convolution's input as it's read: nothing, or a leaky ReLU with this
/// slope. Done as each part copies its block, so the whole signal isn't first copied
/// through it on one core.
#[derive(Clone, Copy)]
enum Pre {
    None,
    Leaky(f32),
    /// A ReLU (`max(0)`, as it was done before, so a negative becomes +0, not -0).
    Relu,
}

fn gelu(v: f32) -> f32 {
    0.5 * v * (1.0 + real::erff(v * core::f32::consts::FRAC_1_SQRT_2))
}

fn sigmoid(v: f32) -> f32 {
    1.0 / (1.0 + real::expf(-v))
}

fn softplus(v: f32) -> f32 {
    if v > 20.0 { v } else { real::log1pf(real::expf(v)) }
}

/// Normalise each time step across the channels (LayerNorm over C), then scale and shift.
fn layer_norm(x: &mut T2, gamma: &[f32], beta: &[f32]) {
    let (c, t) = (x.c, x.t);
    for j in 0..t {
        let mut mean = 0.0f32;
        for i in 0..c {
            mean += x.d[i * t + j];
        }
        mean /= c as f32;
        let mut var = 0.0f32;
        for i in 0..c {
            let d = x.d[i * t + j] - mean;
            var += d * d;
        }
        let inv = 1.0 / real::sqrtf(var / c as f32 + 1e-5);
        for i in 0..c {
            let v = (x.d[i * t + j] - mean) * inv;
            x.d[i * t + j] = v * gamma[i] + beta[i];
        }
    }
}

/// Time steps worked on at once: four output channels' worth stays in the first-level cache.
const TB: usize = 128;

/// Output channels worked on at once: 64-bit ARM has 32 vector registers (room for 16
/// sums), the PC's SSE2 16 (room for 8).
#[cfg(target_arch = "aarch64")]
const GW: usize = 8;
#[cfg(not(target_arch = "aarch64"))]
const GW: usize = 4;

/// Weights packed for `conv_core`, [group of `GW` outputs][in][tap][GW]: 32-bit floats, or
/// the voice file's own 16-bit ones.
#[derive(Clone)]
enum Packed {
    Full(Vec<f32>),
    Half(Vec<u16>),
}

/// The heart of `conv`: `GW` output channels by eight time steps, the sums kept in
/// registers through every input channel and tap. `x`: the input block from its first step
/// (rows `xw` apart); `w`: the packed weights [in][tap][GW]; `out`: rows `t` apart, `on` of
/// them, `m` steps each. On 64-bit ARM each tap's eight weights come in as two vectors (or
/// as eight halves widened, `HALF`), each multiplied in by its lane: four loads for sixteen
/// multiply-adds, where one weight at a time took ten (the Cortex-A72 has one load unit).
#[cfg(target_arch = "aarch64")]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
unsafe fn micro<const HALF: bool>(x: *const f32, xw: usize, w: *const u8, cig: usize, k: usize, dil: usize, bias: [f32; GW], out: *mut f32, res: *const f32, t: usize, on: usize, m: usize) {
    use core::arch::aarch64::{float32x4_t, vdupq_n_f32, vfmaq_laneq_f32, vld1q_f32, vst1q_f32};
    let mut a: [float32x4_t; 2 * GW] = core::array::from_fn(|i| unsafe { vdupq_n_f32(bias[i / 2]) });
    let mut wp = w;
    let step = if HALF { 2 * GW } else { 4 * GW };
    for ci in 0..cig {
        let xrow = unsafe { x.add(ci * xw) };
        for kk in 0..k {
            unsafe {
                let xs = xrow.add(kk * dil);
                let (x0, x1) = (vld1q_f32(xs), vld1q_f32(xs.add(4)));
                let (w0, w1) = if HALF { crate::math::half::load8(wp as *const u16) } else { (vld1q_f32(wp as *const f32), vld1q_f32((wp as *const f32).add(4))) };
                macro_rules! lane {
                    ($j:expr, $v:ident, $l:expr) => {
                        a[2 * $j] = vfmaq_laneq_f32::<$l>(a[2 * $j], x0, $v);
                        a[2 * $j + 1] = vfmaq_laneq_f32::<$l>(a[2 * $j + 1], x1, $v);
                    };
                }
                lane!(0, w0, 0);
                lane!(1, w0, 1);
                lane!(2, w0, 2);
                lane!(3, w0, 3);
                lane!(4, w1, 0);
                lane!(5, w1, 1);
                lane!(6, w1, 2);
                lane!(7, w1, 3);
                wp = wp.add(step);
            }
        }
    }
    let mut tmp = [0.0f32; 8];
    for j in 0..on {
        unsafe {
            vst1q_f32(tmp.as_mut_ptr(), a[2 * j]);
            vst1q_f32(tmp.as_mut_ptr().add(4), a[2 * j + 1]);
            store_row(&tmp, out.add(j * t), res, j * t, m);
        }
    }
}

/// The same on a PC (SSE2: four outputs, each weight spread across a vector; with `HALF`, a
/// tap's four weights widened by F16C first, then each spread from its lane).
#[cfg(not(target_arch = "aarch64"))]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
unsafe fn micro<const HALF: bool>(x: *const f32, xw: usize, w: *const u8, cig: usize, k: usize, dil: usize, bias: [f32; GW], out: *mut f32, res: *const f32, t: usize, on: usize, m: usize) {
    use crate::math::f4::{load_ptr as load, madd, splat, store_ptr as store, F4 as V};
    let mut a: [V; 2 * GW] = core::array::from_fn(|i| splat(bias[i / 2]));
    let mut wp = w;
    let step = if HALF { 2 * GW } else { 4 * GW };
    for ci in 0..cig {
        let xrow = unsafe { x.add(ci * xw) };
        for kk in 0..k {
            let xs = unsafe { xrow.add(kk * dil) };
            let (x0, x1) = unsafe { (load(xs), load(xs.add(4))) };
            if HALF {
                #[cfg(target_arch = "x86_64")]
                {
                    use core::arch::x86_64::_mm_shuffle_ps as shuf;
                    let ws = unsafe { crate::math::half::load4(wp as *const u16) };
                    let wl: [V; 4] = unsafe { [shuf::<0x00>(ws, ws), shuf::<0x55>(ws, ws), shuf::<0xAA>(ws, ws), shuf::<0xFF>(ws, ws)] };
                    for j in 0..GW {
                        a[2 * j] = madd(a[2 * j], wl[j], x0);
                        a[2 * j + 1] = madd(a[2 * j + 1], wl[j], x1);
                    }
                }
            } else {
                for j in 0..GW {
                    let wj = unsafe { splat(*(wp as *const f32).add(j)) };
                    a[2 * j] = madd(a[2 * j], wj, x0);
                    a[2 * j + 1] = madd(a[2 * j + 1], wj, x1);
                }
            }
            wp = unsafe { wp.add(step) };
        }
    }
    let mut tmp = [0.0f32; 8];
    for j in 0..on {
        unsafe {
            store(tmp.as_mut_ptr(), a[2 * j]);
            store(tmp.as_mut_ptr().add(4), a[2 * j + 1]);
            store_row(&tmp, out.add(j * t), res, j * t, m);
        }
    }
}

/// Up to eight sums into the output row at `o`, plus the residual's numbers at the same
/// place (`res` + `at`) if there's one (`res` not null): the residual connection added as
/// the result is stored, not in a pass of its own. (Its sum is the same either way round.)
#[inline(always)]
unsafe fn store_row(tmp: &[f32; 8], o: *mut f32, res: *const f32, at: usize, m: usize) {
    unsafe {
        if res.is_null() {
            core::ptr::copy_nonoverlapping(tmp.as_ptr(), o, m);
        } else {
            let r = res.add(at);
            for i in 0..m {
                *o.add(i) = tmp[i] + *r.add(i);
            }
        }
    }
}

/// The convolutions' common part: `y[o][t] = bias[o] + sum over inputs i and taps m of
/// w[o][i][m] * x[i][t + off + m * dil]` (zero outside `x`), for `t` in `0..out_t`. `wp`: the
/// weights packed four output channels at a time, [quad][in][tap][4]. Each part of the work
/// is a block of time (for some of the output channels): the block of every input channel is
/// copied together first, so the inner loop (`micro`) reads one small, contiguous piece of
/// memory however long the rows are.
#[allow(clippy::too_many_arguments)]
/// `pre` is done to each input number as it's read; `add` (the same shape as the result) is
/// added to it as it's stored.
#[allow(clippy::too_many_arguments)]
fn conv_core(x: &T2, pre: Pre, wp: &Packed, co: usize, taps: usize, dil: usize, off: isize, bias: &[f32], out_t: usize, add: Option<&T2>) -> T2 {
    let cig = x.c;
    let halo = (taps - 1) * dil + 8;
    let blocks = out_t.div_ceil(TB).max(1);
    let quads = co.div_ceil(GW);
    // Few blocks (a short input): split the output channels too, so every core has work.
    let groups = (32 / blocks).clamp(1, quads.max(1));
    let per = quads.div_ceil(groups);
    let mut y = T2::unset(co, out_t);
    let out = Shared(y.d.as_mut_ptr());
    let res = add.filter(|a| a.d.len() == co * out_t).map_or(core::ptr::null(), |a| a.d.as_ptr());
    let res = Shared(res as *mut f32);
    par(blocks * groups, &|part| {
        let (out, res) = (&out, &res);
        let (blk, g) = (part / groups, part % groups);
        let t0 = blk * TB;
        if t0 >= out_t {
            return;
        }
        let n = TB.min(out_t - t0);
        let bw = n + halo;
        let mut local = vec![0.0f32; cig * bw];
        for i in 0..cig {
            let row = x.row(i);
            for j in 0..bw {
                let src = t0 as isize + j as isize + off;
                if src >= 0 && (src as usize) < x.t {
                    let v = row[src as usize];
                    local[i * bw + j] = match pre {
                        Pre::Leaky(slope) if v < 0.0 => v * slope,
                        Pre::Relu => v.max(0.0),
                        _ => v,
                    };
                }
            }
        }
        for q in g * per..((g + 1) * per).min(quads) {
            let o0 = q * GW;
            let on = GW.min(co - o0);
            let b4: [f32; GW] = core::array::from_fn(|j| if j < on { bias[o0 + j] } else { 0.0 });
            let at = q * cig * taps * GW;
            for tt in (0..n).step_by(8) {
                let m = 8.min(n - tt);
                let start = o0 * out_t + t0 + tt;
                let (xs, o) = (unsafe { local.as_ptr().add(tt) }, unsafe { out.0.add(start) });
                let r = if res.0.is_null() { core::ptr::null() } else { unsafe { res.0.add(start) as *const f32 } };
                match wp {
                    Packed::Full(w) => unsafe { micro::<false>(xs, bw, w[at..].as_ptr() as *const u8, cig, taps, dil, b4, o, r, out_t, on, m) },
                    Packed::Half(w) => unsafe { micro::<true>(xs, bw, w[at..].as_ptr() as *const u8, cig, taps, dil, b4, o, r, out_t, on, m) },
                }
            }
        }
    });
    y
}

/// Weights [out][in][tap] packed for `conv_core`, taking taps in the order `order` lists:
/// in 16 bits if `w` keeps them so (each weight `at(o, i, tap)` in `w`).
fn pack(w: &Tensor, co: usize, ci: usize, order: &[usize], at: impl Fn(usize, usize, usize) -> usize) -> Packed {
    let taps = order.len();
    let n = co.div_ceil(GW) * ci * taps * GW;
    let place = |o: usize, i: usize, m: usize| (((o / GW) * ci + i) * taps + m) * GW + o % GW;
    if !w.h.is_empty() {
        let mut p = vec![0u16; n];
        for o in 0..co {
            for i in 0..ci {
                for (m, &kk) in order.iter().enumerate() {
                    p[place(o, i, m)] = w.h[at(o, i, kk)];
                }
            }
        }
        return Packed::Half(p);
    }
    let mut p = vec![0.0f32; n];
    for o in 0..co {
        for i in 0..ci {
            for (m, &kk) in order.iter().enumerate() {
                p[place(o, i, m)] = w.d[at(o, i, kk)];
            }
        }
    }
    Packed::Full(p)
}

/// A 1-D convolution keeping the length ("same" padding), with `pre` done to its input as
/// it's read and `add` added to its result as it's stored (an ordinary convolution, `groups`
/// 1).
fn conv_with(x: &T2, pre: Pre, w: &Tensor, b: Option<&Tensor>, dil: usize, add: Option<&T2>) -> T2 {
    let (co, k) = (w.dims[0], w.dims[2]);
    let pad = dil * (k - 1) / 2;
    let bias: Vec<f32> = match b {
        Some(b) => b.d.clone(),
        None => vec![0.0; co],
    };
    let own;
    let wp = match w.packed.first() {
        Some(p) => p,
        None => {
            own = pack_conv(w);
            &own
        }
    };
    conv_core(x, pre, wp, co, k, dil, -(pad as isize), &bias, x.t, add)
}

/// An ordinary convolution's weights packed for `conv_core`.
fn pack_conv(w: &Tensor) -> Packed {
    let (co, cig, k) = (w.dims[0], w.dims[1], w.dims[2]);
    let order: Vec<usize> = (0..k).collect();
    pack(w, co, cig, &order, |o, i, kk| (o * cig + i) * k + kk)
}

/// A transposed convolution's taps for output phase `r` (`k` taps, `stride`, `pad`), largest
/// first (smallest input offset first).
fn phase_taps(k: usize, stride: usize, pad: usize, r: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..k).filter(|&kk| (r as isize + pad as isize - kk as isize).rem_euclid(stride as isize) == 0).collect();
    order.reverse();
    order
}

/// A transposed convolution's weights packed for each phase.
fn pack_phases(w: &Tensor, stride: usize, pad: usize) -> Vec<Packed> {
    let (ci, co, k) = (w.dims[0], w.dims[1], w.dims[2]);
    (0..stride).map(|r| pack(w, co, ci, &phase_taps(k, stride, pad, r), |o, i, kk| (i * co + o) * k + kk)).collect()
}

/// A 1-D convolution keeping the length ("same" padding), weights [out][in / groups][k].
fn conv(x: &T2, w: &Tensor, b: Option<&Tensor>, dil: usize, groups: usize) -> T2 {
    let (co, cig, k) = (w.dims[0], w.dims[1], w.dims[2]);
    let pad = dil * (k - 1) / 2;
    let bias: Vec<f32> = match b {
        Some(b) => b.d.clone(),
        None => vec![0.0; co],
    };
    if groups == 1 {
        return conv_with(x, Pre::None, w, b, dil, None);
    }
    // Depthwise or grouped (the duration predictor's): each output channel its own inputs.
    let t = x.t;
    let per_group = (co / groups).max(1);
    let mut y = T2::zeros(co, t);
    let out = Shared(y.d.as_mut_ptr());
    par(co, &|o| {
        let out = &out;
        let row = unsafe { core::slice::from_raw_parts_mut(out.0.add(o * t), t) };
        row.fill(bias[o]);
        for ci in 0..cig {
            let xr = x.row((o / per_group) * cig + ci);
            for kk in 0..k {
                let off = (kk * dil) as isize - pad as isize;
                let wv = w.at((o * cig + ci) * k + kk);
                for (j, d) in row.iter_mut().enumerate() {
                    let src = j as isize + off;
                    if src >= 0 && (src as usize) < t {
                        *d += wv * xr[src as usize];
                    }
                }
            }
        }
    });
    y
}

/// A transposed convolution (upsampling by `stride`), weights [in][out][k]. Output sample
/// `q * stride + r` takes the kernel taps `kk` with `r + pad - kk` a multiple of the stride,
/// each from input `q + (r + pad - kk) / stride`: so each phase `r` is an ordinary
/// convolution of the input (worked by `conv_core`), and the phases are then interleaved.
fn conv_t(x: &T2, pre: Pre, w: &Tensor, b: &Tensor, stride: usize, pad: usize) -> T2 {
    let (ci, co, k) = (w.dims[0], w.dims[1], w.dims[2]);
    let len = (x.t - 1) * stride + k - 2 * pad;
    // (Every place is written below, by one phase or another.)
    let mut y = T2::unset(co, len);
    let yp = Shared(y.d.as_mut_ptr());
    for r in 0..stride {
        let n = (len + stride - 1 - r) / stride;
        if n == 0 {
            continue;
        }
        let order = phase_taps(k, stride, pad, r);
        // (Each phase's results put in their places on every core: an output channel a part.)
        let put = |val: &(dyn Fn(usize, usize) -> f32 + Sync)| {
            par(co, &|o| {
                let yp = &yp;
                for q in 0..n {
                    // SAFETY: each part writes only its own channel's places.
                    unsafe { *yp.0.add(o * len + q * stride + r) = val(o, q) };
                }
            });
        };
        if order.is_empty() {
            put(&|o, _| b.d[o]);
            continue;
        }
        let off = (r as isize + pad as isize - order[0] as isize).div_euclid(stride as isize);
        let own;
        let wp = match w.packed.get(r) {
            Some(p) => p,
            None => {
                own = pack(w, co, ci, &order, |o, i, kk| (i * co + o) * k + kk);
                &own
            }
        };
        let part = conv_core(x, pre, wp, co, order.len(), 1, off, &b.d, n, None);
        put(&|o, q| part.d[o * n + q]);
    }
    y
}

// ---- the voice --------------------------------------------------------------------------------

pub struct Voice {
    w: BTreeMap<String, Tensor>,
    pub rate: u32,
    /// Phoneme (as a character) to its number.
    pub ids: BTreeMap<char, u32>,
    pub noise_scale: f32,
    pub length_scale: f32,
    pub noise_w: f32,
    hidden: usize,
    layers: usize,
    heads: usize,
    window: usize,
    flows: Vec<usize>,
    ups: usize,
    kernels: usize,
    /// ResBlock1 (medium and high voices) or ResBlock2 (low).
    resblock1: bool,
    /// The frames either side a stretch is decoded with (`reach` and two to spare).
    margin: usize,
}

/// Tiny JSON reading: the parts of Piper's `.onnx.json` that are needed.
fn json_number(json: &str, key: &str) -> Option<f32> {
    let at = json.find(&alloc::format!("\"{}\"", key))?;
    let rest = &json[at + key.len() + 2..];
    let rest = rest[rest.find(':')? + 1..].trim_start();
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e' || c == 'E' || c == '+')).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// The phoneme map: "phoneme_id_map": {"_": [0], "^": [1], ...}.
fn json_ids(json: &str) -> BTreeMap<char, u32> {
    let mut out = BTreeMap::new();
    let Some(at) = json.find("\"phoneme_id_map\"") else { return out };
    let s = &json[at + 16..];
    let Some(open) = s.find('{') else { return out };
    let s = &s[open + 1..];
    let mut chars = s.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        match c {
            '}' => break,
            '"' => {
                // The key: one character, maybe escaped.
                let mut key = String::new();
                while let Some((_, c)) = chars.next() {
                    match c {
                        '\\' => {
                            if let Some((_, e)) = chars.next() {
                                match e {
                                    'u' => {
                                        let hex: String = (0..4).filter_map(|_| chars.next().map(|x| x.1)).collect();
                                        if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                                            key.push(ch);
                                        }
                                    }
                                    'n' => key.push('\n'),
                                    't' => key.push('\t'),
                                    other => key.push(other),
                                }
                            }
                        }
                        '"' => break,
                        c => key.push(c),
                    }
                }
                // Then ": [n]".
                let mut num = String::new();
                for (_, c) in chars.by_ref() {
                    if c == ']' {
                        break;
                    }
                    if c.is_ascii_digit() {
                        num.push(c);
                    } else if c == ',' && !num.is_empty() {
                        // (A phoneme with several numbers: the first is used.)
                        break;
                    }
                }
                if let (Some(k), Ok(n)) = (key.chars().next(), num.parse()) {
                    if key.chars().count() == 1 {
                        out.insert(k, n);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

impl Voice {
    pub fn load(onnx: &[u8], json: &str) -> Result<Voice, &'static str> {
        let mut w = read_onnx(onnx)?;
        // The convolutions' weights kept in 16 bits, if that's chosen; everything else (and
        // they otherwise) widened to 32-bit floats now.
        let half = keep_half(&w);
        for (name, t) in w.iter_mut() {
            if !t.h.is_empty() && !(half && t.dims.len() == 3 && !name.contains("emb_rel") && t.h.len() >= KEEP_HALF_FROM) {
                t.d = t.h.iter().map(|&h| crate::math::half::from_f16(h)).collect();
                t.h = Vec::new();
            }
        }
        // Every convolution's weights packed for its inner loop now, once, in place of the
        // weights as read (they were packed again at every convolution of every sentence, on
        // one core: 7 to 9% of the voice's time). Not the grouped ones (`convs_sep`, done
        // another way) or the attention's position tables. The transposed ones (`dec.ups`) a
        // packing for each phase of their stride (`decode`'s: half the kernel).
        for (name, t) in w.iter_mut() {
            if t.dims.len() != 3 || name.contains("emb_rel") || name.contains("convs_sep") || !name.ends_with(".weight") {
                continue;
            }
            t.packed = if name.starts_with("dec.ups.") {
                let k = t.dims[2];
                let stride = k / 2;
                pack_phases(t, stride, (k - stride) / 2)
            } else {
                vec![pack_conv(t)]
            };
            t.d = Vec::new();
            t.h = Vec::new();
        }
        let need = |n: &str| w.contains_key(n);
        if !need("enc_p.emb.weight") || !need("enc_p.proj.weight") || !need("dec.conv_pre.weight") || !need("flow.flows.0.pre.weight") {
            return Err("it isn't a Piper voice Theos knows");
        }
        if need("dp.proj.weight") && !need("dp.flows.0.m") {
            return Err("its duration predictor isn't one Theos knows");
        }
        let hidden = w["enc_p.emb.weight"].dims[1];
        let layers = (0..32).take_while(|i| need(&alloc::format!("enc_p.encoder.attn_layers.{}.conv_q.weight", i))).count();
        let heads = hidden / w["enc_p.encoder.attn_layers.0.emb_rel_k"].dims[2];
        let window = (w["enc_p.encoder.attn_layers.0.emb_rel_k"].dims[1] - 1) / 2;
        let flows = (0..16).filter(|i| need(&alloc::format!("flow.flows.{}.pre.weight", i))).collect();
        let ups = (0..8).take_while(|i| need(&alloc::format!("dec.ups.{}.weight", i))).count();
        let resblock1 = need("dec.resblocks.0.convs1.0.weight");
        let nres = (0..64).take_while(|i| need(&alloc::format!("dec.resblocks.{}.{}.0.weight", i, if resblock1 { "convs1" } else { "convs" }))).count();
        let kernels = nres / ups.max(1);
        if layers == 0 || ups == 0 || kernels == 0 {
            return Err("its layers aren't as Theos expects");
        }
        let ids = json_ids(json);
        if ids.is_empty() {
            return Err("its .onnx.json has no phoneme map");
        }
        Ok(Voice {
            rate: json_number(json, "sample_rate").map_or(22050, |r| r as u32),
            noise_scale: json_number(json, "noise_scale").unwrap_or(0.667),
            length_scale: json_number(json, "length_scale").unwrap_or(1.0),
            noise_w: json_number(json, "noise_w").unwrap_or(0.8),
            ids,
            hidden,
            layers,
            heads,
            window,
            flows,
            ups,
            kernels,
            resblock1,
            w,
            margin: 0,
        })
        .map(|mut v| {
            v.margin = v.reach() + 2;
            v
        })
    }

    fn t(&self, name: &str) -> &Tensor {
        &self.w[name]
    }

    fn tn(&self, name: alloc::string::String) -> &Tensor {
        &self.w[&name]
    }

    /// Phonemes (as written in IPA) to the model's numbers: start, each phoneme then the
    /// pad, end (as Piper does). Phonemes the voice doesn't have are left out.
    pub fn phoneme_ids(&self, ipa: &str) -> Vec<u32> {
        let id = |c: char| self.ids.get(&c).copied();
        let mut out = vec![id('^').unwrap_or(1)];
        let pad = id('_').unwrap_or(0);
        for c in ipa.chars() {
            if let Some(n) = id(c) {
                out.push(n);
                out.push(pad);
            }
        }
        out.push(id('$').unwrap_or(2));
        out
    }

    /// Speak: phoneme numbers to sound (from -1 to 1, at `rate`). `seed` makes the noise.
    #[allow(dead_code)]
    pub fn speak(&self, ids: &[u32], speed: f32, seed: u64) -> Vec<f32> {
        self.speak_with(ids, self.noise_scale, self.length_scale / speed.max(0.25), self.noise_w, seed)
    }

    pub fn speak_with(&self, ids: &[u32], noise_scale: f32, length_scale: f32, noise_w: f32, seed: u64) -> Vec<f32> {
        let z = self.latent(ids, noise_scale, length_scale, noise_w, seed);
        self.decode(&z)
    }

    /// The same sound a stretch at a time: `out` is given each stretch as soon as it's made,
    /// the first (a quarter of a second or so) as soon as it can be, so a reading can start
    /// playing before the sentence is finished. Together the stretches are `speak_with`'s
    /// sound exactly, bit for bit: the decoder is all convolutions, so each stretch is made
    /// with `PART_MARGIN` frames more either side, which are then cut off (where it reaches,
    /// a stretch made alone would differ from the whole near its ends). The encoder, the
    /// durations and the flow are done for the whole sentence first.
    ///
    /// `out` answers whether to go on a stretch at a time: false, and the rest is made in one
    /// (where playing can't start early, the margins would only cost time).
    pub fn speak_in_parts(&self, ids: &[u32], noise_scale: f32, length_scale: f32, noise_w: f32, seed: u64, out: &mut dyn FnMut(Part) -> bool) {
        let z = self.latent(ids, noise_scale, length_scale, noise_w, seed);
        // (Samples a frame: the upsampling layers' strides multiplied.)
        let per: usize = (0..self.ups).map(|i| (self.w.get(&alloc::format!("dec.ups.{}.weight", i)).map_or(2, |t| t.dims[2]) / 2).max(1)).product();
        let total = z.t * per;
        let mut t = now_us();
        self.decode_in_parts(&z, self.margin, &mut |p| {
            let now = now_us();
            let us = match (t, now) {
                (Some(a), Some(b)) => b.saturating_sub(a),
                _ => 0,
            };
            t = now;
            out(Part { sound: p, total, us })
        });
    }

    /// How many frames either side of it a decoded sample depends on: from the last layer
    /// back, each convolution's reach at its own rate ((kernel - 1) / 2 times its dilation;
    /// the residual blocks side by side, so the furthest of them), each upsampling dividing
    /// it by its stride and adding its own kernel's reach (two inputs either side). For
    /// Kathleen it's 12, which is what `speechtest --parts` finds: with 10 a stretch differs
    /// from the whole, with 12 it's the same.
    fn reach(&self) -> usize {
        let taps = |name: &str| self.w.get(name).map_or(1, |t| t.dims[2]);
        let mut r = (taps("dec.conv_post.weight") - 1) / 2;
        let dil2: [[usize; 2]; 3] = [[1, 2], [2, 6], [3, 12]];
        for i in (0..self.ups).rev() {
            let mut far = 0;
            for j in 0..self.kernels {
                let b = i * self.kernels + j;
                let reach = if self.resblock1 {
                    [1usize, 3, 5].iter().enumerate().map(|(d, &dil)| (taps(&alloc::format!("dec.resblocks.{}.convs1.{}.weight", b, d)) - 1) / 2 * dil + (taps(&alloc::format!("dec.resblocks.{}.convs2.{}.weight", b, d)) - 1) / 2).sum()
                } else {
                    dil2[j % 3].iter().enumerate().map(|(d, &dil)| (taps(&alloc::format!("dec.resblocks.{}.convs.{}.weight", b, d)) - 1) / 2 * dil).sum()
                };
                far = far.max(reach);
            }
            let k = taps(&alloc::format!("dec.ups.{}.weight", i));
            let stride = (k / 2).max(1);
            r = (r + far).div_ceil(stride) + k.div_ceil(stride);
        }
        r + (taps("dec.conv_pre.weight") - 1) / 2
    }

    /// `z` decoded a stretch at a time with `margin` frames either side (`speak_in_parts`).
    fn decode_in_parts(&self, z: &T2, margin: usize, out: &mut dyn FnMut(&[f32]) -> bool) {
        let total = z.t;
        let (mut a, mut size) = (0, FIRST_PART);
        while a < total {
            // (What's left is about as much as the margins would add: all of it at once.)
            let b = if total - a <= size + margin { total } else { a + size };
            if a == 0 && b == total {
                out(&self.decode(z));
                return;
            }
            let (lo, hi) = (a.saturating_sub(margin), (b + margin).min(total));
            let part = T2 { c: z.c, t: hi - lo, d: (0..z.c).flat_map(|ch| z.d[ch * total + lo..ch * total + hi].iter().copied()).collect() };
            let y = self.decode(&part);
            // (The decoder makes the same number of samples for every frame.)
            let per = y.len() / (hi - lo);
            let go_on = out(&y[(a - lo) * per..(b - lo) * per]);
            a = b;
            size = if go_on { (size * 2).min(LATER_PART) } else { total };
        }
    }

    /// The margin a stretch is made with (frames either side): `reach` and two more.
    #[allow(dead_code)]
    pub fn part_margin(&self) -> usize {
        self.margin
    }

    /// For `tools/speechtest --parts`: whether a sentence decoded a stretch at a time with
    /// each of `margins` (frames either side) comes out exactly as decoded whole.
    #[allow(dead_code)]
    pub fn check_parts(&self, ids: &[u32], seed: u64, margins: &[usize]) -> Vec<(usize, bool)> {
        let z = self.latent(ids, self.noise_scale, self.length_scale, self.noise_w, seed);
        let whole = self.decode(&z);
        margins
            .iter()
            .map(|&m| {
                let mut got: Vec<f32> = Vec::new();
                self.decode_in_parts(&z, m, &mut |p| {
                    got.extend_from_slice(p);
                    true
                });
                (m, got.len() == whole.len() && got.iter().zip(&whole).all(|(a, b)| a.to_bits() == b.to_bits()))
            })
            .collect()
    }

    /// The encoder, the durations, the noise and the flow: the sound's frames before the
    /// decoder (channels by frames).
    fn latent(&self, ids: &[u32], noise_scale: f32, length_scale: f32, noise_w: f32, seed: u64) -> T2 {
        let mut rng = Rng(seed | 1);
        let (m_p, logs_p, x) = self.encode(ids);
        let logw = self.durations(&x, noise_w, &mut rng);
        // Each phoneme's frames.
        let mut frames: Vec<usize> = logw.iter().map(|&l| real::ceilf(real::expf(l) * length_scale).max(0.0) as usize).collect();
        let total: usize = frames.iter().sum();
        if total == 0 {
            frames[0] = 1;
        }
        let total = total.max(1);
        let c = m_p.c;
        let mut z = T2::zeros(c, total);
        let mut f = 0;
        for (p, &n) in frames.iter().enumerate() {
            for _ in 0..n {
                for ch in 0..c {
                    let (m, s) = (m_p.d[ch * m_p.t + p], logs_p.d[ch * m_p.t + p]);
                    z.d[ch * total + f] = m + rng.normal() * real::expf(s) * noise_scale;
                }
                f += 1;
            }
        }
        self.flow_back(z)
    }

    // ---- 1. the text encoder ----------------------------------------------------------------

    fn encode(&self, ids: &[u32]) -> (T2, T2, T2) {
        let emb = self.t("enc_p.emb.weight");
        let h = self.hidden;
        let n = ids.len();
        let scale = real::sqrtf(h as f32);
        let mut x = T2::zeros(h, n);
        for (j, &id) in ids.iter().enumerate() {
            let id = (id as usize).min(emb.dims[0] - 1);
            for c in 0..h {
                x.d[c * n + j] = emb.d[id * h + c] * scale;
            }
        }
        for l in 0..self.layers {
            let p = |s: &str| alloc::format!("enc_p.encoder.{}", s.replace('#', &alloc::format!("{}", l)));
            let y = self.attention(&x, l);
            x.add(&y);
            layer_norm(&mut x, &self.tn(p("norm_layers_1.#.gamma")).d, &self.tn(p("norm_layers_1.#.beta")).d);
            let f = conv(&x, self.tn(p("ffn_layers.#.conv_1.weight")), Some(self.tn(p("ffn_layers.#.conv_1.bias"))), 1, 1);
            // (Its ReLU done as the second convolution reads it.)
            let f = conv_with(&f, Pre::Relu, self.tn(p("ffn_layers.#.conv_2.weight")), Some(self.tn(p("ffn_layers.#.conv_2.bias"))), 1, None);
            x.add(&f);
            layer_norm(&mut x, &self.tn(p("norm_layers_2.#.gamma")).d, &self.tn(p("norm_layers_2.#.beta")).d);
        }
        let stats = conv(&x, self.t("enc_p.proj.weight"), Some(self.t("enc_p.proj.bias")), 1, 1);
        let half = stats.c / 2;
        (stats.rows(0, half), stats.rows(half, half), x)
    }

    /// Self-attention with relative positions (keys and values get a learned vector for each
    /// distance up to the window).
    fn attention(&self, x: &T2, l: usize) -> T2 {
        let p = |s: &str| alloc::format!("enc_p.encoder.attn_layers.{}.{}", l, s);
        let q = conv(x, self.tn(p("conv_q.weight")), Some(self.tn(p("conv_q.bias"))), 1, 1);
        let k = conv(x, self.tn(p("conv_k.weight")), Some(self.tn(p("conv_k.bias"))), 1, 1);
        let v = conv(x, self.tn(p("conv_v.weight")), Some(self.tn(p("conv_v.bias"))), 1, 1);
        let rel_k = self.tn(p("emb_rel_k"));
        let rel_v = self.tn(p("emb_rel_v"));
        let (n, dk, w) = (x.t, self.hidden / self.heads, self.window as isize);
        let inv = 1.0 / real::sqrtf(dk as f32);
        let mut out = T2::unset(self.hidden, n);
        // Each place's query and key as a row of its `dk` numbers (they're columns in `q`
        // and `k`): the dot products then read along memory, not `n` numbers apart. Summed
        // in the same order as before, so the answers are the same. A part is eight query
        // places of one head, on every core.
        let rows = |m: &T2| -> Vec<f32> { (0..self.heads * n * dk).map(|z| { let (hd, i, d) = (z / (n * dk), z / dk % n, z % dk); m.d[(hd * dk + d) * n + i] }).collect() };
        let (qr, kr) = (rows(&q), rows(&k));
        let o = Shared(out.d.as_mut_ptr());
        let groups = n.div_ceil(8);
        par(self.heads * groups, &|part| {
            let o = &o;
            let (hd, g) = (part / groups, part % groups);
            let base = hd * dk;
            let mut scores = vec![0.0f32; n];
            for i in g * 8..(g * 8 + 8).min(n) {
                let qi = &qr[(hd * n + i) * dk..(hd * n + i + 1) * dk];
                let mut max = f32::MIN;
                for j in 0..n {
                    let kj = &kr[(hd * n + j) * dk..(hd * n + j + 1) * dk];
                    let mut s = 0.0;
                    for d in 0..dk {
                        s += qi[d] * kj[d];
                    }
                    let r = j as isize - i as isize;
                    if r.abs() <= w {
                        let e = &rel_k.d[((r + w) as usize) * dk..][..dk];
                        for d in 0..dk {
                            s += qi[d] * e[d];
                        }
                    }
                    scores[j] = s * inv;
                    max = max.max(scores[j]);
                }
                let mut sum = 0.0;
                for s in scores.iter_mut() {
                    *s = real::expf(*s - max);
                    sum += *s;
                }
                for s in scores.iter_mut() {
                    *s /= sum;
                }
                for d in 0..dk {
                    let vd = &v.d[(base + d) * n..(base + d + 1) * n];
                    let mut acc = 0.0;
                    for j in 0..n {
                        acc += scores[j] * vd[j];
                    }
                    for r in -w..=w {
                        let j = i as isize + r;
                        if j >= 0 && (j as usize) < n {
                            acc += scores[j as usize] * rel_v.d[((r + w) as usize) * dk + d];
                        }
                    }
                    // SAFETY: each part writes only its own places' outputs.
                    unsafe { *o.0.add((base + d) * n + i) = acc };
                }
            }
        });
        conv(&out, self.tn(p("conv_o.weight")), Some(self.tn(p("conv_o.bias"))), 1, 1)
    }

    // ---- 2. how long each phoneme lasts -------------------------------------------------------

    /// Dilated depth-separable convolutions (DDSConv) of the duration predictor.
    fn ddsconv(&self, x: &mut T2, prefix: &str) {
        for i in 0..3 {
            let p = |s: &str| alloc::format!("{}.{}.{}", prefix, s, i);
            let dil = [1, 3, 9][i];
            let mut y = conv(x, self.tn(alloc::format!("{}.convs_sep.{}.weight", prefix, i)), Some(self.tn(alloc::format!("{}.convs_sep.{}.bias", prefix, i))), dil, x.c);
            layer_norm(&mut y, &self.tn(p("norms_1") + ".gamma").d, &self.tn(p("norms_1") + ".beta").d);
            y.d.iter_mut().for_each(|v| *v = gelu(*v));
            let mut y = conv(&y, self.tn(alloc::format!("{}.convs_1x1.{}.weight", prefix, i)), Some(self.tn(alloc::format!("{}.convs_1x1.{}.bias", prefix, i))), 1, 1);
            layer_norm(&mut y, &self.tn(p("norms_2") + ".gamma").d, &self.tn(p("norms_2") + ".beta").d);
            y.d.iter_mut().for_each(|v| *v = gelu(*v));
            x.add(&y);
        }
    }

    /// The stochastic duration predictor, run backwards from noise: the log of each
    /// phoneme's length in frames.
    fn durations(&self, x: &T2, noise_w: f32, rng: &mut Rng) -> Vec<f32> {
        let n = x.t;
        let mut h = conv(x, self.t("dp.pre.weight"), Some(self.t("dp.pre.bias")), 1, 1);
        self.ddsconv(&mut h, "dp.convs");
        let h = conv(&h, self.t("dp.proj.weight"), Some(self.t("dp.proj.bias")), 1, 1);
        // z: two channels of noise.
        let mut z0: Vec<f32> = (0..n).map(|_| rng.normal() * noise_w).collect();
        let mut z1: Vec<f32> = (0..n).map(|_| rng.normal() * noise_w).collect();
        // The flows backwards, the first ConvFlow left out (as Piper's infer does): Flip,
        // ConvFlow 7, Flip, 5, Flip, 3, Flip, then the affine flow.
        let conv_flows: Vec<usize> = (1..16).rev().filter(|i| self.w.contains_key(&alloc::format!("dp.flows.{}.pre.weight", i))).collect();
        for &f in &conv_flows {
            core::mem::swap(&mut z0, &mut z1); // Flip
            let x0 = T2 { c: 1, t: n, d: z0.clone() };
            let mut hh = conv(&x0, self.tn(alloc::format!("dp.flows.{}.pre.weight", f)), Some(self.tn(alloc::format!("dp.flows.{}.pre.bias", f))), 1, 1);
            hh.add(&h);
            self.ddsconv(&mut hh, &alloc::format!("dp.flows.{}.convs", f));
            let hh = conv(&hh, self.tn(alloc::format!("dp.flows.{}.proj.weight", f)), Some(self.tn(alloc::format!("dp.flows.{}.proj.bias", f))), 1, 1);
            let filt = real::sqrtf(h.c as f32);
            for j in 0..n {
                let col: Vec<f32> = (0..hh.c).map(|c| hh.d[c * n + j]).collect();
                z1[j] = spline_inverse(z1[j], &col, filt);
            }
        }
        core::mem::swap(&mut z0, &mut z1); // the last Flip
        // The affine flow, backwards: (z - m) * exp(-logs).
        let m = &self.t("dp.flows.0.m").d;
        let scale: Vec<f32> = match self.w.get("dp.flows.0.logs") {
            Some(l) => l.d.iter().map(|&v| real::expf(-v)).collect(),
            None => self.w.get("/dp/flows.0/Exp_output_0").map(|t| t.d.clone()).unwrap_or(vec![1.0, 1.0]),
        };
        z0.iter().map(|&v| (v - m[0]) * scale[0]).collect()
    }

    // ---- 4. the flow, backwards ---------------------------------------------------------------

    fn flow_back(&self, mut z: T2) -> T2 {
        let half = z.c / 2;
        for &f in self.flows.iter().rev() {
            // Flip (the channels' order reversed), then the coupling layer backwards.
            let t = z.t;
            let flipped: Vec<f32> = (0..z.c).rev().flat_map(|c| z.d[c * t..(c + 1) * t].to_vec()).collect();
            z.d = flipped;
            let p = |s: &str| alloc::format!("flow.flows.{}.{}", f, s);
            let x0 = z.rows(0, half);
            let mut h = conv(&x0, self.tn(p("pre.weight")), Some(self.tn(p("pre.bias"))), 1, 1);
            let hc = h.c;
            let mut output = T2::zeros(hc, t);
            let n_layers = (0..16).take_while(|i| self.w.contains_key(&p(&alloc::format!("enc.in_layers.{}.weight", i)))).count();
            for i in 0..n_layers {
                let x_in = conv(&h, self.tn(p(&alloc::format!("enc.in_layers.{}.weight", i))), Some(self.tn(p(&alloc::format!("enc.in_layers.{}.bias", i)))), 1, 1);
                // (The gate, and the sums after, on every core: they were each on one.)
                let mut acts = T2::unset(hc, t);
                let xi = &x_in.d;
                each(&mut acts.d, &|k, a| *a = real::tanhf(xi[k]) * sigmoid(xi[hc * t + k]));
                let rs = conv(&acts, self.tn(p(&alloc::format!("enc.res_skip_layers.{}.weight", i))), Some(self.tn(p(&alloc::format!("enc.res_skip_layers.{}.bias", i)))), 1, 1);
                let r = &rs.d;
                if i + 1 < n_layers {
                    each(&mut h.d, &|k, v| *v += r[k]);
                    each(&mut output.d, &|k, v| *v += r[hc * t + k]);
                } else {
                    output.add(&rs);
                }
            }
            let m = conv(&output, self.tn(p("post.weight")), Some(self.tn(p("post.bias"))), 1, 1);
            let md = &m.d;
            each(&mut z.d[half * t..half * t + half * t], &|k, v| *v -= md[k]);
        }
        z
    }

    // ---- 5. the decoder (HiFi-GAN) --------------------------------------------------------------

    fn decode(&self, z: &T2) -> Vec<f32> {
        let mut x = conv(z, self.t("dec.conv_pre.weight"), Some(self.t("dec.conv_pre.bias")), 1, 1);
        // Low voices' residual blocks: dilations (1, 2), (2, 6), (3, 12); the others' (1, 3, 5).
        let dil2: [[usize; 2]; 3] = [[1, 2], [2, 6], [3, 12]];
        for i in 0..self.ups {
            let up = self.tn(alloc::format!("dec.ups.{}.weight", i));
            let k = up.dims[2];
            let stride = k / 2;
            // (Each leaky ReLU is done as the convolution after it reads its input, and each
            // residual connection as the convolution before it stores its result: no passes
            // of their own over the signal, which here is megabytes long.)
            x = conv_t(&x, Pre::Leaky(0.1), up, self.tn(alloc::format!("dec.ups.{}.bias", i)), stride, (k - stride) / 2);
            let mut sum: Option<T2> = None;
            let inv = 1.0 / self.kernels as f32;
            for j in 0..self.kernels {
                let r = i * self.kernels + j;
                // (`y` is `x` itself until the block's first convolution gives a new one.)
                let mut y: Option<T2> = None;
                if self.resblock1 {
                    for (d, &dil) in [1usize, 3, 5].iter().enumerate() {
                        let cur = y.as_ref().unwrap_or(&x);
                        let a = conv_with(cur, Pre::Leaky(0.1), self.tn(alloc::format!("dec.resblocks.{}.convs1.{}.weight", r, d)), Some(self.tn(alloc::format!("dec.resblocks.{}.convs1.{}.bias", r, d))), dil, None);
                        let b = conv_with(&a, Pre::Leaky(0.1), self.tn(alloc::format!("dec.resblocks.{}.convs2.{}.weight", r, d)), Some(self.tn(alloc::format!("dec.resblocks.{}.convs2.{}.bias", r, d))), 1, Some(cur));
                        y = Some(b);
                    }
                } else {
                    for (d, &dil) in dil2[j % 3].iter().enumerate() {
                        let cur = y.as_ref().unwrap_or(&x);
                        let a = conv_with(cur, Pre::Leaky(0.1), self.tn(alloc::format!("dec.resblocks.{}.convs.{}.weight", r, d)), Some(self.tn(alloc::format!("dec.resblocks.{}.convs.{}.bias", r, d))), dil, Some(cur));
                        y = Some(a);
                    }
                }
                let y = y.unwrap_or_else(|| x.clone());
                match sum.as_mut() {
                    // (The last block's sum and the average in one pass.)
                    Some(s) if j + 1 == self.kernels => {
                        let yd = &y.d;
                        each(&mut s.d, &|k, v| *v = (*v + yd[k]) * inv);
                    }
                    Some(s) => s.add(&y),
                    None if j + 1 == self.kernels => {
                        let mut y = y;
                        each(&mut y.d, &|_, v| *v *= inv);
                        sum = Some(y);
                    }
                    None => sum = Some(y),
                }
            }
            x = sum.unwrap_or(x);
        }
        // (The last leaky ReLU has PyTorch's default slope.)
        let mut y = conv_with(&x, Pre::Leaky(0.01), self.t("dec.conv_post.weight"), self.w.get("dec.conv_post.bias"), 1, None);
        each(&mut y.d, &|_, v| *v = real::tanhf(*v));
        y.d
    }
}

/// The spline flow backwards for one value: the inverse of a monotonic rational-quadratic
/// spline on [-5, 5] with linear tails (Durkan et al., as VITS uses it). `p`: the 29
/// numbers for this value (10 widths, 10 heights, 9 inner derivatives).
fn spline_inverse(y: f32, p: &[f32], filt: f32) -> f32 {
    const BINS: usize = 10;
    const BOUND: f32 = 5.0;
    const MIN_W: f32 = 1e-3;
    const MIN_H: f32 = 1e-3;
    const MIN_D: f32 = 1e-3;
    if !(-BOUND..=BOUND).contains(&y) || p.len() < 3 * BINS - 1 {
        return y;
    }
    let softmax = |v: &[f32]| -> [f32; BINS] {
        let m = v.iter().fold(f32::MIN, |a, &b| a.max(b));
        let mut e = [0.0f32; BINS];
        let mut s = 0.0;
        for k in 0..BINS {
            e[k] = real::expf(v[k] - m);
            s += e[k];
        }
        e.map(|x| x / s)
    };
    let uw: Vec<f32> = p[..BINS].iter().map(|&v| v / filt).collect();
    let uh: Vec<f32> = p[BINS..2 * BINS].iter().map(|&v| v / filt).collect();
    let cumul = |u: &[f32], min: f32| -> [f32; BINS + 1] {
        let s = softmax(u);
        let mut c = [0.0f32; BINS + 1];
        let mut acc = 0.0;
        for k in 0..BINS {
            acc += min + (1.0 - min * BINS as f32) * s[k];
            c[k + 1] = acc;
        }
        let mut out = c.map(|v| 2.0 * BOUND * v - BOUND);
        out[0] = -BOUND;
        out[BINS] = BOUND;
        out
    };
    let cw = cumul(&uw, MIN_W);
    let ch = cumul(&uh, MIN_H);
    // Derivatives at the knots: the ends fixed so the tails join smoothly (1 there).
    let constant = real::logf(real::expf(1.0 - MIN_D) - 1.0);
    let mut d = [0.0f32; BINS + 1];
    for k in 0..=BINS {
        let u = if k == 0 || k == BINS { constant } else { p[2 * BINS + k - 1] };
        d[k] = MIN_D + softplus(u);
    }
    // Which bin (by height, as the inverse searches).
    let mut bin = 0;
    for k in 0..BINS {
        let edge = if k + 1 == BINS { ch[k + 1] + 1e-6 } else { ch[k + 1] };
        if y >= ch[k] && y < edge {
            bin = k;
        }
    }
    if y >= ch[BINS] {
        bin = BINS - 1;
    }
    let (x0, w) = (cw[bin], cw[bin + 1] - cw[bin]);
    let (y0, h) = (ch[bin], ch[bin + 1] - ch[bin]);
    let delta = h / w;
    let (d0, d1) = (d[bin], d[bin + 1]);
    let dy = y - y0;
    let a = dy * (d0 + d1 - 2.0 * delta) + h * (delta - d0);
    let b = h * d0 - dy * (d0 + d1 - 2.0 * delta);
    let c = -delta * dy;
    let disc = (b * b - 4.0 * a * c).max(0.0);
    let root = (2.0 * c) / (-b - real::sqrtf(disc));
    root * w + x0
}

/// Noise: xorshift and Box and Muller's normal numbers.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32 + 0.5) / (1u64 << 24) as f32
    }
    fn normal(&mut self) -> f32 {
        let (a, b) = (self.next(), self.next());
        real::sqrtf(-2.0 * real::logf(a)) * real::cosf(core::f32::consts::TAU * b)
    }
}
