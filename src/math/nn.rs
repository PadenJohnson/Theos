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

/// How many of a sheet's rows `across` goes over at a time: as many as, a block's columns
/// of each, stay in the memory nearest the processor (128 rows of 32 numbers are 16 KB: half
/// of what the smallest such memory holds, which leaves the table's row room beside them).
const NEAR: usize = 128;

/// How many multiplications a sum must be before it's shared out over the cores: a smaller
/// one a core does alone sooner than the others can be woken to help.
const SHARED_FROM: usize = 1 << 20;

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
    if cols == 1 {
        return across_one(&x[..rows * cols_in], cols_in, w, rows_out, bias);
    }
    let mut out = vec![0f32; rows_out * cols];
    if cols == 0 {
        return out;
    }
    let blocks = cols.div_ceil(BLOCK);
    let to = par::Shared(out.as_mut_ptr());
    let block = |b: usize| across_block(x, rows, cols_in, w, rows_out, bias, stride, b * BLOCK, BLOCK.min(cols - b * BLOCK), &to, cols);
    if rows * rows_out * cols < SHARED_FROM {
        (0..blocks).for_each(block);
    } else {
        par::run(blocks, &block);
    }
    out
}

/// One block of `across`: the `n` columns from `from` on (of those kept), written into the
/// answer at `out`, which has `cols` columns to a row.
///
/// The sheet's rows are gone over `NEAR` at a time: the block's columns of those rows are
/// copied side by side (four to a boundary of sixteen bytes, so that each four is one read:
/// `f4::Kept4`), where they stay in the memory nearest the processor while every row of the
/// table goes over them; the block's sums for each row of the table are kept from one
/// stretch of rows to the next. Each sum is still added up in the sheet's rows' order.
#[allow(clippy::too_many_arguments)]
fn across_block(x: &[f32], rows: usize, cols_in: usize, w: &[f32], rows_out: usize, bias: &[f32], stride: usize, from: usize, n: usize, out: &par::Shared<f32>, cols: usize) {
    const FOURS: usize = BLOCK / 4;
    let mut sums = vec![f4::Kept4([0.0; 4]); rows_out * FOURS];
    for (o, b) in bias.iter().enumerate() {
        sums[o * FOURS..(o + 1) * FOURS].iter_mut().for_each(|s| s.0 = [*b; 4]);
    }
    let mut near = vec![f4::Kept4([0.0; 4]); NEAR.min(rows) * FOURS];
    let mut first = 0;
    while first < rows {
        let many = NEAR.min(rows - first);
        for i in 0..many {
            let row = &x[(first + i) * cols_in..(first + i + 1) * cols_in];
            for t in 0..n {
                near[i * FOURS + t / 4].0[t % 4] = row[(from + t) * stride];
            }
        }
        for o in 0..rows_out {
            let weights = &w[o * rows + first..o * rows + first + many];
            let kept = &mut sums[o * FOURS..(o + 1) * FOURS];
            let mut running: [f4::F4; FOURS] = core::array::from_fn(|q| f4::load_kept(&kept[q]));
            for (weight, fours) in weights.iter().zip(near.chunks_exact(FOURS)) {
                let by = f4::splat(*weight);
                for (sum, four) in running.iter_mut().zip(fours) {
                    *sum = f4::madd(*sum, f4::load_kept(four), by);
                }
            }
            for (k, sum) in kept.iter_mut().zip(&running) {
                k.0 = f4::store(*sum);
            }
        }
        first += many;
    }
    for o in 0..rows_out {
        // SAFETY: each block writes its own columns of each row, inside the answer; a row's
        // sums lie one after another, four numbers to each `Kept4`.
        unsafe { core::ptr::copy_nonoverlapping(sums[o * FOURS..].as_ptr() as *const f32, out.0.add(o * cols + from), n) };
    }
}

/// `across` without a bias, every column, on this core alone, into `out` (as many rows as
/// the table has, as long as the sheet's).
fn across_here(x: &[f32], rows: usize, w: &[f32], rows_out: usize, out: &mut [f32]) {
    let cols = x.len() / rows;
    let to = par::Shared(out.as_mut_ptr());
    for b in 0..cols.div_ceil(BLOCK) {
        across_block(x, rows, cols, w, rows_out, &[], 1, b * BLOCK, BLOCK.min(cols - b * BLOCK), &to, cols);
    }
}

/// `across` for a sheet of one column (a network that writes a word at a time is this, over
/// and over): each row of the table against the column, four numbers at a time down the
/// table's row, the table's rows shared out over the cores. `x` has a row to each `step`
/// numbers (its first column is the one).
fn across_one(x: &[f32], step: usize, w: &[f32], rows_out: usize, bias: &[f32]) -> Vec<f32> {
    let rows = w.len() / rows_out.max(1);
    let fours = rows.div_ceil(4);
    // The column on boundaries of sixteen bytes, noughts after its end.
    let mut column = vec![f4::Kept4([0.0; 4]); fours];
    for i in 0..rows {
        column[i / 4].0[i % 4] = x[i * step];
    }
    let mut out = vec![0f32; rows_out];
    // (The table's rows are on such boundaries too where the table is and a row is whole
    // fours: then a row is read as it lies. Otherwise from anywhere, which the ARM kernel
    // does in pieces.)
    let kept = rows % 4 == 0 && (w.as_ptr() as usize) % 16 == 0;
    let share = if rows * rows_out < SHARED_FROM { rows_out } else { rows_out.div_ceil(par::threads().max(1)).max(1) };
    let to = par::Shared(out.as_mut_ptr());
    let column = &column;
    par::run(rows_out.div_ceil(share), &|g| {
        let to = &to;
        for o in g * share..((g + 1) * share).min(rows_out) {
            let row = &w[o * rows..(o + 1) * rows];
            let mut sums = [f4::splat(0.0); 4];
            if kept {
                // SAFETY: the row starts on a boundary of sixteen bytes and is `fours` fours long.
                let row = unsafe { core::slice::from_raw_parts(row.as_ptr() as *const f4::Kept4, fours) };
                for (a, b) in row.chunks(4).zip(column.chunks(4)) {
                    for (k, (p, q)) in a.iter().zip(b).enumerate() {
                        sums[k] = f4::madd(sums[k], f4::load_kept(p), f4::load_kept(q));
                    }
                }
            } else {
                for i in 0..rows / 4 {
                    sums[i % 4] = f4::madd(sums[i % 4], f4::load(row, i * 4), f4::load_kept(&column[i]));
                }
            }
            let parts = [f4::store(sums[0]), f4::store(sums[1]), f4::store(sums[2]), f4::store(sums[3])];
            let mut sum: f32 = parts.iter().map(|p| p[0] + p[1] + p[2] + p[3]).sum();
            if !kept {
                for i in rows / 4 * 4..rows {
                    sum += row[i] * column[i / 4].0[i % 4];
                }
            }
            // SAFETY: each row of the answer is written by the one piece of work that has it.
            unsafe { *to.0.add(o) = sum + if bias.is_empty() { 0.0 } else { bias[o] } };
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

// ---- for networks that attend (a second kind: they read a sound whole and write its words) ---

/// A sound's samples (whole numbers of 16 bits) as a sheet of one row, from -1 to 1.
pub fn sound_row(sound: &[i16]) -> Vec<f32> {
    sound.iter().map(|s| *s as f32 / 32768.0).collect()
}

/// Stretches of every row laid side by side, for a table to go across (which makes a
/// convolution of any shape of it): for each place `t` (every `stride`th, as many as fit
/// whole), the `taps` numbers of each row from there on. What comes back has a row for each
/// row and tap: row `i * taps + j` holds `x[i][t * stride + j]`.
pub fn unfolded(x: &[f32], rows: usize, taps: usize, stride: usize) -> Vec<f32> {
    if rows == 0 || taps == 0 || x.len() % rows != 0 {
        return Vec::new();
    }
    let stride = stride.max(1);
    let cols_in = x.len() / rows;
    if cols_in < taps {
        return Vec::new();
    }
    let cols = (cols_in - taps) / stride + 1;
    let mut out = vec![0f32; rows * taps * cols];
    let to = par::Shared(out.as_mut_ptr());
    let share = rows.div_ceil(par::threads().max(1) * 4).max(1);
    par::run(rows.div_ceil(share), &|g| {
        let to = &to;
        for i in g * share..((g + 1) * share).min(rows) {
            let row = &x[i * cols_in..(i + 1) * cols_in];
            for j in 0..taps {
                // SAFETY: each row's stretch of the answer is written by the one piece of work
                // that has the row.
                let line = unsafe { core::slice::from_raw_parts_mut(to.0.add((i * taps + j) * cols), cols) };
                for (t, v) in line.iter_mut().enumerate() {
                    *v = row[t * stride + j];
                }
            }
        }
    });
    out
}

/// One thing done to every number, shared out over the cores where there are many.
fn each(x: &mut [f32], f: &(dyn Fn(f32) -> f32 + Sync)) {
    let n = x.len();
    if n < 8192 {
        for v in x.iter_mut() {
            *v = f(*v);
        }
        return;
    }
    let share = n.div_ceil(par::threads().max(1) * 4);
    let to = par::Shared(x.as_mut_ptr());
    par::run(n.div_ceil(share), &|g| {
        let to = &to;
        let from = g * share;
        // SAFETY: each piece of work has a stretch of the numbers of its own.
        let part = unsafe { core::slice::from_raw_parts_mut(to.0.add(from), share.min(n - from)) };
        for v in part.iter_mut() {
            *v = f(*v);
        }
    });
}

/// Each number bent to between -1 and 1 (its hyperbolic tangent).
pub fn bent(x: &mut [f32]) {
    each(x, &|v| real::tanhf(v));
}

/// Each number eased past nought: itself times how much of a bell curve lies below it (the
/// "GELU": about nought for one well below nought, about itself for one well above).
pub fn eased(x: &mut [f32]) {
    each(x, &|v| 0.5 * v * (1.0 + real::erff(v * core::f32::consts::FRAC_1_SQRT_2)));
}

/// Each number times itself squashed to between nought and one (the "SiLU").
pub fn swished(x: &mut [f32]) {
    each(x, &|v| v / (1.0 + real::expf(-v)));
}

/// The whole sheet brought to a mean of nought and a spread of one (the spread as it is of
/// all its numbers, a hundred-thousandth added under the root).
pub fn evened(x: &mut [f32]) {
    if x.is_empty() {
        return;
    }
    let n = x.len() as f64;
    let mean = x.iter().map(|v| *v as f64).sum::<f64>() / n;
    let spread = real::sqrt(x.iter().map(|v| (*v as f64 - mean) * (*v as f64 - mean)).sum::<f64>() / n + 1e-5);
    let (mean, by) = (mean as f32, (1.0 / spread) as f32);
    each(x, &|v| (v - mean) * by);
}

/// Each column brought to a mean of nought and a spread of one, likewise (each moment's
/// numbers among themselves).
pub fn column_levelled(x: &mut [f32], rows: usize) {
    if rows == 0 || x.len() % rows != 0 || x.is_empty() {
        return;
    }
    let cols = x.len() / rows;
    let mut means = vec![0f64; cols];
    for row in x.chunks(cols) {
        for (m, v) in means.iter_mut().zip(row) {
            *m += *v as f64;
        }
    }
    means.iter_mut().for_each(|m| *m /= rows as f64);
    let mut spreads = vec![0f64; cols];
    for row in x.chunks(cols) {
        for ((s, m), v) in spreads.iter_mut().zip(&means).zip(row) {
            *s += (*v as f64 - m) * (*v as f64 - m);
        }
    }
    let by: Vec<f32> = spreads.iter().map(|s| (1.0 / real::sqrt(s / rows as f64 + 1e-5)) as f32).collect();
    let means: Vec<f32> = means.iter().map(|m| *m as f32).collect();
    for row in x.chunks_mut(cols) {
        for ((v, m), k) in row.iter_mut().zip(&means).zip(&by) {
            *v = (*v - m) * k;
        }
    }
}

/// Each row plus a number of its own.
pub fn shifted(x: &mut [f32], rows: usize, by: &[f32]) {
    if rows == 0 || x.len() % rows != 0 || by.len() != rows {
        return;
    }
    let cols = x.len() / rows;
    for (row, k) in x.chunks_mut(cols.max(1)).zip(by) {
        for v in row.iter_mut() {
            *v += *k;
        }
    }
}

/// Two sheets multiplied, number by number (as many as the shorter has).
pub fn multiplied(x: &mut [f32], y: &[f32]) {
    for (a, b) in x.iter_mut().zip(y) {
        *a *= *b;
    }
}

/// Where a column stands, turned into its numbers (rotary positions): the rows are heads of
/// `per_head` rows each; in each head the first `rotary` rows go in pairs, and each pair of
/// a column is turned through an angle: the column's place (counted from `first`) times the
/// pair's own rate, which falls from 1 for the first pair towards 1 over `theta`.
pub fn turned(x: &mut [f32], rows: usize, per_head: usize, rotary: usize, theta: f32, first: usize) {
    if rows == 0 || per_head == 0 || x.len() % rows != 0 || rows % per_head != 0 || rotary > per_head || rotary % 2 != 0 {
        return;
    }
    let cols = x.len() / rows;
    let pairs = rotary / 2;
    let mut turns = vec![(0f32, 0f32); pairs * cols];
    for p in 0..pairs {
        let rate = 1.0 / real::powf(theta, (2 * p) as f32 / rotary as f32);
        for t in 0..cols {
            let angle = (first + t) as f32 * rate;
            turns[p * cols + t] = (real::cosf(angle), real::sinf(angle));
        }
    }
    for head in x.chunks_mut(per_head * cols) {
        for p in 0..pairs {
            let (a, b) = head[2 * p * cols..(2 * p + 2) * cols].split_at_mut(cols);
            for ((a, b), (c, s)) in a.iter_mut().zip(b.iter_mut()).zip(&turns[p * cols..(p + 1) * cols]) {
                let (was_a, was_b) = (*a, *b);
                *a = was_a * c - was_b * s;
                *b = was_b * c + was_a * s;
            }
        }
    }
}

/// e to a number that's nought or less, to a few parts in ten million: what shares of one
/// are made with (nothing there turns on the last bit, which `real::expf` gives, slower).
/// The same bits on every processor: only sums and products, none of them fused.
fn exp_down(x: f32) -> f32 {
    if !(x > -87.0) {
        return 0.0;
    }
    // How many times two goes into it (to the nearest), and what's left over: e to that by
    // its series, which at a third either side of nought is good to the seventh power.
    let k = (x * core::f32::consts::LOG2_E - 0.5) as i32;
    let r = x - k as f32 * 0.693_359_4 - k as f32 * -2.121_944_4e-4;
    let p = 1.0 + r * (1.0 + r * (0.5 + r * (1.0 / 6.0 + r * (1.0 / 24.0 + r * (1.0 / 120.0 + r * (1.0 / 720.0))))));
    f32::from_bits(((k + 127) as u32) << 23) * p
}

/// A row of matches made shares of one: e to each (less the biggest), over the sum of them.
fn shared_out(row: &mut [f32]) {
    let most = row.iter().fold(f32::NEG_INFINITY, |m, v| m.max(*v));
    let mut sum = 0f32;
    for v in row.iter_mut() {
        *v = exp_down(*v - most);
        sum += *v;
    }
    let by = 1.0 / sum;
    row.iter_mut().for_each(|v| *v *= by);
}

/// One head of `attended` (`q` has `per` rows of `asked` numbers, `k` and `v` `per` rows of
/// `there`; `out` is as `q`), where many columns ask: 32 of them at a time. Their numbers
/// are a table that goes across `k` (a row of matches for each); the rows are made shares of
/// one and laid the other way, a row for each of `k`'s columns; and `v` goes across those.
fn attend_many(q: &[f32], k: &[f32], v: &[f32], per: usize, asked: usize, there: usize, out: &mut [f32]) {
    let scale = 1.0 / real::sqrtf(per as f32);
    let mut table = vec![0f32; BLOCK * per];
    let mut matches = vec![0f32; BLOCK * there];
    let mut shares = vec![0f32; there * BLOCK];
    let mut answers = vec![0f32; per * BLOCK];
    let mut from = 0;
    while from < asked {
        let n = BLOCK.min(asked - from);
        for d in 0..per {
            for t in 0..n {
                table[t * per + d] = q[d * asked + from + t] * scale;
            }
        }
        across_here(k, per, &table[..n * per], n, &mut matches[..n * there]);
        for (t, row) in matches[..n * there].chunks_mut(there).enumerate() {
            shared_out(row);
            for (c, share) in row.iter().enumerate() {
                shares[c * n + t] = *share;
            }
        }
        across_here(&shares[..there * n], there, v, per, &mut answers[..per * n]);
        for d in 0..per {
            out[d * asked + from..d * asked + from + n].copy_from_slice(&answers[d * n..(d + 1) * n]);
        }
        from += n;
    }
}

/// One head of `attended` where one column asks, or a few (a network that writes a piece at
/// a time asks so, over and over): each straight down `k`'s rows and `v`'s as they lie,
/// with nothing copied.
fn attend_few(q: &[f32], k: &[f32], v: &[f32], per: usize, asked: usize, there: usize, out: &mut [f32]) {
    let scale = 1.0 / real::sqrtf(per as f32);
    let whole = there / 4 * 4;
    let mut matches = vec![0f32; there];
    for t in 0..asked {
        matches.iter_mut().for_each(|m| *m = 0.0);
        for d in 0..per {
            let (row, by) = (&k[d * there..(d + 1) * there], q[d * asked + t] * scale);
            let four = f4::splat(by);
            let mut c = 0;
            while c < whole {
                let sum = f4::madd(f4::load(&matches, c), f4::load(row, c), four);
                matches[c..c + 4].copy_from_slice(&f4::store(sum));
                c += 4;
            }
            for c in whole..there {
                matches[c] += row[c] * by;
            }
        }
        shared_out(&mut matches);
        for d in 0..per {
            let row = &v[d * there..(d + 1) * there];
            let mut sums = [f4::splat(0.0); 4];
            let mut c = 0;
            while c + 16 <= there {
                for (j, sum) in sums.iter_mut().enumerate() {
                    *sum = f4::madd(*sum, f4::load(&matches, c + j * 4), f4::load(row, c + j * 4));
                }
                c += 16;
            }
            let parts = f4::store(f4::add(f4::add(sums[0], sums[1]), f4::add(sums[2], sums[3])));
            let mut sum = parts[0] + parts[1] + parts[2] + parts[3];
            for c in c..there {
                sum += matches[c] * row[c];
            }
            out[d * asked + t] = sum;
        }
    }
}

/// Attention: every column of `q` answered with a mix of `v`'s columns, by how well it
/// matches `k`'s. The rows are `heads` groups of as many as each other, each by itself: a
/// column of `q` is matched against every column of `k` (the sum of their products down the
/// group's rows, over the root of how many rows a group has), the matches along `k` are made
/// shares of one (e to each, over the sum of them), and that much of each of `v`'s columns is
/// added up. `k` and `v` are as long as each other; what comes back is as long as `q`.
pub fn attended(q: &[f32], k: &[f32], v: &[f32], rows: usize, heads: usize) -> Vec<f32> {
    if rows == 0 || heads == 0 || rows % heads != 0 || q.len() % rows != 0 || k.len() % rows != 0 || k.len() != v.len() || q.is_empty() || k.is_empty() {
        return Vec::new();
    }
    let per = rows / heads;
    let (asked, there) = (q.len() / rows, k.len() / rows);
    let mut out = vec![0f32; rows * asked];
    let to = par::Shared(out.as_mut_ptr());
    let head = |h: usize| {
        let to = &to;
        // SAFETY: each head's rows of the answer are written by the one piece of work that
        // has the head.
        let answer = unsafe { core::slice::from_raw_parts_mut(to.0.add(h * per * asked), per * asked) };
        let (q, k, v) = (&q[h * per * asked..(h + 1) * per * asked], &k[h * per * there..(h + 1) * per * there], &v[h * per * there..(h + 1) * per * there]);
        if asked < 4 {
            attend_few(q, k, v, per, asked, there, answer);
        } else {
            attend_many(q, k, v, per, asked, there, answer);
        }
    };
    if 2 * rows * asked * there < SHARED_FROM {
        (0..heads).for_each(head);
    } else {
        par::run(heads, &head);
    }
    out
}

/// A sheet with one more column at its end (an empty sheet: the column alone).
pub fn with_column(x: &[f32], rows: usize, column: &[f32]) -> Vec<f32> {
    if rows == 0 || column.len() != rows || x.len() % rows != 0 {
        return Vec::new();
    }
    let cols = x.len() / rows;
    let mut out = Vec::with_capacity(rows * (cols + 1));
    for (r, last) in column.iter().enumerate() {
        out.extend_from_slice(&x[r * cols..(r + 1) * cols]);
        out.push(*last);
    }
    out
}

