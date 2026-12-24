//! Reading aloud's text side (`src/speech/text.rs`, asking `parts/speaking.bravo`), held to
//! the Rust it was until 24 December 2026 (`src/reference/speech`): every character of
//! Unicode (a letter, a number, a capital, a space); every word of the pronouncing
//! dictionary by the letter-to-sound rules, and in IPA; Theos's own documentation and made-up
//! writing full of numbers, money, times, abbreviations, Roman numerals and signs, sentence
//! by sentence: the words as written and where they start, every sound with its stress and
//! its pause, and the IPA.
//!
//! `bravotest speaking` runs it; `bravotest speaking speed` times both.

use std::path::Path;
use std::time::Instant;

use crate::parts::{ask_values, Value};
use crate::six::Dice;
use crate::Score;

use crate::{speech_new as new, speech_old as old};

fn dictionary() -> Option<Vec<u8>> {
    let xz = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/speech/lexicon.tsv.xz")).ok()?;
    crate::xz::decompress(&xz, xz.len() * 5)
}

fn txt(s: &str) -> Value {
    Value::Text(bravotest::bravo::share::Counted::new(String::from(s)))
}

/// What a text's sentences come to, a line for each.
fn old_lines(text: &str, lex: Option<&old::ipa::Lexicon>) -> Vec<String> {
    old::text::prepare_with(text, lex).iter().map(|s| format!("{} {:?} {} {:?} {:?}", s.start, s.text, s.question, s.ipa, s.phones.iter().map(|p| (p.p, p.stress, p.word_start, p.pause)).collect::<Vec<_>>())).collect()
}

fn new_lines(text: &str, lex: Option<&new::text::Lexicon>) -> Vec<String> {
    new::text::prepare_with(text, lex).iter().map(|s| format!("{} {:?} {} {:?} {:?}", s.start, s.text, s.question, s.ipa, s.phones.iter().map(|p| (p.p, p.stress, p.word_start, p.pause)).collect::<Vec<_>>())).collect()
}

fn differ(a: &[String], b: &[String]) -> Option<String> {
    let k = a.iter().zip(b).position(|(x, y)| x != y).or((a.len() != b.len()).then_some(a.len().min(b.len())))?;
    Some(format!("Rust:  {}\nBravo: {}", a.get(k).map_or("(ends)", |s| s), b.get(k).map_or("(ends)", |s| s)))
}

/// Writing made up to have in it all that's said otherwise than it's written.
fn made_up(d: &mut Dice, words: &[&str]) -> String {
    let odd = [
        "Dr. Smith", "St. Mary", "Main St.", "e.g.", "i.e.", "etc.", "U.S.", "U.S.A.", "USA", "BBC", "TV", "Mr.", "J. R. Tolkien", "No. 5", "no.", "vs.", "ft.", "Mt. Hood", "Prof. X", "Chapter IV", "chapter xii", "Act III", "Part Two", "IV", "MCMXCIX", "Louis XIV", "$5", "$1.01", "$1,234.56", "$0.99", "$", "$x", "5%", "12.5%", "100 %",
        "3:30", "3:05", "3:00", "12:7", "10am", "5pm", "3kg", "7x", "1st", "2nd", "3rd", "11th", "12th", "20th", "100th", "21st", "1984", "1905", "2000", "2026", "1900", "1,984", "999", "1000", "12,345,678", "1234567890123456789", "18446744073709551615", "18446744073709551616", "18446744073709551615th", "9999999999999999999:30", "9999999999999999999.5", "9223372036854775808th", "2100", "2099", "1100", "1099", "1.5.a", "1.5.a.b", "q's", "o's", "e's", "u's", "cs", "es", "section IV", "section iv", "Section XII", "pity", "city", "gravity", "medical", "classically", "music", "public", "99999999999999999999999", "0", "007", "3.14159", "3.", "3.5.", "1.2.3", ".5", "½", "²", "٣", "don't", "it\u{2019}s", "'tis", "dogs'", "James's", "well-known", "a - b", "a \u{2014} b", "(so)", "[so]", "\"so\"", "\u{201c}so\u{201d}", "&", "+", "=", "@", "#", "*", "/", "é", "naïve", "Ærø", "日本", "ß", "ŉ", "ǅ", "kitten", "nation", "electricity", "musically", "precious", "xyzzy", "psst", "hmm", "rhythm", "queue",
        "wait...", "what?!", "no!", "yes?", "yes.\"", "end.)", "a;", "b:", "c,", "...", "?", "!", ".", ",", "\n", "\r\n", "\t", "  ", "\u{a0}", "\u{3000}", "ABOUT THE HOUSE AND ITS PEOPLE", "a.b", "a.", "x.y.z", "file.txt", "www.example.com", "10,20", "10, 20", "1:2:3", "5'6", "5\"", "50%.", "$5.", "$5%", "%", "1%2", "",
    ];
    let mut s = String::new();
    if d.below(4) == 0 {
        // (Sentences long enough to be split, their words short and their joints anywhere:
        // the number of words, and which joint is nearest the middle, are what matters.)
        for _ in 0..1 + d.below(3) {
            let n = 36 + d.below(60);
            for k in 0..n {
                s.push_str(d.pick(&["a", "to", "é", "house", "it's", "7", "&"]));
                s.push_str(match d.below(if k < 8 || k + 8 > n { 4 } else { 16 }) {
                    0 => ", ",
                    1 => *d.pick(&["; ", ": ", ",", " "]),
                    _ => " ",
                });
            }
            s.push_str(". ");
        }
        return s;
    }
    for _ in 0..1 + d.below(70) {
        s.push_str(match d.below(5) {
            0 | 1 => d.pick(words),
            _ => d.pick(&odd),
        });
        s.push_str(match d.below(14) {
            0 => ". ",
            1 => ", ",
            2 => "? ",
            3 => "! ",
            4 => "; ",
            5 => ": ",
            6 => "",
            7 => "\n",
            _ => " ",
        });
    }
    s
}

pub fn exact(score: &mut Score) {
    // (`SPEAKING_ONLY=made`: only the made-up writing, for trying a planted mistake quickly.)
    let quick = std::env::var("SPEAKING_ONLY").is_ok_and(|v| v == "made");
    // Every character there is.
    let mut wrong = Vec::new();
    for (function, was) in [("is_letter", char::is_alphabetic as fn(char) -> bool), ("is_digit", char::is_numeric), ("is_letter_or_digit", char::is_alphanumeric), ("is_capital", char::is_uppercase), ("is_space", char::is_whitespace)] {
        for c in (0..=if quick { 0 } else { 0x10FFFFu32 }).filter_map(char::from_u32) {
            // (A stretch with nothing in it, which is most of Unicode, gone through quickly.)
            if c as u32 > 0x40000 && c as u32 % 61 != 0 && !(0xE0000..0xE0200).contains(&(c as u32)) {
                continue;
            }
            let is = ask_values("speaking", function, vec![Value::Whole(c as i64)]).map(|v| v.truth());
            if is != Some(was(c)) {
                wrong.push(format!("{} of {:x}: {} in Rust", function, c as u32, was(c)));
            }
        }
    }
    score.check("speaking: which characters are letters, digits, capitals and spaces, as in Rust", wrong.is_empty(), || format!("{} otherwise: {}", wrong.len(), wrong.iter().take(12).cloned().collect::<Vec<_>>().join("; ")));

    let Some(lines) = dictionary() else {
        println!("(no pronouncing dictionary here: speaking left out)");
        return;
    };
    let old_lex = old::ipa::Lexicon::new(&[], |_, _| dictionary()).unwrap();
    let new_lex = new::text::Lexicon::new(&[], |_, _| dictionary()).unwrap();
    let mut wrong = Vec::new();
    if old_lex.len() != new_lex.len() {
        wrong.push(format!("{} words in Rust, {} now", old_lex.len(), new_lex.len()));
    }
    // Every word of the dictionary: found there; and by the rules, as if it weren't.
    let all = String::from_utf8(lines.clone()).unwrap();
    let words: Vec<&str> = all.lines().filter_map(|l| l.split('\t').next()).filter(|w| !w.is_empty()).collect();
    let empty = Value::of_bytes(b"zzzz\tz\n".to_vec());
    let empty_old = old::ipa::Lexicon::new(&[], |_, _| Some(b"zzzz\tz\n".to_vec())).unwrap();
    let whole = Value::of_bytes(lines.clone());
    for (k, w) in words.iter().enumerate().take(if quick { 0 } else { usize::MAX }) {
        let found = ask_values("speaking", "looked_up", vec![whole.clone(), txt(w)]);
        if found.as_ref().map(Value::text) != old_lex.get(w) {
            wrong.push(format!("{} looked up: Rust {:?}, Bravo {:?}", w, old_lex.get(w), found.as_ref().map(Value::text)));
        }
        // (By the rules: a fifth of them, each as a sentence of its own.)
        if k % 5 == 0 {
            let s = ask_values("speaking", "sounds_of", vec![txt(w), empty.clone()]);
            let was = old::text::prepare_with(w, Some(&empty_old));
            let is = s.as_ref().map(|s| (s.field(2).map_or("", Value::text), s.field(0).map_or(0, |l| l.items().len())));
            let was = was.first().map_or(("", 0), |s| (s.ipa.as_str(), s.phones.len()));
            if is != Some(was) {
                wrong.push(format!("{} by the rules: Rust {:?}, Bravo {:?}", w, was, is));
            }
        }
    }
    for w in ["", "a", "zz", "zzzzzz", "'", "0", "é", "\u{10ffff}", "aback\t", "kitten's"] {
        let found = ask_values("speaking", "looked_up", vec![whole.clone(), txt(w)]);
        if found.as_ref().map(Value::text) != Some(old_lex.get(w).unwrap_or("")) {
            wrong.push(format!("{:?} looked up: Rust {:?}, Bravo {:?}", w, old_lex.get(w), found.as_ref().map(Value::text)));
        }
    }
    score.check(&format!("speaking: {} words found in the pronouncing dictionary, and a fifth of them said by the letter-to-sound rules, as in Rust", words.len()), wrong.is_empty(), || format!("{} otherwise: {}", wrong.len(), wrong.iter().take(8).cloned().collect::<Vec<_>>().join("\n")));

    // Real writing: Theos's own documentation.
    let mut wrong = Vec::new();
    let mut sentences = 0;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for f in ["README.md", "STATUS.md", "docs/features.md", "docs/real-pc-guide.md", "docs/hardware.md", "docs/bravo-guide.md"].into_iter().take(if quick { 0 } else { 6 }) {
        let text = std::fs::read_to_string(root.join(f)).unwrap_or_default();
        let (was, is) = (old_lines(&text, Some(&old_lex)), new_lines(&text, Some(&new_lex)));
        sentences += is.len();
        if let Some(w) = differ(&was, &is) {
            wrong.push(format!("{}: {}", f, w));
        }
    }
    // And made up.
    let mut d = Dice(0x5bea_4);
    let rounds = std::env::var("SPEAKING_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(1200);
    for round in 0..rounds {
        let text = made_up(&mut d, &words);
        let (was, is) = if round % 4 == 0 { (old_lines(&text, None), new_lines(&text, None)) } else { (old_lines(&text, Some(&old_lex)), new_lines(&text, Some(&new_lex))) };
        sentences += is.len();
        if let Some(w) = differ(&was, &is) {
            wrong.push(format!("made up {}: {}", round, w));
        }
    }
    score.check(&format!("speaking: Theos's documentation and {} pieces of made-up writing, {} sentences, said as in Rust, sound for sound", rounds, sentences), wrong.is_empty(), || format!("{} otherwise; {}", wrong.len(), wrong.iter().take(6).cloned().collect::<Vec<_>>().join("\n")));
}

pub fn speed() {
    let Some(_) = dictionary() else { return };
    let old_lex = old::ipa::Lexicon::new(&[], |_, _| dictionary()).unwrap();
    let new_lex = new::text::Lexicon::new(&[], |_, _| dictionary()).unwrap();
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/features.md")).unwrap_or_default();
    let text: String = text.chars().take(100_000).collect();
    let mut t = [f64::MAX; 5];
    let mut n = 0;
    for _ in 0..3 {
        let at = Instant::now();
        n = old::text::sentences(&text).len();
        t[0] = t[0].min(at.elapsed().as_secs_f64());
        let at = Instant::now();
        let mut all = new::text::sentences(&text);
        t[1] = t[1].min(at.elapsed().as_secs_f64());
        let at = Instant::now();
        old::text::prepare_with(&text, Some(&old_lex));
        t[2] = t[2].min(at.elapsed().as_secs_f64());
        let at = Instant::now();
        all.iter_mut().for_each(|s| s.sound(Some(&new_lex)));
        t[3] = t[3].min(at.elapsed().as_secs_f64());
        let mut all = new::text::sentences(&text);
        let at = Instant::now();
        all.iter_mut().for_each(|s| s.sound(None));
        t[4] = t[4].min(at.elapsed().as_secs_f64());
    }
    println!("100,000 characters, {} sentences: split up in {:.1} ms (Rust {:.1}); each one's sounds and IPA {:.2} ms (Rust {:.3}), its sounds alone {:.2} ms", n, t[1] * 1e3, t[0] * 1e3, t[3] * 1e3 / n as f64, t[2] * 1e3 / n as f64, t[4] * 1e3 / n as f64);
}
