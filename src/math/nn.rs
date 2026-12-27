//! The sums small networks are made of, on sheets of numbers: so many rows (a network's
//! channels), all as long as each other (its frames), a row after a row. What the listening
//! part is worked out with (`src/parts/listen.bravo`, through Bravo's `nets` words): a table
//! of weights across the rows of every column, taps along every row, and the small things
//! between; and a sound's power spectra, which is where it starts. Four numbers at a time
//! (`f4`) and on every core (`par`).
//!
//! Nothing here knows of any one network: which sums, in what order, on which weights, is the
//! part's to say.

use alloc::vec;
use alloc::vec::Vec;

use super::f4;
use super::par;

/// How many columns are worked on together: as many as stay in the processor's registers
/// (eight of four numbers each) while a table's row goes over them.
const BLOCK: usize = 32;

/// How many columns come out of `cols` where every `stride`th is taken, from the first.
fn thinned(cols: usize, stride: usize) -> usize {
    if cols == 0 {
        0
    } else {
        (cols - 1) / stride.max(1) + 1
    }
}

/// Every column through a table of weights: `out[o][t]` is the sum over `i` of `w[o][i] *
/// x[i][t * stride]`, and `bias[o]` where there's a bias (an empty one: none). `x` has
/// `rows` rows, `w` has `rows_out` rows of `rows` weights.
pub fn across(x: &[f32], rows: usize, w: &[f32], rows_out: usize, bias: &[f32], stride: usize) -> Vec<f32> {
    if rows == 0 || rows_out == 0 || x.len() % rows != 0 || w.len() != rows * rows_out || !(bias.is_empty() || bias.len() == rows_out) {
        return Vec::new();
    }
    let stride = stride.max(1);
    let cols_in = x.len() / rows;
    let cols = thinned(cols_in, stride);
    let mut out = vec![0f32; rows_out * cols];
    if cols == 0 {
        return out;
    }
    let blocks = cols.div_ceil(BLOCK);
    let to = par::Shared(out.as_mut_ptr());
    par::run(blocks, &|b| {
        let to = &to;
        let from = b * BLOCK;
        let n = BLOCK.min(cols - from);
        // This block's columns of every row, a row after a row: small enough to stay near,
        // and kept four to a boundary of sixteen bytes, so that each four is one read
        // (`f4::Kept4`: on the ARM kernel a read from anywhere is several).
        let mut near = vec![f4::Kept4([0.0; 4]); rows * (BLOCK / 4)];
        for i in 0..rows {
            let row = &x[i * cols_in..(i + 1) * cols_in];
            for t in 0..n {
                near[i * (BLOCK / 4) + t / 4].0[t % 4] = row[(from + t) * stride];
            }
        }
        for o in 0..rows_out {
            let weights = &w[o * rows..(o + 1) * rows];
            let start = f4::splat(if bias.is_empty() { 0.0 } else { bias[o] });
            let mut sums = [start; BLOCK / 4];
            for (weight, fours) in weights.iter().zip(near.chunks_exact(BLOCK / 4)) {
                let by = f4::splat(*weight);
                for (sum, four) in sums.iter_mut().zip(fours) {
                    *sum = f4::madd(*sum, f4::load_kept(four), by);
                }
            }
            let mut done = [0f32; BLOCK];
            for (q, sum) in sums.iter().enumerate() {
                done[q * 4..q * 4 + 4].copy_from_slice(&f4::store(*sum));
            }
            // SAFETY: each block writes its own columns of each row, inside `out`.
            unsafe { core::ptr::copy_nonoverlapping(done.as_ptr(), to.0.add(o * cols + from), n) };
        }
    });
    out
}

/// Every row with taps of its own along it: `out[c][t]` is the sum over `j` of `taps[c][j] *
/// x[c][t * stride + j - (each - 1) / 2]`, where what's past a row's ends counts as nought.
/// `taps` has `each` numbers for each of the `rows` rows.
pub fn along(x: &[f32], rows: usize, taps: &[f32], each: usize, stride: usize) -> Vec<f32> {
    if rows == 0 || each == 0 || x.len() % rows != 0 || taps.len() != rows * each {
        return Vec::new();
    }
    let stride = stride.max(1);
    let cols_in = x.len() / rows;
    let cols = thinned(cols_in, stride);
    let mut out = vec![0f32; rows * cols];
    if cols == 0 {
        return out;
    }
    let before = (each - 1) / 2;
    // (Rows are shared out a few at a time: one row is little work.)
    let share = rows.div_ceil(par::threads().max(1) * 4).max(1);
    let to = par::Shared(out.as_mut_ptr());
    par::run(rows.div_ceil(share), &|g| {
        let to = &to;
        // A row with noughts before it and after, and room for the last four to be read.
        let mut wide = vec![0f32; cols_in + each + 8];
        let mut done = vec![0f32; cols + 4];
        // The same row four ways, each begun one number further on and kept four to a
        // boundary of sixteen bytes: wherever a tap reads from, its four numbers are one
        // read (`f4::Kept4`: on the ARM kernel a read from anywhere is several).
        let fours = (wide.len() - 3) / 4;
        let mut ways: [Vec<f4::Kept4>; 4] = core::array::from_fn(|_| vec![f4::Kept4([0.0; 4]); fours]);
        for c in g * share..((g + 1) * share).min(rows) {
            wide[before..before + cols_in].copy_from_slice(&x[c * cols_in..(c + 1) * cols_in]);
            let k = &taps[c * each..(c + 1) * each];
            if stride == 1 {
                for (p, way) in ways.iter_mut().enumerate() {
                    for (four, from) in way.iter_mut().zip(wide[p..].chunks_exact(4)) {
                        four.0.copy_from_slice(from);
                    }
                }
                let mut t = 0;
                while t < cols {
                    let mut sum = f4::splat(0.0);
                    for (j, tap) in k.iter().enumerate() {
                        sum = f4::madd(sum, f4::load_kept(&ways[j % 4][(t + j) / 4]), f4::splat(*tap));
                    }
                    done[t..t + 4].copy_from_slice(&f4::store(sum));
                    t += 4;
                }
            } else {
                for (t, d) in done[..cols].iter_mut().enumerate() {
                    let at = t * stride;
                    *d = k.iter().enumerate().map(|(j, tap)| tap * wide[at + j]).sum();
                }
            }
            // SAFETY: each row is written by the one piece of work that has it.
            unsafe { core::ptr::copy_nonoverlapping(done.as_ptr(), to.0.add(c * cols), cols) };
        }
    });
    out
}

/// Nothing below nought: each number, or nought if it's less.
pub fn ramped(x: &mut [f32]) {
    for v in x.iter_mut() {
        if !(*v > 0.0) {
            *v = 0.0;
        }
    }
}

/// Two sheets added, number by number (as many as the shorter has).
pub fn added(x: &mut [f32], y: &[f32]) {
    for (a, b) in x.iter_mut().zip(y) {
        *a += *b;
    }
}

/// The natural logarithm of each number with `guard` added to it first.
pub fn logged(x: &mut [f32], guard: f32) {
    for v in x.iter_mut() {
        *v = real::logf(*v + guard);
    }
}

/// Each row's mean.
pub fn means(x: &[f32], rows: usize) -> Vec<f32> {
    if rows == 0 || x.len() % rows != 0 {
        return Vec::new();
    }
    let cols = x.len() / rows;
    (0..rows).map(|c| if cols == 0 { 0.0 } else { (x[c * cols..(c + 1) * cols].iter().map(|v| *v as f64).sum::<f64>() / cols as f64) as f32 }).collect()
}

/// Each row brought to a mean of nought and a spread of one (the spread as it's worked out
/// from a sample, with one less than how many under the line, and a hundred-thousandth added
/// so that a row that's all one number divides by something).
pub fn levelled(x: &mut [f32], rows: usize) {
    if rows == 0 || x.len() % rows != 0 {
        return;
    }
    let cols = x.len() / rows;
    for row in x.chunks_mut(cols.max(1)) {
        let mean = row.iter().map(|v| *v as f64).sum::<f64>() / cols.max(1) as f64;
        let squares = row.iter().map(|v| (*v as f64 - mean) * (*v as f64 - mean)).sum::<f64>();
        let spread = real::sqrt(squares / (cols as f64 - 1.0).max(1.0)) + 1e-5;
        for v in row.iter_mut() {
            *v = ((*v as f64 - mean) / spread) as f32;
        }
    }
}

/// Each number squashed to between nought and one: one over (one and e to the minus it).
pub fn squashed(x: &mut [f32]) {
    for v in x.iter_mut() {
        *v = 1.0 / (1.0 + real::expf(-*v));
    }
}

/// Each row times a number of its own.
pub fn scaled(x: &mut [f32], rows: usize, by: &[f32]) {
    if rows == 0 || x.len() % rows != 0 || by.len() != rows {
        return;
    }
    let cols = x.len() / rows;
    for (row, k) in x.chunks_mut(cols.max(1)).zip(by) {
        for v in row.iter_mut() {
            *v *= *k;
        }
    }
}

/// For each column, which row has the biggest number in it (from 0; the first, of equals).
pub fn highest(x: &[f32], rows: usize) -> Vec<u32> {
    if rows == 0 || x.len() % rows != 0 {
        return Vec::new();
    }
    let cols = x.len() / rows;
    let mut best = vec![0u32; cols];
    let mut most: Vec<f32> = x[..cols].to_vec();
    for c in 1..rows {
        for (t, v) in x[c * cols..(c + 1) * cols].iter().enumerate() {
            if *v > most[t] {
                most[t] = *v;
                best[t] = c as u32;
            }
        }
    }
    best
}

/// A sound's power spectra. The sound is whole numbers of 16 bits, taken as -1 to 1; each
/// sample has `lean` times the one before it taken off first (which lifts what's high in a
/// voice); then, every `hop` samples, as many samples as `window` has numbers, with that
/// sample in their middle (what would lie before the sound's start or past its end is the
/// sound turned back on itself there), are multiplied by the window and looked at for how
/// much of each pitch is in them. `window`'s length must be a power of two. What comes back
/// has half that many rows and one, the lowest pitch first, and a column for every hop.
pub fn spectra(sound: &[i16], window: &[f32], hop: usize, lean: f32) -> (Vec<f32>, usize) {
    let n = window.len();
    if n < 2 || !n.is_power_of_two() || hop == 0 || sound.len() <= n / 2 {
        return (Vec::new(), 0);
    }
    let len = sound.len();
    let leaned: Vec<f32> = (0..len).map(|i| sound[i] as f32 / 32768.0 - if i == 0 { 0.0 } else { lean * (sound[i - 1] as f32 / 32768.0) }).collect();
    // (The sample at a place that may lie before the start or past the end.)
    let at = |i: isize| -> f32 {
        let i = if i < 0 { -i } else if i >= len as isize { 2 * len as isize - 2 - i } else { i };
        leaned[i as usize]
    };
    let cols = len / hop + 1;
    let rows = n / 2 + 1;
    let mut out = vec![0f32; rows * cols];
    let fft = super::fft::Fft::new(n);
    let to = par::Shared(out.as_mut_ptr());
    let share = cols.div_ceil(par::threads().max(1) * 4).max(1);
    par::run(cols.div_ceil(share), &|g| {
        let to = &to;
        let (mut re, mut im) = (vec![0f32; n], vec![0f32; n]);
        for t in g * share..((g + 1) * share).min(cols) {
            let first = (t * hop) as isize - (n / 2) as isize;
            for j in 0..n {
                re[j] = at(first + j as isize) * window[j];
                im[j] = 0.0;
            }
            fft.run(&mut re, &mut im, false);
            for k in 0..rows {
                // SAFETY: each column is written by the one piece of work that has it.
                unsafe { *to.0.add(k * cols + t) = re[k] * re[k] + im[k] * im[k] };
            }
        }
    });
    (out, rows)
}
