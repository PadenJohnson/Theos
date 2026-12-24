//! speechtest: Theos's reading aloud (src/speech) on the host PC.
//!
//!   cargo run --release --target <this computer> -- out.wav "Text to say." [--higher] [--slow]
//!       the text as a WAV file (16 kHz mono), and its sentences' sounds on standard output
//!   cargo run --release --target <this computer> -- --sounds "words"
//!       just the sounds each word gets
//!
//! tools/speechtest/check.sh makes a set of sentences and has an offline speech recogniser
//! (Vosk) write down what it hears, as a measure of how understandable the voice is.

extern crate alloc;

#[path = "../../../src/speech/mod.rs"]
#[allow(dead_code)]
mod speech;
#[path = "../../../src/math/mod.rs"]
mod math;
#[path = "../../../src/xz.rs"]
#[allow(dead_code)]
mod xz;
/// The kernel's parts in Bravo, which `speech/text.rs` asks (run as instructions here).
#[allow(dead_code)]
#[path = "../../bravotest/src/host_parts.rs"]
mod parts;
use bravotest::bravo;

static LEXICON: &[u8] = include_bytes!("../../../assets/speech/lexicon.tsv.xz");

fn wav(path: &str, pcm: &[i16], rate: u32) {
    let mut b = Vec::new();
    let data = pcm.len() as u32 * 2;
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for s in pcm {
        b.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// Threads standing in for the kernel's cores (four, or `THREADS` from the environment).
fn threads(n: usize, f: &(dyn Fn(usize) + Sync)) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::env::var("THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(4) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if i >= n {
                    break;
                }
                f(i);
            });
        }
    });
}

/// The host's clock for the voice's timing of 16-bit weights against 32-bit (microseconds).
fn host_us() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
}

/// `--numbers 0|1|2` anywhere: the natural voice's weights as Settings' "Smaller numbers"
/// would have them (0 automatic: timed both ways; 1 16-bit; 2 32-bit); and what was found.
fn numbers(args: &[String]) {
    speech::vits::set_clock(host_us);
    if let Some(n) = args.iter().position(|a| a == "--numbers").and_then(|i| args.get(i + 1)).and_then(|s| s.parse().ok()) {
        speech::vits::set_numbers(n);
    }
}

fn found() {
    match speech::vits::numbers_found() {
        Some((half, 0, _)) => eprintln!("weights kept in {} bits (as chosen)", if half { "16 (the big ones)" } else { "32" }),
        Some((half, full, h)) => eprintln!("weights kept in {} bits (a test convolution: {} us with 32-bit weights, {} us with 16-bit)", if half { "16 (the big ones)" } else { "32" }, full, h),
        None => eprintln!("weights kept in 32 bits (the voice's own, or no quick way to widen 16-bit ones here)"),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    numbers(&args);
    // --parts voice.onnx "text": each sentence decoded a stretch at a time against whole, with
    // margins of 0 to 24 frames: which come out exactly the same.
    if args.get(1).map(|s| s.as_str()) == Some("--parts") {
        speech::vits::set_runner(threads);
        let lex = speech::text::Lexicon::new(LEXICON, xz::decompress).expect("the dictionary");
        let onnx = std::fs::read(&args[2]).unwrap();
        let json = std::fs::read_to_string(format!("{}.json", args[2])).unwrap();
        let v = speech::vits::Voice::load(&onnx, &json).unwrap_or_else(|e| panic!("{}", e));
        println!("the voice decodes each stretch with {} frames either side", v.part_margin());
        let margins: Vec<usize> = (0..=24).step_by(2).chain([v.part_margin()]).collect();
        for (n, s) in speech::text::prepare_with(&args[3], Some(&lex)).iter().enumerate() {
            let ids = v.phoneme_ids(&s.ipa);
            let r = v.check_parts(&ids, n as u64 + 1, &margins);
            let exact: Vec<String> = r.iter().map(|(m, ok)| format!("{}:{}", m, if *ok { "same" } else { "differs" })).collect();
            println!("{} ({} phonemes): {}", s.text, ids.len(), exact.join(" "));
            // How soon the first stretch is ready, against the whole sentence.
            let t = std::time::Instant::now();
            let whole = v.speak_with(&ids, v.noise_scale, v.length_scale, v.noise_w, n as u64 + 1);
            let all = t.elapsed();
            let t = std::time::Instant::now();
            let (mut first, mut parts) = (None, 0);
            v.speak_in_parts(&ids, v.noise_scale, v.length_scale, v.noise_w, n as u64 + 1, &mut |p| {
                first.get_or_insert((t.elapsed(), p.sound.len()));
                parts += 1;
                true
            });
            let (f, flen) = first.unwrap();
            println!("   {:.2} s of speech: whole in {} ms; a stretch at a time, the first ({} ms of sound) in {} ms, all {} in {} ms", whole.len() as f32 / v.rate as f32, all.as_millis(), flen as u32 * 1000 / v.rate, f.as_millis(), parts, t.elapsed().as_millis());
        }
        return;
    }
    // --check: the voice's convolution with 16-bit weights against 32-bit (none apart).
    if args.get(1).map(|s| s.as_str()) == Some("--check") {
        speech::vits::set_runner(threads);
        match speech::vits::check_half() {
            Some(d) => println!("{} the voice's 16-bit weights against 32-bit: largest difference {:e}", if d == 0.0 { "ok   " } else { "FAIL " }, d),
            None => println!("no quick way to widen 16-bit numbers on this processor"),
        }
        return;
    }
    // --vits voice.onnx out.f32 "[1, 41, 0, ...]" [noise_scale length_scale noise_w]: the
    // natural voice from phoneme numbers, as raw 32-bit floats (to compare with Piper's).
    if args.get(1).map(|s| s.as_str()) == Some("--vits") {
        speech::vits::set_runner(threads);
        let onnx = std::fs::read(&args[2]).unwrap();
        let json = std::fs::read_to_string(format!("{}.json", args[2])).unwrap();
        let t = std::time::Instant::now();
        let v = speech::vits::Voice::load(&onnx, &json).unwrap_or_else(|e| panic!("{}", e));
        eprintln!("loaded in {:?}", t.elapsed());
        found();
        let ids: Vec<u32> = args[4].trim_matches(|c| c == '[' || c == ']').split(',').filter_map(|s| s.trim().parse().ok()).collect();
        let s: Vec<f32> = args[5..].iter().take_while(|a| *a != "--numbers").filter_map(|a| a.parse().ok()).collect();
        let (ns, ls, nw) = if s.len() == 3 { (s[0], s[1], s[2]) } else { (v.noise_scale, v.length_scale, v.noise_w) };
        let t = std::time::Instant::now();
        let audio = v.speak_with(&ids, ns, ls, nw, 1);
        let secs = audio.len() as f32 / v.rate as f32;
        eprintln!("{:.2} s of speech in {:?} (real-time factor {:.2})", secs, t.elapsed(), t.elapsed().as_secs_f32() / secs);
        let bytes: Vec<u8> = audio.iter().flat_map(|f| f.to_le_bytes()).collect();
        std::fs::write(&args[3], bytes).unwrap();
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("--sounds") {
        for s in speech::text::prepare(&args[2..].join(" ")) {
            let mut line = String::new();
            for p in &s.phones {
                if p.word_start {
                    line.push_str(" | ");
                }
                line.push_str(speech::synth::PHONES[p.p as usize].code);
                if p.stress {
                    line.push('1');
                }
                line.push(' ');
            }
            println!("{}\n   {}", s.text, line);
        }
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("--ipa") {
        let lex = speech::text::Lexicon::new(LEXICON, xz::decompress).expect("the dictionary");
        for s in speech::text::prepare_with(&args[2..].join(" "), Some(&lex)) {
            println!("{}\n   {}", s.text, s.ipa);
        }
        return;
    }
    let out = &args[1];
    let text = &args[2];
    // out.wav "text" --neural voice.onnx [--rate r]: the natural voice.
    if let Some(k) = args.iter().position(|a| a == "--neural") {
        speech::vits::set_runner(threads);
        let t = std::time::Instant::now();
        let lex = speech::text::Lexicon::new(LEXICON, xz::decompress).expect("the dictionary");
        let onnx = std::fs::read(&args[k + 1]).unwrap();
        let json = std::fs::read_to_string(format!("{}.json", args[k + 1])).unwrap();
        let v = speech::vits::Voice::load(&onnx, &json).unwrap_or_else(|e| panic!("{}", e));
        eprintln!("dictionary ({} words) and voice loaded in {:?}", lex.len(), t.elapsed());
        found();
        let speed: f32 = args.iter().position(|a| a == "--rate").and_then(|i| args.get(i + 1)).and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let t = std::time::Instant::now();
        let mut pcm: Vec<i16> = Vec::new();
        for (n, s) in speech::text::prepare_with(text, Some(&lex)).iter().enumerate() {
            eprintln!("{}", s.ipa);
            let ids = v.phoneme_ids(&s.ipa);
            let audio = v.speak(&ids, speed, n as u64 + 1);
            let peak = audio.iter().fold(0.01f32, |m, &x| m.max(x.abs()));
            pcm.extend(audio.iter().map(|&x| (x * 32000.0 / peak) as i16));
            pcm.extend(std::iter::repeat(0).take(v.rate as usize / 4));
        }
        eprintln!("{:.2} s of speech in {:?}", pcm.len() as f32 / v.rate as f32, t.elapsed());
        wav(out, &pcm, v.rate);
        return;
    }
    let mut v = if args.iter().any(|a| a == "--higher") { speech::Voice::HIGHER } else { speech::Voice::LOWER };
    if args.iter().any(|a| a == "--slow") {
        v.slow = 1.3;
    }
    if let Some(k) = args.iter().position(|a| a == "--rate") {
        v.slow = args[k + 1].parse().unwrap_or(1.0);
    }
    let t = std::time::Instant::now();
    let mut pcm = Vec::new();
    for s in speech::text::prepare(text) {
        pcm.extend(speech::synth::render(&s.phones, s.question, &v));
    }
    eprintln!("{} samples ({:.2} s of speech) in {:?}", pcm.len(), pcm.len() as f32 / 16000.0, t.elapsed());
    wav(out, &pcm, speech::synth::RATE);
}
