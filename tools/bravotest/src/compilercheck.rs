//! Bravo's compiler written in Bravo (`src/parts/compiler*.bravo`; STATUS.md, "Theos
//! building itself", step 1), held to the compiler in Rust (`src/bravo`) that it's to
//! replace. So far its first piece: a program's words (`lex.rs`).
//!
//! Both are asked for the words of the same text and what each says is compared, a line a
//! word (where it stands, its kind, what it says, a number's every bit; or the sentence
//! about what's wrong and where). The texts: every Bravo file in the repository as it is
//! (Theos's own parts and programs, and the language's tests, those that must be turned
//! down among them); stretches of those files damaged, a letter taken out, put in or
//! changed, or the text cut short (so most of what a lexer can say is wrong gets said);
//! and texts made up of the pieces a lexer has to be careful about.
//!
//! `COMPILER_ROUNDS=N`: so many damaged stretches and made-up texts (4,000 of each as a
//! rule). `COMPILER_PLAIN=1`: the part run as instructions, not machine code.
//! `COMPILER_LOUD=1`: what stopped the tool, if something did.

use std::path::{Path, PathBuf};

use bravotest::bravo::lex::{self, TextPart, Tok};
use bravotest::bravo::run::Host;

use crate::host_parts::{Counted, Value};
use crate::six::Dice;
use crate::Score;

struct Quiet;

impl Host for Quiet {
    fn show(&mut self, _line: &str) {}
}

/// A text with what would break a line of a listing written out (as the part's `on_a_line`).
fn on_a_line(t: &str) -> String {
    t.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t")
}

/// A program's words as the compiler in Rust has them, a line each (as the part's
/// `words_said`).
fn rust_words(source: &str) -> String {
    let words = match lex::lex(source, 1, 1) {
        Ok(w) => w,
        Err(p) => return format!("problem {}:{}:{}\n", p.line, p.col, p.message),
    };
    let mut out = String::new();
    for w in &words {
        out += &format!("{}:{} ", w.line, w.col);
        match &w.tok {
            Tok::Name(n) => out += &format!("name {}\n", n),
            Tok::TypeName(n) => out += &format!("type {}\n", n),
            Tok::Whole(v, written) => out += &format!("whole {} {}\n", v, written),
            Tok::Number(v, written) => out += &format!("number {:016X} {}\n", v.to_bits(), written),
            Tok::Text(parts) => {
                out += &format!("text {}\n", parts.len());
                for p in parts {
                    match p {
                        TextPart::Lit(t) => out += &format!("    plain {}\n", on_a_line(t)),
                        TextPart::Code(t, line, col) => out += &format!("    worked out at {}:{} {}\n", line, col, on_a_line(t)),
                    }
                }
            }
            Tok::Key(k) => out += &format!("key {} {}\n", *k as u32 + 1, k.word()),
            Tok::Sym(s) => out += &format!("sign {} {}\n", *s as u32 + 1, s.text()),
            Tok::Newline => out += "line end\n",
            Tok::Comment(c) => out += &format!("comment {}\n", on_a_line(c)),
            Tok::Eof => out += "end\n",
        }
    }
    out
}

/// The same from the compiler in Bravo.
fn bravo_words(source: &str) -> Result<String, String> {
    let v = crate::host_parts::run_with("compiler", "words_said", vec![Value::Text(Counted::new(String::from(source)))], &mut Quiet)?;
    Ok(String::from(v.text()))
}

/// Both asked about one text. How many lines they said (words, and a text's pieces), and
/// whether it was a sentence about something wrong; or where they differ.
fn held(source: &str, what: &dyn Fn() -> String) -> Result<(usize, bool), String> {
    let was = rust_words(source);
    let is = bravo_words(source).map_err(|e| format!("{}: {}", what(), e))?;
    if was != is {
        let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), is.lines().collect());
        let k = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
        let before = if k > 0 { a[k - 1] } else { "(the first line)" };
        return Err(format!("{}\n  line {} of what they said, after `{}`:\n    the Rust:  {}\n    the Bravo: {}", what(), k + 1, before, a.get(k).unwrap_or(&"(nothing more)"), b.get(k).unwrap_or(&"(nothing more)")));
    }
    Ok((was.lines().count(), was.starts_with("problem ")))
}

/// Every Bravo file under a folder (not what a build made).
fn files_under(folder: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(folder) else { return };
    let mut inside: Vec<PathBuf> = read.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    inside.sort();
    for p in inside {
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "target" && n != ".git" && n != "test-out" && n != "dist") {
                files_under(&p, out);
            }
        } else if p.extension().is_some_and(|e| e == "bravo") {
            out.push(p);
        }
    }
}

/// What's put in, or put in place of a letter, to damage a text: what a lexer has to be
/// careful about.
const PUT: [&str; 78] = [
    // (Letters of two, three and four bytes, at the edges of how they're written and of
    // what counts as a letter, a capital or a space.)
    "\u{7ff}", "\u{800}", "\u{816}", "\u{e01}", "\u{2126}", "\u{212b}", "\u{3041}", "\u{30fb}", "\u{4e00}", "\u{9fff}", "\u{ac00}", "\u{d7a3}", "\u{fb00}", "\u{ff21}", "\u{ff41}", "\u{fffd}", "\u{10000}",
    "\u{10400}", "\u{10428}", "\u{1d400}", "\u{20000}", "\u{2fa1d}", "\u{e000}", "\u{2028}", "\u{2003}", "\u{1680}", "\u{feff}", "\u{85}", "\u{b}", "\u{c}", "\u{10ffff}", "\u{1e900}", "\u{16f50}", "\u{3ffff}",
    "\"", "{", "}", "\\", "\n", ".", "=", "==", "!=", "!", "0x", "0X", "1e", "e+", "_", "\u{e9}", "\u{c0}", "\u{a0}", "\u{b2}", "\u{663}", "1.", "--", " ", "\t", "\r", "(", "]", "#", "\u{3000}", "\u{1f600}", "\u{1c5}",
    "\u{df}", "9223372036854775808", "0x8000000000000000", "1e999", "<=", ">", "\\n", "\\q", "\"\"", "{\"}\"}", "\u{0}", "$", "~",
];

/// A stretch of a text (some lines of it, or all), damaged in one place.
fn damaged(d: &mut Dice, text: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let many = 1 + d.below(40) as usize;
    let from = d.below(lines.len().max(1) as u64) as usize;
    let mut s: Vec<char> = lines[from.min(lines.len().saturating_sub(1))..(from + many).min(lines.len())].concat().chars().collect();
    if s.is_empty() {
        s.push(' ');
    }
    let at = d.below(s.len() as u64) as usize;
    match d.below(5) {
        0 => {
            s.remove(at);
        }
        1 | 2 => {
            let put: Vec<char> = d.pick(&PUT).chars().collect();
            s.splice(at..at, put);
        }
        3 => {
            let put: Vec<char> = d.pick(&PUT).chars().collect();
            s.splice(at..at + 1, put);
        }
        _ => s.truncate(at),
    }
    s.into_iter().collect()
}

/// Pieces a lexer has to be careful about.
const PIECES: [&str; 96] = [
    "0x1g", "0xFG", "0xag1", "0x_g", "1.x", "1.\u{e9}", "1.\u{4e00}", "\"{f(\"a\\\"}b\")}\"", "\"{\"\\\\\"}\"", "\"{\"\\\u{e9}}\"}\"", "\u{800}x", "\u{10400}x", "x\u{10428}", "\u{1d400}", "\u{4e00}\u{9fff}", "\u{ff21}b",
    "-- \u{2003}\u{2028}", "--\u{800}\u{10400} ", "\u{2126}", "\u{fffd}",
    "0", "7", "42", "1_000_000", "0xff", "0XFF_ff", "0x", "0x_", "0x7fffffffffffffff", "0x8000000000000000", "0x00000000000000000ff", "9223372036854775807", "9223372036854775808", "1.5", "1.", "1.x", "1._a",
    "1..2", "1.5.2", "2e3", "2e", "2e+", "2E-7", "1_.5", "1.5_e3", "1e999", "0.1", "3abc", "3\u{e9}", "name", "_x", "Name", "\u{c9}lan", "\u{e9}lan", "x2", "x\u{b2}", "\u{1c5}x", "and", "is", "not", "div",
    "mod", "or", "end", "if", "then", "returns", "(", ")", "[", "]", ",", ":", ".", "=", "+", "-", "*", "/", "&", "<", "<=", ">", ">=", "==", "!=", "--", "-- a note  ", "--\u{a0}x\u{3000}", "\"\"", "\"a\"",
    "\"a{b}c\"", "\"{\"x}\"}\"", "\"\\n\\t\\\\\\\"\\{\\}\"", "\"{a{b}c}\"", "\"\\q\"",
];

/// A text made up of those pieces.
fn made_up(d: &mut Dice) -> String {
    const BETWEEN: [&str; 8] = [" ", " ", " ", "", "\n", "\n", "\t", "\r\n"];
    let mut out = String::new();
    for _ in 0..1 + d.below(24) {
        out += d.pick(&PIECES);
        out += d.pick(&BETWEEN);
    }
    out
}

/// (files, their words, damaged stretches, made-up texts, the words of those, how many of
/// those texts couldn't be read, how many different sentences were said about them)
type Counts = (usize, usize, usize, usize, usize, usize, usize);

fn same(rounds: usize) -> Result<Counts, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for inside in ["src", "apps", "tools/bravotest/tests", "docs"] {
        files_under(&root.join(inside), &mut files);
    }
    let mut texts = Vec::new();
    let mut words = 0;
    for f in &files {
        let Ok(text) = crate::seen::text(f) else { continue };
        words += held(&text, &|| format!("{}", f.strip_prefix(&root).unwrap_or(f).display()))?.0;
        texts.push(text);
    }
    if texts.len() < 200 {
        return Err(format!("only {} Bravo files were found under {}", texts.len(), root.display()));
    }
    // Every piece by itself, and every two of them side by side and a space apart (so each
    // is tried as the very last thing in a text, and against each other with nothing
    // between).
    let mut pairs = 0;
    for a in PIECES {
        pairs += 1;
        held(a, &|| format!("the text `{}`", a))?;
        for b in PIECES {
            for between in ["", " "] {
                let text = format!("{}{}{}", a, between, b);
                held(&text, &|| format!("the text `{}`", text))?;
                pairs += 1;
            }
        }
    }
    let mut d = Dice(0x51f1_5eed_c0de_0001);
    let (mut more, mut wrong) = (0, 0);
    let mut sentences = std::collections::BTreeSet::new();
    for round in 0..rounds * 2 {
        let text = if round % 2 == 0 { { let k = d.below(texts.len() as u64) as usize; damaged(&mut d, &texts[k]) } } else { made_up(&mut d) };
        let (n, problem) = held(&text, &|| format!("a text {} (round {}):\n{}", if round % 2 == 0 { "damaged" } else { "made up" }, round, text.chars().take(1500).collect::<String>()))?;
        more += n;
        if problem {
            wrong += 1;
            let said = rust_words(&text);
            let sentence = said.trim_end().splitn(3, ':').nth(2).unwrap_or("").chars().filter(|c| !c.is_ascii_digit()).take(40).collect::<String>();
            sentences.insert(sentence);
        }
    }
    Ok((texts.len(), words, rounds, rounds + pairs, more, wrong, sentences.len()))
}

pub fn exact(score: &mut Score) {
    if std::env::var_os("COMPILER_PLAIN").is_none() {
        crate::host_parts::with_machine_code(|code| {
            bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
        });
    }
    let rounds = std::env::var("COMPILER_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(4000);
    let quiet = std::panic::take_hook();
    if std::env::var("COMPILER_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(|| same(rounds)).unwrap_or_else(|e| Err(format!("something stopped the tool: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (files, words, damaged, made, more, wrong, sentences) = *done.as_ref().unwrap_or(&(0, 0, 0, 0, 0, 0, 0));
    score.check(
        &format!(
            "the compiler in Bravo, a program's words: {} Bravo files ({} words), {} damaged stretches of them and {} made-up texts ({} words in those picked by chance; {} of them can't be read, in {} different sentences): each word and each sentence the Rust's",
            files, words, damaged, made, more, wrong, sentences
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}

/// `bravotest compiler speed`: every Bravo file's words read by each compiler, timed.
pub fn speed() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for inside in ["src", "apps", "tools/bravotest/tests", "docs"] {
        files_under(&root.join(inside), &mut files);
    }
    let texts: Vec<String> = files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).collect();
    let bytes: usize = texts.iter().map(|t| t.len()).sum();
    let count = |by_bravo: bool| -> (usize, f64) {
        let mut best = f64::MAX;
        let mut words = 0;
        for _ in 0..5 {
            let began = std::time::Instant::now();
            words = 0;
            for t in &texts {
                words += if by_bravo {
                    crate::host_parts::run_with("compiler", "words_counted", vec![Value::Text(Counted::new(t.clone()))], &mut Quiet).map_or(0, |v| v.whole() as usize)
                } else {
                    lex::lex(t, 1, 1).map_or(0, |w| w.len())
                };
            }
            best = best.min(began.elapsed().as_secs_f64());
        }
        (words, best)
    };
    let (was_words, was) = count(false);
    let (is_words, is) = count(true);
    println!("{} Bravo files, {} KB, {} words ({} by the part)", texts.len(), bytes / 1024, was_words, is_words);
    println!("    the compiler in Rust:  {:.1} ms ({:.0} thousand-millionths of a second a word)", was * 1000.0, was * 1e9 / was_words.max(1) as f64);
    println!("    the compiler in Bravo: {:.1} ms ({:.0} a word): {:.1} times the Rust's", is * 1000.0, is * 1e9 / is_words.max(1) as f64, is / was);
}
