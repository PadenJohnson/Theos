//! Listening (`src/parts/listen.bravo`, on the maths core's `nn` sums through Bravo's `nets`
//! words). First the sums by themselves, on sheets made up at random, held to the same sums
//! done one number at a time. Then, where this computer has the network's file and speech to
//! try it on (`LISTEN_MODEL`, by default `~/.cache/theos-listen/models/english.listen`;
//! `LISTEN_SPEECH`, by default LibriSpeech's test-clean in `~/.cache/theos-listen/speech`),
//! what the part hears in every so-manieth utterance, held to what was said (the words wrong
//! in a hundred) and, where `~/.cache/theos-listen/ref-words.txt` has them, to what the same
//! network worked out plainly hears (`tools/listentest/ref.py --words`).
//!
//! And the second kind of network (`src/parts/listen_writer.bravo`: one that writes its
//! words, capitals and marks and all), where this computer has its file (`LISTEN_WRITER`, by
//! default `~/.cache/theos-listen/models/english-2.listen`): the same utterances, held to
//! what was said and to what the same network worked out plainly writes
//! (`~/.cache/theos-listen/ref-words-2.txt`, from `tools/listentest/ref2.py --words`); with
//! the first kind's file here too, the two listen together as Theos does, and sounds with no
//! speech in them must come out as nothing.

use std::path::{Path, PathBuf};

use crate::host_parts::{ask_values, Value};
use crate::six::Dice;
use crate::Score;
use bravotest::bravo::kit::nets;

fn sheet(v: &[f32]) -> Value {
    Value::of_bytes(v.iter().flat_map(|n| n.to_le_bytes()).collect())
}

fn numbers(v: &Value) -> Vec<f32> {
    match v {
        Value::Bytes(b) => b.0.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
        _ => Vec::new(),
    }
}

fn whole(n: usize) -> Value {
    Value::Whole(n as i64)
}

/// Numbers at random from -1 to 1.
fn random(d: &mut Dice, n: usize) -> Vec<f32> {
    (0..n).map(|_| (d.below(20001) as f32 - 10000.0) / 10000.0).collect()
}

/// Are two rows of numbers the same, give or take what adding in another order changes?
fn near(what: &str, got: &[f32], want: &[f32], by: f32) -> Result<(), String> {
    if got.len() != want.len() {
        return Err(format!("{}: {} numbers where {} were wanted", what, got.len(), want.len()));
    }
    for (k, (g, w)) in got.iter().zip(want).enumerate() {
        if !((g - w).abs() <= by * (1.0 + w.abs())) {
            return Err(format!("{}: number {} is {} where {} was wanted", what, k, g, w));
        }
    }
    Ok(())
}

/// The sums, on sheets made up at random: each held to the same done a number at a time.
fn sums() -> Result<usize, String> {
    let mut d = Dice(0x5ee7_0001);
    let mut tried = 0;
    let said = |function: &str, args: &[Value]| nets(function, args).map_err(|e| format!("{}: {}", function, e));
    for round in 0..60 {
        // A table across the rows of every column, with and without a bias, at every stride.
        let (rows, cols, rows_out, stride) = (1 + d.below(9) as usize, 1 + d.below(90) as usize, 1 + d.below(7) as usize, 1 + d.below(3) as usize);
        let (x, w) = (random(&mut d, rows * cols), random(&mut d, rows_out * rows));
        let bias = if round % 2 == 0 { random(&mut d, rows_out) } else { Vec::new() };
        let cols_out = (cols - 1) / stride + 1;
        let mut want = vec![0f32; rows_out * cols_out];
        for o in 0..rows_out {
            for t in 0..cols_out {
                want[o * cols_out + t] = (0..rows).map(|i| w[o * rows + i] * x[i * cols + t * stride]).sum::<f32>() + bias.get(o).copied().unwrap_or(0.0);
            }
        }
        let got = said("across", &[sheet(&x), whole(rows), sheet(&w), whole(rows_out), sheet(&bias), whole(stride)])?;
        near(&format!("across ({} rows of {} to {} rows, every {})", rows, cols, rows_out, stride), &numbers(&got), &want, 1e-4)?;
        // Taps along every row, of every length, at stride 1 and 2.
        let (rows, cols, each, stride) = (1 + d.below(8) as usize, 1 + d.below(120) as usize, 1 + 2 * d.below(21) as usize, 1 + d.below(2) as usize);
        let (x, taps) = (random(&mut d, rows * cols), random(&mut d, rows * each));
        let cols_out = (cols - 1) / stride + 1;
        let before = (each - 1) / 2;
        let mut want = vec![0f32; rows * cols_out];
        for c in 0..rows {
            for t in 0..cols_out {
                want[c * cols_out + t] = (0..each).map(|j| (t * stride + j).checked_sub(before).filter(|at| *at < cols).map_or(0.0, |at| taps[c * each + j] * x[c * cols + at])).sum();
            }
        }
        let got = said("along", &[sheet(&x), whole(rows), sheet(&taps), whole(each), whole(stride)])?;
        near(&format!("along ({} rows of {}, {} taps, every {})", rows, cols, each, stride), &numbers(&got), &want, 1e-4)?;
        // The small ones.
        let (rows, cols) = (1 + d.below(6) as usize, 2 + d.below(40) as usize);
        let (x, y) = (random(&mut d, rows * cols), random(&mut d, rows * cols));
        near("ramped", &numbers(&said("ramped", &[sheet(&x)])?), &x.iter().map(|v| v.max(0.0)).collect::<Vec<_>>(), 0.0)?;
        near("summed", &numbers(&said("summed", &[sheet(&x), sheet(&y)])?), &x.iter().zip(&y).map(|(a, b)| a + b).collect::<Vec<_>>(), 0.0)?;
        near("logged", &numbers(&said("logged", &[sheet(&x.iter().map(|v| v.abs()).collect::<Vec<_>>()), Value::Number(0.5)])?), &x.iter().map(|v| (v.abs() + 0.5).ln()).collect::<Vec<_>>(), 1e-6)?;
        near("squashed", &numbers(&said("squashed", &[sheet(&x)])?), &x.iter().map(|v| 1.0 / (1.0 + (-v).exp())).collect::<Vec<_>>(), 1e-6)?;
        let means: Vec<f32> = (0..rows).map(|c| x[c * cols..(c + 1) * cols].iter().sum::<f32>() / cols as f32).collect();
        near("row_means", &numbers(&said("row_means", &[sheet(&x), whole(rows)])?), &means, 1e-5)?;
        let by = random(&mut d, rows);
        near("row_scaled", &numbers(&said("row_scaled", &[sheet(&x), whole(rows), sheet(&by)])?), &(0..rows * cols).map(|k| x[k] * by[k / cols]).collect::<Vec<_>>(), 0.0)?;
        let mut level = x.clone();
        for c in 0..rows {
            let row = &mut level[c * cols..(c + 1) * cols];
            let mean = row.iter().map(|v| *v as f64).sum::<f64>() / cols as f64;
            let spread = (row.iter().map(|v| (*v as f64 - mean).powi(2)).sum::<f64>() / (cols as f64 - 1.0)).sqrt() + 1e-5;
            row.iter_mut().for_each(|v| *v = ((*v as f64 - mean) / spread) as f32);
        }
        near("levelled", &numbers(&said("levelled", &[sheet(&x), whole(rows)])?), &level, 1e-5)?;
        let best: Vec<i64> = (0..cols).map(|t| (0..rows).fold(0, |b, c| if x[c * cols + t] > x[b * cols + t] { c } else { b }) as i64).collect();
        match said("highest_rows", &[sheet(&x), whole(rows)])? {
            Value::List(items) if items.iter().map(|v| v.whole()).collect::<Vec<_>>() == best => {}
            _ => return Err(String::from("highest_rows: not the rows with the biggest numbers")),
        }
        // Numbers of two bytes made four, and a list of numbers a sheet and back.
        let halves: Vec<u8> = x.iter().flat_map(|v| bravotest::math::half::to_f16(*v).to_le_bytes()).collect();
        near("wider", &numbers(&said("wider", &[Value::of_bytes(halves)])?), &x, 1e-3)?;
        let list = Value::of_items(x.iter().map(|v| Value::Number(*v as f64)).collect());
        match said("numbers_of", &[said("sheet_of", &[list])?])? {
            Value::List(items) if items.iter().zip(&x).all(|(a, b)| matches!(a, Value::Number(n) if *n as f32 == *b)) && items.len() == x.len() => {}
            _ => return Err(String::from("sheet_of, numbers_of: not the numbers that went in")),
        }
        tried += 12;
        tried += attending_sums(&mut d, round)?;
    }
    // A table across one column, big enough to be shared out over the cores.
    {
        let (rows, rows_out) = (288usize, 300usize);
        let (x, w, bias) = (random(&mut d, rows), random(&mut d, rows_out * rows), random(&mut d, rows_out));
        let want: Vec<f32> = (0..rows_out).map(|o| (0..rows).map(|i| w[o * rows + i] * x[i]).sum::<f32>() + bias[o]).collect();
        near("across (a column through a big table)", &numbers(&said("across", &[sheet(&x), whole(rows), sheet(&w), whole(rows_out), sheet(&bias), whole(1)])?), &want, 1e-4)?;
        tried += 1;
    }
    // A sound's power spectra, held to every pitch worked out by itself.
    for (n, hop, len) in [(16usize, 4usize, 100usize), (64, 16, 500), (32, 10, 333), (128, 50, 900)] {
        let sound: Vec<i16> = (0..len).map(|_| (d.below(40001) as i32 - 20000) as i16).collect();
        let window = random(&mut d, n);
        let lean = 0.97f32;
        let leaned: Vec<f64> = (0..len).map(|i| sound[i] as f64 / 32768.0 - if i == 0 { 0.0 } else { lean as f64 * (sound[i - 1] as f64 / 32768.0) }).collect();
        let at = |i: isize| leaned[(if i < 0 { -i } else if i >= len as isize { 2 * len as isize - 2 - i } else { i }) as usize];
        let (cols, rows) = (len / hop + 1, n / 2 + 1);
        let mut want = vec![0f32; rows * cols];
        for t in 0..cols {
            for k in 0..rows {
                let (mut re, mut im) = (0f64, 0f64);
                for j in 0..n {
                    let v = at((t * hop) as isize - (n / 2) as isize + j as isize) * window[j] as f64;
                    let a = -2.0 * std::f64::consts::PI * (j * k) as f64 / n as f64;
                    re += v * a.cos();
                    im += v * a.sin();
                }
                want[k * cols + t] = (re * re + im * im) as f32;
            }
        }
        let bytes: Vec<u8> = sound.iter().flat_map(|s| s.to_le_bytes()).collect();
        let got = said("spectra", &[Value::of_bytes(bytes), sheet(&window), whole(hop), Value::Number(lean as f64)])?;
        near(&format!("spectra ({} samples, a window of {}, every {})", len, n, hop), &numbers(&got), &want, 2e-3)?;
        tried += 1;
    }
    // What doesn't fit gives an empty sheet, and never stops anything.
    for (function, args) in [
        ("across", vec![sheet(&[1.0; 6]), whole(4), sheet(&[1.0; 8]), whole(2), sheet(&[]), whole(1)]),
        ("across", vec![sheet(&[1.0; 6]), whole(3), sheet(&[1.0; 7]), whole(2), sheet(&[]), whole(1)]),
        ("along", vec![sheet(&[1.0; 6]), whole(3), sheet(&[1.0; 7]), whole(2), whole(1)]),
        ("along", vec![sheet(&[1.0; 6]), whole(0), sheet(&[]), whole(0), whole(0)]),
        ("spectra", vec![Value::of_bytes(vec![0; 40]), sheet(&[1.0; 48]), whole(4), Value::Number(0.0)]),
        ("spectra", vec![Value::of_bytes(vec![0; 8]), sheet(&[1.0; 64]), whole(4), Value::Number(0.0)]),
        ("unfolded", vec![sheet(&[1.0; 6]), whole(2), whole(5), whole(1)]),
        ("unfolded", vec![sheet(&[1.0; 7]), whole(2), whole(1), whole(1)]),
        ("attended", vec![sheet(&[1.0; 6]), sheet(&[1.0; 8]), sheet(&[1.0; 8]), whole(4), whole(2)]),
        ("attended", vec![sheet(&[1.0; 8]), sheet(&[1.0; 8]), sheet(&[1.0; 12]), whole(4), whole(2)]),
        ("attended", vec![sheet(&[1.0; 8]), sheet(&[1.0; 8]), sheet(&[1.0; 8]), whole(4), whole(3)]),
        ("with_column", vec![sheet(&[1.0; 6]), whole(3), sheet(&[1.0; 2])]),
        ("sound_row", vec![Value::of_bytes(Vec::new())]),
    ] {
        if !numbers(&said(function, &args)?).is_empty() {
            return Err(format!("{}: something came of what doesn't fit", function));
        }
        tried += 1;
    }
    Ok(tried)
}

/// The error function by its series: good to far more than a number of four bytes needs,
/// up to 4 either side of nought.
fn erf(x: f64) -> f64 {
    let (mut sum, mut term) = (x, x);
    for n in 1..200 {
        term *= -x * x / n as f64;
        sum += term / (2 * n + 1) as f64;
    }
    sum * 2.0 / std::f64::consts::PI.sqrt()
}

/// The sums of networks that attend, on sheets made up at random, each held to the same
/// done a number at a time: how many were tried.
fn attending_sums(d: &mut Dice, round: usize) -> Result<usize, String> {
    let said = |function: &str, args: &[Value]| nets(function, args).map_err(|e| format!("{}: {}", function, e));
    // A table across a sheet of one column, and across a sheet thinned to one.
    let (rows, rows_out) = (1 + d.below(70) as usize, 1 + d.below(40) as usize);
    let (x, w) = (random(d, rows), random(d, rows_out * rows));
    let bias = if round % 2 == 0 { Vec::new() } else { random(d, rows_out) };
    let want: Vec<f32> = (0..rows_out).map(|o| (0..rows).map(|i| w[o * rows + i] * x[i]).sum::<f32>() + bias.get(o).copied().unwrap_or(0.0)).collect();
    near(&format!("across (a column of {} to {} rows)", rows, rows_out), &numbers(&said("across", &[sheet(&x), whole(rows), sheet(&w), whole(rows_out), sheet(&bias), whole(1)])?), &want, 1e-4)?;
    let cols = 2 + d.below(6) as usize;
    let x = random(d, rows * cols);
    let want: Vec<f32> = (0..rows_out).map(|o| (0..rows).map(|i| w[o * rows + i] * x[i * cols]).sum::<f32>() + bias.get(o).copied().unwrap_or(0.0)).collect();
    near(&format!("across ({} rows of {} thinned to one column)", rows, cols), &numbers(&said("across", &[sheet(&x), whole(rows), sheet(&w), whole(rows_out), sheet(&bias), whole(cols + d.below(3) as usize)])?), &want, 1e-4)?;
    // A sound as a sheet of one row.
    let sound: Vec<i16> = (0..40).map(|_| (d.below(65536) as i32 - 32768) as i16).collect();
    near("sound_row", &numbers(&said("sound_row", &[Value::of_bytes(sound.iter().flat_map(|s| s.to_le_bytes()).collect())])?), &sound.iter().map(|s| *s as f32 / 32768.0).collect::<Vec<_>>(), 0.0)?;
    // Stretches of every row side by side.
    let (rows, cols, taps, stride) = (1 + d.below(5) as usize, 1 + d.below(60) as usize, 1 + d.below(9) as usize, 1 + d.below(4) as usize);
    let x = random(d, rows * cols);
    let mut want = Vec::new();
    if cols >= taps {
        let cols_out = (cols - taps) / stride + 1;
        want = vec![0f32; rows * taps * cols_out];
        for i in 0..rows {
            for j in 0..taps {
                for t in 0..cols_out {
                    want[(i * taps + j) * cols_out + t] = x[i * cols + t * stride + j];
                }
            }
        }
    }
    near(&format!("unfolded ({} rows of {}, {} at a time, every {})", rows, cols, taps, stride), &numbers(&said("unfolded", &[sheet(&x), whole(rows), whole(taps), whole(stride)])?), &want, 0.0)?;
    // Things done to every number (numbers up to 4 either side of nought).
    let (rows, cols) = (1 + d.below(6) as usize, 2 + d.below(40) as usize);
    let (x, y) = (random(d, rows * cols), random(d, rows * cols));
    let wide: Vec<f32> = x.iter().map(|v| v * 4.0).collect();
    near("bent", &numbers(&said("bent", &[sheet(&wide)])?), &wide.iter().map(|v| (*v as f64).tanh() as f32).collect::<Vec<_>>(), 1e-6)?;
    near("eased", &numbers(&said("eased", &[sheet(&wide)])?), &wide.iter().map(|v| (0.5 * *v as f64 * (1.0 + erf(*v as f64 / std::f64::consts::SQRT_2))) as f32).collect::<Vec<_>>(), 1e-6)?;
    near("swished", &numbers(&said("swished", &[sheet(&wide)])?), &wide.iter().map(|v| (*v as f64 / (1.0 + (-*v as f64).exp())) as f32).collect::<Vec<_>>(), 1e-6)?;
    near("multiplied", &numbers(&said("multiplied", &[sheet(&x), sheet(&y)])?), &x.iter().zip(&y).map(|(a, b)| a * b).collect::<Vec<_>>(), 0.0)?;
    let by = random(d, rows);
    near("row_shifted", &numbers(&said("row_shifted", &[sheet(&x), whole(rows), sheet(&by)])?), &(0..rows * cols).map(|k| x[k] + by[k / cols]).collect::<Vec<_>>(), 0.0)?;
    // A sheet brought level whole, and column by column.
    let mean = x.iter().map(|v| *v as f64).sum::<f64>() / x.len() as f64;
    let spread = (x.iter().map(|v| (*v as f64 - mean).powi(2)).sum::<f64>() / x.len() as f64 + 1e-5).sqrt();
    near("evened", &numbers(&said("evened", &[sheet(&x)])?), &x.iter().map(|v| ((*v as f64 - mean) / spread) as f32).collect::<Vec<_>>(), 1e-5)?;
    let mut level = x.clone();
    for t in 0..cols {
        let mean = (0..rows).map(|c| x[c * cols + t] as f64).sum::<f64>() / rows as f64;
        let spread = ((0..rows).map(|c| (x[c * cols + t] as f64 - mean).powi(2)).sum::<f64>() / rows as f64 + 1e-5).sqrt();
        for c in 0..rows {
            level[c * cols + t] = ((x[c * cols + t] as f64 - mean) / spread) as f32;
        }
    }
    near("column_levelled", &numbers(&said("column_levelled", &[sheet(&x), whole(rows)])?), &level, 1e-5)?;
    // A column put at a sheet's end, and at the end of none.
    let column = random(d, rows);
    let mut want = Vec::new();
    for r in 0..rows {
        want.extend_from_slice(&x[r * cols..(r + 1) * cols]);
        want.push(column[r]);
    }
    near("with_column", &numbers(&said("with_column", &[sheet(&x), whole(rows), sheet(&column)])?), &want, 0.0)?;
    near("with_column (to an empty sheet)", &numbers(&said("with_column", &[sheet(&[]), whole(rows), sheet(&column)])?), &column, 0.0)?;
    // Where a column stands turned into its numbers.
    let (heads, per_head, cols, first) = (1 + d.below(3) as usize, 2 * (1 + d.below(5) as usize), 1 + d.below(30) as usize, d.below(400) as usize);
    let rotary = 2 * d.below(per_head as u64 / 2 + 1) as usize;
    let (rows, theta) = (heads * per_head, 10000.0f32);
    let x = random(d, rows * cols);
    let mut want = x.clone();
    for h in 0..heads {
        for p in 0..rotary / 2 {
            let rate = 1.0 / theta.powf((2 * p) as f32 / rotary as f32);
            for t in 0..cols {
                let angle = ((first + t) as f32 * rate) as f64;
                let (at_a, at_b) = ((h * per_head + 2 * p) * cols + t, (h * per_head + 2 * p + 1) * cols + t);
                let (a, b) = (x[at_a] as f64, x[at_b] as f64);
                want[at_a] = (a * angle.cos() - b * angle.sin()) as f32;
                want[at_b] = (b * angle.cos() + a * angle.sin()) as f32;
            }
        }
    }
    let got = said("turned", &[sheet(&x), whole(rows), whole(per_head), whole(rotary), Value::Number(theta as f64), whole(first)])?;
    near(&format!("turned ({} heads of {} rows, {} of them turned, {} columns from {})", heads, per_head, rotary, cols, first), &numbers(&got), &want, 1e-4)?;
    // (What doesn't fit is left as it was: an odd number of rows to turn.)
    near("turned (what doesn't fit)", &numbers(&said("turned", &[sheet(&x), whole(rows), whole(per_head), whole(1), Value::Number(theta as f64), whole(0)])?), &x, 0.0)?;
    // Attention: each column of what's asked answered with a mix of the answers.
    let (heads, per, asked, there) = (1 + d.below(3) as usize, 1 + d.below(6) as usize, 1 + d.below(12) as usize, 1 + d.below(40) as usize);
    let rows = heads * per;
    let scaled = |v: Vec<f32>| v.into_iter().map(|n| n * 3.0).collect::<Vec<f32>>();
    let (q, k, v) = (scaled(random(d, rows * asked)), scaled(random(d, rows * there)), random(d, rows * there));
    let mut want = vec![0f32; rows * asked];
    for h in 0..heads {
        for t in 0..asked {
            let matches: Vec<f64> = (0..there).map(|c| (0..per).map(|r| q[(h * per + r) * asked + t] as f64 * k[(h * per + r) * there + c] as f64).sum::<f64>() / (per as f64).sqrt()).collect();
            let most = matches.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let total: f64 = matches.iter().map(|m| (m - most).exp()).sum();
            for r in 0..per {
                want[(h * per + r) * asked + t] = (0..there).map(|c| (matches[c] - most).exp() / total * v[(h * per + r) * there + c] as f64).sum::<f64>() as f32;
            }
        }
    }
    let got = said("attended", &[sheet(&q), sheet(&k), sheet(&v), whole(rows), whole(heads)])?;
    near(&format!("attended ({} heads of {} rows, {} columns asking of {})", heads, per, asked, there), &numbers(&got), &want, 1e-4)?;
    Ok(17)
}

fn home(rest: &str) -> PathBuf {
    Path::new(&std::env::var("HOME").unwrap_or_default()).join(rest)
}

fn model_file() -> PathBuf {
    std::env::var_os("LISTEN_MODEL").map_or_else(|| home(".cache/theos-listen/models/english.listen"), PathBuf::from)
}

/// A sound file's samples at 16,000 a second, one channel, two bytes each (FFmpeg decodes
/// it; a `.raw` file is taken to be that already).
fn sound_of(path: &Path) -> Option<Vec<u8>> {
    if path.extension().is_some_and(|e| e == "raw") {
        return std::fs::read(path).ok();
    }
    let out = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(path).args(["-f", "s16le", "-ac", "1", "-ar", "16000", "-"]).output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// The file of the second kind of network (one that writes its words: `LISTEN_WRITER`, by
/// default `~/.cache/theos-listen/models/english-2.listen`).
fn writer_file() -> PathBuf {
    std::env::var_os("LISTEN_WRITER").map_or_else(|| home(".cache/theos-listen/models/english-2.listen"), PathBuf::from)
}

/// What's listened with: a network of the first kind, one of the second, or a listener made
/// of the files of both, as Theos has where it carries both.
#[derive(Clone, Copy, PartialEq)]
pub enum Which {
    First,
    Second,
    Both,
}

pub struct With {
    which: Which,
    it: Value,
}

impl With {
    /// The words of the same network worked out plainly, where they're kept: an utterance's
    /// name, a tab, what it heard.
    fn reference(&self) -> PathBuf {
        home(match self.which {
            Which::First => ".cache/theos-listen/ref-words.txt",
            _ => ".cache/theos-listen/ref-words-2.txt",
        })
    }
}

/// Which to listen with: `LISTEN_WITH` ("first", "second" or "both"), or by the files this
/// computer has: both where it has both.
fn which_asked() -> Which {
    match std::env::var("LISTEN_WITH").as_deref() {
        Ok("first") => Which::First,
        Ok("second") => Which::Second,
        Ok("both") => Which::Both,
        _ => match (model_file().is_file(), writer_file().is_file()) {
            (true, true) => Which::Both,
            (false, true) => Which::Second,
            _ => Which::First,
        },
    }
}

/// The listening part made ready with machine code.
fn part_given() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let folder = crate::host_parts::home().join("../../src/parts");
    crate::host_parts::given("listen", &crate::seen::text(folder.join("listen.bravo")).unwrap_or_default(), &folder);
}

/// What's listened with read from its file or files (None: this computer hasn't them; an
/// error: the part couldn't read them).
fn ready_with(which: Which) -> Option<Result<With, String>> {
    let files: Vec<Vec<u8>> = match which {
        Which::First => vec![std::fs::read(model_file()).ok()?],
        Which::Second => vec![std::fs::read(writer_file()).ok()?],
        Which::Both => vec![std::fs::read(model_file()).ok()?, std::fs::read(writer_file()).ok()?],
    };
    part_given();
    let mut files = files.into_iter().map(Value::of_bytes);
    let made = match which {
        Which::First => ask_values("listen", "net_of", vec![files.next()?]),
        Which::Second => ask_values("listen", "writer_of", vec![files.next()?]),
        Which::Both => ask_values("listen", "listener_of", vec![Value::of_items(files.collect())]),
    };
    Some(match made {
        // (With both, each must have been read: one alone would pass for the two.)
        Some(it) if it.field(0).is_some_and(|p| p.text().is_empty()) && (which != Which::Both || (it.field(1).is_some_and(Value::truth) && it.field(3).is_some_and(Value::truth))) => Ok(With { which, it }),
        Some(it) if which == Which::Both && it.field(0).is_some_and(|p| p.text().is_empty()) => Err(String::from("one of the two files couldn't be read")),
        Some(it) => Err(format!("the file couldn't be read: {}", it.field(0).map_or("", Value::text))),
        None => Err(String::from("the part stopped while reading the file")),
    })
}

/// The first kind's network alone.
fn ready() -> Option<Result<With, String>> {
    ready_with(Which::First)
}

fn heard(with: &With, sound: Vec<u8>) -> Option<String> {
    let function = match with.which {
        Which::First => "heard",
        Which::Second => "written_by",
        Which::Both => "heard_by",
    };
    ask_values("listen", function, vec![with.it.clone(), Value::of_bytes(sound)]).map(Value::into_text)
}

/// What was heard as the words alone: small letters, no marks (what a network of the second
/// kind writes has both).
fn plain_words(heard: &str) -> String {
    let small: String = heard.to_lowercase().chars().map(|c| if c == '\u{2019}' { '\'' } else if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '\'' { c } else { ' ' }).collect();
    small.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How many words must be changed, put in or taken out to make `got` of `want`, and how
/// many words `want` has.
fn wrong_words(want: &str, got: &str) -> (usize, usize) {
    let (w, g): (Vec<&str>, Vec<&str>) = (want.split_whitespace().collect(), got.split_whitespace().collect());
    let mut row: Vec<usize> = (0..=g.len()).collect();
    for i in 1..=w.len() {
        let mut new = vec![i];
        for j in 1..=g.len() {
            new.push((row[j] + 1).min(new[j - 1] + 1).min(row[j - 1] + (w[i - 1] != g[j - 1]) as usize));
        }
        row = new;
    }
    (row[g.len()], w.len())
}

/// Every so-manieth utterance of LibriSpeech under `folder`, `many` of them, spread over its
/// speakers, each with what was said in it.
fn utterances(folder: &Path, many: usize) -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, flacs: &mut Vec<PathBuf>, said: &mut std::collections::HashMap<String, String>) {
        let mut inside: Vec<PathBuf> = std::fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect()).unwrap_or_default();
        inside.sort();
        for p in inside {
            if p.is_dir() {
                walk(&p, flacs, said);
            } else if p.extension().is_some_and(|e| e == "flac") {
                flacs.push(p);
            } else if p.to_string_lossy().ends_with(".trans.txt") {
                for line in crate::seen::text(&p).unwrap_or_default().lines() {
                    if let Some((id, words)) = line.trim().split_once(' ') {
                        said.insert(id.to_string(), words.to_lowercase());
                    }
                }
            }
        }
    }
    let (mut flacs, mut said) = (Vec::new(), std::collections::HashMap::new());
    walk(folder, &mut flacs, &mut said);
    let step = (flacs.len() / many.max(1)).max(1);
    flacs.into_iter().step_by(step).take(many).filter_map(|p| said.get(&p.file_stem()?.to_string_lossy().to_string()).cloned().map(|s| (p, s))).collect()
}

/// What the part hears in `many` utterances: the words wrong, the words in all, the seconds
/// of speech, the seconds it took, and how many utterances it heard otherwise than the plain
/// reference (of those the reference's words are known for).
fn tried(net: &With, folder: &Path, many: usize, loud: bool) -> (usize, usize, f64, f64, usize, usize) {
    let known: std::collections::HashMap<String, String> = crate::seen::text(net.reference()).unwrap_or_default().lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let (mut wrong, mut words, mut seconds, mut took, mut other, mut compared) = (0, 0, 0.0, 0.0, 0, 0);
    for (path, said) in utterances(folder, many) {
        let Some(sound) = sound_of(&path) else { continue };
        seconds += sound.len() as f64 / 32000.0;
        let t = std::time::Instant::now();
        let got = heard(net, sound).unwrap_or_default();
        took += t.elapsed().as_secs_f64();
        let (e, n) = wrong_words(&said, &plain_words(&got));
        wrong += e;
        words += n;
        let id = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if let Some(plain) = known.get(&id) {
            compared += 1;
            if *plain != got {
                other += 1;
                if loud {
                    println!("{}: not as the plain reference hears it\n  it:   {}\n  here: {}", id, plain, got);
                }
            }
        }
        if loud && e > 0 {
            println!("{}: {} wrong\n  said: {}\n  got:  {}", id, e, said, got);
        }
    }
    (wrong, words, seconds, took, other, compared)
}

/// `bravotest listen FILE...`: what's said in each; `bravotest listen wer [MANY]`: the words
/// wrong in so many utterances (`LISTEN_LOUD=1`: each one that's wrong).
pub fn hear(args: &[String]) -> i32 {
    let net = match ready_with(which_asked()) {
        Some(Ok(net)) => net,
        Some(Err(why)) => {
            eprintln!("{}", why);
            return 1;
        }
        None => {
            eprintln!("{} or {} isn't here (tools/listentest/make-listening.py makes them)", model_file().display(), writer_file().display());
            return 1;
        }
    };
    if args.first().is_some_and(|a| a == "dictate") {
        return dictate(&net, &args[1..]);
    }
    if args.first().is_some_and(|a| a == "said") {
        // (Utterances one after another through the ear: `bravotest listen said [MANY]`.)
        let many = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(12);
        let folder = std::env::var_os("LISTEN_SPEECH").map_or_else(|| home(".cache/theos-listen/speech/LibriSpeech/test-clean"), PathBuf::from);
        return match dictated(&net, &folder, many, std::env::var_os("LISTEN_LOUD").is_some()) {
            Ok((wrong, words, count, pieces, took)) => {
                println!("{} utterances came out as {} sayings: {} of {} words wrong ({:.2}%); the ear takes {:.4} s for a second of sound", count, pieces, wrong, words, 100.0 * wrong as f64 / words.max(1) as f64, took);
                0
            }
            Err(why) => {
                eprintln!("{}", why);
                1
            }
        };
    }
    if args.first().is_some_and(|a| a == "noises") {
        // (Sounds with no speech in them: `bravotest listen noises`.)
        let mut d = Dice(0x0153_0153);
        for (what, sound) in noises(&mut d) {
            let seconds = sound.len() as f64 / 32000.0;
            let t = std::time::Instant::now();
            let got = heard(&net, sound).unwrap_or_else(|| String::from("(the part stopped)"));
            println!("{} ({:.1} s, heard in {:.2} s): \"{}\"", what, seconds, t.elapsed().as_secs_f64(), got);
        }
        return 0;
    }
    if args.first().is_some_and(|a| a == "wer") {
        let many = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(100);
        let folder = std::env::var_os("LISTEN_SPEECH").map_or_else(|| home(".cache/theos-listen/speech/LibriSpeech/test-clean"), PathBuf::from);
        let (wrong, words, seconds, took, other, compared) = tried(&net, &folder, many, std::env::var_os("LISTEN_LOUD").is_some());
        println!("{:.0} s of speech: {} of {} words wrong ({:.2}%); {:.3} s of work for a second of speech; {} of {} utterances heard otherwise than the plain reference", seconds, wrong, words, 100.0 * wrong as f64 / words.max(1) as f64, took / seconds.max(1e-9), other, compared);
        return 0;
    }
    let times = std::env::var_os("LISTEN_TIMES").is_some();
    if times {
        fn now() -> u64 {
            static BEGAN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            BEGAN.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
        }
        bravotest::bravo::kit::set_nets_clock(now);
    }
    for path in args {
        let Some(sound) = sound_of(Path::new(path)) else {
            eprintln!("{}: it couldn't be read as sound", path);
            continue;
        };
        let seconds = sound.len() as f64 / 32000.0;
        let _ = bravotest::bravo::kit::nets_spent();
        let t = std::time::Instant::now();
        let got = heard(&net, sound).unwrap_or_else(|| String::from("(the part stopped)"));
        println!("{} ({:.1} s, heard in {:.2} s): {}", path, seconds, t.elapsed().as_secs_f64(), got);
        // (`LISTEN_TIMES=1`: what the time went on.)
        if times {
            let spent = bravotest::bravo::kit::nets_spent();
            let ms = |k: usize| spent[k] as f64 / 1000.0;
            println!("    tables across {:.0} ms, taps along {:.0} ms, spectra {:.0} ms, attention {:.0} ms, stretches side by side {:.0} ms, curves {:.0} ms, the other sums {:.0} ms; outside the sums {:.0} ms", ms(0), ms(1), ms(2), ms(3), ms(4), ms(5), ms(6), t.elapsed().as_secs_f64() * 1000.0 - spent.iter().sum::<u64>() as f64 / 1000.0);
        }
    }
    0
}

/// A number that's so many sixteenths, as a listening file has it: two bytes, half as precise.
fn sixteenths(k: i64) -> [u8; 2] {
    if k == 0 {
        return [0, 0];
    }
    let (n, e) = (k.unsigned_abs(), k.unsigned_abs().ilog2() as u64);
    (((k < 0) as u64) << 15 | (e + 11) << 10 | (n << (10 - e)) & 1023).to_le_bytes()[..2].try_into().unwrap()
}

/// A listening file of the first kind as small as one can be: numbers by the dice, a few
/// pieces of words (one that goes on, an apostrophe, a mark), two blocks, one after another.
fn tiny_first(d: &mut Dice) -> Vec<u8> {
    let pieces = ["hel", "##lo", "'", "s", "[noise]", "there", "##by"];
    let blocks = ["block 8 2 3 1 1 2", "block 16 1 2 2 0 8"];
    let head = |long: usize| format!("theos listening 1 {}\nrate 8000\nhop 8\nfft 16\nlean 0.5\nmels 2\nguard 0.001\nclasses {}\n{}\n{}\n", long, pieces.len() + 1, blocks.join("\n"), pieces.map(|p| format!("piece {}", p)).join("\n"));
    let long = head(100).len();
    let mut file = head(long).into_bytes();
    let (rows, bins) = (2, 9);
    let mut many = vec![(16, true), (rows * bins, true)];
    many.extend([(rows * 3, false), (8 * rows, false), (8, false), (8 * 3, false), (8 * 8, false), (8, false), (8, false), (8, false), (8 * rows, false), (8, false)]);
    many.extend([(8 * 2, false), (16 * 8, false), (16, false), (2 * 16, false), (16 * 2, false)]);
    many.extend([((pieces.len() + 1) * 16, false), (pieces.len() + 1, false)]);
    for (n, up) in many {
        for _ in 0..n {
            let k = d.below(31) as i64 - 15;
            file.extend(sixteenths(if up { k.abs() } else { k }));
        }
    }
    file
}

/// And one of the second kind: eight numbers a column, two heads, a layer that takes in and one
/// that writes, sixteen pieces.
fn tiny_second(d: &mut Dice) -> Vec<u8> {
    let pieces = ["", "", " The", " a", "n", "s", " it", ".", ",", " is", " said", "!", " w", "ell", " so", "?"];
    let table: Vec<u8> = pieces.iter().flat_map(|p| std::iter::once(p.len() as u8).chain(p.bytes())).collect();
    let head = |long: usize| format!("theos listening 2 {}\nrate 16000\ndim 8\nheads 2\ninner 8\nencoder 1\ndecoder 1\nrotary 2\ntheta 100.0\nvocab {}\nstart 0\nstop 1\nper_second 100.0\npieces {}\n", long, pieces.len(), table.len());
    let long = head(100).len();
    let mut file = head(long).into_bytes();
    file.extend(&table);
    let many = 8 * 127 + 8 + 8 + 16 * 8 * 7 + 16 + 8 * 16 * 3 + 8 + (8 + 256 + 8 + 64 + 8 + 64 + 8) + 8 + (8 + 256 + 8 + 256 + 8 + 128 + 16 + 64 + 8) + 8 + pieces.len() * 8;
    for _ in 0..many {
        file.extend(sixteenths(d.below(31) as i64 - 15));
    }
    file
}

/// Two networks as small as they can be, read from files made here and listened with: what's
/// heard is what it was when this was written, in machine code and without; and files that
/// aren't right are refused, each for what's wrong with it. (The real networks are megabytes:
/// what's asked of these is small enough for Theos to ask the part itself, `src/questions.rs`.)
fn tiny() -> Result<usize, String> {
    let (first, second) = (tiny_first(&mut Dice(0x1111_2222_3333_4444)), tiny_second(&mut Dice(0x5555_6666_7777_8888)));
    // (A sound that steps from one height to another.)
    let sound = |heights: &[(u8, usize)]| heights.iter().flat_map(|(h, n)| std::iter::repeat_n(*h, n * 2)).collect::<Vec<u8>>();
    let sounds = [
        sound(&[(3, 300), (250, 200), (16, 150), (240, 300), (7, 250), (252, 400)]),
        sound(&[(0, 1200), (5, 100), (251, 100), (5, 100), (251, 100), (0, 100)]),
        sound(&[(0, 1500)]),
        sound(&[(9, 200)]),
        sound(&[(9, 9)]),
        Vec::new(),
    ];
    let swapped = |file: &[u8], old: &str, new: &str| {
        let at = file.windows(old.len()).position(|w| w == old.as_bytes()).ok_or_else(|| format!("{:?} isn't in the file", old))?;
        Ok::<_, String>([&file[..at], new.as_bytes(), &file[at + old.len()..]].concat())
    };
    let heads = "its head doesn't say what a network needs";
    let mut wrong: Vec<(Vec<u8>, &str, String)> = vec![
        (first[..50].to_vec(), "net_of", "it's too short to be a listening file".into()),
        (second.clone(), "net_of", "it isn't a listening file of the first kind".into()),
        (first[..first.len() - 1].to_vec(), "net_of", "it ends before its numbers do".into()),
        (swapped(&first, "piece there", "peace there")?, "net_of", "it has 6 pieces of words for 8 rows".into()),
        (swapped(&first, "block 16 1", "block 16 0")?, "net_of", "its block 2 isn't one a network can have".into()),
        (swapped(&first, "2 0 8\n", "2 0 9\n")?, "net_of", "its block 2 isn't one a network can have".into()),
        (second[..50].to_vec(), "writer_of", "it's too short to be a listening file".into()),
        (first.clone(), "writer_of", "it isn't a listening file of the second kind".into()),
        (second[..second.len() - 1].to_vec(), "writer_of", "it ends before its numbers do".into()),
        ([&second[..], &[0, 0]].concat(), "writer_of", "it goes on after its numbers end".into()),
        (swapped(&second, "\u{4} The", "\u{5} The")?, "writer_of", "its table of word pieces is damaged".into()),
        (swapped(&second, "vocab 16", "vocab 99")?, "writer_of", "its table of word pieces is damaged".into()),
    ];
    for (old, new) in [("rate 8", "rate 7"), ("hop 8", "hop 0"), ("fft 16", "fft 15"), ("mels 2", "mels 0"), ("fft 16", "fft xy")] {
        wrong.push((swapped(&first, old, new)?, "net_of", heads.into()));
    }
    for (old, new) in [("rate 16000", "rate 16001"), ("dim 8", "dim 7"), ("heads 2", "heads 3"), ("inner 8", "inner 7"), ("encoder 1", "encoder 0"), ("decoder 1", "decoder 0"), ("rotary 2", "rotary 3"), ("rotary 2", "rotary 6"), ("theta 100.0", "theta 000.5"), ("vocab 16", "vocab 15"), ("start 0", "start x"), ("stop 1\n", "stop ?\n"), ("per_second 100.0", "per_second 000.5")] {
        wrong.push((swapped(&second, old, new)?, "writer_of", heads.into()));
    }
    for (file, function, n) in [(&first, "net_of", 1), (&second, "writer_of", 2)] {
        let long = String::from_utf8_lossy(&file[18..21]).into_owned();
        for bad in ["063", "x00", "999999"] {
            wrong.push((swapped(file, &format!("listening {} {}", n, long), &format!("listening {} {}", n, bad))?, function, "its head is damaged".into()));
        }
    }
    let mut asked = 0;
    let mut once = |machine: bool| -> Result<Vec<String>, String> {
        if machine {
            part_given();
        } else {
            crate::host_parts::with_machine_code(|_| ());
            let folder = crate::host_parts::home().join("../../src/parts");
            crate::host_parts::given("listen", &crate::seen::text(folder.join("listen.bravo")).unwrap_or_default(), &folder);
        }
        let stopped = |what: &str| format!("the part stopped at {}", what);
        for (k, (file, function, why)) in wrong.iter().enumerate() {
            let made = ask_values("listen", function, vec![Value::of_bytes(file.clone())]).ok_or_else(|| stopped(function))?;
            let said = made.field(0).map_or("", Value::text);
            if said != why {
                return Err(format!("damaged file {}, `{}`: it says {:?}, not {:?}", k + 1, function, said, why));
            }
            asked += 1;
        }
        let mut out = Vec::new();
        for (files, name) in [(vec![&first], "first"), (vec![&second], "second"), (vec![&first, &second], "both"), (vec![&second, &first, &first], "the other way round")] {
            let files = Value::of_items(files.into_iter().map(|f| Value::of_bytes(f.clone())).collect());
            let listener = ask_values("listen", "listener_of", vec![files]).ok_or_else(|| stopped("listener_of"))?;
            if listener.field(0).is_none_or(|p| !p.text().is_empty()) {
                return Err(format!("{}: it can't be listened with: {:?}", name, listener.field(0).map(Value::text)));
            }
            for (k, sound) in sounds.iter().enumerate() {
                let said = ask_values("listen", "heard_by", vec![listener.clone(), Value::of_bytes(sound.clone())]).ok_or_else(|| stopped("heard_by"))?.into_text();
                out.push(format!("{}, sound {}: {}", name, k + 1, said));
                asked += 1;
            }
        }
        // (How pieces come together, worked out by hand: a row said several times running once,
        // one that goes on, one that goes on from nothing, an apostrophe, a mark, and rows there
        // are none of.)
        let (net, writer) = (ask_values("listen", "net_of", vec![Value::of_bytes(first.clone())]), ask_values("listen", "writer_of", vec![Value::of_bytes(second.clone())]));
        let (net, writer) = (net.ok_or_else(|| stopped("net_of"))?, writer.ok_or_else(|| stopped("writer_of"))?);
        let together: [(&Value, &str, &[i64], &str); 11] = [
            (&net, "words_of", &[0, 0, 1, 2, 3, 3, 7], "hello's"),
            (&net, "words_of", &[1, 1, 7, 1, 5], "lolo there"),
            (&net, "words_of", &[7, 4, 5, 6, 4, 0, 7, 7, 0], "thereby hel hel"),
            (&net, "words_of", &[7, 7], ""),
            (&net, "words_of", &[99, 5, -1, 5], "there there"),
            (&net, "words_of", &[], ""),
            (&writer, "pieces_text", &[2, 4, 7], "Then."),
            (&writer, "pieces_text", &[13, 3, 11], "ell a!"),
            (&writer, "pieces_text", &[0, 1], ""),
            (&writer, "pieces_text", &[16, -1, 9, 15], "is?"),
            (&writer, "pieces_text", &[], ""),
        ];
        for (with, function, rows, want) in together {
            let said = ask_values("listen", function, vec![with.clone(), Value::of_items(rows.iter().map(|r| Value::Whole(*r)).collect())]).ok_or_else(|| stopped(function))?.into_text();
            if said != want {
                return Err(format!("`{}` of {:?}: {:?}, not {:?}", function, rows, said, want));
            }
            asked += 1;
        }
        for files in [vec![], vec![b"nothing of the sort".to_vec()], vec![first[..first.len() - 2].to_vec(), second[..60].to_vec()]] {
            let listener = ask_values("listen", "listener_of", vec![Value::of_items(files.into_iter().map(Value::of_bytes).collect())]).ok_or_else(|| stopped("listener_of"))?;
            let said = ask_values("listen", "heard_by", vec![listener.clone(), Value::of_bytes(sounds[0].clone())]).ok_or_else(|| stopped("heard_by"))?.into_text();
            out.push(format!("nobody: {} / {:?}", listener.field(0).map_or("", Value::text), said));
            asked += 1;
        }
        Ok(out)
    };
    let (machine, plain) = (once(true)?, once(false)?);
    part_given();
    if machine != plain {
        return Err(format!("with machine code: {:#?}\nwithout: {:#?}", machine, plain));
    }
    let want: Vec<&str> = TINY_SAID.lines().collect();
    match (0..machine.len().max(want.len())).find(|&k| machine.get(k).map(String::as_str) != want.get(k).copied()) {
        None => Ok(asked),
        Some(k) => Err(format!("it was {:?} and is {:?}; all of it now:\n{}", want.get(k), machine.get(k), machine.join("\n"))),
    }
}

/// What the tiny networks hear in the sounds made for them.
const TINY_SAID: &str = "\
first, sound 1: helby helby helby hel
first, sound 2: helby helby helby helby hel
first, sound 3: hel
first, sound 4: hel
first, sound 5: hel
first, sound 6:\u{20}
second, sound 1: said said said, said, said, said
second, sound 2: said said, is is is is is is
second, sound 3: said said said, said is is is
second, sound 4:\u{20}
second, sound 5:\u{20}
second, sound 6:\u{20}
both, sound 1: said said said, said, said, said
both, sound 2: said said, is is is is is is
both, sound 3:\u{20}
both, sound 4:\u{20}
both, sound 5:\u{20}
both, sound 6:\u{20}
the other way round, sound 1: said said said, said, said, said
the other way round, sound 2: said said, is is is is is is
the other way round, sound 3:\u{20}
the other way round, sound 4:\u{20}
the other way round, sound 5:\u{20}
the other way round, sound 6:\u{20}
nobody: there's no listening file / \"\"
nobody: it's too short to be a listening file / \"\"
nobody: it's too short to be a listening file / \"\"
";

pub fn exact(score: &mut Score) {
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let done = std::panic::catch_unwind(sums).unwrap_or_else(|_| Err(String::from("something stopped the program")));
    std::panic::set_hook(quiet);
    score.check(&format!("listening: the sums of networks are the same done a number at a time ({} of them, on sheets made up at random)", done.as_ref().unwrap_or(&0)), done.is_ok(), || done.clone().err().unwrap_or_default());
    // (The sums a computer's speed is tried with, where it has several networks that write
    // to choose from, and the rule that goes by how long they took.)
    part_given();
    let t = std::time::Instant::now();
    let summed = ask_values("listen", "sums_tried", Vec::new()).map(|n| n.whole());
    println!("      (listening: the sums that try how quick a computer is take {} ms here)", t.elapsed().as_millis());
    let rule = |ms: i64| ask_values("listen", "brisk_enough", vec![Value::Whole(ms)]).is_some_and(|b| b.truth());
    score.check("listening: the sums that try how quick a computer is run, and the bigger network is for the quick ones", summed == Some(491_520) && rule(1) && !rule(100_000), || format!("the sums gave {:?}; a computer that takes 1 ms is quick enough: {}; one that takes 100 s: {}", summed, rule(1), rule(100_000)));
    let small = tiny();
    score.check(&format!("listening: two networks as small as they can be are read and listened with, in machine code and without, and files that aren't right are refused ({} things asked)", small.as_ref().unwrap_or(&0)), small.is_ok(), || small.clone().err().unwrap_or_default());
    // (What's heard, where this computer has the network's file and speech to try it on.)
    let folder = std::env::var_os("LISTEN_SPEECH").map_or_else(|| home(".cache/theos-listen/speech/LibriSpeech/test-clean"), PathBuf::from);
    match ready() {
        None => println!("      (listening: {} isn't here, so nothing was listened to)", model_file().display()),
        Some(Err(why)) => score.check("listening: the network's file is read", false, || why.clone()),
        Some(Ok(net)) if folder.is_dir() => {
            let many = std::env::var("LISTEN_MANY").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
            let (wrong, words, seconds, took, other, compared) = tried(&net, &folder, many, false);
            println!("      (listening: {:.3} s of work for a second of speech; {} of {} utterances heard otherwise than the plain reference)", took / seconds.max(1e-9), other, compared);
            score.check(&format!("listening: {:.0} s of speech heard with {} of {} words wrong ({:.2}%; no more than 6 in the hundred)", seconds, wrong, words, 100.0 * wrong as f64 / words.max(1) as f64), words > 0 && wrong * 100 <= words * 6, || String::from("too many words wrong"));
        }
        Some(Ok(_)) => println!("      (listening: no speech to try it on in {})", folder.display()),
    }
    // The second kind of network, where this computer has its file: with the first, as
    // Theos listens where it carries both (the first says whether anything was said), or
    // else by itself.
    let which = if model_file().is_file() { Which::Both } else { Which::Second };
    match ready_with(which) {
        None => println!("      (listening: {} isn't here, so the network that writes its words wasn't tried)", writer_file().display()),
        Some(Err(why)) => score.check("listening: the file of the network that writes its words is read", false, || why.clone()),
        Some(Ok(net)) => {
            if folder.is_dir() {
                let many = std::env::var("LISTEN_MANY").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
                let (wrong, words, seconds, took, other, compared) = tried(&net, &folder, many, false);
                println!("      (listening, the network that writes its words: {:.3} s of work for a second of speech; {} of {} utterances written otherwise than the plain reference)", took / seconds.max(1e-9), other, compared);
                score.check(&format!("listening: the network that writes its words{}: {:.0} s of speech with {} of {} words wrong ({:.2}%; no more than 8 in the hundred)", if which == Which::Both { ", the first asked first whether anything was said" } else { "" }, seconds, wrong, words, 100.0 * wrong as f64 / words.max(1) as f64), words > 0 && wrong * 100 <= words * 8, || String::from("too many words wrong"));
                score.check(&format!("listening: it writes what the same network worked out plainly writes (all but {} of {} utterances; at least nine in ten)", other, compared), other * 10 <= compared, || String::from("too many utterances written otherwise"));
            }
            if which == Which::Both {
                let mut d = Dice(0x0153_0153);
                let noises = noises(&mut d);
                let heard: Vec<(&str, String)> = noises.iter().map(|(what, sound)| (*what, heard(&net, sound.clone()).unwrap_or_else(|| String::from("(the part stopped)")))).collect();
                let said: Vec<String> = heard.iter().filter(|(_, got)| !got.is_empty()).map(|(what, got)| format!("{}: \"{}\"", what, got)).collect();
                score.check(&format!("listening: sounds with no speech in them come out as nothing ({} of them: noise, tones, knocks, a hum, clicks, notes)", noises.len()), said.is_empty(), || said.join("; "));
            }
        }
    }
}

/// Sounds with no speech in them, as the network gets a saying (16,000 samples a second,
/// two bytes each): what each is, and the sound.
fn noises(d: &mut Dice) -> Vec<(&'static str, Vec<u8>)> {
    let rate = 16000.0f64;
    let bytes = |v: Vec<f64>| -> Vec<u8> { v.into_iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect() };
    let noise = |d: &mut Dice, n: usize, loud: f64| -> Vec<f64> { (0..n).map(|_| (d.below(20001) as f64 - 10000.0) / 10000.0 * loud).collect() };
    let tone = |n: usize, pitch: f64, loud: f64| -> Vec<f64> { (0..n).map(|i| (2.0 * std::f64::consts::PI * pitch * i as f64 / rate).sin() * loud).collect() };
    let mut out: Vec<(&'static str, Vec<u8>)> = Vec::new();
    out.push(("noise", bytes(noise(d, 32000, 0.2))));
    out.push(("a quiet room", bytes(noise(d, 40000, 0.004))));
    out.push(("a tone", bytes(tone(24000, 440.0, 0.3))));
    // A hum: three pitches a mains hum has.
    out.push(("a hum", bytes((0..40000).map(|i| [100.0, 200.0, 300.0].iter().map(|p| (2.0 * std::f64::consts::PI * p * i as f64 / rate).sin() * 0.1).sum::<f64>()).collect())));
    // Knocks: bursts of noise that die away in a twentieth of a second, a few a second.
    let mut knocks = noise(d, 32000, 0.003);
    for k in 0..5 {
        let at = 2000 + k * 5500;
        for i in 0..1600 {
            knocks[at + i] += (d.below(20001) as f64 - 10000.0) / 10000.0 * 0.6 * (-(i as f64) / 250.0).exp();
        }
    }
    out.push(("knocks", bytes(knocks)));
    // Clicks: a sample or two each, as a keyboard's keys or a scratch.
    let mut clicks = noise(d, 32000, 0.003);
    for k in 0..24 {
        let at = 500 + k * 1300 + d.below(300) as usize;
        clicks[at] = 0.8;
        clicks[at + 1] = -0.6;
    }
    out.push(("clicks", bytes(clicks)));
    // A pitch that slides up, and one that slides down.
    out.push(("a sliding pitch", bytes((0..32000).map(|i| (2.0 * std::f64::consts::PI * (200.0 + 0.02 * i as f64) * i as f64 / rate).sin() * 0.25).collect())));
    // Notes: a little tune, each note with its overtones, dying away.
    let mut notes = vec![0f64; 48000];
    for (k, pitch) in [262.0, 294.0, 330.0, 349.0, 392.0, 349.0, 330.0, 294.0, 262.0, 392.0, 330.0, 262.0].iter().enumerate() {
        for i in 0..4000 {
            let t = i as f64 / rate;
            notes[k * 4000 + i] += (1..=4).map(|h| (2.0 * std::f64::consts::PI * pitch * h as f64 * t).sin() / h as f64).sum::<f64>() * 0.15 * (-t * 6.0).exp();
        }
    }
    out.push(("notes", bytes(notes)));
    // Noise that swells and dies away, as breath or wind on the microphone.
    out.push(("a breath", bytes((0..24000).map(|i| (d.below(20001) as f64 - 10000.0) / 10000.0 * 0.3 * (std::f64::consts::PI * i as f64 / 24000.0).sin().powi(2)).collect())));
    out
}

// ---- dictation: the microphone's sound made sayings, and what's typed for the words ----------

fn text(t: &str) -> Value {
    Value::Text(bravotest::bravo::share::Counted::new(String::from(t)))
}

/// More sound for an ear: the saying that ended, if one did, and the ear after it.
fn fed(ear: Value, sound: &[u8]) -> Result<(Vec<u8>, Value), String> {
    let (said, now) = crate::host_parts::change("dictation", "fed", vec![ear, Value::of_bytes(sound.to_vec())]);
    match (said, now) {
        (Some(s), Some(e)) => Ok((s.bytes().to_vec(), e)),
        _ => Err(String::from("the dictation part stopped while it was fed")),
    }
}

/// A whole sound fed to a new ear in pieces of so many frames (the dice choose how many, up
/// to `most`; none: all at once), then quiet enough for the last saying to end: the sayings.
fn sayings(sound: &[u8], d: &mut Dice, most: u64) -> Result<Vec<Vec<u8>>, String> {
    let mut ear = ask_values("dictation", "new_ear", Vec::new()).ok_or("the dictation part gave no ear")?;
    let mut out = Vec::new();
    let mut at = 0;
    while at < sound.len() {
        let n = if most == 0 { sound.len() } else { (1 + d.below(most) as usize) * 4 };
        let end = (at + n).min(sound.len());
        let (said, now) = fed(ear, &sound[at..end])?;
        ear = now;
        if !said.is_empty() {
            out.push(said);
        }
        at = end;
    }
    // (Sayings that ended in the same piece as another come out one a call.)
    loop {
        let (said, now) = fed(ear, &[])?;
        ear = now;
        if said.is_empty() {
            return Ok(out);
        }
        out.push(said);
    }
}

/// The filter's taps as its formula gives them: 63 of them, a sinc that lets through what's
/// under 6,900 a second of 48,000, under a Kaiser window of 6.
fn filter() -> Vec<f64> {
    fn i0(x: f64) -> f64 {
        let (mut sum, mut term) = (1.0, 1.0);
        for k in 1..60 {
            term *= x / 2.0 / k as f64;
            sum += term * term;
        }
        sum
    }
    let (n, pass, beta) = (63usize, 2.0 * 6900.0 / 48000.0, 6.0);
    let middle = (n - 1) as f64 / 2.0;
    let mut taps: Vec<f64> = (0..n)
        .map(|k| {
            let x = std::f64::consts::PI * pass * (k as f64 - middle);
            let r = (k as f64 - middle) / middle;
            pass * if x == 0.0 { 1.0 } else { x.sin() / x } * i0(beta * (1.0 - r * r).max(0.0).sqrt()) / i0(beta)
        })
        .collect();
    let sum: f64 = taps.iter().sum();
    taps.iter_mut().for_each(|t| *t /= sum);
    taps
}

/// What the network is to hear of a sound of 48,000 samples a second, left and right: the
/// two added, filtered, every third kept, worked out plainly.
fn thirds(sound: &[u8], taps: &[f64]) -> Vec<i16> {
    let mono: Vec<f64> = sound.chunks_exact(4).map(|f| (i16::from_le_bytes([f[0], f[1]]) as f64 + i16::from_le_bytes([f[2], f[3]]) as f64) / 2.0).collect();
    (0..)
        .map(|i| i * 3)
        .take_while(|t| t + taps.len() <= mono.len())
        .map(|t| taps.iter().zip(&mono[t..]).map(|(a, b)| a * b).sum::<f64>().round().clamp(-32768.0, 32767.0) as i16)
        .collect()
}

/// A sound made up: seconds of a quiet room with tones in it from `tones` (when each begins
/// and ends, in seconds, how high, how loud), 48,000 samples a second, left and right. A
/// tone comes as talk does, in bursts: on for 170 thousandths of a second and off for 30
/// (a negative loudness: it never lets up, as a hum doesn't).
fn made_up(seconds: f64, tones: &[(f64, f64, f64, f64)], d: &mut Dice) -> Vec<u8> {
    let mut out = Vec::new();
    for k in 0..(seconds * 48000.0) as usize {
        let t = k as f64 / 48000.0;
        let mut v = d.below(35) as f64 - 17.0;
        for (from, to, hertz, loud) in tones {
            if t >= *from && t < *to && (*loud < 0.0 || (t - from) % 0.2 < 0.17) {
                v += loud.abs() * (std::f64::consts::TAU * hertz * t).sin() + loud.abs() / 4.0 * (std::f64::consts::TAU * hertz * 3.0 * t).sin();
            }
        }
        // (The right a little quieter than the left: the two are added, not one taken.)
        out.extend_from_slice(&(v.round() as i16).to_le_bytes());
        out.extend_from_slice(&((v * 0.75).round() as i16).to_le_bytes());
    }
    out
}

/// Where a saying lies in what the network was to hear (a sample more or less each), looked
/// for at every measure's start.
fn found_in(saying: &[u8], stream: &[i16]) -> Option<usize> {
    let s: Vec<i16> = saying.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    (0..stream.len().saturating_sub(s.len()) + 1).step_by(320).find(|o| s.iter().zip(&stream[*o..]).all(|(a, b)| (*a as i32 - *b as i32).abs() <= 1))
}

/// The ear by itself, on sounds made up: the filter's taps, what it hands on of a sound, where
/// sayings begin and end, that pieces of any length make no difference, and when it's tired.
fn ear_checks() -> Result<usize, String> {
    let mut d = Dice(0x5eed_1157);
    let taps = filter();
    let ear = ask_values("dictation", "new_ear", Vec::new()).ok_or("the dictation part gave no ear")?;
    let its: Vec<f64> = ear.field(0).map(|t| t.items().iter().map(|v| if let Value::Number(n) = v { *n } else { f64::NAN }).collect()).unwrap_or_default();
    if its.len() != taps.len() || its.iter().zip(&taps).any(|(a, b)| !((a - b).abs() < 1e-9)) {
        return Err(String::from("the filter's taps aren't the ones its formula gives"));
    }
    let mut tried = 1;
    // A second of room, two seconds of a tone, quiet, a click, a short knock, a second of
    // another tone, quiet.
    let sound = made_up(9.5, &[(1.0, 3.0, 1000.0, 8000.0), (5.0, 5.03, 2000.0, 9000.0), (6.0, 6.1, 700.0, 9000.0), (7.0, 8.0, 440.0, 5000.0)], &mut d);
    let stream = thirds(&sound, &taps);
    let whole = sayings(&sound, &mut d, 0)?;
    if whole.len() != 2 {
        return Err(format!("{} sayings were found in a sound with two (and a click and a knock)", whole.len()));
    }
    for (k, (saying, (from, to))) in whole.iter().zip([(1.0, 3.0), (7.0, 8.0)]).enumerate() {
        let Some(at) = found_in(saying, &stream) else { return Err(format!("saying {} isn't a stretch of what the network was to hear", k + 1)) };
        let (begins, ends) = (at as f64 / 16000.0, (at + saying.len() / 2) as f64 / 16000.0);
        if !(begins > from - 0.33 && begins < from - 0.2 && ends > to + 0.17 && ends < to + 0.25) {
            return Err(format!("saying {} is from {:.2} s to {:.2} s where the tone is from {} to {}", k + 1, begins, ends, from, to));
        }
        tried += 1;
    }
    for most in [1, 7, 160, 480, 2000, 48000] {
        if sayings(&sound, &mut d, most)? != whole {
            return Err(format!("the sayings differ when the sound comes in pieces of up to {} frames", most));
        }
        tried += 1;
    }
    // Loud all the time: the room is known a second and a half on, and nothing is said in it.
    let steady = made_up(8.0, &[(0.0, 8.0, 300.0, -3000.0)], &mut d);
    let said = sayings(&steady, &mut d, 480)?;
    if said.len() > 1 || said.iter().any(|s| s.len() > 3 * 32000) {
        return Err(format!("a steady hum was taken for {} sayings (the longest of {} bytes)", said.len(), said.iter().map(Vec::len).max().unwrap_or(0)));
    }
    tried += 1;
    // Twenty-five seconds of talk without a pause: cut at twenty.
    let long = made_up(27.0, &[(1.0, 26.0, 500.0, 6000.0)], &mut d);
    let said = sayings(&long, &mut d, 480)?;
    if said.len() != 2 || said[0].len() != 1000 * 640 {
        return Err(format!("25 seconds without a pause made {} sayings, the first of {} bytes", said.len(), said.first().map_or(0, Vec::len)));
    }
    tried += 1;
    // Tired after twenty seconds with nothing said, and not before; not while something is.
    let tired = |ear: &Value| ask_values("dictation", "tired", vec![ear.clone()]).map(|t| t.truth());
    let quiet = made_up(19.0, &[], &mut d);
    let (_, ear) = fed(ear, &quiet)?;
    if tired(&ear) != Some(false) {
        return Err(String::from("the ear is tired after 19 seconds"));
    }
    let (_, ear) = fed(ear, &made_up(1.5, &[], &mut d))?;
    if tired(&ear) != Some(true) {
        return Err(String::from("the ear isn't tired after 20 seconds and a half"));
    }
    let (_, ear) = fed(ear, &made_up(1.0, &[(0.2, 1.0, 600.0, 7000.0)], &mut d))?;
    if tired(&ear) != Some(false) || ask_values("dictation", "hearing", vec![ear.clone()]).map(|t| t.truth()) != Some(true) {
        return Err(String::from("the ear is tired, or isn't hearing, while something is being said"));
    }
    Ok(tried + 3)
}

/// What's typed for what's heard, one go of dictation after another.
fn typing_checks() -> Result<usize, String> {
    let goes: [&[(&str, &str)]; 5] = [
        &[
            ("hello how are you", "Hello how are you"),
            ("i think i'm fine full stop", " I think I'm fine."),
            ("is that so question mark", " Is that so?"),
            ("yes comma it is", " Yes, it is"),
            ("new line", "\n"),
            ("two cups of flour", "Two cups of flour"),
            ("a period of rest period", " a period of rest."),
            ("new paragraph next", "\n\nNext"),
            ("wow exclamation point", " wow!"),
            ("and i'll say so exclamation mark i did", " And I'll say so! I did"),
            ("", ""),
        ],
        &[("coconut rice", "Coconut rice"), ("with lime", " with lime")],
        &[("comma", ","), ("question", " Question"), ("full", " full"), ("new", " new"), ("exclamation", " exclamation"), ("period of", " period of")],
        &[("i", "I"), ("i've seen it full stop new line i'd say", " I've seen it.\nI'd say"), ("  spaced   out  ", " spaced out")],
        &[("is it so questioned mark", "Is it so?"), ("that's all ful stop", " That's all."), ("a questionable mark", " A questionable mark"), ("the full stops", " the full stops")],
    ];
    let mut tried = 0;
    for go in goes {
        let mut writing = ask_values("dictation", "new_writing", Vec::new()).ok_or("the dictation part gave nothing to write with")?;
        for (heard, want) in go {
            let (typed, now) = crate::host_parts::change("dictation", "written", vec![writing, text(heard)]);
            let (Some(typed), Some(now)) = (typed, now) else { return Err(format!("the part stopped at \"{}\"", heard)) };
            if typed.text() != *want {
                return Err(format!("\"{}\" is typed {:?} where {:?} was wanted", heard, typed.text(), want));
            }
            writing = now;
            tried += 1;
        }
    }
    Ok(tried)
}

/// What's typed for what a network of the second kind heard (its own capitals and marks),
/// one go of dictation after another. (A "\u{8}" is Backspace.)
fn typing_marked_checks() -> Result<usize, String> {
    let goes: [&[(&str, &str)]; 6] = [
        &[
            ("Hello, how are you?", "Hello, how are you?"),
            ("I'm fine full stop new line two cups of flour.", " I'm fine.\nTwo cups of flour."),
            ("Coconut rice.", " Coconut rice."),
            ("New paragraph.", "\n\n"),
            ("next we stir", "Next we stir"),
            ("", ""),
        ],
        // A mark that's named takes the place of the one the network wrote: in the same
        // saying, and where it was typed for the saying before.
        &[
            ("I went to the shop.", "I went to the shop."),
            ("Comma and bought milk.", "\u{8}, and bought milk."),
            ("Is that so. Question mark.", " Is that so?"),
            ("Question mark?", ""),
            ("Exclamation mark!", "\u{8}!"),
            ("Hello, how are you questioned, Mark?", " Hello, how are you?"),
            ("Well, full stop. That was that!", " Well. That was that!"),
        ],
        // "Period" is a word, but for where it's all that's said or follows a mark.
        &[
            ("I had a difficult period last year.", "I had a difficult period last year."),
            ("It was good. Period.", " It was good."),
            ("Period.", ""),
            ("The Victorian period.", " The Victorian period."),
            ("A period of rest", " A period of rest"),
            ("period", "."),
        ],
        // Capitals: only where Theos knows a sentence begins and the network gave none.
        &[
            ("two cups, 350 degrees.", "Two cups, 350 degrees."),
            ("at 9 a.m. on Monday", " at 9 a.m. on Monday"),
            ("new line", "\n"),
            ("350 degrees.", "350 degrees."),
            ("New line. \"so,\" she said", "\n\"So,\" she said"),
            ("that's all, exclamation point and more", " that's all! And more"),
        ],
        &[("comma", ","), ("Question", " Question"), ("full", " full"), ("new", " new"), ("  spaced   out  ", " spaced out"), ("\u{2014} well", " \u{2014} well")],
        &[("Dear Paddon,", "Dear Paddon,"), ("New line.", "\n"), ("The stew was lovely (truly).", "The stew was lovely (truly)."), ("Comma", "\u{8},"), ("New paragraph", "\n\n"), ("i'm glad", "I'm glad")],
    ];
    let mut tried = 0;
    for go in goes {
        let mut writing = ask_values("dictation", "new_writing", Vec::new()).ok_or("the dictation part gave nothing to write with")?;
        for (heard, want) in go {
            let (typed, now) = crate::host_parts::change("dictation", "written_marked", vec![writing, text(heard)]);
            let (Some(typed), Some(now)) = (typed, now) else { return Err(format!("the part stopped at \"{}\"", heard)) };
            if typed.text() != *want {
                return Err(format!("\"{}\" is typed {:?} where {:?} was wanted", heard, typed.text(), want));
            }
            writing = now;
            tried += 1;
        }
    }
    Ok(tried)
}

/// A sound file as the sound card would give it: 48,000 samples a second, left and right.
fn card_sound_of(path: &Path) -> Option<Vec<u8>> {
    let out = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(path).args(["-f", "s16le", "-ac", "2", "-ar", "48000", "-"]).output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// Utterances one after another as a microphone would hear them, a second and a half of a
/// quiet room between them, fed to an ear a few hundredths of a second at a time; each
/// saying that ends is heard by the network. The words wrong, the words in all, how many
/// sayings the utterances came out as, and the seconds the ear took for a second of sound.
fn dictated(net: &With, folder: &Path, many: usize, loud: bool) -> Result<(usize, usize, usize, usize, f64), String> {
    let mut d = Dice(0xd1c7_a7e5);
    let (mut sound, mut said_all, mut count) = (made_up(1.5, &[], &mut d), Vec::new(), 0);
    for (path, said) in utterances(folder, many) {
        let Some(s) = card_sound_of(&path) else { continue };
        sound.extend_from_slice(&s);
        sound.extend_from_slice(&made_up(1.5, &[], &mut d));
        said_all.push(said);
        count += 1;
    }
    let t = std::time::Instant::now();
    let pieces = sayings(&sound, &mut d, 1920)?;
    let took = t.elapsed().as_secs_f64() / (sound.len() as f64 / 192000.0);
    let mut got_all = Vec::new();
    for p in &pieces {
        let got = heard(net, p.clone()).ok_or("the listening part stopped")?;
        if loud {
            println!("  a saying of {:.1} s: {}", p.len() as f64 / 32000.0, got);
        }
        got_all.push(got);
    }
    let (wrong, words) = wrong_words(&said_all.join(" "), &plain_words(&got_all.join(" ")));
    Ok((wrong, words, count, pieces.len(), took))
}

/// `bravotest listen dictate FILE...`: each file as a microphone would hear it, through the
/// ear and the network, and what would be typed.
pub fn dictate(net: &With, paths: &[String]) -> i32 {
    // (What a network of the second kind hears is typed as it wrote it.)
    let typing = if net.which == Which::First { "written" } else { "written_marked" };
    let mut d = Dice(7);
    let Some(mut writing) = ask_values("dictation", "new_writing", Vec::new()) else { return 1 };
    for path in paths {
        let Some(mut sound) = card_sound_of(Path::new(path)) else {
            eprintln!("{}: it couldn't be read as sound", path);
            continue;
        };
        sound.extend_from_slice(&made_up(1.5, &[], &mut d));
        let pieces = match sayings(&sound, &mut d, 1920) {
            Ok(p) => p,
            Err(why) => {
                eprintln!("{}: {}", path, why);
                return 1;
            }
        };
        for (k, p) in pieces.into_iter().enumerate() {
            // (`LISTEN_KEEP=FOLDER`: each saying kept there as the network gets it, to be
            // listened to: 16,000 samples a second, two bytes each.)
            if let Some(folder) = std::env::var_os("LISTEN_KEEP") {
                let name = format!("{}-{}.raw", Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), k + 1);
                let _ = std::fs::write(Path::new(&folder).join(name), &p);
            }
            let got = heard(net, p.clone()).unwrap_or_default();
            let (typed, now) = crate::host_parts::change("dictation", typing, vec![writing, text(&got)]);
            let (Some(typed), Some(now)) = (typed, now) else { return 1 };
            writing = now;
            println!("{} ({:.1} s said): heard \"{}\", typed {:?}", path, p.len() as f64 / 32000.0, got, typed.text());
        }
    }
    0
}

pub fn exact_dictation(score: &mut Score) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let ear = std::panic::catch_unwind(ear_checks).unwrap_or_else(|_| Err(String::from("something stopped the program")));
    let typing = std::panic::catch_unwind(typing_checks).unwrap_or_else(|_| Err(String::from("something stopped the program")));
    let marked = std::panic::catch_unwind(typing_marked_checks).unwrap_or_else(|_| Err(String::from("something stopped the program")));
    std::panic::set_hook(quiet);
    score.check(&format!("dictation: sounds made up come out as the sayings in them, a sample for a sample what the filter's formula gives, in pieces of any length ({} things looked at)", ear.as_ref().unwrap_or(&0)), ear.is_ok(), || ear.clone().err().unwrap_or_default());
    score.check(&format!("dictation: what's typed for what's heard: capitals, \"I\", the marks said by name ({} lines)", typing.as_ref().unwrap_or(&0)), typing.is_ok(), || typing.clone().err().unwrap_or_default());
    score.check(&format!("dictation: what's typed for what a network that writes its own capitals and marks heard: as it wrote it, a named mark in place of its own ({} lines)", marked.as_ref().unwrap_or(&0)), marked.is_ok(), || marked.clone().err().unwrap_or_default());
    let folder = std::env::var_os("LISTEN_SPEECH").map_or_else(|| home(".cache/theos-listen/speech/LibriSpeech/test-clean"), PathBuf::from);
    if let (Some(Ok(net)), true) = (ready(), folder.is_dir()) {
        let many = std::env::var("LISTEN_MANY").ok().and_then(|n| n.parse().ok()).unwrap_or(40usize).min(12);
        match dictated(&net, &folder, many, false) {
            Ok((wrong, words, count, pieces, took)) => {
                println!("      (dictation: the ear takes {:.4} s for a second of sound; {} utterances came out as {} sayings)", took, count, pieces);
                score.check(&format!("dictation: {} utterances as a microphone would hear them, one after another, heard with {} of {} words wrong ({:.2}%; no more than 7 in the hundred)", count, wrong, words, 100.0 * wrong as f64 / words.max(1) as f64), words > 0 && wrong * 100 <= words * 7, || String::from("too many words wrong"));
            }
            Err(why) => score.check("dictation: utterances as a microphone would hear them", false, || why.clone()),
        }
    }
    // (And where this computer has both kinds of network: the same, heard by the two.)
    if let (true, true, Some(Ok(net))) = (folder.is_dir(), model_file().is_file() && writer_file().is_file(), ready_with(Which::Both)) {
        let many = std::env::var("LISTEN_MANY").ok().and_then(|n| n.parse().ok()).unwrap_or(40usize).min(12);
        match dictated(&net, &folder, many, false) {
            Ok((wrong, words, count, _, _)) => score.check(&format!("dictation: {} utterances as a microphone would hear them, heard by both networks with {} of {} words wrong ({:.2}%; no more than 8 in the hundred)", count, wrong, words, 100.0 * wrong as f64 / words.max(1) as f64), words > 0 && wrong * 100 <= words * 8, || String::from("too many words wrong")),
            Err(why) => score.check("dictation: utterances as a microphone would hear them, heard by both networks", false, || why.clone()),
        }
    }
}
