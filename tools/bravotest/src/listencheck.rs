//! Listening (`src/parts/listen.bravo`, on the maths core's `nn` sums through Bravo's `nets`
//! words). First the sums by themselves, on sheets made up at random, held to the same sums
//! done one number at a time. Then, where this computer has the network's file and speech to
//! try it on (`LISTEN_MODEL`, by default `~/.cache/theos-listen/models/english.listen`;
//! `LISTEN_SPEECH`, by default LibriSpeech's test-clean in `~/.cache/theos-listen/speech`),
//! what the part hears in every so-manieth utterance, held to what was said (the words wrong
//! in a hundred) and, where `~/.cache/theos-listen/ref-words.txt` has them, to what the same
//! network worked out plainly hears (`tools/listentest/ref.py --words`).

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
    ] {
        if !numbers(&said(function, &args)?).is_empty() {
            return Err(format!("{}: something came of what doesn't fit", function));
        }
        tried += 1;
    }
    Ok(tried)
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

/// The part made ready with machine code, and the network read from its file (None: this
/// computer hasn't the file; an error: the part couldn't read it).
fn ready() -> Option<Result<Value, String>> {
    let model = std::fs::read(model_file()).ok()?;
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/parts");
    crate::host_parts::given("listen", &std::fs::read_to_string(folder.join("listen.bravo")).unwrap_or_default(), &folder);
    Some(match ask_values("listen", "net_of", vec![Value::of_bytes(model)]) {
        Some(net) if net.field(0).is_some_and(|p| p.text().is_empty()) => Ok(net),
        Some(net) => Err(format!("the file couldn't be read: {}", net.field(0).map_or("", Value::text))),
        None => Err(String::from("the part stopped while reading the file")),
    })
}

fn heard(net: &Value, sound: Vec<u8>) -> Option<String> {
    ask_values("listen", "heard", vec![net.clone(), Value::of_bytes(sound)]).map(Value::into_text)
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
                for line in std::fs::read_to_string(&p).unwrap_or_default().lines() {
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
fn tried(net: &Value, folder: &Path, many: usize, loud: bool) -> (usize, usize, f64, f64, usize, usize) {
    let known: std::collections::HashMap<String, String> = std::fs::read_to_string(home(".cache/theos-listen/ref-words.txt")).unwrap_or_default().lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let (mut wrong, mut words, mut seconds, mut took, mut other, mut compared) = (0, 0, 0.0, 0.0, 0, 0);
    for (path, said) in utterances(folder, many) {
        let Some(sound) = sound_of(&path) else { continue };
        seconds += sound.len() as f64 / 32000.0;
        let t = std::time::Instant::now();
        let got = heard(net, sound).unwrap_or_default();
        took += t.elapsed().as_secs_f64();
        let (e, n) = wrong_words(&said, &got);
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
    let net = match ready() {
        Some(Ok(net)) => net,
        Some(Err(why)) => {
            eprintln!("{}", why);
            return 1;
        }
        None => {
            eprintln!("{} isn't here (tools/listentest/make-listening.py makes it)", model_file().display());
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
    if args.first().is_some_and(|a| a == "wer") {
        let many = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(100);
        let folder = std::env::var_os("LISTEN_SPEECH").map_or_else(|| home(".cache/theos-listen/speech/LibriSpeech/test-clean"), PathBuf::from);
        let (wrong, words, seconds, took, other, compared) = tried(&net, &folder, many, std::env::var_os("LISTEN_LOUD").is_some());
        println!("{:.0} s of speech: {} of {} words wrong ({:.2}%); {:.3} s of work for a second of speech; {} of {} utterances heard otherwise than the plain reference", seconds, wrong, words, 100.0 * wrong as f64 / words.max(1) as f64, took / seconds.max(1e-9), other, compared);
        return 0;
    }
    for path in args {
        let Some(sound) = sound_of(Path::new(path)) else {
            eprintln!("{}: it couldn't be read as sound", path);
            continue;
        };
        let seconds = sound.len() as f64 / 32000.0;
        let t = std::time::Instant::now();
        let got = heard(&net, sound).unwrap_or_else(|| String::from("(the part stopped)"));
        println!("{} ({:.1} s, heard in {:.2} s): {}", path, seconds, t.elapsed().as_secs_f64(), got);
    }
    0
}

pub fn exact(score: &mut Score) {
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let done = std::panic::catch_unwind(sums).unwrap_or_else(|_| Err(String::from("something stopped the program")));
    std::panic::set_hook(quiet);
    score.check(&format!("listening: the sums of networks are the same done a number at a time ({} of them, on sheets made up at random)", done.as_ref().unwrap_or(&0)), done.is_ok(), || done.clone().err().unwrap_or_default());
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

/// A sound file as the sound card would give it: 48,000 samples a second, left and right.
fn card_sound_of(path: &Path) -> Option<Vec<u8>> {
    let out = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(path).args(["-f", "s16le", "-ac", "2", "-ar", "48000", "-"]).output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// Utterances one after another as a microphone would hear them, a second and a half of a
/// quiet room between them, fed to an ear a few hundredths of a second at a time; each
/// saying that ends is heard by the network. The words wrong, the words in all, how many
/// sayings the utterances came out as, and the seconds the ear took for a second of sound.
fn dictated(net: &Value, folder: &Path, many: usize, loud: bool) -> Result<(usize, usize, usize, usize, f64), String> {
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
    let (wrong, words) = wrong_words(&said_all.join(" "), &got_all.join(" "));
    Ok((wrong, words, count, pieces.len(), took))
}

/// `bravotest listen dictate FILE...`: each file as a microphone would hear it, through the
/// ear and the network, and what would be typed.
pub fn dictate(net: &Value, paths: &[String]) -> i32 {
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
            let (typed, now) = crate::host_parts::change("dictation", "written", vec![writing, text(&got)]);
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
    std::panic::set_hook(quiet);
    score.check(&format!("dictation: sounds made up come out as the sayings in them, a sample for a sample what the filter's formula gives, in pieces of any length ({} things looked at)", ear.as_ref().unwrap_or(&0)), ear.is_ok(), || ear.clone().err().unwrap_or_default());
    score.check(&format!("dictation: what's typed for what's heard: capitals, \"I\", the marks said by name ({} lines)", typing.as_ref().unwrap_or(&0)), typing.is_ok(), || typing.clone().err().unwrap_or_default());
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
}
