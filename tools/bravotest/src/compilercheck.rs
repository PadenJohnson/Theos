//! Bravo's compiler written in Bravo (`src/parts/compiler*.bravo`; STATUS.md, "Theos
//! building itself", step 1), held to the compiler in Rust (`src/bravo`) that it's to
//! replace: a program's words, its tree, what it declares, its values and lines and apps
//! checked, its instructions, and machine code for ARM and for PCs, each piece by itself
//! first and then the whole program from text to image (`made_same`).
//!
//! The words, for one (`lex.rs`): both are asked for the words of the same text and what
//! each says is compared, a line a word (where it stands, its kind, what it says, a number's every bit; or the sentence
//! about what's wrong and where). The texts: every Bravo file in the repository as it is
//! (Theos's own parts and programs, and the language's tests, those that must be turned
//! down among them); stretches of those files damaged, a letter taken out, put in or
//! changed, or the text cut short (so most of what a lexer can say is wrong gets said);
//! and texts made up of the pieces a lexer has to be careful about.
//!
//! `COMPILER_ROUNDS=N`: so many damaged stretches and made-up texts (4,000 of each as a
//! rule). `COMPILER_PLAIN=1`: the part run as instructions, not machine code.
//! `COMPILER_LOUD=1`: what stopped the tool, if something did. `COMPILER_ONLY=words`,
//! `tree`, `form` or another: that piece's check alone. `COMPILER_FEWER=N`: every Nth made-up
//! program only (both for planting mistakes in one piece, a run in seconds; what such a
//! run misses is then tried with all of them).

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

/// The compiler's files: each in the standard form and passing the checker; then every
/// check of what they make.
pub fn all(score: &mut Score, folder: &Path) {
    for part in ["words", "tree", "form", "kits", "check", "files", "values", "lines", "apps", "image", "asked", "steps", "body", "inline", "code", "arm", "pc", "asm", "flow", "keep", "make", "native"] {
        crate::six::part(score, folder, &format!("compiler_{}", part));
    }
    crate::six::part(score, folder, "compiler_said");
    exact(score);
    exact_tree(score);
    exact_form(score);
    exact_declared(score);
    exact_files(score);
    exact_values(score);
    exact_lines(score);
    exact_apps(score);
    exact_quick(score);
    exact_image(score);
    exact_asked(score);
    exact_asm(score);
    exact_machine(score);
    exact_runs(score);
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
    let v = crate::host_parts::run_with("compiler_said", "words_said", vec![Value::Text(Counted::new(String::from(source)))], &mut Quiet)?;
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
const PIECES: [&str; 100] = [
    // (Names of exactly eight bytes with a letter of two bytes in them: a key word is told
    // by its bytes read as one number, and eight bytes with the top one set is the edge.)
    "abcdef\u{e9}", "\u{e9}abcdef", "functio\u{144}", "abc\u{e9}\u{e9}\u{e9}",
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
    let root = crate::host_parts::home().join("../..");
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

/// Whether a piece's check is to be run (`COMPILER_ONLY`).
fn wanted(piece: &str) -> bool {
    std::env::var("COMPILER_ONLY").map_or(true, |only| only.split(',').any(|one| one == piece))
}

/// Every Nth of the made-up programs (`COMPILER_FEWER`; all of them as a rule).
fn fewer(all: Vec<String>) -> Vec<String> {
    let every = std::env::var("COMPILER_FEWER").ok().and_then(|n| n.parse().ok()).unwrap_or(1).max(1);
    all.into_iter().step_by(every).collect()
}

/// `COMPILER_QUICK=images`: of a program with nothing wrong only its images are compared,
/// and the others aren't asked about (for planting mistakes in what makes instructions,
/// where every run counts).
fn only_images() -> bool {
    std::env::var("COMPILER_QUICK").is_ok_and(|q| q == "images")
}

/// `COMPILER_SHARD=K/N`: this run does the Kth (from 0) of every N of the made-up programs
/// and of the files, so that N runs side by side do them all (`tools/lists/compiler`).
fn ours(which: usize) -> bool {
    static SHARD: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();
    let (k, n) = *SHARD.get_or_init(|| {
        let said = std::env::var("COMPILER_SHARD").unwrap_or_default();
        said.split_once('/').and_then(|(k, n)| Some((k.parse().ok()?, n.parse::<usize>().ok()?.max(1)))).unwrap_or((0, 1))
    });
    which % n == k
}

/// Made-up programs as they're made, every Nth kept (`COMPILER_FEWER`; all of them as a
/// rule): the others are let go at once, where keeping all of them to pick from was
/// hundreds of megabytes.
struct Sampled {
    kept: Vec<String>,
    seen: usize,
    every: usize,
}

impl Sampled {
    fn new() -> Sampled {
        Sampled { kept: Vec::new(), seen: 0, every: std::env::var("COMPILER_FEWER").ok().and_then(|n| n.parse().ok()).unwrap_or(1).max(1) }
    }
    fn push(&mut self, program: String) {
        if self.seen % self.every == 0 && ours(self.seen / self.every) {
            self.kept.push(program);
        }
        self.seen += 1;
    }
}

pub fn exact(score: &mut Score) {
    if std::env::var_os("COMPILER_PLAIN").is_none() {
        crate::host_parts::with_machine_code(|code| {
            bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
        });
    }
    if !wanted("words") {
        return;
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

/// `bravotest compiler parts [NAME...]`: each of the kernel's parts made as Theos's `build` makes
/// one, by each compiler, timed, the slowest first.
pub fn parts_speed(names: &[String]) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let folder = crate::host_parts::home().join("../../src/parts");
    let carried = std::fs::read_to_string(crate::host_parts::home().join("../../src/parts.rs")).unwrap_or_default();
    let text = |name: &str| std::fs::read_to_string(folder.join(format!("{}.bravo", name))).ok();
    let numbers = Value::List(Counted::new(crate::host_parts::Items(laid_out().into_iter().map(Value::Whole).collect())));
    let Some(lay) = bravotest::bravo::native::layout() else { return };
    let mut rows = Vec::new();
    for name in carried.lines().filter_map(|l| l.strip_prefix("part!(")?.split('"').nth(1)).filter(|n| names.is_empty() || names.iter().any(|o| o == n)) {
        let mut files: Vec<(String, String)> = Vec::new();
        let mut todo = vec![String::from(name)];
        while let Some(n) = todo.pop() {
            if files.iter().any(|f| f.0 == n) {
                continue;
            }
            let Some(t) = text(&n) else { continue };
            todo.extend(t.lines().filter_map(|l| Some(String::from(l.trim().strip_prefix("use \"")?.split('"').next()?))));
            files.push((n, t));
        }
        let listed = |of: fn(&(String, String)) -> &String| Value::List(Counted::new(crate::host_parts::Items(files.iter().map(|f| Value::Text(Counted::new(of(f).clone()))).collect())));
        let given = vec![Value::Text(Counted::new(files[0].1.clone())), Value::Text(Counted::new(String::from(name))), listed(|f| &f.0), listed(|f| &f.1), Value::Whole(1), Value::Truth(false), Value::Truth(false), numbers.clone()];
        let began = std::time::Instant::now();
        let made = crate::host_parts::run_with("compiler_said", "made_ready", given, &mut Quiet).map_or(0, |v| if let Value::Bytes(b) = v { b.0.len() } else { 0 });
        let by_bravo = began.elapsed().as_secs_f64();
        let began = std::time::Instant::now();
        if let Ok(mut code) = bravotest::bravo::compile_with(&files[0].1, name, &mut |key| files.iter().find(|f| f.0 == key).map(|f| f.1.clone()).ok_or_else(String::new)) {
            bravotest::bravo::native::make_named("aarch64", lay, &mut code, &mut |_| Some(1 << 20));
        }
        rows.push((by_bravo, began.elapsed().as_secs_f64(), String::from(name), files.len(), made));
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (bravo, rust, name, files, made) in &rows {
        println!("{:>12}: {:>7.1} ms, the Rust {:>6.1}; {} files, {} KB made", name, bravo * 1000.0, rust * 1000.0, files, made / 1024);
    }
    println!("{} parts, one after another: {:.1} s, the Rust {:.1}", rows.len(), rows.iter().map(|r| r.0).sum::<f64>(), rows.iter().map(|r| r.1).sum::<f64>());
}

/// `bravotest compiler speed`: every Bravo file's words read by each compiler, timed.
pub fn speed() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let root = crate::host_parts::home().join("../..");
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
                    crate::host_parts::run_with("compiler_said", "words_counted", vec![Value::Text(Counted::new(t.clone()))], &mut Quiet).map_or(0, |v| v.whole() as usize)
                } else {
                    lex::lex(t, 1, 1).map_or(0, |w| w.len())
                };
            }
            best = best.min(began.elapsed().as_secs_f64());
        }
        (words, best)
    };
    // The tree: how many things each file holds, by each.
    let tree = |by_bravo: bool| -> (usize, f64) {
        let mut best = f64::MAX;
        let mut items = 0;
        for _ in 0..3 {
            let began = std::time::Instant::now();
            items = 0;
            for t in &texts {
                items += if by_bravo {
                    crate::host_parts::run_with("compiler_said", "tree_counted", vec![Value::Text(Counted::new(t.clone()))], &mut Quiet).map_or(0, |v| v.whole() as usize)
                } else {
                    bravotest::bravo::read(t).map_or(0, |p| p.items.len())
                };
            }
            best = best.min(began.elapsed().as_secs_f64());
        }
        (items, best)
    };
    // The standard form: every file written out, by each.
    let form = |by_bravo: bool| -> (usize, f64, f64, String) {
        let began = std::time::Instant::now();
        let (mut letters, mut slowest, mut which) = (0, 0.0f64, String::new());
        for (t, f) in texts.iter().zip(&files) {
            let one = std::time::Instant::now();
            letters += if by_bravo { bravo_form(t).map_or(0, |v| v.len()) } else { rust_form(t).len() };
            if one.elapsed().as_secs_f64() > slowest {
                slowest = one.elapsed().as_secs_f64();
                which = format!("{} ({} KB)", f.file_name().unwrap_or_default().to_string_lossy(), t.len() / 1024);
            }
        }
        (letters, began.elapsed().as_secs_f64(), slowest, which)
    };
    // The checker: every file checked through with the files beside it, by each (what
    // comes before it, the words and the tree, read each time too).
    let besides: Vec<Vec<(String, String)>> = files
        .iter()
        .map(|f| {
            let folder = f.parent().unwrap_or(Path::new("."));
            files.iter().filter(|o| o.parent() == Some(folder)).filter_map(|o| Some((o.file_stem()?.to_str()?.to_lowercase(), std::fs::read_to_string(o).ok()?))).collect()
        })
        .collect();
    // (What's handed to the part, the names and the texts of the files beside each, made
    // once for each folder and shared: copying them for every file was most of a second.)
    let handed: Vec<(Value, Value)> = besides
        .iter()
        .map(|beside| {
            let listed = |of: fn(&(String, String)) -> &String| Value::List(Counted::new(crate::host_parts::Items(beside.iter().map(|f| Value::Text(Counted::new(of(f).clone()))).collect())));
            (listed(|f| &f.0), listed(|f| &f.1))
        })
        .collect();
    // (And only read, with their other files: what of the checking is reading.)
    let read_only = || -> f64 {
        let began = std::time::Instant::now();
        for ((f, given_files), t) in files.iter().zip(&handed).zip(&texts) {
            let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let given = vec![Value::Text(Counted::new(t.clone())), Value::Text(Counted::new(String::from(name))), given_files.0.clone(), given_files.1.clone()];
            let _ = crate::host_parts::run_with("compiler_said", "program_counted", given, &mut Quiet);
        }
        began.elapsed().as_secs_f64()
    };
    let only_ready = std::env::args().any(|a| a == "ready");
    let is_read = if only_ready { 0.0 } else { read_only() };
    let checked = |by_bravo: bool| -> (i64, f64, f64, String) {
        let began = std::time::Instant::now();
        let (mut functions, mut slowest, mut which) = (0i64, 0.0f64, String::new());
        for (((f, beside), given_files), t) in files.iter().zip(&besides).zip(&handed).zip(&texts) {
            let one = std::time::Instant::now();
            let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let got = if by_bravo {
                let given = vec![Value::Text(Counted::new(t.clone())), Value::Text(Counted::new(String::from(name))), given_files.0.clone(), given_files.1.clone()];
                crate::host_parts::run_with("compiler_said", "checked_counted", given, &mut Quiet).map_or(0, |v| v.whole())
            } else {
                let mut find = |key: &str| beside.iter().find(|f| f.0 == key).map(|f| f.1.clone()).ok_or_else(|| String::from("no such file"));
                bravotest::bravo::check_with(t, name, &mut find).map_or(0, |code| code.functions.len() as i64)
            };
            functions += got.max(0);
            if one.elapsed().as_secs_f64() > slowest {
                slowest = one.elapsed().as_secs_f64();
                which = format!("{} ({} KB)", name, t.len() / 1024);
            }
        }
        (functions, began.elapsed().as_secs_f64(), slowest, which)
    };
    let nothing = || (0i64, 0.0f64, 0.0f64, String::new());
    let (was_functions, was_checked, _, _) = if only_ready { nothing() } else { checked(false) };
    let (is_functions, is_checked, slowest_checked, which_checked) = if only_ready { nothing() } else { checked(true) };
    // And made ready: every file with nothing wrong compiled to its image's bytes, by each;
    // and the same with machine code in it, for ARM's processors.
    let lay = bravotest::bravo::native::layout();
    let numbers = Value::List(Counted::new(crate::host_parts::Items(laid_out().into_iter().map(Value::Whole).collect())));
    let none = Value::List(Counted::new(crate::host_parts::Items(Vec::new())));
    let ready = |by_bravo: bool, machine: bool| -> (usize, f64, f64, String) {
        let began = std::time::Instant::now();
        let (mut size, mut slowest, mut which) = (0, 0.0f64, String::new());
        for (((f, beside), given_files), t) in files.iter().zip(&besides).zip(&handed).zip(&texts) {
            let one = std::time::Instant::now();
            let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
            size += if by_bravo {
                let given = vec![Value::Text(Counted::new(t.clone())), Value::Text(Counted::new(String::from(name))), given_files.0.clone(), given_files.1.clone(), Value::Whole(1), Value::Truth(false), Value::Truth(false), if machine { numbers.clone() } else { none.clone() }];
                crate::host_parts::run_with("compiler_said", "made_ready", given, &mut Quiet).map_or(0, |v| match v {
                    Value::Bytes(b) => b.0.len(),
                    _ => 0,
                })
            } else {
                let mut find = |key: &str| beside.iter().find(|f| f.0 == key).map(|f| f.1.clone()).ok_or_else(|| String::from("no such file"));
                bravotest::bravo::compile_with(t, name, &mut find).map_or(0, |mut code| match lay.filter(|_| machine) {
                    Some(lay) => {
                        let mut bytes = Vec::new();
                        bravotest::bravo::native::make_named("aarch64", lay, &mut code, &mut |b| {
                            bytes = b.to_vec();
                            Some(1 << 20)
                        });
                        bravotest::bravo::image::to_bytes_for(&code, Some(&bytes), "aarch64", lay, false).len()
                    }
                    None => bravotest::bravo::image::to_bytes(&code, None).len(),
                })
            };
            if one.elapsed().as_secs_f64() > slowest {
                slowest = one.elapsed().as_secs_f64();
                which = format!("{} ({} KB)", name, t.len() / 1024);
            }
        }
        (size, began.elapsed().as_secs_f64(), slowest, which)
    };
    // (`bravotest compiler speed ready`: that alone, by the Bravo alone, for a profiler;
    // `speed ready machine`: with machine code.)
    if only_ready {
        let (size, seconds, slowest, which) = ready(true, std::env::args().any(|a| a == "machine"));
        println!("made ready by the compiler in Bravo: {} KB of images in {:.1} ms; the slowest file {:.1} ms, {}", size / 1024, seconds * 1000.0, slowest * 1000.0, which);
        return;
    }
    let (was_size, was_ready, _, _) = ready(false, false);
    let (is_size, is_ready, slowest_ready, which_ready) = ready(true, false);
    let (was_all, was_machine, _, _) = ready(false, true);
    let (is_all, is_machine, slowest_machine, which_machine) = ready(true, true);
    let (was_letters, was_form, _, _) = form(false);
    let (is_letters, is_form, slowest, which) = form(true);
    let (was_items, was_tree) = tree(false);
    let (is_items, is_tree) = tree(true);
    let (was_words, was) = count(false);
    let (is_words, is) = count(true);
    println!("{} Bravo files, {} KB, {} words ({} by the part)", texts.len(), bytes / 1024, was_words, is_words);
    println!("    the compiler in Rust:  {:.1} ms ({:.0} thousand-millionths of a second a word)", was * 1000.0, was * 1e9 / was_words.max(1) as f64);
    println!("    the compiler in Bravo: {:.1} ms ({:.0} a word): {:.1} times the Rust's", is * 1000.0, is * 1e9 / is_words.max(1) as f64, is / was);
    println!("their trees (the words read first): {} things outside the functions ({} by the part)", was_items, is_items);
    println!("    the compiler in Rust:  {:.1} ms", was_tree * 1000.0);
    println!("    the compiler in Bravo: {:.1} ms: {:.1} times the Rust's", is_tree * 1000.0, is_tree / was_tree);
    println!("written out in the standard form (read into trees first): {} KB ({} by the part)", was_letters / 1024, is_letters / 1024);
    println!("    the compiler in Rust:  {:.1} ms", was_form * 1000.0);
    println!("    the compiler in Bravo: {:.1} ms: {:.1} times the Rust's; the slowest file {:.1} ms, {}", is_form * 1000.0, is_form / was_form, slowest * 1000.0, which);
    println!("checked through (read into trees first, with the files beside each): {} functions in the files with nothing wrong ({} by the part)", was_functions, is_functions);
    println!("    the compiler in Rust:  {:.1} ms", was_checked * 1000.0);
    println!("    the compiler in Bravo: {:.1} ms: {:.1} times the Rust's; the slowest file {:.1} ms, {}", is_checked * 1000.0, is_checked / was_checked, slowest_checked * 1000.0, which_checked);
    println!("    (of the Bravo's, {:.1} ms is reading each with its other files, and {:.1} ms the checking itself)", is_read * 1000.0, (is_checked - is_read) * 1000.0);
    println!("made ready (all of the above, then its instructions and its image): {} KB of images ({} by the part)", was_size / 1024, is_size / 1024);
    println!("    the compiler in Rust:  {:.1} ms", was_ready * 1000.0);
    println!("    the compiler in Bravo: {:.1} ms: {:.1} times the Rust's; the slowest file {:.1} ms, {}", is_ready * 1000.0, is_ready / was_ready, slowest_ready * 1000.0, which_ready);
    println!("    (of the Bravo's, {:.1} ms is what comes after checking)", (is_ready - is_checked) * 1000.0);
    println!("made ready with machine code (ARM's): {} KB of images ({} by the part)", was_all / 1024, is_all / 1024);
    println!("    the compiler in Rust:  {:.1} ms", was_machine * 1000.0);
    println!("    the compiler in Bravo: {:.1} ms: {:.1} times the Rust's; the slowest file {:.1} ms, {}", is_machine * 1000.0, is_machine / was_machine, slowest_machine * 1000.0, which_machine);
    println!("    (the machine code by itself: the Rust {:.1} ms, the Bravo {:.1}: {:.1} times it)", (was_machine - was_ready) * 1000.0, (is_machine - is_ready) * 1000.0, (is_machine - is_ready) / (was_machine - was_ready).max(1e-9));
}

// ---- the tree ----------------------------------------------------------------------------------

/// A program's tree as the compiler in Rust has it, as the part's `tree_said` lists its
/// own: a line a node from the top down, each node's inside after it. Which kind a node is,
/// and what's inside each kind in what order, are written in `compiler_tree.bravo` beside
/// the kinds' numbers; this is the same arrangement made from `ast`.
mod listing {
    use bravotest::bravo::ast::*;

    pub struct Out(pub String);

    #[derive(Default)]
    pub struct N<'a> {
        pub kind: u32,
        pub line: u32,
        pub col: u32,
        pub flag: bool,
        pub value: i64,
        pub kids: usize,
        pub says: &'a str,
        pub more: &'a str,
        pub real: Option<f64>,
        pub lead: &'a [Lead],
        pub trail: Option<&'a str>,
        pub tail: &'a [Lead],
    }

    impl Out {
        pub fn node(&mut self, n: N) {
            self.0 += &format!("{} {}:{} {} {} k{} l{} t{} [{}] [{}]", n.kind, n.line, n.col, n.flag as u8, n.value, n.kids, n.lead.len(), n.tail.len(), super::on_a_line(n.says), super::on_a_line(n.more));
            if let Some(r) = n.real {
                self.0 += &format!(" r{:016X}", r.to_bits());
            }
            self.0.push('\n');
            for (what, notes) in [("lead", n.lead), ("tail", n.tail)] {
                if what == "tail" {
                    if let Some(t) = n.trail {
                        self.0 += &format!("  trail {}\n", super::on_a_line(t));
                    }
                }
                for l in notes {
                    match l {
                        Lead::Blank => self.0 += &format!("  {} blank\n", what),
                        Lead::Comment(c) => self.0 += &format!("  {} comment {}\n", what, super::on_a_line(c)),
                    }
                }
            }
        }
        fn none(&mut self) {
            self.node(N::default());
        }
        fn numbered(&mut self, n: &(i64, String)) {
            self.node(N { kind: 17, value: n.0, says: &n.1, ..N::default() });
        }

        pub fn program(&mut self, p: &Program) {
            self.node(N { kind: 1, kids: p.items.len(), tail: &p.tail, ..N::default() });
            for i in &p.items {
                self.item(i);
            }
        }
        fn fields(&mut self, fields: &[FieldDecl]) {
            for f in fields {
                self.node(N { kind: 3, says: &f.name, flag: f.fresh, kids: 2, lead: &f.lead, line: f.line, trail: f.trail.as_deref(), ..N::default() });
                self.ty(&f.ty);
                self.maybe_expr(f.default.as_ref());
            }
        }
        fn item(&mut self, i: &Item) {
            let about = || N { lead: &i.lead, line: i.line, trail: i.trail.as_deref(), ..N::default() };
            match &i.kind {
                ItemKind::Record(r) => {
                    self.node(N { kind: 2, says: &r.name, kids: r.fields.len(), tail: &r.tail, ..about() });
                    self.fields(&r.fields);
                }
                ItemKind::Choice(c) => {
                    self.node(N { kind: 4, says: &c.name, kids: c.cases.len(), tail: &c.tail, ..about() });
                    for case in &c.cases {
                        self.node(N { kind: 5, says: &case.name, kids: case.fields.len(), lead: &case.lead, line: case.line, trail: case.trail.as_deref(), ..N::default() });
                        for (name, ty) in &case.fields {
                            self.node(N { kind: 6, says: name, kids: 1, ..N::default() });
                            self.ty(ty);
                        }
                    }
                }
                ItemKind::Function(f) => {
                    self.node(N { kind: 7, says: &f.name, flag: f.can_fail, kids: 3, ..about() });
                    self.node(N { kind: 8, kids: f.params.len(), ..N::default() });
                    for p in &f.params {
                        self.node(N { kind: 9, says: &p.name, flag: p.change, kids: 1, line: p.line, ..N::default() });
                        self.ty(&p.ty);
                    }
                    match &f.returns {
                        Some(t) => self.ty(t),
                        None => self.none(),
                    }
                    self.block(&f.body);
                }
                ItemKind::Constant { name, ty, value } => {
                    self.node(N { kind: 10, says: name, kids: 2, ..about() });
                    match ty {
                        Some(t) => self.ty(t),
                        None => self.none(),
                    }
                    self.expr(value);
                }
                ItemKind::Use { name } => self.node(N { kind: 11, says: name, ..about() }),
                ItemKind::UseFile { name } => self.node(N { kind: 12, says: name, ..about() }),
                ItemKind::App { name } => self.node(N { kind: 13, says: name, ..about() }),
                ItemKind::State { fields, tail } => {
                    self.node(N { kind: 14, kids: fields.len(), tail, ..about() });
                    self.fields(fields);
                }
                ItemKind::Window { title, size, when, body } => {
                    self.node(N { kind: 15, kids: 4, ..about() });
                    self.expr(title);
                    match size {
                        Some((wide, tall)) => {
                            self.node(N { kind: 16, kids: 2, ..N::default() });
                            self.numbered(wide);
                            self.numbered(tall);
                        }
                        None => self.none(),
                    }
                    self.maybe_expr(when.as_ref());
                    self.block(body);
                }
            }
        }
        fn ty(&mut self, t: &TypeExpr) {
            match t {
                TypeExpr::Name(n, line) => self.node(N { kind: 20, says: n, line: *line, ..N::default() }),
                TypeExpr::Any(n, line) => self.node(N { kind: 21, says: n, line: *line, ..N::default() }),
                TypeExpr::List(t) => {
                    self.node(N { kind: 22, kids: 1, ..N::default() });
                    self.ty(t);
                }
                TypeExpr::Table(k, v) => {
                    self.node(N { kind: 23, kids: 2, ..N::default() });
                    self.ty(k);
                    self.ty(v);
                }
                TypeExpr::Maybe(t) => {
                    self.node(N { kind: 24, kids: 1, ..N::default() });
                    self.ty(t);
                }
            }
        }
        fn block(&mut self, b: &Block) {
            self.node(N { kind: 30, kids: b.stmts.len(), tail: &b.tail, ..N::default() });
            for s in &b.stmts {
                self.stmt(s);
            }
        }
        fn maybe_block(&mut self, b: Option<&Block>) {
            match b {
                Some(b) => self.block(b),
                None => self.none(),
            }
        }
        fn maybe_expr(&mut self, e: Option<&Expr>) {
            match e {
                Some(e) => self.expr(e),
                None => self.none(),
            }
        }
        fn pointer(&mut self, p: Option<&Pressed>) {
            let Some(p) = p else { return self.none() };
            self.node(N { kind: 66, says: &p.x, more: &p.y, kids: 2, line: p.line, trail: p.trail.as_deref(), ..N::default() });
            match &p.steps {
                Some(s) => self.node(N { kind: 73, says: s, ..N::default() }),
                None => self.none(),
            }
            self.block(&p.does);
        }
        fn stmt(&mut self, s: &Stmt) {
            let about = || N { lead: &s.lead, line: s.line, trail: s.trail.as_deref(), ..N::default() };
            match &s.kind {
                StmtKind::Let { var, name, ty, value } => {
                    self.node(N { kind: 31, says: name, flag: *var, kids: 2, ..about() });
                    match ty {
                        Some(t) => self.ty(t),
                        None => self.none(),
                    }
                    self.expr(value);
                }
                StmtKind::Assign { place, value } => {
                    self.node(N { kind: 32, kids: 2, ..about() });
                    self.expr(place);
                    self.expr(value);
                }
                StmtKind::If { branches, otherwise } => {
                    self.node(N { kind: 33, kids: branches.len() + 1, ..about() });
                    for (cond, body) in branches {
                        self.node(N { kind: 34, kids: 2, ..N::default() });
                        match cond {
                            Cond::Expr(e) => self.expr(e),
                            Cond::Have { name, value } => {
                                self.node(N { kind: 35, says: name, kids: 1, ..N::default() });
                                self.expr(value);
                            }
                        }
                        self.block(body);
                    }
                    self.maybe_block(otherwise.as_ref());
                }
                StmtKind::While { cond, body } => {
                    self.node(N { kind: 36, kids: 2, ..about() });
                    self.expr(cond);
                    self.block(body);
                }
                StmtKind::Repeat { count, body } => {
                    self.node(N { kind: 37, kids: 2, ..about() });
                    self.expr(count);
                    self.block(body);
                }
                StmtKind::ForEach { change, name, second, over, body } => {
                    self.node(N { kind: 38, says: name, more: second.as_deref().unwrap_or(""), flag: *change, kids: 2, ..about() });
                    self.expr(over);
                    self.block(body);
                }
                StmtKind::ForRange { name, from, to, step, body } => {
                    self.node(N { kind: 39, says: name, kids: 4, ..about() });
                    self.expr(from);
                    self.expr(to);
                    self.maybe_expr(step.as_ref());
                    self.block(body);
                }
                StmtKind::When { subject, arms, otherwise } => {
                    self.node(N { kind: 40, kids: arms.len() + 2, ..about() });
                    self.expr(subject);
                    for a in arms {
                        self.node(N { kind: 41, kids: 2, lead: &a.lead, line: a.line, trail: a.trail.as_deref(), ..N::default() });
                        self.node(N { kind: 42, kids: a.patterns.len(), ..N::default() });
                        for p in &a.patterns {
                            match p {
                                Pattern::Case { name, bindings, line } => {
                                    self.node(N { kind: 43, says: name, kids: bindings.len(), line: *line, ..N::default() });
                                    for b in bindings {
                                        self.node(N { kind: 73, says: b, ..N::default() });
                                    }
                                }
                                Pattern::Whole(v, raw) => self.node(N { kind: 44, value: *v, says: raw, ..N::default() }),
                                Pattern::Text(t) => self.node(N { kind: 45, says: t, ..N::default() }),
                                Pattern::Truth(t) => self.node(N { kind: 46, flag: *t, ..N::default() }),
                            }
                        }
                        self.block(&a.body);
                    }
                    self.maybe_block(otherwise.as_ref());
                }
                StmtKind::Return(v) => {
                    self.node(N { kind: 47, kids: 1, ..about() });
                    self.maybe_expr(v.as_ref());
                }
                StmtKind::Leave => self.node(N { kind: 48, ..about() }),
                StmtKind::Skip => self.node(N { kind: 49, ..about() }),
                StmtKind::Show(e) | StmtKind::Fail(e) | StmtKind::Call(e) | StmtKind::Label(e) => {
                    let kind = match &s.kind {
                        StmtKind::Show(_) => 50,
                        StmtKind::Fail(_) => 51,
                        StmtKind::Call(_) => 52,
                        _ => 57,
                    };
                    self.node(N { kind, kids: 1, ..about() });
                    self.expr(e);
                }
                StmtKind::Try { call, body } => {
                    self.node(N { kind: 53, kids: 2, ..about() });
                    self.expr(call);
                    self.block(body);
                }
                StmtKind::Together(b) | StmtKind::Column(b) | StmtKind::Row(b) => {
                    let kind = match &s.kind {
                        StmtKind::Together(_) => 54,
                        StmtKind::Column(_) => 55,
                        _ => 56,
                    };
                    self.node(N { kind, kids: 1, ..about() });
                    self.block(b);
                }
                StmtKind::Button { label, does } | StmtKind::Item { label, does } => {
                    self.node(N { kind: if matches!(s.kind, StmtKind::Button { .. }) { 58 } else { 72 }, kids: 2, ..about() });
                    self.expr(label);
                    self.block(does);
                }
                StmtKind::Field { label, into, lines } => {
                    self.node(N { kind: 59, kids: 3, ..about() });
                    self.expr(label);
                    self.expr(into);
                    match lines {
                        Some(n) => self.numbered(n),
                        None => self.none(),
                    }
                }
                StmtKind::Slider { label, low, high, into } => {
                    self.node(N { kind: 60, kids: 4, ..about() });
                    for e in [label, low, high, into] {
                        self.expr(e);
                    }
                }
                StmtKind::Tick { label, into } => {
                    self.node(N { kind: 61, kids: 2, ..about() });
                    self.expr(label);
                    self.expr(into);
                }
                StmtKind::Space => self.node(N { kind: 62, ..about() }),
                StmtKind::Every { seconds, does } => {
                    self.node(N { kind: 63, kids: 2, ..about() });
                    self.expr(seconds);
                    self.block(does);
                }
                StmtKind::Pick { items, into } => {
                    self.node(N { kind: 64, kids: 2, ..about() });
                    self.expr(items);
                    self.expr(into);
                }
                StmtKind::Canvas { wide, tall, fills, draws, pressed, dragged, released, scrolled } => {
                    self.node(N { kind: 65, flag: *fills, kids: 7, ..about() });
                    self.numbered(wide);
                    self.numbered(tall);
                    self.block(draws);
                    for p in [pressed, dragged, released, scrolled] {
                        self.pointer(p.as_ref());
                    }
                }
                StmtKind::Typed { key, does } => {
                    self.node(N { kind: 67, says: key, kids: 1, ..about() });
                    self.block(does);
                }
                StmtKind::Opened { place, does } => {
                    self.node(N { kind: 68, says: place, kids: 1, ..about() });
                    self.block(does);
                }
                StmtKind::Closing { does } => {
                    self.node(N { kind: 69, kids: 1, ..about() });
                    self.block(does);
                }
                StmtKind::Dialog { title, body } | StmtKind::Menu { title, body } => {
                    self.node(N { kind: if matches!(s.kind, StmtKind::Dialog { .. }) { 70 } else { 71 }, kids: 2, ..about() });
                    self.expr(title);
                    self.block(body);
                }
            }
        }
        fn expr(&mut self, e: &Expr) {
            let at = || N { line: e.line, col: e.col, ..N::default() };
            match &e.kind {
                ExprKind::Whole(v, raw) => self.node(N { kind: 80, value: *v, says: raw, ..at() }),
                ExprKind::Number(v, raw) => self.node(N { kind: 81, real: Some(*v), says: raw, ..at() }),
                ExprKind::Text(pieces) => {
                    self.node(N { kind: 82, kids: pieces.len(), ..at() });
                    for p in pieces {
                        match p {
                            TextPiece::Lit(t) => self.node(N { kind: 83, says: t, ..N::default() }),
                            TextPiece::Code(e) => self.expr(e),
                        }
                    }
                }
                ExprKind::Truth(t) => self.node(N { kind: 84, flag: *t, ..at() }),
                ExprKind::Nothing => self.node(N { kind: 85, ..at() }),
                ExprKind::Name(n) => self.node(N { kind: 86, says: n, ..at() }),
                ExprKind::Call { name, args } => {
                    self.node(N { kind: 87, says: name, kids: args.len(), ..at() });
                    for a in args {
                        self.node(N { kind: 88, flag: a.change, kids: 1, ..N::default() });
                        self.expr(&a.value);
                    }
                }
                ExprKind::Construct { ty, fields } => {
                    self.node(N { kind: 89, says: ty, kids: fields.len(), ..at() });
                    for (name, value) in fields {
                        self.node(N { kind: 90, says: name, kids: 1, ..N::default() });
                        self.expr(value);
                    }
                }
                ExprKind::Field(of, name) => {
                    self.node(N { kind: 91, says: name, kids: 1, ..at() });
                    self.expr(of);
                }
                ExprKind::Index(of, item) => {
                    self.node(N { kind: 92, kids: 2, ..at() });
                    self.expr(of);
                    self.expr(item);
                }
                ExprKind::List(items) => {
                    self.node(N { kind: 93, kids: items.len(), ..at() });
                    for i in items {
                        self.expr(i);
                    }
                }
                ExprKind::Table(entries) => {
                    self.node(N { kind: 94, kids: entries.len(), ..at() });
                    for (k, v) in entries {
                        self.node(N { kind: 95, kids: 2, ..N::default() });
                        self.expr(k);
                        self.expr(v);
                    }
                }
                ExprKind::Unary(op, inner) => {
                    self.node(N { kind: 96, value: (*op == UnOp::Not) as i64, kids: 1, ..at() });
                    self.expr(inner);
                }
                ExprKind::Binary(op, l, r) => {
                    self.node(N { kind: 97, value: *op as i64, kids: 2, ..at() });
                    self.expr(l);
                    self.expr(r);
                }
                ExprKind::OrElse(l, r) => {
                    self.node(N { kind: 98, kids: 2, ..at() });
                    self.expr(l);
                    self.expr(r);
                }
                ExprKind::Try(inner, fallback) => {
                    self.node(N { kind: 99, kids: 2, ..at() });
                    self.expr(inner);
                    self.maybe_expr(fallback.as_deref());
                }
                ExprKind::Paren(inner) => {
                    self.node(N { kind: 100, kids: 1, ..at() });
                    self.expr(inner);
                }
                ExprKind::From { name, over, filter, sort, select } => {
                    self.node(N { kind: 101, says: name, kids: 4, ..at() });
                    self.expr(over);
                    for part in [filter, sort, select] {
                        self.maybe_expr(part.as_deref());
                    }
                }
                ExprKind::Noted { before, value, after, below } => {
                    let lead: Vec<Lead> = before.iter().cloned().map(Lead::Comment).collect();
                    let tail: Vec<Lead> = below.iter().cloned().map(Lead::Comment).collect();
                    self.node(N { kind: 102, kids: 1, lead: &lead, trail: after.as_deref(), tail: &tail, ..at() });
                    self.expr(value);
                }
            }
        }
    }
}

/// A program's tree as the compiler in Rust has it, listed; or what's wrong with it.
fn rust_tree(source: &str) -> String {
    match bravotest::bravo::read(source) {
        Ok(p) => {
            let mut out = listing::Out(String::new());
            out.program(&p);
            out.0
        }
        Err(p) => format!("problem {}:{}:{}\n", p.line, p.col, p.message),
    }
}

/// The same from the compiler in Bravo.
fn bravo_tree(source: &str) -> Result<String, String> {
    let v = crate::host_parts::run_with("compiler_said", "tree_said", vec![Value::Text(Counted::new(String::from(source)))], &mut Quiet)?;
    Ok(String::from(v.text()))
}

/// Both asked for one text's tree. How many lines they said, and whether it was a
/// sentence about something wrong; or where they differ.
fn held_tree(source: &str, what: &dyn Fn() -> String) -> Result<(usize, bool), String> {
    let was = rust_tree(source);
    let is = bravo_tree(source).map_err(|e| format!("{}: {}", what(), e))?;
    if was != is {
        let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), is.lines().collect());
        let k = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
        let before: Vec<&str> = a[k.saturating_sub(4)..k].to_vec();
        return Err(format!(
            "{}\n  line {} of what they said, after:\n      {}\n    the Rust:  {}\n    the Bravo: {}",
            what(),
            k + 1,
            before.join("\n      "),
            a.get(k).unwrap_or(&"(nothing more)"),
            b.get(k).unwrap_or(&"(nothing more)")
        ));
    }
    Ok((was.lines().count(), was.starts_with("problem ")))
}

/// A whole text damaged in one place: a letter (as `damaged`), or a line taken out, said
/// twice, or changed places with the next.
fn damaged_whole(d: &mut Dice, text: &str) -> String {
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    if lines.len() < 2 || d.below(3) == 0 {
        let mut s: Vec<char> = text.chars().collect();
        if s.is_empty() {
            s.push(' ');
        }
        let at = d.below(s.len() as u64) as usize;
        match d.below(4) {
            0 => {
                s.remove(at);
            }
            1 | 2 => {
                let put: Vec<char> = d.pick(&PUT).chars().collect();
                s.splice(at..at, put);
            }
            _ => s.truncate(at),
        }
        return s.into_iter().collect();
    }
    let at = d.below(lines.len() as u64 - 1) as usize;
    match d.below(3) {
        0 => {
            lines.remove(at);
        }
        1 => lines.insert(at, lines[at]),
        _ => lines.swap(at, at + 1),
    }
    lines.concat()
}

/// Lines a parser has to be careful about: every kind of statement and value, written
/// right and written wrong.
const LINES: &[&str] = &[
    "let a = 1", "var b: whole = 2", "let c: list of text = []", "var d: table of text to whole = [:]", "let e: maybe Thing = nothing", "let f", "var g: = 3", "let H = 1", "let if = 2", "x = 1", "x.y[2].z = a + b * c",
    "x + 1", "show x", "show", "fail \"no\"", "fail", "return", "return x", "return x y", "leave", "skip", "leave now", "f()", "f(1, change x)", "f(1,)", "f(,)", "f(1 2)", "f(a)(b)", "try f()", "try f() else", "let v = try f() else 0",
    "let v = try f()", "try f() else\nshow problem\nend", "try f() else -- why\nend", "try x.y(1) else\nend", "try 5 else\nend", "if a then\nend", "if a then\nelse\nend", "if a then\nelse if b then\nelse\nend",
    "if have v = f() then\nshow v\nend", "if have V = f() then\nend", "if a\nend", "if a then", "if a then\nend extra", "if a then -- one\n-- two\nelse -- three\n-- four\nend -- five", "if a then\nx = 1\n-- about the else\nelse\nx = 2\nend",
    "if a then\n    x = 1\n        -- further in\nelse\nend", "while a < 3\nend", "while\nend", "repeat 3 times\nend", "repeat 3\nend", "for each x in xs\nend", "for each change x in xs\nend", "for each k, v in t\nend",
    "for each in xs\nend", "for i from 1 to 10\nend", "for i from 1 to 10 step 2\nend", "for i from 1\nend", "for 3 from 1 to 2\nend", "when x\nis a\nshow 1\nis b(c, d), e\nis 3, -4\nis \"t\"\nis true, false\nelse\nshow 2\nend",
    "when x\nend", "when x\nis\nend", "when x\nis -a\nend", "when x\nis \"a{b}\"\nend", "when x\nshow 1\nend", "when x\n-- before is\nis a -- after is\n-- inside\n-- before else\nelse -- after else\nend",
    "when x\nis a(B)\nend", "together\nf()\nlet v = g()\nend", "together", "together = 1", "function g()\nend", "record R\nend", "choice C\nend", "let s = \"a{b + 1}c{\"d\"}\"", "let s = \"{}\"", "let s = \"{1 2}\"",
    "let s = \"{a -- note\n}\"", "let s = \"{f(1, -- note\n2)}\"", "let n = -x", "let n = - - x", "let n = not a is b", "let n = not not a", "let n = a is not b", "let n = a < b < c", "let n = a is b is c", "let n = a or else b",
    "let n = a or b or else c or d", "let n = a or else b or else c", "let n = a and b or c and d", "let n = a + b - c * d / e div f mod g & h", "let n = (a)", "let n = ()", "let n = (a", "let n = [1, 2, 3]",
    "let n = [1, 2: 3]", "let n = [1: 2, 3: 4]", "let n = [:]", "let n = [: 1]", "let n = [\n    -- first\n    1, -- one\n    2,\n    -- last\n]", "let n = [\n    -- only\n]", "let n = [1 -- one\n]", "let n = f(\n    a, -- the a\n    -- before b\n    b\n    -- below\n)",
    "let n = Thing(a: 1, b: 2)", "let n = Thing(1)", "let n = Thing", "let n = Thing(a: 1,)", "let n = thing.field.other[1][2]", "let n = thing.Field", "let n = thing.", "let n = thing[", "let n = from x in xs", "let n = from x in xs where x > 1 sort by x select x * 2",
    "let n = from x in xs select x where x", "let n = from x in xs sort x", "let n = from", "let n = from + 1", "let n = 1.5 + 0x10 + 1_000", "let n = true and false or nothing", "let n = try f() else try g() else 0", "let n = x[1].y(2)",
    "let n = column", "column", "label \"x\"", "space", "button", "let n = a +\n    b", "let n = a\n    + b", "f(a,\n  b)", "-- a note\nlet n = 1 -- trailing\n\n\n-- another", "let n = 1 2", "end", "else", "is a", "then", "x = = 1", "let n = a b",
    "let n = ((((((((((((((((((((((((((((((((((((((((a))))))))))))))))))))))))))))))))))))))))", "let n = a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a",
    "let n = [[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[1]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]","let n = - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - x",
    // (What the first planting of mistakes showed wasn't tried: comments before an `else`
    // some further in than it and some not; comparisons chained with each of the signs;
    // `not` after a sign; a pointer's word where there's no canvas.)
    "if a then\n    x = 1\n        -- further in\n-- about the else\nelse\nend", "if a then\n-- one\n\n        -- two\n-- three\nelse\nend", "when x\nis a\n        -- far\n-- near\nis b\nend",
    "when x\nis a\n        -- far\n\n-- near\nelse\nend", "let n = a < b <= c", "let n = a <= b > c", "let n = a > b >= c", "let n = a >= b is c", "let n = a is b < c", "let n = a + not b", "let n = -not a", "let n = a < not b",
    "let n = a & not not b", "pressed x, y does", "dragged a", "scrolled x",
    // (What planting mistakes in the standard form showed wasn't tried: values that need
    // brackets only in one place; comments inside brackets inside brackets; blank lines
    // before a `when`'s first arm.)
    "repeat a or else 3 times\nend", "for i from a or else 1 to b or else 9 step c or else 2\nend", "if have v = a or else b then\nend", "let n = [a or else b: 1, try f() else 2: 3]", "let n = (a < b) is c", "let n = a is (b < c)",
    "let n = (a is b) is not (c is d)", "let n = [\n    -- one\n    [\n        -- two\n        1,\n        f(\n            -- three\n            2,\n        ),\n    ],\n]", "let n = f(g(\n    -- deep\n    1), [h(2, -- beside\n    3)])",
    "when x\n\nis a\n\nis b\n\n-- last\n\nelse\n\nend", "when x\n\n-- before the first\n\nis a\nend", "let n = (from x in f(\n    -- why\n    a) where p or q sort by r or else s select t or u)", "let n = -(-a) - -b", "let n = (try f()).x + (try g())[1]",
    // (What the second planting in the tree showed wasn't tried: a type called `table`,
    // `list` or `any` with nothing after it that makes it more; `not` after `and`.)
    "let n: table = 1", "let n: list = 1", "let n: any = 1", "let n: thing of whole = 1", "let n: any thing = 1", "let n: table to whole = 1", "let n = a and not b is c", "let n = a or not b < c and d", "let n = a and not not b is c",
    "var", "let n = \"a\" & \"b\" is \"ab\"", "x.y = try f(change x.y)", "let n = a.b.c.d.e(1)",
];

/// Lines of a window's description.
const THINGS: &[&str] = &[
    "column\nlabel \"a\"\nend", "row\nspace\nend", "column\nend extra", "label", "label \"n: {n}\" -- note", "button \"Add\" does\nn = n + 1\nend", "button \"Add\"\nend", "button \"Add\" does\nlabel \"x\"\nend", "field \"Name\" into name",
    "field \"Notes\" into notes lines 8", "field \"Name\"", "field \"Notes\" into notes lines x", "tick \"Done\" into done", "tick \"Done\" into", "slider \"Speed\" from 0 to 10 into speed", "slider \"Speed\" from 0 into speed",
    "slider \"Speed\" to 10", "slider \"Speed\" from 0 to 10", "space", "space 3", "every 2 seconds does\nn = n + 1\nend", "every 2 does\nend", "every 2 seconds\nend", "pick names into chosen", "pick names", "canvas 300 by 200\ncircle(1, 2, 3)\nend",
    "canvas fills\nend", "canvas 300\nend", "canvas x by 2\nend", "canvas fills\npressed x, y does\nshow x\ndragged x, y does\nreleased x, y does\nscrolled x, y, steps does\nend", "canvas fills\ndragged x, y does\npressed x, y does\nend",
    "canvas fills\npressed x, y does\npressed x, y does\nend", "canvas fills\nscrolled x, y does\nend", "canvas fills\npressed x does\nend", "canvas fills\npressed x, y\nend", "canvas fills\nlet pressed = 1\npressed = 2\nend",
    "every 2 seconds does\nlabel \"x\"\nend", "item \"Open\" does\nspace\nend", "typed key does\nlabel \"x\"\nend", "closing does\nspace\nend", "opened place does\nspace\nend", "column\npressed x, y does\nend",
    "canvas fills\nend\ncolumn\ndragged a, b does\nend", "column\nscrolled a\nend",
    "slider \"S\" from 0 to 1 into f(1, 2)", "pick xs into f(1, 2)", "field \"N\" into g(1, 2) lines 2", "tick \"T\" into h(1, 2)", "slider \"S\" from f(1, 2) to g(3, 4) into h.x[1]", "slider \"S\" from a or else 1 to b or else 2 into c", "pick f(1, 2) into chosen[1].x", "field f(1, 2) into name.first lines 2", "tick g(1, 2) into done[2]",
    "typed key does\nshow key\nend", "typed does\nend", "opened place does\nend", "closing does\nend", "dialog \"Sure?\"\nbutton \"Yes\" does\nend\nend", "menu \"File\"\nitem \"Open\" does\nend\nitem \"Close\"\nend", "let x = 1", "together\nf()\nend",
];

/// What can stand outside the functions, written right and written wrong.
const ITEMS: &[&str] = &[
    "use graphics", "use \"shapes\"", "use \"a{b}\"", "use", "use Graphics", "use 3", "let top = 1", "let top: list of whole = [1, 2]", "var top = 1", "let top", "app \"Thing\"", "app \"a{b}\"", "app = 1", "app",
    "record Point\n    x: number\n    y: number = 0 -- starts here\n    -- last\nend", "record point\nend", "record Point\n    X: number\nend", "record Point\n    x number\nend", "record Point\n    x: \nend", "record Point extra\nend", "record Point\nend extra",
    "record Point\nend -- note", "choice Shape\n    circle(radius: number)\n    box(wide: number, tall: number)\n    dot -- nothing in it\nend", "choice Shape\n    Circle\nend", "choice Shape\n    circle(radius)\nend", "choice Shape\n    circle(\nend",
    "function f(a: whole, change b: list of text) returns number can fail\nend", "function f(a: any T, b: list of any T) returns maybe T\nend", "function f() can\nend", "function f() returns\nend", "function f(a)\nend", "function f(a: whole,)\nend",
    "function F()\nend", "function f(\nend", "function f()", "function f()\nend end", "state\n    count: whole = 0\n    fresh name: text = \"\"\n    fresh: truth = false\nend", "state\n    count\nend", "state = 1", "state extra\nend",
    "window \"W\" when shown(\n    -- why\n    1, 2)\n    label \"x\"\nend", "window \"W\" when showing(1, 2)\nend", "window \"W\" size 3 by 4 when shown.now[1]\nend", "choice Shape\n\n    -- first\n    circle\n\n    -- second\n    dot\n\n    -- after\n\nend", "record Point\n\n    -- first\n    x: number\n\n    -- second\n    y: number\n\nend",
    "state\n\n    -- first\n    a: whole = 1\n\n    -- second\n    fresh b: text = \"\"\nend", "-- top\n\n\nlet a = 1\n\n\n-- about b\nlet b = 2\nuse graphics\nuse \"x\"\n\n\nuse data\n-- the end\n\n",
    "window \"Main\"\nlabel \"x\"\nend", "window \"Main\" size 300 by 200\nend", "window \"Other\" when showing\nend", "window \"Main\" size 300\nend", "window \"a{b}\"\nend", "window\nend",
];

/// The made-up programs: every careful line by itself in a function, in one with no
/// `end`, and every two one after the other; every thing of a window the same way in a
/// window; every item alone and in pairs; and every shape at every depth round the most
/// allowed.
fn made_up_programs() -> Vec<String> {
    let mut out = Vec::new();
    // Every careful line by itself in a function, every thing by itself in a window, every
    // item by itself; and every two lines, things and items one after the other.
    for a in LINES {
        out.push(format!("function f()\n{}\nend\n", a));
        out.push(format!("function f()\n{}", a));
        for b in LINES {
            out.push(format!("function f()\n{}\n{}\nend\n", a, b));
        }
    }
    for a in THINGS {
        out.push(format!("window \"W\"\n{}\nend\n", a));
        for b in THINGS {
            out.push(format!("window \"W\"\n{}\n{}\nend\n", a, b));
        }
    }
    for a in ITEMS {
        out.push(String::from(*a));
        out.push(format!("{}\n", a));
        for b in ITEMS {
            out.push(format!("{}\n{}\n", a, b));
        }
    }
    // How deep things may be inside each other, tried at the edge: each shape so many
    // deep, for every depth from well short of the most allowed to past it, so a count
    // that's one out anywhere moves the depth at which the two say "too deeply".
    for n in 30..=126usize {
        for inner in ["a", "-a", "not a", "a.b", "a[1]", "f(a)", "[a]", "from x in xs", "try f()", "a + b", "a is b", "\"{a}\"", "T(a: 1)", "a or else b", "[1: a]", "from x in xs where a select b", "- - a", "not not a", "a < not b"] {
            for (open, close) in [("(", ")"), ("[", "]"), ("f(", ")"), ("T(a: ", ")"), ("\"{", "}\""), ("[1: ", "]"), ("a[", "]"), ("(a + ", ")"), ("(-", ")"), ("(not ", ")"), ("(try f(", "))"), ("(from x in ", ")")] {
                if open == "\"{" && n > 40 {
                    continue;
                }
                out.push(format!("function f()\nlet n = {}{}{}\nend\n", open.repeat(n), inner, close.repeat(n)));
            }
        }
        for start in ["a", "-a", "not a", "(a)", "f()", "a * a", "a.b", "- - a", "a is b", "try f()"] {
            for more in [" + a", " and a", " or a", " & a", " * a", ".b", "[1]", " + -a", " and not a"] {
                out.push(format!("function f()\nlet n = {}{}\nend\n", start, more.repeat(n)));
            }
        }
        for one in ["-", "not ", "- not "] {
            out.push(format!("function f()\nlet n = {}a\nend\n", one.repeat(n)));
        }
        for (open, close) in [("if a then\n", "end\n"), ("while a\n", "end\n"), ("when a\nis b\n", "end\n"), ("for each x in xs\n", "end\n"), ("if a then\nelse\n", "end\n")] {
            out.push(format!("function f()\n{}{}end\n", open.repeat(n), close.repeat(n)));
        }
        for kind in ["list of ", "maybe ", "table of text to ", "table of "] {
            out.push(format!("let n: {}whole = 1\n", kind.repeat(n)));
        }
    }
    out
}

/// (files, the lines of their listings, damaged texts, made-up texts, how many of those
/// couldn't be read, how many different sentences were said about them)
type TreeCounts = (usize, usize, usize, usize, usize, usize);

fn same_tree(rounds: usize) -> Result<TreeCounts, String> {
    let root = crate::host_parts::home().join("../..");
    let mut files = Vec::new();
    for inside in ["src", "apps", "tools/bravotest/tests", "docs"] {
        files_under(&root.join(inside), &mut files);
    }
    let mut texts = Vec::new();
    let mut lines = 0;
    for f in &files {
        let Ok(text) = crate::seen::text(f) else { continue };
        lines += held_tree(&text, &|| format!("{}", f.strip_prefix(&root).unwrap_or(f).display()))?.0;
        texts.push(text);
    }
    let (mut wrong, mut made) = (0, 0);
    let mut sentences = std::collections::BTreeSet::new();
    let mut tried = |text: &str, what: &str| -> Result<(), String> {
        let (_, problem) = held_tree(text, &|| format!("{}:\n{}", what, text.chars().take(3000).collect::<String>()))?;
        if problem {
            wrong += 1;
            let said = rust_tree(text);
            sentences.insert(said.trim_end().splitn(3, ':').nth(2).unwrap_or("").split('`').step_by(2).collect::<Vec<_>>().join("`").chars().filter(|c| !c.is_ascii_digit()).take(60).collect::<String>());
        }
        Ok(())
    };
    for text in fewer(made_up_programs()) {
        tried(&text, "a made-up program")?;
        made += 1;
    }
    let mut d = Dice(0x7ee5_0f_b4a70_0002);
    for round in 0..rounds {
        let k = d.below(texts.len() as u64) as usize;
        // (The longest files only now and then: each is read whole.)
        if texts[k].len() > 60_000 && round % 16 != 0 {
            continue;
        }
        let text = damaged_whole(&mut d, &texts[k]);
        tried(&text, &format!("a file damaged (round {})", round))?;
    }
    Ok((texts.len(), lines, rounds, made, wrong, sentences.len()))
}

pub fn exact_tree(score: &mut Score) {
    if !wanted("tree") {
        return;
    }
    let rounds = std::env::var("COMPILER_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(4000);
    let quiet = std::panic::take_hook();
    if std::env::var("COMPILER_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(|| same_tree(rounds)).unwrap_or_else(|e| Err(format!("something stopped the tool: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (files, lines, damaged, made, wrong, sentences) = *done.as_ref().unwrap_or(&(0, 0, 0, 0, 0, 0));
    score.check(
        &format!(
            "the compiler in Bravo, a program's tree: {} Bravo files ({} lines of their trees' listings), {} of them damaged and {} made-up programs ({} that can't be read, in {} different sentences): each tree and each sentence the Rust's",
            files, lines, damaged, made, wrong, sentences
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}

// ---- the standard form -----------------------------------------------------------------------

/// A program in the standard form as the compiler in Rust writes it; or what's wrong.
fn rust_form(source: &str) -> String {
    match bravotest::bravo::format(source) {
        Ok(text) => text,
        Err(p) => format!("problem {}:{}:{}\n", p.line, p.col, p.message),
    }
}

/// The same from the compiler in Bravo.
fn bravo_form(source: &str) -> Result<String, String> {
    let v = crate::host_parts::run_with("compiler_said", "form_said", vec![Value::Text(Counted::new(String::from(source)))], &mut Quiet)?;
    Ok(String::from(v.text()))
}

/// Both asked to write one text out. Whether it could be read; or where they differ.
fn held_form(source: &str, what: &dyn Fn() -> String) -> Result<bool, String> {
    let was = rust_form(source);
    let is = bravo_form(source).map_err(|e| format!("{}: {}", what(), e))?;
    if was != is {
        let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), is.lines().collect());
        let k = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
        return Err(format!("{}\n  line {} of what they wrote:\n    the Rust:  {}\n    the Bravo: {}", what(), k + 1, a.get(k).unwrap_or(&"(nothing more)"), b.get(k).unwrap_or(&"(nothing more)")));
    }
    Ok(!was.starts_with("problem "))
}

/// Programs whose lines are about as wide as a line may be, so that each is tried a
/// letter short of being spread out at its brackets, just wide enough, and wider: calls,
/// lists, tables, records made and questions in brackets, inside each other, at every
/// level in, with letters that take more than one byte (a line's width is in letters).
fn wide_programs() -> Vec<String> {
    let mut out = Vec::new();
    let inners = ["a", "\"\u{e9}t\u{e9} \u{4e00}\"", "g(b, c)", "[1, 2, 3]", "T(a: 1, b: 2)", "[\"k\": 1, \"m\": 2]", "(from x in xs where x > 1 select x * 2)", "h(change q)", "-x", "a + b * c", "try f(1) else 0", "x.y[2]"];
    for level in 0..4usize {
        let (open, close) = ("if a then\n".repeat(level), "end\n".repeat(level));
        for (before, after) in [("let n = f(", ")"), ("let n = [", "]"), ("let n = T(a: ", ")"), ("n = g(1, [", "])"), ("return f(", ")"), ("show f(", ")"), ("f(", ")"), ("let n = (from x in xs where p(", ") select x)"), ("let n = [\"k\": ", "]"), ("try f(", ") else\nend")] {
            for inner in inners {
                for many in 1..=14usize {
                    let list: Vec<&str> = std::iter::repeat(inner).take(many).collect();
                    let line = format!("{}{}{}", before, list.join(", "), after);
                    let wide = level * 4 + 4 + line.lines().next().unwrap_or("").chars().count();
                    if (84..=118).contains(&wide) {
                        out.push(format!("function f()\n{}{}\n{}end\n", open, line, close));
                    }
                }
            }
        }
    }
    // A question in brackets too wide for its line, a part to a line: with parts that hold
    // together loosely, and a list with comments in it inside.
    for many in 1..=12usize {
        let list = vec!["some_name"; many].join(", ");
        for level in 0..3usize {
            let (open, close) = ("if a then\n".repeat(level), "end\n".repeat(level));
            out.push(format!("function f()\n{}let n = (from x in f({}) where p(x) or q(x) sort by r(x) or else s(x) select t(x) or u(x))\n{}end\n", open, list, close));
            out.push(format!("function f()\n{}let n = (from x in [\n-- why\n{}] where p(x) or q(x) select [\n-- what\nx])\n{}end\n", open, list, close));
            out.push(format!("function f()\n{}let n = g(1, (from x in f({}) where p(x) select x), 2)\n{}end\n", open, list, close));
            out.push(format!("function f()\n{}let n = (from x in f({}) or g(1) where p(x) select x)\n{}end\n", open, list, close));
        }
    }
    // Window lines with something after the value, and things outside the functions.
    for many in 1..=30usize {
        let list = vec!["\"abc\""; many].join(", ");
        out.push(format!("window \"W\"\nbutton pick_of({}) does\nend\nfield f({}) into name lines 3\nslider g({}) from 0 to 10 into speed\nend\n", list, list, list));
        out.push(format!("let top = [{}]\nlet other: list of text = f({})\n", list, list));
        out.push(format!("record R\n    a: list of text = [{}]\nend\nstate\n    fresh b: list of text = [{}]\nend\nwindow f({}) size 3 by 4 when shown\nend\n", list, list, list));
    }
    out
}

/// (files, files and made-up programs written out, damaged files, how many texts couldn't
/// be read)
type FormCounts = (usize, usize, usize, usize);

fn same_form(rounds: usize) -> Result<FormCounts, String> {
    let root = crate::host_parts::home().join("../..");
    let mut files = Vec::new();
    for inside in ["src", "apps", "tools/bravotest/tests", "docs"] {
        files_under(&root.join(inside), &mut files);
    }
    let mut texts = Vec::new();
    let (mut written, mut wrong) = (0, 0);
    for f in &files {
        let Ok(text) = crate::seen::text(f) else { continue };
        if held_form(&text, &|| format!("{}", f.strip_prefix(&root).unwrap_or(f).display()))? {
            written += 1;
        } else {
            wrong += 1;
        }
        texts.push(text);
    }
    let mut made = made_up_programs();
    made.extend(wide_programs());
    for text in &fewer(made) {
        if held_form(text, &|| format!("a made-up program:\n{}", text.chars().take(3000).collect::<String>()))? {
            written += 1;
        } else {
            wrong += 1;
        }
    }
    let mut d = Dice(0xf0_4d5_0f_b4a70_0003);
    for round in 0..rounds {
        let k = d.below(texts.len() as u64) as usize;
        if texts[k].len() > 60_000 && round % 16 != 0 {
            continue;
        }
        let text = damaged_whole(&mut d, &texts[k]);
        if held_form(&text, &|| format!("a file damaged (round {}):\n{}", round, text.chars().take(3000).collect::<String>()))? {
            written += 1;
        } else {
            wrong += 1;
        }
    }
    Ok((texts.len(), written, rounds, wrong))
}

pub fn exact_form(score: &mut Score) {
    if !wanted("form") {
        return;
    }
    let rounds = std::env::var("COMPILER_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(4000);
    let quiet = std::panic::take_hook();
    if std::env::var("COMPILER_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(|| same_form(rounds)).unwrap_or_else(|e| Err(format!("something stopped the tool: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (files, written, damaged, wrong) = *done.as_ref().unwrap_or(&(0, 0, 0, 0));
    score.check(
        &format!(
            "the compiler in Bravo, the standard form: {} Bravo files, made-up programs and {} damaged files: {} written out the Rust's way, letter for letter ({} more can't be read, and the same is said of each)",
            files, damaged, written, wrong
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}

// ---- the checker: what a program declares --------------------------------------------------------

/// `src/parts/compiler_kits.bravo` as the compiler in Rust's own list of the sub-languages
/// makes it (`kit::KITS`): their names, and each one's functions' and values' names. The
/// file is this text while both are here (`bravotest compiler kits` writes it out).
pub fn kits_file() -> String {
    use bravotest::bravo::kit;
    let quoted = |names: Vec<&str>| names.iter().map(|n| format!("\"{}\"", n)).collect::<Vec<_>>().join(", ");
    let mut out = String::from(
        "-- The sub-languages' words, as the checker in Bravo needs them (`compiler_check.bravo`):\n-- each one's name, and the names of its functions and of its values. Made from the\n-- compiler in Rust's own list (`src/bravo/kit.rs`) by `bravotest compiler kits`, and held\n-- to it: while both are here, this file is what that command writes.\n\n",
    );
    out += &format!("let kit_names = [{}]\n\n", quoted(kit::KITS.iter().map(|k| k.name).collect()));
    out += "-- Sub-languages that are planned and not made: named here so that asking for one says so.\n";
    out += &format!("let kits_planned: list of text = [{}]\n\n", quoted(kit::PLANNED.to_vec()));
    out += "-- The names of each one's functions, in `kit_names`' order.\nlet kit_functions: list of list of text = [\n";
    for k in kit::KITS {
        out += &format!("    [{}],\n", quoted(k.functions.iter().map(|f| f.name).collect()));
    }
    out += "]\n\n-- And of each one's values (the colours), and the number each stands for.\nlet kit_values: list of list of text = [\n";
    for k in kit::KITS {
        out += &format!("    [{}],\n", quoted(k.values.iter().map(|v| v.0).collect()));
    }
    out += "]\n\nlet kit_value_numbers: list of list of whole = [\n";
    for k in kit::KITS {
        out += &format!("    [{}],\n", k.values.iter().map(|v| v.1.to_string()).collect::<Vec<_>>().join(", "));
    }
    out += "]\n\n";
    out += "-- What a function of a sub-language takes (each thing's name, for what's said of it, and\n-- its kind) and gives, whether it only works a value out (so that a `let` outside\n-- the functions may call it), and whether a program may have to wait for it (0 never, 1\n-- always, 2 sometimes). The kinds: 0 a whole number, 1 a number, 2 a truth, 3 a\n-- text, 4 a colour, 5 a list of numbers, 6 a list of texts, 7 a table of text to whole,\n-- 8 a text or nothing, 9 a list of whole numbers, 10 one or nothing, 11 a list of bytes,\n-- 12 one or nothing, 13 a whole number or nothing, 14 a thing, 15 a list of them, 16 one\n-- or nothing, 17 (taken) anything, 18 (given) a maybe of what's wanted where the call\n-- stands, 19 nothing.\nrecord KitWord\n    name: text\n    takes: list of text\n    kinds: list of whole\n    gives: whole\n    pure: truth\n    waits: whole\nend\n\n";
    out += "-- Each sub-language's functions, in `kit_names`' order (and each one's in the order of\n-- `kit_functions`).\nlet kit_words: list of list of KitWord = [\n";
    for k in kit::KITS {
        out += "    [\n";
        for f in k.functions {
            out += &format!(
                "        KitWord(name: \"{}\", takes: [{}], kinds: [{}], gives: {}, pure: {}, waits: {}),\n",
                f.name,
                quoted(f.takes.iter().map(|t| t.0).collect()),
                f.takes.iter().map(|t| (t.1 as u32).to_string()).collect::<Vec<_>>().join(", "),
                f.gives as u32,
                f.pure,
                match f.waits {
                    kit::Waits::Never => 0,
                    kit::Waits::Always => 1,
                    kit::Waits::Maybe => 2,
                }
            );
        }
        out += "    ],\n";
    }
    out += "]\n";
    bravotest::bravo::format(&out).unwrap_or(out)
}

/// A sort as the listing of what a program declares says it.
fn sort_text(code: &bravotest::bravo::code::Code, t: &bravotest::bravo::code::Type) -> String {
    use bravotest::bravo::code::Type;
    match t {
        Type::Whole => String::from("whole"),
        Type::Number => String::from("number"),
        Type::Truth => String::from("truth"),
        Type::Text => String::from("text"),
        Type::List(t) => format!("list of {}", sort_text(code, t)),
        Type::Table(k, v) => format!("table of {} to {}", sort_text(code, k), sort_text(code, v)),
        Type::Maybe(t) => format!("maybe {}", sort_text(code, t)),
        Type::Record(r) => code.records[*r].name.clone(),
        Type::Choice(c) => code.choices[*c].name.clone(),
        Type::Colour => String::from("Colour"),
        Type::Thing => String::from("Thing"),
        Type::Byte => String::from("byte"),
        Type::Int16 => String::from("int16"),
        Type::Int32 => String::from("int32"),
        Type::Var(k) => format!("any#{}", k + 1),
        Type::Unit => String::from("nothing at all"),
        _ => String::from("?"),
    }
}

/// What a program declares as the compiler in Rust has it (its records, choices and
/// functions, listed); or everything it says is wrong, a line each. None if the text can
/// be read but something's wrong and `only_listing` (a file whose other files aren't here).
fn rust_declared(source: &str, only_listing: bool) -> Option<String> {
    let p = match bravotest::bravo::read(source) {
        Ok(p) => p,
        Err(p) => return Some(format!("problem {}:{}:{}\n", p.line, p.col, p.message)),
    };
    match bravotest::bravo::check::check(&p) {
        Err(_) if only_listing => None,
        Err(problems) => Some(problems.iter().map(|p| format!("problem {}:{}:{}\n", p.line, p.col, p.message)).collect()),
        Ok(code) => {
            let mut out = String::new();
            for r in &code.records {
                out += &format!("record {}\n", r.name);
                for (name, t) in &r.fields {
                    out += &format!("  {}: {}\n", name, sort_text(&code, t));
                }
            }
            for c in &code.choices {
                out += &format!("choice {}\n", c.name);
                for case in &c.cases {
                    out += &format!("  case {}\n", case.name);
                    for (name, t) in &case.fields {
                        out += &format!("    {}: {}\n", name, sort_text(&code, t));
                    }
                }
            }
            for f in &code.functions {
                out += &format!("function {}\n", f.name);
                for (k, change) in f.params.iter().enumerate() {
                    out += &format!("  takes {}{}\n", if *change { "change " } else { "" }, sort_text(&code, &f.types[k]));
                }
                out += &format!("  gives {}\n", sort_text(&code, &f.returns));
            }
            Some(out)
        }
    }
}

fn bravo_declared(source: &str) -> Result<String, String> {
    let v = crate::host_parts::run_with("compiler_said", "declared_said", vec![Value::Text(Counted::new(String::from(source)))], &mut Quiet)?;
    Ok(String::from(v.text()))
}

/// Programs that are declarations and nothing else, written right and written wrong:
/// `use` lines, records, choices and functions' first lines, every one alone, in every
/// pair, and in threes picked by chance.
fn declaring_programs(d: &mut Dice) -> Vec<String> {
    const TYPES: &[&str] = &[
        "whole", "number", "truth", "text", "byte", "int16", "int32", "list of byte", "list of int16", "list of int32", "list of list of byte", "list of whole", "table of text to whole", "table of whole to list of text",
        "table of number to whole", "table of truth to text", "table of P to whole", "table of maybe text to whole", "maybe whole", "maybe maybe whole", "maybe list of maybe text", "Colour", "Thing", "P", "Q", "Shape", "Missing",
        "list of P", "maybe P", "list of maybe Shape", "table of text to Q", "any T", "list of any T", "table of text to any U", "maybe Missing", "list of Colour", "table of Colour to whole", "maybe Thing",
        // (What planting mistakes showed wasn't tried: a table's key that's a list, a table
        // or an `any` type, which the sentence about it has to say in words.)
        "table of list of whole to text", "table of table of text to whole to whole", "table of any K to whole", "table of T to whole", "table of maybe list of P to text",
    ];
    let mut items: Vec<String> = Vec::new();
    for name in ["graphics", "data", "store", "time", "sound", "game", "game3d", "machine", "maths", "firmware", "drive", "shade", "nets", "memory", "nothing_such", "robots"] {
        items.push(format!("use {}", name));
    }
    for t in TYPES {
        items.push(format!("record P\n    a: {}\nend", t));
        items.push(format!("record Q\n    a: whole\n    b: {}\n    a: text\nend", t));
        items.push(format!("choice Shape\n    dot\n    circle(r: {})\n    box(w: {}, h: whole)\nend", t, t));
        items.push(format!("function f(a: {})\nend", t));
        items.push(format!("function g(a: whole, change b: {}, a: text) returns {} can fail\n    fail \"no\"\nend", t, t));
        items.push(format!("function h(a: any T, b: {}, c: any T, d: T) returns T can fail\n    fail \"no\"\nend", t));
    }
    for extra in [
        "record P\nend", "choice Shape\nend", "record P\n    p: P\nend", "record P\n    p: maybe P\nend", "record P\n    p: list of P\nend", "record P\n    q: Q\nend\n\nrecord Q\n    p: maybe P\nend",
        "record P\n    s: Shape\nend\n\nchoice Shape\n    one(p: P)\n    none\nend", "choice Shape\n    more(s: Shape)\nend", "choice Shape\n    more(s: table of text to Shape)\nend", "record Thing\n    a: whole\nend", "record Colour\n    a: whole\nend",
        "choice Shape\n    count\n    ink\n    red\n    circle\n    circle\n    sum\nend", "choice Other\n    dot\n    circle\nend", "function count()\nend", "function circle()\nend", "function ink()\nend", "function red()\nend", "function sum()\nend",
        "function dot()\nend", "function f()\nend", "function main()\nend", "function main(a: whole)\nend", "function main() returns whole can fail\n    fail \"no\"\nend", "function main() can fail\nend",
        "function many(a: any A, b: any B, c: any C, d: any D, e: any E, f: any F, g: any G, h: any H, i: any I, j: any J, k: any K, l: any L, m: any M, n: any N, o: any O, p: any P2, q: any Q2, r: any R2)\nend",
        "function sixteen(a: any A, b: any B, c: any C, d: any D, e: any E, f: any F, g: any G, h: any H, i: any I, j: any J, k: any K, l: any L, m: any M, n: any N, o: any O, p: any P2)\nend",
        "function seventeen(a: any A, b: any B, c: any C, d: any D, e: any E, f: any F, g: any G, h: any H, i: any I, j: any J, k: any K, l: any L, m: any M, n: any N, o: any O, p: any P2, q: any Q2)\nend",
        "function f(a: any P)\nend", "function f() returns any T can fail\n    fail \"no\"\nend", "record T\n    a: whole\nend\n\nfunction f(a: any T)\nend",
    ] {
        items.push(String::from(extra));
    }
    let mut out = Vec::new();
    for a in &items {
        out.push(format!("{}\n", a));
    }
    // (Every pair would be 100,000 programs: each with each `use` line and each of the
    // extra ones, and the rest in pairs and threes picked by chance.)
    for a in &items {
        for b in items.iter().take(15).chain(items.iter().rev().take(29)) {
            out.push(format!("{}\n\n{}\n", b, a));
            out.push(format!("{}\n\n{}\n", a, b));
        }
    }
    for _ in 0..30_000 {
        let n = 2 + d.below(3);
        let picked: Vec<&str> = (0..n).map(|_| d.pick(&items).as_str()).collect();
        out.push(format!("{}\n", picked.join("\n\n")));
    }
    out
}

/// (programs that are declarations, how many of them have something wrong, how many
/// different sentences, files whose declarations were compared, files left out)
type DeclaredCounts = (usize, usize, usize, usize, usize);

fn same_declared() -> Result<DeclaredCounts, String> {
    let mut d = Dice(0xdec1_a4ed_0000_0004);
    let (mut wrong, mut made) = (0, 0);
    let mut sentences = std::collections::BTreeSet::new();
    for text in fewer(declaring_programs(&mut d)) {
        let was = rust_declared(&text, false).unwrap_or_default();
        let is = bravo_declared(&text).map_err(|e| format!("a made-up program:\n{}\n{}", text, e))?;
        if was != is {
            return Err(format!("a made-up program:\n{}\n  the Rust says:\n{}\n  the Bravo says:\n{}", text, was, is));
        }
        made += 1;
        if was.starts_with("problem ") {
            wrong += 1;
            for line in was.lines() {
                sentences.insert(line.splitn(3, ':').nth(2).unwrap_or("").split('`').step_by(2).collect::<Vec<_>>().join("`"));
            }
        }
    }
    let root = crate::host_parts::home().join("../..");
    let mut files = Vec::new();
    for inside in ["src", "apps", "tools/bravotest/tests", "docs"] {
        files_under(&root.join(inside), &mut files);
    }
    let (mut compared, mut left_out) = (0, 0);
    for f in &files {
        let Ok(text) = crate::seen::text(f) else { continue };
        // (A file that needs the program's other files, or that's meant to be turned down
        // for something past its declarations: not this piece's to judge.)
        let Some(was) = rust_declared(&text, true) else {
            left_out += 1;
            continue;
        };
        let is = bravo_declared(&text).map_err(|e| format!("{}: {}", f.display(), e))?;
        if was != is {
            let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), is.lines().collect());
            let k = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
            return Err(format!("{}\n  line {} of what they declare:\n    the Rust:  {}\n    the Bravo: {}", f.strip_prefix(&root).unwrap_or(f).display(), k + 1, a.get(k).unwrap_or(&"(nothing more)"), b.get(k).unwrap_or(&"(nothing more)")));
        }
        compared += 1;
    }
    Ok((made, wrong, sentences.len(), compared, left_out))
}

pub fn exact_declared(score: &mut Score) {
    if !wanted("declared") {
        return;
    }
    let kits = crate::seen::text(crate::host_parts::home().join("../../src/parts/compiler_kits.bravo")).unwrap_or_default();
    score.check("the compiler in Bravo: its list of the sub-languages' words is the Rust's (`bravotest compiler kits` writes it)", kits == kits_file(), || String::from("src/parts/compiler_kits.bravo isn't what `bravotest compiler kits` writes"));
    let quiet = std::panic::take_hook();
    if std::env::var("COMPILER_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(same_declared).unwrap_or_else(|e| Err(format!("something stopped the tool: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (made, wrong, sentences, compared, left_out) = *done.as_ref().unwrap_or(&(0, 0, 0, 0, 0));
    score.check(
        &format!(
            "the compiler in Bravo, what a program declares: {} made-up programs of declarations ({} with something wrong, in {} different sentences): every sentence the Rust's; and the records, choices and functions of {} Bravo files ({} more need their other files, or are wrong further in)",
            made, wrong, sentences, compared, left_out
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}

// ---- a program in several files ----------------------------------------------------------------

/// A sort and a whole program's declarations, listed (as `rust_declared` lists them).
fn code_listed(code: &bravotest::bravo::code::Code) -> String {
    let mut out = String::new();
    for r in &code.records {
        out += &format!("record {}\n", r.name);
        for (name, t) in &r.fields {
            out += &format!("  {}: {}\n", name, sort_text(code, t));
        }
    }
    for c in &code.choices {
        out += &format!("choice {}\n", c.name);
        for case in &c.cases {
            out += &format!("  case {}\n", case.name);
            for (name, t) in &case.fields {
                out += &format!("    {}: {}\n", name, sort_text(code, t));
            }
        }
    }
    for f in &code.functions {
        out += &format!("function {}\n", f.name);
        for (k, change) in f.params.iter().enumerate() {
            out += &format!("  takes {}{}\n", if *change { "change " } else { "" }, sort_text(code, &f.types[k]));
        }
        out += &format!("  gives {}\n", sort_text(code, &f.returns));
    }
    out
}

/// What a program in several files declares as the compiler in Rust has it, or everything
/// it says is wrong (each with its file's name where that isn't the program's own). The
/// files beside it are `beside` (name without `.bravo` in small letters, and text). None
/// if something's wrong and `only_listing`.
fn rust_program(source: &str, name: &str, beside: &[(String, String)], only_listing: bool) -> Option<String> {
    let mut find = |key: &str| beside.iter().find(|f| f.0 == key).map(|f| f.1.clone()).ok_or_else(|| format!("there's no `{}.bravo` beside the program", key));
    match bravotest::bravo::compile_with(source, name, &mut find) {
        Ok(code) => Some(code_listed(&code)),
        Err(_) if only_listing => None,
        Err(problems) => Some(
            problems
                .iter()
                .map(|p| match &p.file {
                    Some(file) => format!("problem {} {}:{}:{}\n", file, p.line, p.col, p.message),
                    None => format!("problem {}:{}:{}\n", p.line, p.col, p.message),
                })
                .collect(),
        ),
    }
}

fn bravo_program(source: &str, name: &str, beside: &[(String, String)]) -> Result<String, String> {
    let texts = |of: fn(&(String, String)) -> &String| Value::List(Counted::new(crate::host_parts::Items(beside.iter().map(|f| Value::Text(Counted::new(of(f).clone()))).collect())));
    let given = vec![Value::Text(Counted::new(String::from(source))), Value::Text(Counted::new(String::from(name))), texts(|f| &f.0), texts(|f| &f.1)];
    let v = crate::host_parts::run_with("compiler_said", "program_said", given, &mut Quiet)?;
    Ok(String::from(v.text()))
}

/// What Theos's `build` asks of the compiler in Bravo, by the part it carries
/// (`compiler.bravo`): the program's bytes, and what's wrong with it, a sentence each.
fn bravo_built(source: &str, name: &str, beside: &[(String, String)], processor: i64, layout: Vec<i64>) -> Result<(Vec<u8>, Vec<String>), String> {
    bravo_built_as(source, name, beside, processor, false, layout)
}

/// (`alone`: as one of Theos's parts that stand alone.)
fn bravo_built_as(source: &str, name: &str, beside: &[(String, String)], processor: i64, alone: bool, layout: Vec<i64>) -> Result<(Vec<u8>, Vec<String>), String> {
    let texts = |of: fn(&(String, String)) -> &String| Value::List(Counted::new(crate::host_parts::Items(beside.iter().map(|f| Value::Text(Counted::new(of(f).clone()))).collect())));
    let numbers = Value::List(Counted::new(crate::host_parts::Items(layout.into_iter().map(Value::Whole).collect())));
    let given = vec![Value::Text(Counted::new(String::from(source))), Value::Text(Counted::new(String::from(name))), texts(|f| &f.0), texts(|f| &f.1), Value::Whole(processor), Value::Truth(false), Value::Truth(alone), numbers];
    let Value::Record(_, made) = crate::host_parts::run_with("compiler", "built", given, &mut Quiet)? else { return Err(String::from("`built` didn't give its record")) };
    match (&made[0], &made[1]) {
        (Value::Bytes(image), Value::List(wrongs)) => Ok((image.0.clone(), wrongs.0.iter().map(|w| String::from(w.text())).collect())),
        _ => Err(String::from("`built` gave something other than bytes and sentences")),
    }
}

/// A program's image as the compiler in Bravo makes it for this computer.
pub fn made_ready(source: &str, name: &str, beside: &[(String, String)], stepping: bool) -> Result<Vec<u8>, String> {
    let texts = |of: fn(&(String, String)) -> &String| Value::List(Counted::new(crate::host_parts::Items(beside.iter().map(|f| Value::Text(Counted::new(of(f).clone()))).collect())));
    let numbers = Value::List(Counted::new(crate::host_parts::Items(laid_out().into_iter().map(Value::Whole).collect())));
    let processor = if cfg!(target_arch = "aarch64") { 1 } else { 2 };
    let given = vec![Value::Text(Counted::new(String::from(source))), Value::Text(Counted::new(String::from(name))), texts(|f| &f.0), texts(|f| &f.1), Value::Whole(processor), Value::Truth(stepping), Value::Truth(false), numbers];
    match crate::host_parts::run_with("compiler_said", "made_ready", given, &mut Quiet)? {
        Value::Bytes(image) => Ok(image.0.clone()),
        _ => Err(String::from("`made_ready` gave something other than bytes")),
    }
}

/// One of Theos's parts that stand alone, or a program made as one, by both compilers and for
/// both kinds of processor: every byte the same, or refused for the same reason at the same
/// line. How many bytes it came to, or why it's refused.
pub fn same_alone(source: &str, name: &str, beside: &[(String, String)]) -> Result<Result<usize, String>, String> {
    use bravotest::bravo;
    let Some(lay) = bravo::native::layout() else { return Err(String::from("values here aren't laid out as machine code takes them")) };
    let told = |file: &str, line: u32, why: &str| format!("{}: line {}: {}", file, bravo::line_of(line), why);
    let (mut all, mut why) = (0, None);
    for (number, processor) in [(1, "aarch64"), (2, "x86_64")] {
        let mut find = |key: &str| beside.iter().find(|f| f.0 == key).map(|f| f.1.clone()).ok_or_else(|| format!("there's no `{}.bravo` beside the program", key));
        let mut made = None;
        let was = match bravo::compile_alone(source, name, &mut find) {
            Ok(mut code) => match bravo::alone::made(processor, lay, &mut code) {
                Ok(part) => {
                    let bytes = bravo::image::to_bytes_for(&code, Some(&part.machine), processor, lay, false);
                    made = Some(code);
                    Ok(bytes)
                }
                // (The instruction itself, as the Rust has it, is left out.)
                Err((line, why)) => Err(vec![told(name, line, why.split(" (").next().unwrap_or(""))]),
            },
            Err(problems) => Err(problems.iter().map(|p| format!("{}: line {}: {}", p.file.as_deref().map_or(name, |f| f.trim_end_matches(".bravo")), p.line, p.message)).collect()),
        };
        let (image, wrongs) = bravo_built_as(source, name, beside, number, true, lay.to_numbers())?;
        let is = if wrongs.is_empty() { Ok(image) } else { Err(wrongs.iter().map(|w| w.replace("this part stands alone, and this isn't", "this isn't")).collect::<Vec<_>>()) };
        match (was, is) {
            (Ok(was), Ok(is)) if was == is => all += was.len(),
            (Err(was), Err(is)) if was == is => why = Some(was.join("; ")),
            (Ok(was), Ok(is)) => {
                if let Ok(folder) = std::env::var("COMPILER_KEEP") {
                    let _ = std::fs::write(format!("{}/{}-{}-rust", folder, name, processor), &was);
                    let _ = std::fs::write(format!("{}/{}-{}-bravo", folder, name, processor), &is);
                }
                return Err(format!("{} for {}: {}", name, processor, steps_differ(made.as_ref().unwrap(), source, name, beside, false, &was, &is)));
            }
            (was, is) => return Err(format!("{} for {}: the Rust says {:?}, the Bravo {:?}", name, processor, was.map(|b| b.len()), is.map(|b| b.len()))),
        }
    }
    Ok(why.map_or(Ok(all), Err))
}

/// What's wrong with a program as Theos's `build` says it, by the compiler in Rust.
fn rust_told(source: &str, name: &str, beside: &[(String, String)]) -> Vec<String> {
    let mut find = |key: &str| beside.iter().find(|f| f.0 == key).map(|f| f.1.clone()).ok_or_else(|| format!("there's no `{}.bravo` beside the program", key));
    bravotest::bravo::compile_with(source, name, &mut find).err().unwrap_or_default().iter().map(|p| format!("{}: line {}: {}", p.file.as_deref().map_or(name, |f| f.trim_end_matches(".bravo")), p.line, p.message)).collect()
}

/// (made-up programs in several files, how many of them have something wrong, how many
/// different sentences; Bravo files compared with the files beside them, files left out)
type FilesCounts = (usize, usize, usize, usize, usize);

fn same_files() -> Result<FilesCounts, String> {
    // Made-up folders: files of declarations that use each other, rightly and wrongly.
    let bodies: &[&str] = &[
        "record A\n    n: whole\nend\n",
        "use \"b\"\n\nrecord A\n    b: list of B\nend\n",
        "use \"a\"\n\nrecord B\n    a: maybe A\nend\n\nfunction main()\nend\n",
        "use graphics\n\nrecord Paint\n    c: Colour\nend\n",
        "record Paint\n    c: Colour\nend\n",
        "choice Shape\n    dot\n    circle(r: number)\nend\n\nfunction area(s: Shape) returns number can fail\n    fail \"no\"\nend\n",
        "app \"Thing\"\n\nstate\n    n: whole = 0\nend\n\nwindow \"W\"\nend\n",
        "record A\n    n: whole\nend\n\nrecord A\n    m: whole\nend\n",
        "record Broken\n    n whole\nend\n",
        "function helper(a: any T) returns T can fail\n    fail \"no\"\nend\n\nfunction main(a: whole)\nend\n",
        "use \"c\"\nuse \"d\"\nuse \"missing\"\n\nrecord E\n    a: A\nend\n",
        "",
        "-- only a note\n",
        "use \"E\"\nuse \" f.BRAVO \"\n\nfunction f()\nend\n",
        "function f()\nend\n\nfunction f()\nend\n\nrecord Text\n    t: text\nend\n",
        "use game\nuse game3d\n\nrecord Mob\n    it: Thing\nend\n",
        "app \"Only an app\"\n\nrecord A\n    n: whole\nend\n",
        "state\n    n: whole = 0\nend\n\nrecord A\n    n: whole\nend\n",
        "record A\n    n: whole\nend\n\nwindow \"W\"\nend\n",
        "record A\n    n: whole\nend\n\nrecord Paint\n    n: whole\nend\n",
    ];
    let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
    // (What a program writes between the quotes of `use "..."`, as it's written there: a
    // quote and a backslash with a backslash before them.)
    let sixty = "abcdefghij".repeat(6);
    let mut uses: Vec<String> = [
        "a", "b", "c", "d", "e", "f", "g", "h", "A", "B.bravo", " c ", "D.BRAVO", "missing", "", " ", ".hidden", "x.", "a/b", "a:b", "what?", "As it was", "as it was.txt", "AS IT WAS.TXT", "as it was.bravo", "x.bravo.bravo", "\\{a}",
        "\u{e9}t\u{e9}", "name with spaces", "a.b.c", "a.txt", "a*b", "a\\\"b", "a\\\\b", "a|b", "a<b", "a>b", "a\\tb", "a\u{1}b", "a\u{1f}b", "a\u{7f}b", "a\u{80}b", "a\u{9f}b", "a\u{a0}b", "a~b", "a)b", "a+b", "a#b", "a!b", "a]b", "a}b", "a{b",
        "as it was.md", "as it was.toolongending", "as it was.12345678", "as it was.123456789", "as it was.t-t", "as it was.", "as it was.t.txt", "as it was.TXT", "as it wasx", "xas it was", "as it was.0", "as it was.z", "as it was.A", "as it was.Z", "as it was.9",
        "as it was.a/", "as it was.a{", "as it was.a@", "as it was.a[", "as it was.a`", "as it was.a:", ".bravo", "a.bravo", "abcdef.bravo", "\u{e9}.bravo",
    ]
    .iter()
    .map(|u| String::from(*u))
    .collect();
    for many in [59usize, 60, 61] {
        uses.push(sixty[..many.min(60)].to_string() + if many == 61 { "x" } else { "" });
        uses.push(format!("{}{}", "\u{e9}".repeat(many - 1), "z"));
    }
    let mut d = Dice(0xf11e_5_0f_a_0005);
    let (mut made, mut wrong) = (0, 0);
    let mut sentences = std::collections::BTreeSet::new();
    let mut tried = |source: &str, beside: &[(String, String)]| -> Result<(), String> {
        let was = rust_program(source, "main", beside, false).unwrap_or_default();
        let is = bravo_program(source, "main", beside).map_err(|e| format!("a made-up program in several files:\n{}\n{}", source, e))?;
        if was != is {
            let folder: Vec<String> = beside.iter().map(|f| format!("--- {}.bravo\n{}", f.0, f.1)).collect();
            return Err(format!("a made-up program in several files:\n{}\n{}\n  the Rust says:\n{}\n  the Bravo says:\n{}", source, folder.join("\n"), was, is));
        }
        made += 1;
        if was.starts_with("problem ") {
            wrong += 1;
            // (And as `build` says them, every fourth.)
            if wrong % 4 == 1 {
                let (was, is) = (rust_told(source, "main", beside), bravo_built(source, "main", beside, 1, Vec::new())?);
                if (&Vec::new(), &was) != (&is.0, &is.1) {
                    return Err(format!("what's wrong with a made-up program, as `build` says it:\n{}\n  the Rust says:\n{}\n  the Bravo says ({} bytes made):\n{}", source, was.join("\n"), is.0.len(), is.1.join("\n")));
                }
            }
            for line in was.lines() {
                sentences.insert(line.splitn(3, ':').nth(2).unwrap_or("").split(['`', '"']).step_by(2).collect::<Vec<_>>().join("`"));
            }
        }
        Ok(())
    };
    for round in 0..fewer((0..24_000).map(|k| k.to_string()).collect()).len() {
        let beside: Vec<(String, String)> = names.iter().take(1 + d.below(8) as usize).map(|n| (String::from(*n), String::from(*d.pick(bodies)))).collect();
        let mut source = String::new();
        for _ in 0..d.below(5) {
            source += &format!("use \"{}\"\n", d.pick(&uses));
        }
        if round % 3 == 0 {
            // (Not the last four: part of an app in the program's own file is for the
            // checker's piece about apps to judge.)
            source += d.pick(&bodies[..bodies.len() - 4]);
        } else {
            source += "\nrecord Mine\n    a: A\n    p: Paint\nend\n";
        }
        tried(&source, &beside)?;
    }
    // Every name by itself, with every file there; and more things wrong than are said at
    // once (twenty-five), in the using and in the files used.
    let all: Vec<(String, String)> = names.iter().map(|n| (String::from(*n), String::from("record A\n    n: whole\nend\n"))).collect();
    for u in &uses {
        tried(&format!("use \"{}\"\n", u), &all)?;
        tried(&format!("use \"{}\"\nuse \"a\"\n\nrecord Mine\n    a: A\nend\n", u), &all)?;
    }
    for many in [24usize, 25, 26, 40] {
        let missing: String = (0..many).map(|k| format!("use \"gone{}\"\n", k)).collect();
        tried(&missing, &all)?;
        let twice: String = (0..many).map(|k| format!("record R{}\n    n: whole\nend\n\nrecord R{}\n    m: whole\nend\n\n", k, k)).collect();
        tried("use \"a\"\n", &[(String::from("a"), twice.clone())])?;
        tried(&format!("use \"a\"\n\n{}", twice), &[(String::from("a"), twice.clone())])?;
    }
    // More files than a program can use: sixty-two, each using the next.
    let chain: Vec<(String, String)> = (0..64).map(|k| (format!("f{}", k), format!("use \"f{}\"\n\nrecord R{}\n    n: whole\nend\n", k + 1, k))).collect();
    for many in [58usize, 59, 60, 61, 62, 63, 64] {
        tried("use \"f0\"\n", &chain[..many])?;
        let all: String = (0..many).map(|k| format!("use \"f{}\"\n", k)).collect();
        tried(&all, &chain[..many])?;
    }
    // Every Bravo file in the repository with the files beside it.
    let root = crate::host_parts::home().join("../..");
    let mut files = Vec::new();
    for inside in ["src", "apps", "tools/bravotest/tests", "docs"] {
        files_under(&root.join(inside), &mut files);
    }
    let (mut compared, mut left_out) = (0, 0);
    for f in &files {
        let Ok(text) = crate::seen::text(f) else { continue };
        let folder = f.parent().unwrap_or(Path::new("."));
        let mut beside: Vec<(String, String)> = Vec::new();
        for other in files.iter().filter(|o| o.parent() == Some(folder)) {
            if let (Some(name), Ok(text)) = (other.file_stem().and_then(|n| n.to_str()), crate::seen::text(other)) {
                beside.push((name.to_lowercase(), text));
            }
        }
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let Some(was) = rust_program(&text, name, &beside, true) else {
            left_out += 1;
            continue;
        };
        let is = bravo_program(&text, name, &beside).map_err(|e| format!("{}: {}", f.display(), e))?;
        if was != is {
            let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), is.lines().collect());
            let k = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
            return Err(format!("{}\n  line {} of what they declare:\n    the Rust:  {}\n    the Bravo: {}", f.strip_prefix(&root).unwrap_or(f).display(), k + 1, a.get(k).unwrap_or(&"(nothing more)"), b.get(k).unwrap_or(&"(nothing more)")));
        }
        compared += 1;
    }
    Ok((made, wrong, sentences.len(), compared, left_out))
}

pub fn exact_files(score: &mut Score) {
    if !wanted("files") {
        return;
    }
    let quiet = std::panic::take_hook();
    if std::env::var("COMPILER_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(same_files).unwrap_or_else(|e| Err(format!("something stopped the tool: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (made, wrong, sentences, compared, left_out) = *done.as_ref().unwrap_or(&(0, 0, 0, 0, 0));
    score.check(
        &format!(
            "the compiler in Bravo, a program in several files: {} made-up programs of declarations with up to sixty-four files beside them ({} with something wrong, in {} different sentences): every sentence the Rust's, with its file's name, in a list and as `build` says it; and what {} Bravo files declare with the files beside them brought in ({} more are wrong further in)",
            made, wrong, sentences, compared, left_out
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}

// ---- the checker: values -------------------------------------------------------------------------

/// What the checker in Rust made of a value, listed as the part's `made_listed` lists its
/// own: each thing by its name with what's inside it in brackets, numbers with a fraction
/// by their bits.
mod made {
    use bravotest::bravo::code::{Arg, Block, Code, Cond, Expr, Pattern, Place, Stmt, TextPiece};

    fn row(code: &Code, of: &[Expr]) -> String {
        of.iter().map(|e| expr(code, e)).collect::<Vec<_>>().join(", ")
    }
    fn handed(code: &Code, of: &[Arg]) -> String {
        of.iter()
            .map(|a| match a {
                Arg::Value(e) => format!("Value({})", expr(code, e)),
                Arg::Change(p) => format!("Change({})", place(code, p)),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
    pub fn place(code: &Code, p: &Place) -> String {
        match p {
            Place::Local(n) => format!("Local({})", n),
            Place::Field(p, k) => format!("Field({}, {})", place(code, p), k),
            Place::Item(p, i, line) => format!("Item({}, {}, {})", place(code, p), expr(code, i), line),
            Place::Entry(p, k) => format!("Entry({}, {})", place(code, p), expr(code, k)),
        }
    }
    fn maybe(code: &Code, e: &Option<Expr>) -> String {
        e.as_ref().map_or(String::from("-"), |e| expr(code, e))
    }
    pub fn expr(code: &Code, e: &Expr) -> String {
        match e {
            Expr::Whole(v) => format!("Whole({})", v),
            Expr::Number(v) => format!("Number({:016X})", v.to_bits()),
            Expr::Truth(b) => format!("Truth({})", b),
            Expr::Text(t) => format!("Text(\"{}\")", super::on_a_line(t)),
            Expr::Nothing => String::from("Nothing"),
            Expr::Local(n) => format!("Local({})", n),
            Expr::Take(n) => format!("Take({})", n),
            Expr::Constant(n) => format!("Constant({})", n),
            Expr::Field(e, k) => format!("Field({}, {})", expr(code, e), k),
            Expr::Item(e, i, line) => format!("Item({}, {}, {})", expr(code, e), expr(code, i), line),
            Expr::Entry(e, k) => format!("Entry({}, {})", expr(code, e), expr(code, k)),
            Expr::Call(f, args, line) => format!("Call({}, [{}], {})", f, handed(code, args), line),
            Expr::Builtin(b, args, line) => format!("Builtin({:?}, [{}], {})", b, handed(code, args), line),
            Expr::Kit(k, f, args, line) => format!("Kit({}, {}, [{}], {})", k, f, row(code, args), line),
            Expr::Kept(e, t, line) => format!("Kept({}, {}, {})", expr(code, e), super::sort_text(code, t), line),
            Expr::From(q) => format!("From({}, {}, {}, {}, {}, {})", q.slot, expr(code, &q.over), maybe(code, &q.filter), maybe(code, &q.sort), maybe(code, &q.select), q.line),
            Expr::Colour(n) => format!("Colour({})", n),
            Expr::Record(r, fields) => format!("Record({}, [{}])", r, row(code, fields)),
            Expr::Case(c, k, held) => format!("Case({}, {}, [{}])", c, k, row(code, held)),
            Expr::List(items) => format!("List([{}])", row(code, items)),
            Expr::Table(pairs) => format!("Table([{}])", pairs.iter().map(|(k, v)| format!("({}, {})", expr(code, k), expr(code, v))).collect::<Vec<_>>().join(", ")),
            Expr::Neg(e, number, line) => format!("Neg({}, {}, {})", expr(code, e), number, line),
            Expr::Not(e) => format!("Not({})", expr(code, e)),
            Expr::Binary(op, l, r, line) => format!("Binary({:?}, {}, {}, {})", op, expr(code, l), expr(code, r), line),
            Expr::And(l, r) => format!("And({}, {})", expr(code, l), expr(code, r)),
            Expr::Or(l, r) => format!("Or({}, {})", expr(code, l), expr(code, r)),
            Expr::Pieces(pieces) => format!(
                "Pieces([{}])",
                pieces
                    .iter()
                    .map(|p| match p {
                        TextPiece::Lit(t) => format!("Lit(\"{}\")", super::on_a_line(t)),
                        TextPiece::Code(e) => format!("Code({})", expr(code, e)),
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Expr::OrElse(l, r) => format!("OrElse({}, {})", expr(code, l), expr(code, r)),
            Expr::Try(c, f, slot) => format!("Try({}, {}, {})", expr(code, c), expr(code, f), slot),
        }
    }

    /// A block of lines, each with its line.
    pub fn block(code: &Code, b: &Block) -> String {
        format!("[{}]", b.iter().map(|(line, s)| format!("({}, {})", line, stmt(code, s))).collect::<Vec<_>>().join(", "))
    }
    fn maybe_block(code: &Code, b: &Option<Block>) -> String {
        b.as_ref().map_or(String::from("-"), |b| block(code, b))
    }
    fn stmt(code: &Code, s: &Stmt) -> String {
        match s {
            Stmt::Let(slot, e) => format!("Let({}, {})", slot, expr(code, e)),
            Stmt::Assign(p, e) => format!("Assign({}, {})", place(code, p), expr(code, e)),
            Stmt::If(branches, otherwise) => format!(
                "If([{}], {})",
                branches
                    .iter()
                    .map(|(c, b)| match c {
                        Cond::Expr(e) => format!("(Expr({}), {})", expr(code, e), block(code, b)),
                        Cond::Have(slot, e) => format!("(Have({}, {}), {})", slot, expr(code, e), block(code, b)),
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                maybe_block(code, otherwise)
            ),
            Stmt::While(e, b) => format!("While({}, {})", expr(code, e), block(code, b)),
            Stmt::Repeat(e, b, line) => format!("Repeat({}, {}, {})", expr(code, e), block(code, b), line),
            Stmt::ForEach(slot, e, b) => format!("ForEach({}, {}, {})", slot, expr(code, e), block(code, b)),
            Stmt::ForEachEntry(k, v, e, b) => format!("ForEachEntry({}, {}, {}, {})", k, v, expr(code, e), block(code, b)),
            Stmt::ForEachChange(slot, p, b) => format!("ForEachChange({}, {}, {})", slot, place(code, p), block(code, b)),
            Stmt::ForRange(slot, f, t, st, b, line) => format!("ForRange({}, {}, {}, {}, {}, {})", slot, expr(code, f), expr(code, t), maybe(code, st), block(code, b), line),
            Stmt::When(e, arms, otherwise) => format!(
                "When({}, [{}], {})",
                expr(code, e),
                arms.iter()
                    .map(|(patterns, b)| {
                        let matches = patterns
                            .iter()
                            .map(|p| match p {
                                Pattern::Case(k, slots) => format!("Case({}, [{}])", k, slots.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ")),
                                Pattern::Whole(v) => format!("Whole({})", v),
                                Pattern::Text(t) => format!("Text(\"{}\")", super::on_a_line(t)),
                                Pattern::Truth(b) => format!("Truth({})", b),
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        format!("([{}], {})", matches, block(code, b))
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                maybe_block(code, otherwise)
            ),
            Stmt::Return(e) => format!("Return({})", maybe(code, e)),
            Stmt::Leave => String::from("Leave"),
            Stmt::Skip => String::from("Skip"),
            Stmt::Show(e) => format!("Show({})", expr(code, e)),
            Stmt::Fail(e) => format!("Fail({})", expr(code, e)),
            Stmt::Expr(e) => format!("Expr({})", expr(code, e)),
            Stmt::Try(e, slot, b) => format!("Try({}, {}, {})", expr(code, e), slot, block(code, b)),
            Stmt::Together(started) => format!(
                "Together([{}])",
                started.iter().map(|s| format!("Started({}, [{}], {}, {})", s.function, row(code, &s.args), s.into.map_or(String::from("-"), |n| n.to_string()), s.line)).collect::<Vec<_>>().join(", ")
            ),
            // What's on a window's screen.
            Stmt::Column(b) => format!("Column({})", block(code, b)),
            Stmt::Row(b) => format!("Row({})", block(code, b)),
            Stmt::Label(e) => format!("Label({})", expr(code, e)),
            Stmt::Button(e, does, floor) => format!("Button({}, {}, {})", expr(code, e), does, floor),
            Stmt::Field(e, slot, tall) => format!("Field({}, {}, {})", expr(code, e), slot, tall),
            Stmt::Tick(e, slot) => format!("Tick({}, {})", expr(code, e), slot),
            Stmt::Slider(e, least, most, slot, whole) => format!("Slider({}, {}, {}, {}, {})", expr(code, e), expr(code, least), expr(code, most), slot, whole),
            Stmt::Space => String::from("Space"),
            Stmt::Every(e, does, floor) => format!("Every({}, {}, {})", expr(code, e), does, floor),
            Stmt::Pick(e, slot) => format!("Pick({}, {})", expr(code, e), slot),
            Stmt::Canvas(wide, tall, drawn, held) => format!(
                "Canvas({}, {}, {}, [{}])",
                wide,
                tall,
                block(code, drawn),
                held.iter().map(|h| h.map_or(String::from("-"), |(does, floor, at)| format!("({}, {}, {})", does, floor, at))).collect::<Vec<_>>().join(", ")
            ),
            Stmt::Typed(does, floor, at) => format!("Typed({}, {}, {})", does, floor, at),
            Stmt::Opened(does, floor, at) => format!("Opened({}, {}, {})", does, floor, at),
            Stmt::Closing(does, floor) => format!("Closing({}, {})", does, floor),
            Stmt::Window(e, wide, tall, inside, slot, which) => format!("Window({}, {}, {}, {}, {}, {})", expr(code, e), wide, tall, block(code, inside), slot, which),
            Stmt::Dialog(e, inside) => format!("Dialog({}, {})", expr(code, e), block(code, inside)),
            Stmt::Menu(e, items) => format!("Menu({}, [{}])", expr(code, e), items.iter().map(|(line, words, does, floor)| format!("({}, {}, {}, {})", line, expr(code, words), does, floor)).collect::<Vec<_>>().join(", ")),
        }
    }

    /// An app as the checker made it: what its state starts as, its window, what the
    /// things on its screen do, and its frame's places and names.
    pub fn app(code: &Code) -> String {
        let Some(app) = &code.app else { return String::new() };
        let mut out = format!(
            "app \"{}\" {} size {} {} slots {} [{}]\n  title {}\n",
            super::on_a_line(&app.name),
            app.line,
            app.size.0,
            app.size.1,
            app.slots,
            app.types.iter().map(|t| super::sort_text(code, t)).collect::<Vec<_>>().join(", "),
            expr(code, &app.title)
        );
        for (k, (line, e)) in app.state.iter().enumerate() {
            out += &format!("  state {} {} {}\n", line, if app.fresh[k] { "fresh" } else { "kept" }, expr(code, e));
        }
        for n in &app.names {
            out += &format!("  name {} {} {} {}\n", n.name, n.slot, n.from, n.to);
        }
        out += &format!("  body {}\n", block(code, &app.body));
        for (k, does) in app.does.iter().enumerate() {
            out += &format!("  does {} {}\n", k, block(code, does));
        }
        out
    }

    /// The functions as the checker made them: each with its frame's places and their
    /// sorts, its names and the lines each is in sight for, and its lines.
    pub fn functions(code: &Code) -> String {
        let mut out = String::new();
        for f in &code.functions {
            out += &format!(
                "made {} {} ({}) slots {} [{}] returns {}\n",
                f.name,
                f.line,
                f.params.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(", "),
                f.slots,
                f.types.iter().map(|t| super::sort_text(code, t)).collect::<Vec<_>>().join(", "),
                super::sort_text(code, &f.returns)
            );
            for n in &f.names {
                out += &format!("  name {} {} {} {}\n", n.name, n.slot, n.from, n.to);
            }
            out += &format!("  body {}\n", block(code, &f.body));
        }
        out
    }
}

/// A program's declarations, the values of its `let`s outside the functions and what its
/// records' fields start as, as the checker in Rust made them, listed; or everything it
/// says is wrong. None if something's wrong and `only_listing`.
fn rust_values(source: &str, name: &str, beside: &[(String, String)], only_listing: bool) -> Option<String> {
    let mut find = |key: &str| beside.iter().find(|f| f.0 == key).map(|f| f.1.clone()).ok_or_else(|| format!("there's no `{}.bravo` beside the program", key));
    match bravotest::bravo::check_with(source, name, &mut find) {
        Ok(code) => {
            let mut out = code_listed(&code);
            for (k, (line, e)) in code.constants.iter().enumerate() {
                out += &format!("let {}: {} = {}\n", line, sort_text(&code, &code.constant_types[k]), made::expr(&code, e));
            }
            for r in &code.records {
                for (k, first) in r.defaults.iter().enumerate() {
                    if let Some(e) = first {
                        out += &format!("first {}.{} = {}\n", r.name, r.fields[k].0, made::expr(&code, e));
                    }
                }
            }
            Some(out)
        }
        Err(_) if only_listing => None,
        Err(problems) => Some(
            problems
                .iter()
                .map(|p| match &p.file {
                    Some(file) => format!("problem {} {}:{}:{}\n", file, p.line, p.col, p.message),
                    None => format!("problem {}:{}:{}\n", p.line, p.col, p.message),
                })
                .collect(),
        ),
    }
}

fn bravo_values(source: &str, name: &str, beside: &[(String, String)]) -> Result<String, String> {
    let texts = |of: fn(&(String, String)) -> &String| Value::List(Counted::new(crate::host_parts::Items(beside.iter().map(|f| Value::Text(Counted::new(of(f).clone()))).collect())));
    let given = vec![Value::Text(Counted::new(String::from(source))), Value::Text(Counted::new(String::from(name))), texts(|f| &f.0), texts(|f| &f.1)];
    let v = crate::host_parts::run_with("compiler_said", "values_said", given, &mut Quiet)?;
    Ok(String::from(v.text()))
}

/// What the made-up programs of values begin with: records, a choice, functions, and
/// `let`s of every kind to be named by the values after them. With the sub-languages'
/// `use` lines, and without.
const VALUES_BEGIN: &str = "record P\n    a: whole\n    b: text = \"b\"\nend\n\nrecord Q\n    a: whole\n    b: list of whole\n    p: maybe P = nothing\nend\n\nchoice Shape\n    spot\n    hoop(r: number)\n    crate(w: number, h: number)\nend\n\nfunction f() returns whole can fail\n    fail \"no\"\nend\n\nfunction g(a: whole)\nend\n\nfunction helper(a: list of any T) returns maybe T can fail\n    fail \"no\"\nend\n\nfunction pick_one(t: table of text to any T, d: T) returns T\n    return d\nend\n\nfunction or_this(m: maybe any T, d: T) returns T\n    return d\nend\n\nfunction keyed(t: table of whole to any V, m: maybe V) returns list of V\n    return values(t)\nend\n\nlet v1 = [1, 2, 3]\nlet v2 = 5\nlet v3: maybe whole = nothing\nlet v4 = P(a: 1, b: \"b\")\nlet v5 = [\"k\": 1]\nlet v6 = \"words\"\nlet v7 = 2.5\nlet v8 = hoop(1.5)\nlet v9: list of byte = [1, 2]\nlet v10: maybe P = nothing\n";

/// Values a checker has to be careful about, right and wrong.
const VALUES: &[&str] = &[
    "1", "-1", "1.5", "-2.5", "true", "false", "nothing", "\"a\"", "\"a{1}b\"", "\"{v2}\"", "\"{g(1)}\"", "\"{missing}\"", "\"\"", "[]", "[:]", "[1, 2]", "[1, 2.5]", "[1.5, 2]", "[\"a\", 1]", "[[1], [2]]", "[[1], []]", "[nothing]", "[nothing, 1]", "[1, nothing]",
    "[\"k\": 1]", "[1: \"a\", 2: \"b\"]", "[\"a\": 1, 2: 3]", "[1.5: 2]", "[\"k\": nothing]", "[\"k\": []]", "[\"k\": 1, \"m\": 2.5]", "[v4: 1]", "[255, 256]", "[-1]", "[-32769, 40000]", "[1, -2147483649]", "[v2]", "[v2, 300]", "[- - 5]",
    "v1", "v2", "v3", "v4", "v5", "v6", "v7", "v8", "v9", "v10", "later", "missing", "pi", "red", "count", "spot", "hoop", "dot", "ring", "P", "sum", "ink", "f", "helper", "problem", "x",
    "1 + 2", "1 + 2.5", "1.5 + 2", "\"a\" + \"b\"", "1 - \"a\"", "2 * 3", "7 / 2", "7 div 2", "7 mod 2", "7.5 div 2", "7 mod 2.5", "1 & 2", "\"a\" & \"b\"", "\"a\" & 1", "[1] & [2]", "[1] & [\"a\"]", "[1] & 2", "[] & [1]", "[1] & []", "v9 & v9", "v1 & v9",
    "1 is 1", "1 is 1.5", "\"a\" is 1", "nothing is nothing", "v3 is nothing", "v3 is 1", "v4 is v4", "v4 is v8", "1 is not 2", "1 < 2", "1.5 < 2", "1 <= 2.5", "\"a\" < \"b\"", "true < false", "1 < \"a\"", "v3 > 1", "v3 + 1", "v3 & \"a\"", "not true", "not 1",
    "true and false", "1 and true", "true or 1", "true and (1 < 2)", "-true", "-\"a\"", "- -1", "-v2", "-v7", "-v3", "1024 * 1024", "9223372036854775807 + 1", "-9223372036854775807 - 1", "4611686018427387904 * 2", "4611686018427387904 * -2", "-4611686018427387904 * 2",
    "3037000500 * 3037000500", "3037000499 * 3037000499", "-(-9223372036854775807 - 1)", "9223372036854775807 - -1", "-9223372036854775807 + -2", "0 * (-9223372036854775807 - 1)", "(-9223372036854775807 - 1) * -1", "(-9223372036854775807 - 1) * 1", "2 * 3 + 4 * 5", "1.5 * 2",
    "-1.5 * 2", "- 0.0", "1 + 2 - 3 * 4", "(1 + 2) * 3", "7 / 2 + 1", "7 div 2 + 1.5",
    "nothing or else 1", "v2 or else 2", "v3 or else 2", "v3 or else 2.5", "v3 or else \"a\"", "v10 or else v4", "find(v1, 1) or else 0", "first([\"a\"]) or else \"b\"", "whole(\"1\") or else 0", "number(\"1.5\") or else 0", "number(\"1\") or else 1", "missing or else 1",
    "v3 or else missing", "(v3 or else 1) + 1", "v3 or else v3", "try 1", "try f()", "try f() else 0", "try g(1) else nothing", "try missing() else 1", "f()", "g(1)", "g()", "g(1, 2)", "g(\"a\")", "g(change v2)", "helper([1])", "helper([])", "missing(1)", "missing(missing)",
    "P(a: 1)", "P(a: \"x\")", "P()", "P(a: 1, a: 2)", "P(b: \"c\")", "P(a: 1, b: \"c\")", "P(a: 1, zz: 2)", "P(a: 1.5)", "Q(a: 1, b: [1])", "Q(a: 1, b: [])", "Q(a: 1, b: [1.5])", "Q(a: 1, b: [1], p: v4)", "Q(a: 1, b: [1], p: nothing)", "Q(a: 1)", "Missing(a: 1)", "Shape(1)",
    "hoop(1.5)", "hoop(1)", "hoop(\"a\")", "hoop()", "hoop(1, 2)", "crate(2, 3)", "crate(2)", "hoop(change v7)", "spot()", "spot(1)", "P(a: 1).a", "P(a: 1).b", "P(a: 1).zz", "v4.a", "v4.b & \"x\"", "v2.a", "v3.a", "v10.a", "missing.a", "v1[1]", "v1[\"a\"]", "v1[1.5]", "v5[\"k\"]", "v5[1]",
    "v5[\"k\"] or else 0", "v6[1]", "v3[1]", "v2[1]", "v9[1]", "v9[1] + 1", "missing[1]", "[1, 2][1]", "[\"k\": 1][\"k\"]", "(v10 or else v4).a", "v4.a.a", "[v4][1].a", "[[1, 2], [3]][1][2]",
    "count([1, 2])", "count(\"abc\")", "count(v5)", "count(1)", "count()", "count([1], [2])", "count([])", "count([:])", "count(change v1)", "count(v3)", "bytes([1, 2])", "bytes([256])", "bytes([1.5])", "bytes(\"a\")", "bytes(v9)", "bytes([])", "bytes(v1)", "int16s([40000])",
    "int16s([1])", "int32s([-1])", "int32s(v9)", "upper(\"a\")", "upper(1)", "lower(\"A\")", "trim(\" a \")", "trim()", "part(\"abc\", 1, 2)", "part(\"abc\", 1.5, 2)", "part(\"abc\", 1)", "split(\"a,b\", \",\")", "split(\"a\", 1)", "join([\"a\"], \",\")", "join([1], \",\")", "join([], \",\")",
    "join(v1, \",\")", "starts_with(\"a\", \"b\")", "ends_with(\"a\", 1)", "replace(\"a\", \"b\", \"c\")", "replace(\"a\", \"b\")", "number(1)", "number(1.5)", "number(\"1\")", "number(true)", "number(v3)", "whole(1)", "whole(1.5)", "whole(\"1\")", "whole(nothing)", "whole(missing)",
    "text(1)", "text([])", "text(nothing)", "text([1])", "text(v4)", "text(g(1))", "truth(1)", "round(1.5)", "round(1)", "round(\"a\")", "floor(2.5)", "ceiling(2)", "abs(-1)", "abs(-1.5)", "abs(\"a\")", "abs(change v2)", "abs(missing)", "min(1, 2)", "min(1, 2.5)", "min(\"a\", 1)",
    "min(missing, 1)", "max(1.5, 2.5)", "max(1)", "sqrt(2)", "sqrt(4.0)", "sqrt(\"a\")", "sqrt()", "sin(1)", "cos(0)", "tan(1)", "asin(1)", "acos(1)", "atan2(1, 2)", "atan2(1)", "power(2, 10)", "power(2.5, \"a\")", "random(1, 6)", "random(1.5, 6)", "ask(\"q\")", "ask(1)",
    "copy(\"a\")", "copied()", "copied(1)", "contains([1, 2], 1)", "contains(\"abc\", \"b\")", "contains(1, 2)", "contains([], 1)", "contains([1, 2], \"a\")", "contains(missing, 1)", "contains(v9, 1)", "find([\"a\"], \"a\")", "find(\"abc\", 1)", "first([1])", "last([\"a\"])",
    "first(1)", "first([])", "first([v3])", "first(v9)", "last(missing)", "keys([\"k\": 1])", "values([\"k\": 1])", "has([\"k\": 1], \"k\")", "has([\"k\": 1], 1)", "keys([1])", "values(missing)", "has(v5)", "add(change v1, 1)", "remove(change v1, 1)", "clear(change v1)",
    "sort(change v1)", "reverse(change v1)", "insert(change v1, 1, 2)", "add(v1, 1)", "add([1], 2)", "add(change v2, 1)", "add(change missing, 1)", "add(change v4.a, 1)", "remove(change v5, \"k\")", "remove(change v5, 1)", "remove(change v2, 1)", "clear(change v5)",
    "clear(change v6)", "sort(change v5)", "sort(change [v4])", "reverse(change v6)", "clear(v1)",
    "colour(1, 2, 3)", "colour(1.5, 2, 3)", "colour(1, 2)", "colour(change v2, 2, 3)", "ink(red)", "ink(1)", "red", "sum([1, 2])", "sum([1.5])", "sum(v1)", "sum(v9)", "sum([\"a\"])", "sum([])", "mean([\"a\"])", "tally([\"a\"])", "tally([1])", "words_in(\"a b\")",
    "sorted([2, 1])", "largest(v1)", "bits_and(1, 2)", "bits_and(1.5, 2)", "shift_left(1, 2)", "unsigned([1, 2], 1, 2)", "unsigned(bytes([1, 2]), 1, 2)", "unsigned(v9, 1, 2)", "unsigned(v1, 1, 2)", "unsigned([1.5], 1, 2)", "unsigned(\"a\", 1, 2)", "text_at([65], 1, 1)",
    "bytes_of_text(\"a\")", "bytes_at(v9, 1, 1)", "sha256_of(bytes([1]))", "sha256_of(v1)", "hex_text(255, 2)", "cores()", "cores(1)", "memory()", "battery()", "battery() or else 0", "read_bytes(\"f\")", "read_bytes(\"f\") or else []", "kept(\"x\")", "kept(\"x\") or else 0",
    "kept(\"x\") or else []", "kept(\"x\") or else v4", "kept()", "kept(1)", "keep(\"x\", 1)", "keep(\"x\", [])", "keep(\"x\", g(1))", "wait(1)", "circle(1, 2, 3)", "line(1, 2, 3, 4)", "double_at(v9, 1)", "single(1.5)", "single(1)", "float_bytes(1.5)", "count_ones(7)",
    "crc32_over(v9, 1, 2, 0)", "crc32_over(v1, 1, 2, 0)", "low_bits(v2, 8)", "bits_not(v7)",
    // (Sums plain to see that come to exactly the most or the least a whole number holds, and
    // to one past it: seen in a `let` that names the first, which is the number itself or not.)
    "-9223372036854775807 + -1", "9223372036854775806 + 1", "9223372036854775807 + 0", "0 + 9223372036854775807", "9223372036854775806 - -1", "-9223372036854775806 - 2", "-9223372036854775807 - 2", "9223372036854775807 - 0", "0 - 9223372036854775807",
    "4611686018427387904 * -3", "-3037000500 * 3037000500", "3074457345618258603 * -3", "-3074457345618258603 * 3", "3074457345618258602 * -3", "1537228672809129302 * -6", "2 * -4611686018427387904", "-2 * 4611686018427387904", "-2 * -4611686018427387904",
    "1 * 9223372036854775807", "-1 * 9223372036854775807", "9223372036854775807 * -1", "3 * 3074457345618258602", "0 * 0", "1 + 2 * 3", "true and false", "1.5 + 2.5", "- 5", "- -5", "-(1 + 2)", "2 - 3 - 4",
    // (What an `any` sort is learnt to be, through a table and through a maybe.)
    "pick_one(v5, 2)", "pick_one(v5, \"a\")", "pick_one([:], 1)", "pick_one([\"k\": 1.5], 2)", "pick_one(v1, 1)", "pick_one([1: 2], 3)", "or_this(v3, 1)", "or_this(v3, \"a\")", "or_this(1, 2)", "or_this(nothing, 2)", "or_this(v10, v4)", "or_this(1.5, 2)",
    "or_this(v3, 2.5)", "or_this(\"a\", 1)", "keyed(v5, 1)", "keyed([1: \"a\"], \"b\")", "keyed([1: \"a\"], nothing)", "keyed([1: \"a\"], 2)", "keyed([:], 1)", "keyed(v1, 1)", "keyed([1: [1]], [2])", "keyed([1: 1.5], v3)", "keyed([1: 2], v3)", "keyed([1: v3], 2)", "pick_one([\"k\": v3], 1)", "or_this(v3, v3)",
    // (An `any` sort handed what says nothing of what it is; more handed than is taken,
    // with something wrong in what's over; the least there is, and one taken from it.)
    "or_this([], 1)", "or_this([:], 1)", "or_this(g(1), 1)", "or_this([], [1])", "or_this([:], [\"k\": 1])", "pick_one([\"k\": []], [1])", "pick_one([\"k\": [:]], 1)", "or_this(missing, 1)", "g(1, missing)", "g(1, 2, missing)", "g(1, missing, also)", "f(missing)", "h2(1, 2, 3, missing)",
    "(-9223372036854775807 - 1) - 1", "-9223372036854775807 - 1 - 1", "(-9223372036854775807 - 1) + -1", "9223372036854775807 + 1 - 1", "(-9223372036854775807 - 1) - 0", "(-9223372036854775807 - 1) + 0", "(-9223372036854775807 - 1) - -1",
    // (More handed over than is taken, the one too many on a line of its own with something
    // wrong in it: what's wrong is said once a line, so only there does it show.)
    "g(\n    1,\n    missing,\n)", "hoop(\n    1.5,\n    missing,\n)", "circle(\n    1,\n    2,\n    3,\n    missing,\n)", "count(\n    [1],\n    missing,\n)", "helper(\n    [1],\n    missing,\n)", "g(\n    1,\n    2,\n    missing,\n)",
    "P(\n    a: 1,\n    b: \"c\",\n    zz: missing,\n)", "or_this(\n    v3,\n    1,\n    missing,\n)", "spot(\n    missing,\n)",
    // (Questions asked of a list, and `or`, right ones too: in a `let` they're in the image.)
    "from n in v1 where n > 1 select n * 2", "from n in v1 sort by n", "from n in v1 select \"{n}\"", "from n in v1 where n > 1", "from n in v1 where n sort by n", "from n in v5 select n", "from p in [v4] where p.a > 0 sort by p.b select p.a",
    "from n in missing select n", "from v2 in v1 select v2", "from n in v1 where n > 1 sort by -n select n + 0.5", "from n in v9 select n", "from n in v1 select missing", "true or false", "v2 > 1 or v3 is nothing", "false or (1 < 2)", "(1 < 2) or (v6 is \"a\") and not (v7 > 1)",
];

/// Sorts a `let` or a field can be said to be, right and wrong for the values above.
const VALUE_SORTS: &[&str] = &[
    "whole", "number", "text", "truth", "list of whole", "list of number", "list of byte", "list of int16", "list of int32", "list of text", "list of P", "maybe whole", "maybe number", "maybe P", "maybe list of byte", "maybe list of whole", "table of text to whole",
    "table of whole to text", "table of text to number", "P", "Shape", "Colour", "list of maybe whole", "table of text to list of whole", "maybe text", "list of list of whole", "maybe Shape", "list of Shape",
];

/// (made-up programs of values, how many have something wrong, how many different
/// sentences; Bravo files compared, files left out)
type ValuesCounts = (usize, usize, usize, usize, usize);

fn same_values() -> Result<ValuesCounts, String> {
    let mut d = Dice(0x7a1_0e5_0f_a_1e7_0006);
    let (mut made, mut wrong) = (0, 0);
    let mut sentences = std::collections::BTreeSet::new();
    let mut programs = Sampled::new();
    for uses in ["use graphics\nuse data\nuse machine\nuse store\nuse time\n\n", ""] {
        for v in VALUES {
            programs.push(format!("{}{}let x = {}\nlet later = 1\nlet after = x\n", uses, VALUES_BEGIN, v));
            for t in VALUE_SORTS {
                programs.push(format!("{}{}let x: {} = {}\nlet later = 1\nlet after = [x]\n", uses, VALUES_BEGIN, t, v));
                if uses.is_empty() {
                    continue;
                }
                programs.push(format!("{}{}record D\n    a: whole\n    d: {} = {}\nend\n\nlet made = D(a: 1)\n", uses, VALUES_BEGIN, t, v));
            }
        }
    }
    // Several of them one after another, each named for the next to use; and two-sided
    // things and calls made of two of them.
    for _ in 0..12_000 {
        let mut program = format!("use graphics\nuse data\nuse machine\n\n{}", VALUES_BEGIN);
        for k in 0..1 + d.below(4) {
            let (a, b) = (d.pick(VALUES), d.pick(VALUES));
            let value = match d.below(12) {
                0 => format!("{} + {}", a, b),
                1 => format!("{} is {}", a, b),
                2 => format!("{} & {}", a, b),
                3 => format!("{} or else {}", a, b),
                4 => format!("[{}, {}]", a, b),
                5 => format!("[{}: {}]", a, b),
                6 => format!("min({}, {})", a, b),
                7 => format!("Q(a: {}, b: {})", a, b),
                8 => format!("contains({}, {})", a, b),
                9 => format!("\"{{{}}} and {{{}}}\"", a.replace('"', "'"), b.replace('"', "'")),
                10 => format!("{} < {}", a, b),
                _ => String::from(*a),
            };
            if d.below(3) == 0 {
                program += &format!("let w{}: {} = {}\n", k, d.pick(VALUE_SORTS), value);
            } else {
                program += &format!("let w{} = {}\n", k, value);
            }
            if d.below(4) == 0 {
                program += &format!("let u{} = w{}\n", k, k);
            }
        }
        programs.push(program);
    }
    for text in programs.kept {
        let was = rust_values(&text, "main", &[], false).unwrap_or_default();
        let is = bravo_values(&text, "main", &[]).map_err(|e| format!("a made-up program:\n{}\n{}", &text[text.len().saturating_sub(400)..], e))?;
        if was != is {
            let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), is.lines().collect());
            let k = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
            return Err(format!("a made-up program, which ends:\n{}\n  line {} of what they say:\n    the Rust:  {}\n    the Bravo: {}", &text[text.len().saturating_sub(300)..], k + 1, a.get(k).unwrap_or(&"(nothing more)"), b.get(k).unwrap_or(&"(nothing more)")));
        }
        made += 1;
        if was.starts_with("problem ") {
            wrong += 1;
            for line in was.lines() {
                sentences.insert(line.splitn(3, ':').nth(2).unwrap_or("").split(['`', '"']).step_by(2).collect::<Vec<_>>().join("`").chars().filter(|c| !c.is_ascii_digit()).collect::<String>());
            }
        } else {
            let is_made = bravo_everything(&text, "main", &[])?;
            made_same(&text, "main", &[], &is_made)?;
        }
    }
    // Every Bravo file in the repository with the files beside it.
    let root = crate::host_parts::home().join("../..");
    let mut files = Vec::new();
    for inside in ["src", "apps", "tools/bravotest/tests", "docs"] {
        files_under(&root.join(inside), &mut files);
    }
    let (mut compared, mut left_out) = (0, 0);
    for (at, f) in files.iter().enumerate() {
        if !ours(at) {
            continue;
        }
        let Ok(text) = crate::seen::text(f) else { continue };
        let folder = f.parent().unwrap_or(Path::new("."));
        let mut beside: Vec<(String, String)> = Vec::new();
        for other in files.iter().filter(|o| o.parent() == Some(folder)) {
            if let (Some(name), Ok(text)) = (other.file_stem().and_then(|n| n.to_str()), crate::seen::text(other)) {
                beside.push((name.to_lowercase(), text));
            }
        }
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let Some(was) = rust_values(&text, name, &beside, true) else {
            left_out += 1;
            continue;
        };
        let is = bravo_values(&text, name, &beside).map_err(|e| format!("{}: {}", f.display(), e))?;
        if was != is {
            let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), is.lines().collect());
            let k = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
            let cut = |l: Option<&&str>| l.map_or(String::from("(nothing more)"), |l| l.chars().take(900).collect::<String>());
            return Err(format!("{}\n  line {} of what they say:\n    the Rust:  {}\n    the Bravo: {}", f.strip_prefix(&root).unwrap_or(f).display(), k + 1, cut(a.get(k)), cut(b.get(k))));
        }
        compared += 1;
    }
    Ok((made, wrong, sentences.len(), compared, left_out))
}

pub fn exact_values(score: &mut Score) {
    if !wanted("values") {
        return;
    }
    let quiet = std::panic::take_hook();
    if std::env::var("COMPILER_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(same_values).unwrap_or_else(|e| Err(format!("something stopped the tool: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (made, wrong, sentences, compared, left_out) = *done.as_ref().unwrap_or(&(0, 0, 0, 0, 0));
    score.check(
        &format!(
            "the compiler in Bravo, values: {} made-up programs of `let`s and records' first values ({} with something wrong, in {} different sentences): every sentence, and what every value is made into, the Rust's; and the same for the `let`s and first values of {} Bravo files ({} more are wrong further in)",
            made, wrong, sentences, compared, left_out
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}

/// A program's declarations and every function's lines as the checker in Rust made them,
/// listed; or everything it says is wrong. None if something's wrong and `only_listing`.
fn rust_lines(source: &str, name: &str, beside: &[(String, String)], only_listing: bool) -> Option<String> {
    let mut find = |key: &str| beside.iter().find(|f| f.0 == key).map(|f| f.1.clone()).ok_or_else(|| format!("there's no `{}.bravo` beside the program", key));
    match bravotest::bravo::check_with(source, name, &mut find) {
        Ok(code) => Some(code_listed(&code) + &made::functions(&code) + &made::app(&code)),
        Err(_) if only_listing => None,
        Err(problems) => Some(
            problems
                .iter()
                .map(|p| match &p.file {
                    Some(file) => format!("problem {} {}:{}:{}\n", file, p.line, p.col, p.message),
                    None => format!("problem {}:{}:{}\n", p.line, p.col, p.message),
                })
                .collect(),
        ),
    }
}

/// Everything the part makes of a program from one reading of it (`compiler.bravo`'s
/// `everything`): the checker's listing or what's wrong, what was asked before
/// instructions were made, and its image, made to be stepped through and made quick.
struct Everything {
    listing: String,
    asked: String,
    stepped: Vec<u8>,
    quick: Vec<u8>,
    flows: Vec<i64>,
    /// With machine code, for ARM's processors and for a PC's.
    machine: [Vec<u8>; 2],
}

/// How values are laid out here, as the part is told it (`compiler_native.bravo`'s
/// `layout_of`); nothing where machine code isn't asked for (`COMPILER_MACHINE=no`).
fn laid_out() -> Vec<i64> {
    bravotest::bravo::native::layout().filter(|_| std::env::var("COMPILER_MACHINE").map_or(true, |v| v != "no")).map_or(Vec::new(), |l| l.to_numbers())
}

fn bravo_everything(source: &str, name: &str, beside: &[(String, String)]) -> Result<Everything, String> {
    let texts = |of: fn(&(String, String)) -> &String| Value::List(Counted::new(crate::host_parts::Items(beside.iter().map(|f| Value::Text(Counted::new(of(f).clone()))).collect())));
    let given = vec![
        Value::Text(Counted::new(String::from(source))),
        Value::Text(Counted::new(String::from(name))),
        texts(|f| &f.0),
        texts(|f| &f.1),
        Value::Whole(processor() as i64),
        Value::Truth(true),
        Value::Truth(!only_images()),
        Value::List(Counted::new(crate::host_parts::Items(laid_out().into_iter().map(Value::Whole).collect()))),
    ];
    let Value::Record(_, made) = crate::host_parts::run_with("compiler_said", "everything", given, &mut Quiet)? else { return Err(String::from("`everything` didn't give its record")) };
    let bytes = |v: &Value| match v {
        Value::Bytes(b) => b.0.clone(),
        Value::List(items) => items.0.iter().map(|v| v.whole() as u8).collect(),
        _ => Vec::new(),
    };
    let wholes = |v: &Value| if let Value::List(items) = v { items.0.iter().map(|v| v.whole()).collect() } else { Vec::new() };
    Ok(Everything { listing: String::from(made[0].text()), asked: String::from(made[1].text()), stepped: bytes(&made[2]), quick: bytes(&made[3]), flows: wholes(&made[4]), machine: [bytes(&made[5]), bytes(&made[6])] })
}

/// The number an image has for the processor this tool is running on.
fn processor() -> u8 {
    static NUMBER: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *NUMBER.get_or_init(|| bravotest::bravo::compile("").map_or(0, |code| bravotest::bravo::image::to_bytes(&code, None)[12]))
}

/// What machine code has to know of each function (`maker.rs`'s `flows`), and where the two
/// differ: which function, which row and which instruction.
fn flows_same(code: &bravotest::bravo::code::Code, is: &[i64]) -> Result<(), String> {
    let was = bravotest::bravo::native::flows(code);
    if was == is {
        return Ok(());
    }
    let wrong = was.iter().zip(is).position(|(a, b)| a != b).unwrap_or(was.len().min(is.len()));
    let mut at = 0;
    for chunk in &code.chunks {
        let begins = at;
        let n = was[at] as usize;
        at += 1;
        if n == 0 {
            if wrong < at {
                return Err(format!("`{}`: only one of them says it can have machine code", chunk.name));
            }
            continue;
        }
        let slots = was[at] as usize;
        let (sets, working) = (at + 1, slots - chunk.locals as usize);
        let holds = sets + slots.div_ceil(64) * n * 3;
        let sizes = holds + n * working;
        let loops = sizes + chunk.locals as usize;
        let mut inner = loops + 1;
        for _ in 0..was[loops] {
            inner += 3 + was[inner + 2] as usize;
        }
        at = inner + n + 1;
        if wrong >= at {
            continue;
        }
        let (what, pc) = match wrong {
            w if w < sets => (String::from("how big it is"), 0),
            w if w < holds => (format!("which of its places from the {}th {}", (w - sets) / 3 / n * 64, ["may be read again as it begins", "may be read again after it", "may hold something"][(w - sets) % 3]), (w - sets) / 3 % n),
            w if w < sizes => (format!("what place {} holds", chunk.locals as usize + (w - holds) % working.max(1)), (w - holds) / working.max(1)),
            w if w < loops => (format!("the size of the items of name {}'s list", w - sizes), 0),
            w if w < inner => (format!("its loops ({:?}, not {:?})", &was[loops..inner], is.get(loops..inner.min(is.len()))), 0),
            w => (String::from("the loop it's in"), w - inner),
        };
        let listed: Vec<String> = chunk.ops.iter().enumerate().skip(pc.saturating_sub(6)).take(12).map(|(k, i)| format!("{} {:?}", k, i)).collect();
        return Err(format!("`{}` (from number {} of {}), instruction {}: {}: {:x?}, not {:x?}\n    {}", chunk.name, begins, was.len(), pc, what, was.get(wrong), is.get(wrong), listed.join("\n    ")));
    }
    Err(String::from("there are more rows than functions"))
}

/// How many bytes of machine code have been held to the Rust's, and how many functions'.
static MACHINE_BYTES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static MACHINE_CHUNKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A program's whole image with its machine code in it, for ARM's processors and for a PC's,
/// and where the two differ: which function, which instruction, and the bytes there. (With
/// `COMPILER_KEEP=FOLDER` the machine code of both is left there, to be read.)
fn machine_same(code: &bravotest::bravo::code::Code, is: &[Vec<u8>; 2]) -> Result<(), String> {
    use bravotest::bravo::{image, native};
    let Some(lay) = native::layout().filter(|_| !laid_out().is_empty()) else { return Ok(()) };
    for (processor, is) in ["aarch64", "x86_64"].into_iter().zip(is) {
        const AT: usize = 1 << 20;
        let (mut made, mut bytes) = (code.clone(), Vec::new());
        native::make_named(processor, lay, &mut made, &mut |b| {
            bytes = b.to_vec();
            Some(AT)
        });
        MACHINE_BYTES.fetch_add(bytes.len(), std::sync::atomic::Ordering::Relaxed);
        MACHINE_CHUNKS.fetch_add(made.chunks.iter().filter(|c| !c.fast.is_empty()).count(), std::sync::atomic::Ordering::Relaxed);
        let was = image::to_bytes_for(&made, Some(&bytes), processor, lay, false);
        if was == *is {
            continue;
        }
        // (The machine code is the last thing in an image, and begins with the way in.)
        let begins = if bytes.len() < 16 { None } else { is.windows(16).rposition(|w| *w == bytes[..16]) };
        let Some(begins) = begins else {
            return Err(format!("for {}: {} bytes of machine code, and none of the Bravo's that begins the same", processor, bytes.len()));
        };
        let ours = &is[begins..];
        if let Ok(folder) = std::env::var("COMPILER_KEEP") {
            let _ = std::fs::write(format!("{}/{}-rust", folder, processor), &bytes);
            let _ = std::fs::write(format!("{}/{}-bravo", folder, processor), ours);
        }
        let wrong = bytes.iter().zip(ours).position(|(a, b)| a != b).unwrap_or(bytes.len().min(ours.len()));
        if wrong == bytes.len() && wrong == ours.len() {
            let k = was.iter().zip(is).position(|(a, b)| a != b).unwrap_or(was.len().min(is.len()));
            return Err(format!("for {}: the machine code is the same, but not where it's gone into: byte {} of {} (the Bravo has {})", processor, k, was.len(), is.len()));
        }
        let laid = native::laid_for(processor, lay, code);
        let chunk = (0..made.chunks.len()).filter(|k| made.chunks[*k].native >= AT && made.chunks[*k].native - AT <= wrong).max_by_key(|k| made.chunks[*k].native);
        return Err(format!("for {}: byte {} of {} of the machine code", processor, wrong, bytes.len()) + &chunk.map_or(String::from(", in the shared pieces"), |k| {
            let c = &made.chunks[k];
            let inside = (wrong - (c.native - AT)) as u32;
            let pc = (0..c.ops.len()).filter(|pc| laid[k][*pc] <= inside).max_by_key(|pc| laid[k][*pc]).unwrap_or(0);
            let listed: Vec<String> = c.ops.iter().enumerate().skip(pc.saturating_sub(4)).take(9).map(|(k, i)| format!("{} {:?}", k, i)).collect();
            format!(", in `{}` ({} names of {} places), {} bytes in, instruction {}\n    {}", c.name, c.locals, c.slots, inside, pc, listed.join("\n    "))
        }));
    }
    Ok(())
}

/// A program with nothing wrong, held on all that's made of it after the checker: what the
/// instruction maker asks of it first, and the whole of its image, both ways. (Where an
/// image differs, the two listings of its instructions say where.)
fn made_same(source: &str, name: &str, beside: &[(String, String)], is: &Everything) -> Result<(), String> {
    let (flows, machine) = (&is.flows, &is.machine);
    let mut find = |key: &str| beside.iter().find(|f| f.0 == key).map(|f| f.1.clone()).ok_or_else(|| format!("there's no `{}.bravo` beside the program", key));
    if !only_images() {
        let Ok(checked) = bravotest::bravo::check_with(source, name, &mut find) else { return Err(String::from("the Rust found something wrong the second time")) };
        asked_same(&checked, &is.asked, source)?;
    }
    for (stepping, is) in [(true, &is.stepped), (false, &is.quick)] {
        let Ok(code) = bravotest::bravo::compile_for(source, name, &mut find, stepping) else { return Err(String::from("the Rust couldn't make its instructions")) };
        let was = bravotest::bravo::image::to_bytes(&code, None);
        if was != *is {
            return Err(steps_differ(&code, source, name, beside, stepping, &was, is));
        }
        CHUNKS.fetch_add(code.chunks.len(), std::sync::atomic::Ordering::Relaxed);
        if !stepping {
            flows_same(&code, flows)?;
            machine_same(&code, machine)?;
        }
    }
    IMAGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// What the made-up programs of lines have after what the values' begin with: a function
/// that gives something back, and one that changes what it's handed.
const LINES_BEGIN: &str = "function h(a: whole) returns whole\n    return a\nend\n\nfunction ch(change a: list of whole)\nend\n\nfunction two(change a: list of whole, change b: list of whole)\nend\n\nfunction fill(change a: list of any T, b: T)\nend\n\nfunction took(change a: list of whole) returns whole\n    return count(a)\nend\n\nfunction mk(change a: list of whole) returns P\n    return P(a: count(a), b: \"b\")\nend\n\nfunction tx(change a: text) returns text\n    a = a & \"!\"\n    return a\nend\n\nfunction mix(change a: list of whole, b: whole) returns whole\n    return b\nend\n\n";

/// Statements a checker has to be careful about, right and wrong (in a function that
/// takes `change p: list of whole` and `q: maybe whole`).
const STATEMENTS: &[&str] = &[
    "let a = 1", "var a = 1", "let a: number = 1", "let a: whole = 1.5", "let a = missing", "let p = 1", "let v2 = 1", "let spot = 1", "let count = 1", "let circle = 1", "let a = []", "let a: list of whole = []", "let a = nothing", "let a: maybe whole = nothing",
    "var a = v1\nadd(change a, 1)", "let a = v1\nadd(change a, 1)", "let a = g(1)", "let a = h(1)", "let a = f()", "let a = try f()", "let a = try f() else 0", "let a = try h(1) else 0", "let a: text = try f() else 0", "var a: list of byte = [1, 2]\nadd(change a, 300)",
    "let a = 1\nlet a = 2", "let a = 1\nlet b = a + 1\nlet c = b * a", "let problem = 1", "let h = 1", "let t = 1", "let P = 1", "var a: maybe P = nothing\na = v4", "var a = v10\nlet b = a.a",
    "var a = 1\na = 2", "let a = 1\na = 2", "var a = 1\na = \"x\"", "p[1] = 2", "p[1] = \"a\"", "p[\"a\"] = 1", "q = 1", "q = nothing", "q = 1.5", "v2 = 3", "missing = 1", "var r = v4\nr.a = 2", "var r = v4\nr.zz = 2", "var r = v4\nr.b = 1", "let r = v4\nr.a = 2",
    "var t5 = v5\nt5[\"k\"] = 2", "var t5 = v5\nt5[1] = 2", "var t5 = v5\nt5[\"k\"] = nothing", "var a = 1\na[1] = 2", "var a = 1.5\na = 2", "var r = [v4]\nr[1].a = 5", "var r = [v4]\nr[1].a.a = 5", "v1[1] = 2", "v4.a = 2", "p = []", "p = [1.5]", "p = v9", "var a = []\na = [1]",
    "var a = v8\na = spot", "var a = v8\na = hoop(2)", "var a = v8\na = 1", "var a = [[1]]\na[1][1] = 2", "var a = [\"k\": [1]]\na[\"k\"][1] = 2", "var a = \"x\"\na[1] = \"y\"", "var a = v10\na.a = 1",
    "if true then\n    let a = 1\nend", "if 1 then\nend", "if v2 > 1 then\n    return 1\nelse\n    return 2\nend", "if v2 > 1 then\n    return 1\nelse if v2 > 0 then\n    return 2\nend", "if v2 > 1 then\n    return 1\nelse if v2 > 0 then\n    return 2\nelse\n    fail \"x\"\nend",
    "if have x = q then\n    return x\nend", "if have x = v2 then\nend", "if have x = nothing then\nend", "if have x = missing then\n    let y = x\nend", "if have x = v3 then\n    let y = x + 1\nelse\n    let y = 2\nend", "if have p = q then\nend", "if have x = q then\nend\nlet x = 1",
    "if have x = first(p) then\n    return x\nend", "if have x = v10 then\n    return x.a\nend", "if have x = q then\n    x = 2\nend", "if true then\n    let a = 1\nelse\n    let a = 2\nend\nlet a = 3", "if have x = q then\n    return x\nelse if have x = v3 then\n    return x\nend",
    "if q is nothing then\n    return 0\nend", "if not true then\n    leave\nend", "if g(1) then\nend", "if true then\n    if true then\n        return 1\n    else\n        return 2\n    end\nelse\n    return 3\nend",
    "while true\n    leave\nend", "while 1\nend", "while v2 > 0\n    skip\nend", "while true\n    return 1\nend", "repeat 3 times\n    let a = 1\nend", "repeat 1.5 times\nend", "repeat v2 times\n    leave\nend", "leave", "skip", "repeat count(p) times\n    while true\n        leave\n    end\n    skip\nend",
    "for each x in p\n    let y = x + 1\nend", "for each x in v5\nend", "for each k, v in v5\n    let y = v + 1\nend", "for each k, v in p\nend", "for each x in []\nend", "for each x in [:]\nend", "for each x in 5\nend", "for each x in missing\n    let y = x\nend",
    "for each x in v9\n    let y = x + 1\nend", "for each change x in p\n    x = x + 1\nend", "for each change x in p\n    add(change p, 1)\nend", "for each change x in v1\nend", "for each change x in v2\nend", "for each change x, y in p\nend", "for each x in p\n    x = 1\nend",
    "for each change x in p\n    p[1] = 2\nend", "var l = [v4]\nfor each change r in l\n    r.a = 2\nend", "for each x in [1, 2]\n    skip\nend", "for each x in p\nend\nfor each x in p\nend", "for each x in p\n    let x = 1\nend", "for each k, k in v5\nend", "for each q in p\nend",
    "for each change x in missing\nend", "for each change x in p\n    for each change y in p\n    end\nend", "var l = [[1]]\nfor each change x in l\n    for each change y in x\n        y = 2\n    end\n    add(change x, 1)\nend", "for each change x in p\n    clear(change p)\nend\nclear(change p)",
    "for each x in p\n    add(change p, x)\nend", "for each x in \"abc\"\nend", "for each x in q\nend", "for each change x in h(1)\nend", "var l = [\"k\": [1]]\nfor each change x in l[\"k\"]\n    x = 2\nend", "for each k, v in v5\n    v = 2\nend",
    "for k from 1 to 3\n    let a = k\nend", "for k from 1.5 to 3\nend", "for k from 1 to \"a\"\nend", "for k from 1 to 10 step 2\nend", "for k from 10 to 1 step -1\nend", "for k from 1 to 3 step 1.5\nend", "for k from 1 to 3\n    k = 2\nend", "for p from 1 to 3\nend",
    "for k from 1 to count(p)\n    for j from k to 3\n        skip\n    end\n    leave\nend", "for k from 1 to 3\nend\nlet k = 1", "for k from missing to 3 step missing\nend",
    "when v8\n    is spot\n        return 1\n    is hoop(r)\n        return 2\n    is crate(w, h)\n        return 3\nend", "when v8\n    is spot\n        return 1\n    else\n        return 2\nend", "when v8\n    is spot\n        return 1\nend", "when v8\n    is spot\n        return 1\n    is hoop\n        return 2\nend",
    "when v8\n    is spot, hoop\n        return 1\n    is crate(w)\n        return 2\nend", "when v8\n    is spot, hoop(r)\n        return 1\n    else\n        skip\nend", "when v8\n    is spot\n        return 1\n    is spot\n        return 2\n    else\n        return 3\nend",
    "when v8\n    is square\n        return 1\n    else\n        return 3\nend", "when v8\n    is 1\n        return 1\n    else\n        return 3\nend", "when v8\n    is hoop(p)\n        return 1\n    else\n        return 3\nend",
    "when v8\n    is hoop(r)\n        let a = r + 1\n    is crate(r, h)\n        let a = r + h\n    else\n        let a = 1\nend", "when v2\n    is 1\n        return 1\n    is 2, 3\n        return 2\n    else\n        return 3\nend", "when v2\n    is 1\n        return 1\nend",
    "when v2\n    is 1\n        return 1\n    is 1\n        return 1\n    else\n        return 3\nend", "when v2\n    is -1\n        return 1\n    is \"a\"\n        return 2\n    else\n        return 3\nend", "when v6\n    is \"a\"\n        return 1\n    is \"b\", \"a\"\n        return 2\n    else\n        return 3\nend",
    "when v6\n    is \"a\"\n        return 1\nend", "when true\n    is true\n        return 1\n    is false\n        return 2\nend", "when v2 > 1\n    is true\n        return 1\nend", "when v2 > 1\n    is true\n        return 1\n    is true\n        return 1\n    else\n        return 2\nend",
    "when v7\n    is 1\n        return 1\n    else\n        return 2\nend", "when v7\n    is 1\n        return 1\nend", "when missing\n    is 1\n        return 1\nend", "when v4\n    else\n        return 2\nend", "when v8\n    is hoop(r)\n        return 1\n    is crate(r, r)\n        return 2\n    is spot\n        return 3\nend",
    "when q\n    is 1\n        return 1\n    else\n        return 2\nend", "when v8\n    is spot\n        when v2\n            is 1\n                return 1\n            else\n                return 2\n        end\n    else\n        return 3\nend",
    "return 1", "return", "return \"a\"", "return 1.5", "return q", "return q or else 0", "return f()", "return try f()", "return h(1)", "return g(1)", "return missing", "show 1", "show g(1)", "show []", "show nothing", "show missing", "show \"{v2} of {q or else 0}\"", "show p", "show v8",
    "fail \"no\"", "fail 1", "fail \"{v2}\"", "fail missing", "g(1)", "f()", "h(1)", "try f()", "1", "v2", "missing(1)", "add(change p, 1)", "add(change q, 1)", "add(p, 1)", "ch(change p)", "ch(p)", "ch(change v1)", "ch(change q)", "remove(change p, 1)", "clear(change p)",
    "try f() else\n    show problem\nend", "try g(1) else\n    show problem\nend", "try f() else\n    try f() else\n        show problem\n    end\n    show problem\nend", "try f() else\n    let problem = 1\nend", "try f() else\n    return 0\nend\nshow problem", "try (f()) else\nend",
    "try helper(p) else\n    fail problem\nend", "try h(f()) else\nend", "try f() else\n    problem = \"x\"\nend", "try missing() else\nend", "try count(p) else\nend",
    "together\n    g(1)\n    g(2)\nend", "together\n    let a = h(1)\n    let b = h(2)\nend\nreturn a + b", "together\nend", "together\n    var a = h(1)\nend", "together\n    let a = 1\nend", "together\n    f()\nend", "together\n    let a = h(1)\n    let b = h(a)\nend",
    "together\n    return 1\nend", "together\n    add(change p, 1)\nend", "together\n    ch(change p)\nend", "together\n    let a: number = h(1)\nend\nlet z = a", "together\n    let a = (h(1))\nend\nlet z = a + 1", "together\n    let a = g(1)\nend", "together\n    let p = h(1)\nend",
    "together\n    count(p)\nend", "together\n    let a = h(1)\n    let a = h(2)\nend", "together\n    let a = try f() else 0\nend", "together\n    let a = try f()\nend", "together\n    h(1)\n    let a: text = h(2)\n    g(h(3))\nend", "together\n    let a = h(1)\nend\nlet a = 2",
    "together\n    let a = missing(1)\nend", "together\n    g(\"a\")\n    h()\nend", "while true\n    together\n        g(1)\n    end\n    leave\nend",
    // (Something handed over to be changed that's the wrong sort for it, or just the right.)
    "var a = 1\nch(change a)", "var a = [1.5]\nch(change a)", "var a = v9\nch(change a)", "var a: list of whole = []\nch(change a)", "var a = [v4]\nch(change a[1].b)", "var a = [[1]]\nch(change a[1])", "var a = [\"k\": [1]]\nch(change a[\"k\"])", "var a = v4\nch(change a.a)",
    "var a = missing\nch(change a)", "var a = \"x\"\nadd(change a, 1)", "var a = [1]\nadd(change a, \"x\")", "var a = [1]\ninsert(change a, \"x\", 2)",
    // (Two things handed over to be changed that are, or may be, or can't be the same.)
    "var a = [[1], [2]]\ntwo(change a[1], change a[2])", "var a = [1]\nvar b = [2]\ntwo(change a, change b)", "two(change p, change p)", "var a = [[1]]\ntwo(change a[1], change p)", "var r = Q(a: 1, b: [1])\ntwo(change r.b, change r.b)",
    "var r = Q(a: 1, b: [1])\nvar s = r\ntwo(change r.b, change s.b)", "var a = [[1], [2]]\ntwo(change a[1], change a)", "var r = [Q(a: 1, b: [1])]\ntwo(change r[1].b, change p)", "var r = [Q(a: 1, b: [1])]\ntwo(change r[1].b, change r[2].b)",
    "var a = [\"k\": [1]]\ntwo(change a[\"k\"], change p)", "var a = [[1]]\ntwo(change (a[1]), change a[1])", "var r = Q(a: 1, b: [1])\nvar l = [[1]]\ntwo(change r.b, change l[r.a])", "two(change p)", "two(change p, change p, change p)",
    // (A function with an `any` sort handed something to change.)
    "var a = [1]\nfill(change a, 2)", "var a = [1]\nfill(change a, \"x\")", "var a = 1\nfill(change a, 2)", "var a = [\"k\": [1]]\nfill(change a[\"k\"], 2)", "var a = [1]\nfill(a, 2)", "var a = [1]\nfill(change a, change a)",
    "var a = [1]\nfill(change a, 2,\n    missing)", "fill(change p, q)", "var a = [1.5]\nfill(change a, 2)", "var a: list of text = []\nfill(change a, 2)", "var a = [[1]]\nfill(change a[1], 2)", "var a = [[1]]\nfill(change a, [2])", "fill(change missing, 2)",
    "var a = v4\nfill(change a, 2)", "var a = [v4]\nfill(change a, v4)", "let a = [1]\nfill(change a, 2)", "fill(change p, 2)\nfill(change p,\n    2,\n    3,\n    missing)",
    // (Questions asked of a list, with every kind of thing in their parts.)
    "let a = from n in p where n > 1 select n * 2", "let a = from n in p sort by n", "let a = from n in p select \"{n}\"", "let a = from n in p where n > v2 and h(n) > 1 select [n, v2]", "let a = from n in p where has([\"k\": n + 1], \"k\") select P(a: n, b: \"x\")",
    "let a = from n in v9 select n", "let a = from n in p select q", "let a = from n in p where f() > 1 select n", "let a = from n in p where n > 1 sort by -n select hoop(n * 1.5)", "let a = from n in p select from m in p where m > n select m + n",
    "let a = from n in p where add(change p, 1)", "let a = from p in p select p", "for each x in from n in p where n > 1 select n\n    show x\nend", "let a = from n in missing select n", "let a = from n in p where n", "let a = from n in p sort by [n]",
    "var total = 0\nlet a = from n in p where n > total select n + total", "let a = from n in v5 select n", "let a = count(from n in p where n mod 2 is 0)", "return first(from n in p sort by n) or else 0", "let a = from n in p where (try f() else 0) > n select n",
    "var b = 2\nlet a = from n in p where n > b sort by n * b select [\"{n}\": b, \"x\": n]", "let a = from n in p select g(n)", "let a = from n in p where contains(p, n) and n is not v2 select [[n], [n, n]]", "let a = from n in [v4] where n.a > 0 sort by n.b select n.a",
    "var b = [1]\nlet a = from n in p where n > b[1] select b[n]", "let a = from n in p where q is nothing select n or else 0", "let a = from n in p where n > 0 select P(a: n, b: \"{n} of {count(p)}\")",
    // (What makes a function more than a working-out, in every place it can stand; and
    // something of the function's own changed there, which doesn't.)
    "for k from random(1, 2) to 3\n    let z = k\nend", "for k from 1 to random(3, 4)\n    let z = k\nend", "for k from 1 to 9 step random(1, 2)\n    let z = k\nend", "while random(1, 2) > 1\n    leave\nend", "if random(1, 2) > 1 then\n    let z = 1\nend",
    "repeat random(1, 2) times\n    let z = 1\nend", "for each x in [random(1, 2)]\n    let z = x\nend", "when random(1, 2)\n    is 1\n        let z = 1\n    else\n        let z = 2\nend", "let a = [\"k\": 1, \"m\": v2]", "let a = [\"{random(1, 2)}\": 1]", "let a = [\"k\": random(1, 2)]",
    "let a = \"{random(1, 2)}\"", "let a = P(a: random(1, 2), b: \"x\")", "let a = [1, random(1, 2)]", "let a = -random(1, 2)", "let a = v1[random(1, 3)]", "let a = v3 or else random(1, 2)", "let a = ask(\"q\")", "copy(\"x\")", "let a = copied()", "let a = kept(\"x\") or else 0",
    "var l = [1]\nwhile took(change l) > 5\n    leave\nend", "var l = [1]\nif took(change l) > 5 then\n    let z = 1\nend", "var l = [1]\nlet b = took(change l)", "var l = [1]\nrepeat took(change l) times\n    let z = 1\nend", "var l = [1]\nfor k from took(change l) to 3\n    let z = k\nend",
    "var l = [1]\nwhen took(change l)\n    is 1\n        let z = 1\n    else\n        let z = 2\nend", "var l = [1]\nfor each x in [took(change l)]\n    let z = x\nend", "var l = [[1], [2]]\nvar i = 1\nlet a = from n in p where took(change l[i]) > n select n",
    "var l = [[1], [2]]\nvar i = 1\nlet a = from n in p where contains(l[i], n) select n + i", "var l = [1]\nlet b = mk(change l).a", "var l = [1]\nlet b = -took(change l)", "var l = [1]\nlet b = not (took(change l) > 1)", "var l = [1]\nlet b = [mk(change l).b: took(change l)]",
    "var l = [1]\nvar r = [v4]\nr[took(change l)].a = 2", "var l = [1]\nlet b = \"{took(change l)}\"", "var l = [1]\nlet b = v3 or else took(change l)", "var l = [1]\nlet b = h(took(change l)) + count(l)", "var l = [1]\nl[took(change l)] = 3",
    // (A place to be changed with something in it that's more than a working-out; the
    // sub-languages' words that are sums, and that read numbers out of bytes.)
    "var l = [[1]]\nl[random(1, 1)][1] = 3", "var r = [v4]\nr[random(1, 1)].a = 2", "var t9 = [\"k\": 1]\nt9[\"{random(1, 2)}\"] = 2", "var l = [[1]]\nfor each change x in l[random(1, 1)]\n    x = 2\nend", "var l = [[1]]\nch(change l[random(1, 1)])",
    "let a = finite(1.5)", "let a = decimals(1.5, 2)", "let a = exp(1.0) + ln(2.0)", "let a = power32(2.0, 3.0)", "let a = atan2_32(1.0, 2.0) * erf(0.5)", "let a = sinh(v7) - log10(v2)", "let a = bits_and(v2, 255)", "let a = bits_not(v2)", "let a = shift_left(1, v2)",
    "let a = add64(v2, 1)", "let a = below64(v2, 3)", "let a = count_ones(v2) + first_one(v2) + last_one(v2)", "let a = single(v7)", "let a = unsigned(v9, 1, 2)", "let d = v9\nlet a = unsigned(d, 1, 2)", "let d = v9\nlet a = unsigned(d, v2, 3)",
    "let d = v9\nlet a = signed_big(d, 1, 4) + unsigned_big(d, 1, 8) + signed(d, 1, 1)", "let d = v9\nlet a = text_at(d, 1, v2)", "let d = v9\nlet a = unsigned(d, 1, took(change p))", "let d = v9\nlet a = signed(d, 1, 8) + signed_big(d, 1, 2) + unsigned_big(d, 2, 2)",
    "let d = v9\nlet a = unsigned(d, 1, 5) + signed(d, count(p), v2 + 1)", "let d = v9\nlet a = low_bits(shift_right(sub64(mul64(v2, 3), 1), 2), 4) + shift_down(v2, 1) + bits_xor(v2, bits_or(1, 2))",
    // (Something read before what comes after it changes it: in a join, in what a word of
    // Theos's own is handed, in a list, a record, a text and a table written out; and
    // items and fields of the function's own lists and records that aren't numbers.)
    "var s = \"x\"\nlet b = s & tx(change s)", "var s = \"x\"\nlet b = s & \"-\" & tx(change s)", "var s = \"x\"\ns = s & tx(change s) & s", "var s = \"x\"\ns = s & \"a\" & \"b\"", "var s = \"x\"\nlet b = \"a\" & s & tx(change s) & s",
    "var s = \"x\"\nvar u = \"y\"\ns = s & u & \"{count(p)}\"\nu = s & u", "var l = [1]\nlet b = contains(l, took(change l))", "var l = [1]\nlet b = part(\"abc\", count(l), took(change l))", "var l = [1]\nlet b = max(count(l), took(change l)) + min(took(change l), count(l))",
    "var l = [1]\nlet b = [count(l), took(change l), count(l)]", "var l = [1]\nlet b = P(a: count(l), b: \"{took(change l)}\")", "var l = [1]\nlet b = \"{count(l)} {took(change l)} {l[1]}\"", "var l = [1]\nlet b = [\"{count(l)}\": took(change l)]",
    "var l = [1]\nlet b = h(l[1]) + took(change l) + l[1]", "var l = [1]\nlet b = [l, [took(change l)], l]", "var l = [1]\nvar i = 1\nlet b = l[i] + took(change l) * i", "var ws = [\"a\", \"b\"]\nlet b = upper(ws[1]) & ws[2]", "var rs = [v4]\nlet b = rs[1].a + 1",
    "var rs = [v4]\nshow rs[1].b", "var ll = [[1], [2]]\nlet b = count(ll[1]) + ll[2][1]", "var ws = [\"a\"]\nlet b = contains(ws[1], \"a\")", "var rs = [v4]\nlet b = abs(rs[1].a) + max(rs[1].a, 2)", "var r = v4\nlet b = r.a * 2 + count(r.b)",
    "var r = Q(a: 1, b: [1])\nlet b = r.b[r.a] + count(r.b)", "var r = Q(a: 1, b: [1])\nr.b[r.a] = r.b[1] + 1", "var ll = [[1], [2]]\nll[count(ll)][1] = ll[1][1]", "var ws = [\"a\"]\nlet b = ws[1] is \"a\" and ws[1] < \"b\"", "var r = v4\nlet b = r.b is v6 or r is v4",
    "var i = 2\nlet b = v1[i] + v9[1] + [1, 2, 3][i]", "var a = 7\nlet b = a div 8 + a mod 16 + a div 6 + a mod 1 + a div -8 + a * 2147483647 + a * 2147483648 + a - -2147483648", "var a = 1.5\nlet b = a * 0.5 + a / 0.1 - a * 16777217.0 + -a + abs(a)",
    "var a = 7\nlet b = min(a, 3)\nlet e = max(b, a)\nvar m = abs(a)\nm = min(m, e)\nm = max(a, m)\nm = abs(m)", "var m: maybe whole = nothing\nvar a = 1\na = m or else 2\nlet t9 = m or else a\nm = m or else 3",
    // (More that the planting in the instruction maker showed wasn't tried: quick sums inside
    // a text and a word; a function handed a place and then a value that calls; a place
    // inside a place with something to work out in both; a word of Theos's own handed
    // something to change and a call; one name copied to another; an empty list put into
    // an item and a field of an item; a number read out of bytes inside a text; a question
    // in a place.)
    "var a = 7\nlet b = \"{max(a, 3)} {min(a, 2)} {abs(a)} {number(a)}\"", "var a = 7\nlet b = text(max(a, 3)) & text(min(a, 2)) & text(abs(a))", "var a = 7\nlet b = number(a) + 0.5", "var ll = [[1]]\nlet b = mix(change ll[1], h(2))",
    "var ll = [[1]]\nlet b = mix(change ll[h(1)], took(change ll[1]))", "var l = [1]\nlet b = mix(change l, h(2))", "var ll = [[1]]\nlet b = mix(change ll[1], 2)", "var ll = [[1]]\nlet b = mix(change ll[1], count(ll)) + mix(change ll[1], ll[1][1])",
    "var ll = [[1], [2]]\nvar i = 1\nll[i + 1][h(1)] = 2", "var rs = [Q(a: 1, b: [1])]\nvar i = 1\nrs[i].b[h(1)] = 2", "var ll = [[[1]]]\nvar i = 1\nll[i][i + 0][h(i)] = took(change ll[1][1])", "var l = [1]\ninsert(change l, h(1), 2)",
    "var l = [1]\nremove(change l, h(1))", "var t5 = v5\nremove(change t5, \"{h(1)}\")", "var ll = [[1]]\ninsert(change ll[h(1)], 1, took(change ll[1]))", "var a = 1\nlet b = a\nvar e = b\ne = a\na = a", "let b = p\nlet e = q\nvar m = q\nm = e",
    "var ll = [[1]]\nll[1] = []", "var rs = [Q(a: 1, b: [1])]\nrs[1].b = []", "var r = Q(a: 1, b: [1])\nr.b = []\nvar l = [1]\nl = []", "var l9: list of byte = []\nl9 = []\nvar r = Q(a: 1, b: [])",
    "let d = v9\nvar i = 1\nlet b = \"{unsigned(d, i + 1, 3)} {unsigned(d, 1, i + 2)} {signed(d, i, 2)} {text_at(d, 1, i)}\"", "var l = [1]\nl[count(from n in p where n > 0)] = 2", "var l = [1]\nshow count(from n in l where n > 0)",
    // (A number read out of bytes at a place that has to be worked out by a call; a join
    // over several lines.)
    "let d = v9\nvar i = 3\nlet b = unsigned(d, h(1), i) + signed(d, took(change p), 3)\nlet t9 = text_at(d, h(1), i)", "let d = v9\nvar i = 3\nlet b = unsigned(d, i, h(1)) + signed_big(d, i + 1, i)\nlet t9 = text_at(d, i, h(2))",
    "let d = v9\nvar i = 3\nlet b = \"{unsigned(d, q or else 1, i)} {text_at(d, q or else 1, i)} {signed(d, i, q or else 2)}\"",
    "var s = \"x\"\nlet b = (s &\n    \"a\" &\n    \"b\" &\n    s)", "var s = \"x\"\ns = (s &\n    \"a\" &\n    tx(change s) &\n    \"{count(p)}\")",
    // (Ways through that give nothing back, each in a different place among ways that do.)
    "if v2 > 1 then\n    let a = 1\nelse if v2 > 0 then\n    return 2\nelse\n    return 3\nend", "if v2 > 1 then\n    return 1\nelse if v2 > 0 then\n    let a = 1\nelse\n    return 3\nend", "if v2 > 1 then\n    return 1\nelse\n    let a = 1\nend",
    "if v2 > 1 then\n    return 1\nelse if v2 > 0 then\n    return 2\nelse if v2 > -1 then\n    show 1\nelse\n    return 3\nend", "when v2\n    is 1\n        let a = 1\n    is 2\n        return 2\n    else\n        return 3\nend",
    "when v2\n    is 1\n        return 1\n    is 2\n        let a = 1\n    else\n        return 3\nend", "when v2\n    is 1\n        return 1\n    is 2\n        return 2\n    else\n        let a = 1\nend",
    "when v8\n    is spot\n        return 1\n    is hoop(r)\n        let a = 1\n    is crate(w, h)\n        return 3\nend", "when v8\n    is spot\n        let a = 1\n    is hoop(r)\n        return 2\n    is crate(w, h)\n        return 3\nend",
    "when v8\n    is spot\n        return 1\n    is hoop(r)\n        return 2\n    is crate(w, h)\n        show w\nend", "when v2 > 1\n    is true\n        return 1\n    is false\n        fail \"x\"\nend", "when v2 > 1\n    is true\n        show 1\n    is false\n        return 2\nend",
    "while true\n    return 1\nend\nif true then\n    fail \"x\"\nend", "if true then\n    when v2\n        is 1\n            return 1\n        else\n            fail \"x\"\n    end\nelse\n    return 2\nend",
];

/// What a statement can stand inside (`{}`: where), for the made-up programs.
const AROUND: &[&str] = &[
    "while v2 > 0\n{}\nend", "for each x9 in p\n{}\nend", "if have x9 = q then\n{}\nelse\n{}\nend", "repeat 2 times\n{}\nend", "for each change x9 in p\n{}\nend", "try f() else\n{}\nend", "when v8\n    is spot\n{}\n    is hoop(x9)\n{}\n    else\n{}\nend",
    "for x9 from 1 to 3\n{}\nend", "if v2 > 1 then\n{}\nend", "for each x8, x9 in v5\n{}\nend", "when v2\n    is 1\n{}\n    else\n{}\nend",
];

fn pushed_in(text: &str, by: usize) -> String {
    text.lines().map(|l| format!("{}{}", " ".repeat(by), l)).collect::<Vec<_>>().join("\n")
}

/// A statement inside one of the things it can stand inside (in each of its places).
fn inside(around: &str, statement: &str) -> String {
    let mut out = Vec::new();
    for line in around.lines() {
        if line == "{}" {
            // (As far in as the line before it, and four more.)
            let before = out.last().map_or(0, |l: &String| l.len() - l.trim_start().len());
            out.push(pushed_in(statement, before + 4));
        } else {
            out.push(String::from(line));
        }
    }
    out.join("\n")
}

/// A statement with the short names it makes called something else (`a`: `a2`).
fn other_names(statement: &str) -> String {
    names_with(statement, "2")
}

fn names_with(statement: &str, after_them: &str) -> String {
    let letters: Vec<char> = statement.chars().collect();
    let mut out = String::new();
    let mut k = 0;
    while k < letters.len() {
        let c = letters[k];
        if c.is_ascii_alphanumeric() || c == '_' {
            let from = k;
            while k < letters.len() && (letters[k].is_ascii_alphanumeric() || letters[k] == '_') {
                k += 1;
            }
            let word: String = letters[from..k].iter().collect();
            let before = if from == 0 { ' ' } else { letters[from - 1] };
            let after = letters.get(k).copied().unwrap_or(' ');
            out += &word;
            if ["a", "b", "c", "x", "y", "r", "k", "v", "w", "l", "z", "j", "t5"].contains(&word.as_str()) && before != '.' && before != '"' && after != '"' && after != ':' {
                out += after_them;
            }
        } else {
            out.push(c);
            k += 1;
        }
    }
    out
}

/// The functions the made-up statements stand in: one that gives a whole number back and
/// can fail (with a `return` after them, and without), and one that does neither.
fn in_function(body: &str, which: usize) -> String {
    match which % 3 {
        0 => format!("function t(change p: list of whole, q: maybe whole) returns whole can fail\n{}\n    return 0\nend\n", pushed_in(body, 4)),
        1 => format!("function t(change p: list of whole, q: maybe whole) returns whole can fail\n{}\nend\n", pushed_in(body, 4)),
        _ => format!("function t(p: list of whole, q: maybe whole)\n{}\nend\n", pushed_in(body, 4)),
    }
}

/// (made-up programs of lines, how many have something wrong, how many different
/// sentences; Bravo files compared, files left out)
fn same_lines() -> Result<ValuesCounts, String> {
    let mut d = Dice(0x11e5_0f_a_f0_1c7_10e);
    let (mut made, mut wrong) = (0, 0);
    let mut sentences = std::collections::BTreeSet::new();
    let mut programs = Sampled::new();
    let with_uses = "use graphics\nuse data\nuse machine\nuse maths\n\n";
    for (i, a) in STATEMENTS.iter().enumerate() {
        for which in 0..3 {
            programs.push(format!("{}{}{}", VALUES_BEGIN, LINES_BEGIN, in_function(a, which)));
            programs.push(format!("{}{}{}{}", with_uses, VALUES_BEGIN, LINES_BEGIN, in_function(a, which)));
        }
        for (j, around) in AROUND.iter().enumerate() {
            programs.push(format!("{}{}{}", VALUES_BEGIN, LINES_BEGIN, in_function(&inside(around, a), i + j)));
        }
        for (j, b) in STATEMENTS.iter().enumerate() {
            // (Every third pair as written; the others with the second's names changed, so
            // that two right statements are a right function more often than not.)
            let second = if (i + j) % 3 == 0 { String::from(*b) } else { other_names(b) };
            programs.push(format!("{}{}{}", VALUES_BEGIN, LINES_BEGIN, in_function(&format!("{}\n{}", a, second), i + j)));
        }
    }
    // Several of them, some inside others inside others.
    for n in 0..8_000 {
        let mut body = Vec::new();
        for _ in 0..1 + d.below(5) {
            let mut one = String::from(*d.pick(STATEMENTS));
            for _ in 0..d.below(4) {
                one = inside(d.pick(AROUND), &one).replace("x9", &format!("x{}", d.below(4))).replace("x8", &format!("y{}", d.below(3)));
            }
            body.push(one);
        }
        let uses = if d.below(3) == 0 { with_uses } else { "" };
        programs.push(format!("{}{}{}{}", uses, VALUES_BEGIN, LINES_BEGIN, in_function(&body.join("\n"), n)));
    }
    // The same of statements that are right by themselves, each with names of its own: a
    // right function more often than not, with its names in and out of sight.
    let right: Vec<&str> = STATEMENTS.iter().copied().filter(|a| rust_lines(&format!("{}{}{}", VALUES_BEGIN, LINES_BEGIN, in_function(a, 0)), "main", &[], true).is_some()).collect();
    for n in 0..9_000 {
        let mut body = Vec::new();
        let mut names = 0;
        for k in 0..1 + d.below(7) {
            let mut one = names_with(d.pick(&right), &format!("{}", k + 2));
            for _ in 0..d.below(5) {
                names += 1;
                one = inside(d.pick(AROUND), &one).replace("x9", &format!("i{}", names)).replace("x8", &format!("j{}", names));
            }
            body.push(one);
        }
        programs.push(format!("{}{}{}", VALUES_BEGIN, LINES_BEGIN, in_function(&body.join("\n"), if n % 4 == 0 { 1 } else { 0 })));
    }
    // Functions with about as many names as places may be before names never in sight
    // together share them (150): names of every sort, in blocks and out of them.
    let sorts = ["1", "\"t\"", "[1]", "v4", "v8", "1.5", "true", "v5", "v3", "[\"a\"]"];
    for names in [100usize, 140, 146, 147, 148, 149, 150, 151, 152, 160, 200, 260] {
        for shape in 0..10 {
            let mut body = String::new();
            let mut k = 0;
            while k < names {
                let value = if shape == 0 { "1" } else if shape == 1 { "\"t\"" } else { sorts[d.below(sorts.len() as u64) as usize] };
                match if shape < 2 { shape as u64 } else { d.below(6) } {
                    0 => body += &format!("let n{} = {}\n", k, value),
                    1 | 2 => body += &format!("if true then\n    let n{} = {}\n    let m{} = n{}\nend\n", k, value, k, k),
                    3 => body += &format!("for each i{} in p\n    let n{} = {}\n    if have j{} = q then\n        let m{} = \"{{i{}}}\"\n    end\nend\n", k, k, value, k, k, k),
                    4 => body += &format!("try f() else\n    let n{} = {}\nend\n", k, value),
                    _ => body += &format!("when v8\n    is hoop(n{})\n        let m{} = {}\n    else\n        let m{} = [n{}]\nend\n", k, k, value, k, k.saturating_sub(1)),
                }
                k += 1;
            }
            programs.push(format!("{}{}{}", VALUES_BEGIN, LINES_BEGIN, in_function(body.trim_end(), 0)));
        }
    }
    // Every value a checker has to be careful about, where a function's line has a value:
    // made into a name, given back, shown, put into a name, a field and an item, handed
    // to a function and to a word of Theos's own; and twos of them joined.
    let all_uses = "use graphics\nuse data\nuse machine\nuse store\nuse time\nuse maths\n\n";
    for (i, v) in VALUES.iter().enumerate() {
        for (j, body) in [
            format!("let x = {}\nshow x", v),
            format!("return {}", v),
            format!("show {}", v),
            format!("var y = v2\ny = {}", v),
            format!("g({})", v),
            format!("var r = v4\nr.a = {}\nr.b = {}", v, v),
            format!("var l9 = [1, 2]\nl9[{}] = 2\nl9[1] = {}", v, v),
            format!("add(change p, {})\nlet z = h({}) + 1", v, v),
            format!("var y: number = 1.5\ny = {}\nvar m: maybe whole = nothing\nm = {}", v, v),
            format!("let x = [{}, {}]\nlet y = P(a: {}, b: \"b\")", v, v, v),
        ]
        .iter()
        .enumerate()
        {
            programs.push(format!("{}{}{}{}", if (i + j) % 4 == 0 { "" } else { all_uses }, VALUES_BEGIN, LINES_BEGIN, in_function(body, if (i + j) % 5 == 0 { 2 } else { 0 })));
        }
    }
    for n in 0..9_000 {
        let mut body = Vec::new();
        for k in 0..1 + d.below(3) {
            let (a, b) = (d.pick(VALUES), d.pick(VALUES));
            let value = match d.below(14) {
                0 => format!("{} + {}", a, b),
                1 => format!("{} is {}", a, b),
                2 => format!("{} & {}", a, b),
                3 => format!("{} or else {}", a, b),
                4 => format!("[{}, {}]", a, b),
                5 => format!("[\"k\": {}, \"m\": {}]", a, b),
                6 => format!("min({}, {})", a, b),
                7 => format!("Q(a: {}, b: {})", a, b),
                8 => format!("contains({}, {})", a, b),
                9 => format!("\"{{{}}} and {{{}}}\"", a.replace('"', "'"), b.replace('"', "'")),
                10 => format!("{} < {}", a, b),
                11 => format!("h({}) * {}", a, b),
                12 => format!("{} & {} & \"x\"", a, b),
                _ => format!("({}) and ({})", a, b),
            };
            body.push(match d.below(5) {
                0 => format!("return {}", value),
                1 => format!("show {}", value),
                2 => format!("var w{} = v2\nw{} = {}", k, k, value),
                _ => format!("let w{} = {}", k, value),
            });
        }
        programs.push(format!("{}{}{}{}", all_uses, VALUES_BEGIN, LINES_BEGIN, in_function(&body.join("\n"), if n % 3 == 0 { 2 } else { 0 })));
    }
    // A program in two files, where a function of one is called like a sub-language's
    // word that the other uses (and the other way about).
    let beside = [(String::from("other"), String::from("function circle(a: whole) returns whole\n    return a\nend\n\nfunction plain(a: whole) returns whole\n    return a\nend\n\nfunction sum(a: list of whole) returns whole\n    return 0\nend\n"))];
    for (uses, body) in [("use graphics\n", "show circle(1)"), ("", "show circle(1)\nshow plain(2)"), ("use graphics\n", "circle(1, 2, 3)\nshow plain(2)"), ("use graphics\nuse data\n", "show plain(circle(1))\nshow sum([1])"), ("use data\n", "show sum([1, 2])\nshow circle(2)"), ("use machine\n", "show plain(1) + circle(2) + sum([3])")] {
        let text = format!("{}use \"other\"\n\nfunction main()\n{}\nend\n", uses, pushed_in(body, 4));
        let was = rust_lines(&text, "main", &beside, false).unwrap_or_default();
        let is_made = bravo_everything(&text, "main", &beside).map_err(|e| format!("a made-up program in two files:\n{}\n{}", text, e))?;
        let is = &is_made.listing;
        if !was.starts_with("problem ") {
            made_same(&text, "main", &beside, &is_made)?;
        }
        if was != *is {
            return Err(format!("a made-up program in two files:\n{}\n    the Rust:  {}\n    the Bravo: {}", text, was.chars().take(900).collect::<String>(), is.chars().take(900).collect::<String>()));
        }
        made += 1;
        if was.starts_with("problem ") {
            wrong += 1;
        }
    }
    // And with exactly so many places, some of them shared if any are: blocks of two
    // names that could share (each block's the last block's places), and names that
    // can't, to make up the number.
    for places in [148usize, 149, 150, 151, 152, 153] {
        for blocks in 6..26 {
            let mut body = String::new();
            for k in 0..places - 2 - 2 * blocks {
                body += &format!("let n{} = {}\n", k, k);
            }
            for k in 0..blocks {
                body += &format!("if true then\n    let t{} = \"t\"\n    let l{} = [t{}]\nend\n", k, k, k);
            }
            programs.push(format!("{}{}{}", VALUES_BEGIN, LINES_BEGIN, in_function(body.trim_end(), 0)));
        }
    }
    for text in programs.kept {
        let was = rust_lines(&text, "main", &[], false).unwrap_or_default();
        // (`COMPILER_QUICK=images`: programs with something wrong aren't asked about, and of
        // the others only their images, for a mistake planted in what makes those.)
        if only_images() && was.starts_with("problem ") {
            continue;
        }
        let is_made = bravo_everything(&text, "main", &[]).map_err(|e| format!("a made-up program:\n{}\n{}", &text[text.len().saturating_sub(400)..], e))?;
        let is = &is_made.listing;
        if was != *is {
            let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), is.lines().collect());
            let k = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
            let cut = |l: Option<&&str>| l.map_or(String::from("(nothing more)"), |l| l.chars().take(1200).collect::<String>());
            let from = text.find("function t(").unwrap_or(text.len().saturating_sub(300));
            return Err(format!("a made-up program, which ends:\n{}\n  line {} of what they say:\n    the Rust:  {}\n    the Bravo: {}", text[from..].chars().take(1500).collect::<String>(), k + 1, cut(a.get(k)), cut(b.get(k))));
        }
        made += 1;
        if was.starts_with("problem ") {
            wrong += 1;
            for line in was.lines() {
                sentences.insert(line.splitn(3, ':').nth(2).unwrap_or("").split(['`', '"']).step_by(2).collect::<Vec<_>>().join("`").chars().filter(|c| !c.is_ascii_digit()).collect::<String>());
            }
        } else {
            made_same(&text, "main", &[], &is_made)?;
        }
    }
    // (Every function of every Bravo file in the repository is held by the apps' check,
    // `same_apps`, which goes through all their programs whole.)
    Ok((made, wrong, sentences.len(), 0, 0))
}

pub fn exact_lines(score: &mut Score) {
    if !wanted("lines") {
        return;
    }
    let quiet = std::panic::take_hook();
    if std::env::var("COMPILER_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(same_lines).unwrap_or_else(|e| Err(format!("something stopped the tool: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (made, wrong, sentences, _, _) = *done.as_ref().unwrap_or(&(0, 0, 0, 0, 0));
    score.check(
        &format!(
            "the compiler in Bravo, lines: {} made-up functions ({} with something wrong, in {} different sentences): every sentence, and what every line is made into with its names and their places, the Rust's",
            made, wrong, sentences
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}

/// What an app's state is in the made-up apps.
const APP_STATE: &str = "state\n    name: text = \"\"\n    n: whole = 0\n    speed: number = 5\n    done: truth = false\n    showing: truth = false\n    words: list of text = [\"a\", \"b\"]\n    fresh seen: whole = 0\n    held: maybe P = nothing\nend\n";

/// Things on a window's screen a checker has to be careful about, right and wrong.
const SCREEN_THINGS: &[&str] = &[
    "label \"a\"", "label 1", "label \"{n} of {speed}\"", "label name", "label missing", "label words",
    "button \"Add\" does\n    n = n + 1\nend", "button 1 does\nend", "button \"X\" does\n    name = \"x\"\n    done = not done\nend", "button \"X\" does\n    let z = n\n    n = z + 1\nend", "button \"X\" does\n    return\nend", "button \"X\" does\n    return 1\nend",
    "button \"X\" does\n    leave\nend", "button \"X\" does\n    fail \"no\"\nend", "button \"X\" does\n    let a = try f() else 0\n    n = a\nend", "button \"X\" does\n    try f() else\n        name = problem\n    end\nend", "button \"X\" does\n    together\n        g(1)\n    end\nend",
    "button \"X\" does\n    for each w in words\n        name = name & w\n    end\nend", "button \"X\" does\n    add(change words, \"c\")\n    words[1] = \"z\"\nend", "button \"X\" does\n    held = v4\nend", "button \"X\" does\n    seen = seen + 1\nend", "button \"X\" does\n    let a = f()\nend",
    "button \"X\" does\n    while n > 0\n        n = n - 1\n        skip\n    end\nend", "button \"X\" does\n    let name = 1\nend", "button \"X\" does\n    if have p = held then\n        n = p.a\n    end\nend", "button name does\n    button \"Y\" does\n    end\nend",
    "let a = n + 1\nlabel \"{a}\"", "let a = n\nbutton \"X\" does\n    n = a\nend", "let a = n\nbutton \"X\" does\n    a = 2\nend", "var a = n\na = 2", "var a = n\nbutton \"X\" does\n    a = 2\nend", "n = 2", "name = \"x\"", "add(change words, \"x\")", "g(1)", "show n", "return", "let a = f()",
    "let a = try f() else 0", "var l = words\nbutton \"X\" does\n    add(change l, \"x\")\nend", "var l = words\nadd(change l, \"x\")\nlabel \"{count(l)}\"", "let n = 1", "let a = 1\nlet a = 2", "held = nothing", "fail \"x\"",
    "if done then\n    label \"yes\"\nelse\n    label \"no\"\nend", "if n then\n    label \"x\"\nend", "for each w in words\n    label w\nend", "for each w in words\n    button w does\n        name = w\n    end\nend", "for k from 1 to n\n    label \"{k}\"\nend",
    "for k from 1 to 3\n    button \"{k}\" does\n        n = k\n    end\nend", "while n > 0\n    label \"x\"\n    leave\nend", "for each change w in words\n    label w\nend", "repeat 2 times\n    space\nend", "when n\n    is 1\n        label \"one\"\n    else\n        space\nend",
    "if have p = held then\n    label p.b\nend", "if have p = held then\n    button \"X\" does\n        n = p.a\n    end\nend", "together\n    g(1)\nend", "for each w in words\n    button \"X\" does\n        leave\n    end\nend", "while true\n    every 1 seconds does\n        skip\n    end\n    leave\nend",
    "for each w in words\n    button \"X\" does\n        w = \"x\"\n    end\nend", "for k from 1 to 3\n    every k seconds does\n        n = k\n        k = 2\n    end\nend", "leave", "for each w in words\n    skip\nend",
    "column\n    label \"a\"\n    label \"b\"\nend", "row\n    label \"a\"\n    space\n    button \"B\" does\n        n = 0\n    end\nend", "column\nend", "row\n    column\n        row\n            label \"deep\"\n        end\n    end\nend", "column\n    let a = 1\nend\nlabel \"{a}\"",
    "field \"Name\" into name", "field \"Name\" into n", "field \"Name\" into name lines 8", "field \"Name\" into name lines 1", "field \"Name\" into name lines 2", "field \"Name\" into name lines 40", "field \"Name\" into name lines 41", "field \"Name\" into n lines 99",
    "field \"Name\" into missing", "field \"Name\" into held.b", "field 5 into name", "field \"Name\" into v6", "field \"Name\" into words[1]", "let a = \"x\"\nfield \"N\" into a", "field \"{n}\" into name", "field missing into missing lines 0",
    "tick \"Done\" into done", "tick \"Done\" into name", "tick \"Done\" into missing", "tick 1 into done", "tick \"D\" into showing", "tick \"D\" into (done)", "tick \"D\" into not done",
    "slider \"Speed\" from 0 to 10 into speed", "slider \"Speed\" from 0 to 10 into n", "slider \"Speed\" from 0.5 to 9.5 into speed", "slider \"Speed\" from \"a\" to 10 into speed", "slider \"Speed\" from 0 to done into speed", "slider \"Speed\" from 0 to 10 into name",
    "slider \"Speed\" from 0 to 10 into missing", "slider 5 from n to n + 1 into n", "slider \"S\" from v7 to v2 into speed", "slider \"S\" from 0 to 10 into held.a", "slider \"S\" from missing to 10 into missing", "slider \"S\" from -5 to v3 into seen", "let a = 1.5\nslider \"S\" from a to 10 into a",
    "space", "every 2 seconds does\n    n = n + 1\nend", "every 0.5 seconds does\nend", "every \"a\" seconds does\nend", "every n seconds does\n    leave\nend", "every speed seconds does\n    let z = 1\n    n = z\nend", "every missing seconds does\nend", "every v3 seconds does\nend",
    "every 1 seconds does\n    every 2 seconds does\n    end\nend", "every 2 seconds does\n    return\nend",
    "pick words into n", "pick words into name", "pick [1, 2] into n", "pick [\"a\"] into n", "pick words into missing", "pick [] into n", "pick v1 into n", "pick words into held.a", "pick missing into n", "pick words into seen", "pick \"abc\" into n",
    "typed key does\n    name = key\nend", "typed key does\n    n = key\nend", "typed key does\nend\ntyped key does\nend", "typed n does\nend", "typed key does\n    when key\n        is \"a\"\n            n = 1\n        else\n            n = 2\n    end\nend", "let key = 1\ntyped key does\nend",
    "closing does\n    n = 0\nend", "closing does\nend\nclosing does\nend", "opened place does\n    n = place\nend", "opened place does\n    name = place\nend", "opened place does\nend\nopened place does\nend", "opened n does\nend", "closing does\n    leave\nend",
    "canvas 300 by 200\n    circle(10, 10, n)\nend", "canvas fills\n    circle(10, 10, 5)\nend", "canvas fills\nend\ncanvas fills\nend", "canvas 15 by 16\nend", "canvas 16 by 16\nend", "canvas 2000 by 2001\nend", "canvas 2000 by 2000\nend", "canvas 300 by 200\n    n = 1\nend",
    "canvas 300 by 200\n    let z = n\n    circle(z, z, z)\nend", "canvas 300 by 200\n    circle(1, 2, 3)\npressed x, y does\n    speed = x + y\nend", "canvas 300 by 200\npressed x, y does\n    n = x\nend",
    "canvas 300 by 200\npressed x, y does\n    speed = x\ndragged x, y does\n    speed = y\nreleased a, b does\n    speed = a - b\nscrolled x, y, steps does\n    n = n + steps\nend", "canvas 300 by 200\nscrolled x, y, steps does\n    speed = steps\nend",
    "canvas 300 by 200\npressed n, y does\nend", "canvas 300 by 200\npressed x, x does\nend", "canvas fills\n    leave\nend", "for each w in words\n    canvas 100 by 100\n        leave\n    pressed x, y does\n        leave\n    end\nend", "canvas 100 by 100\n    label \"x\"\nend",
    "canvas 100 by 100\n    button \"X\" does\n    end\nend", "let a = 1\ncanvas 100 by 100\n    circle(a, a, a)\npressed x, y does\n    n = a\nend\nlet b = 2", "canvas 100 by 100\n    let q = 1\npressed x, y does\n    let q = 2\nend", "canvas 0 by 0\nend",
    "canvas 100 by 100\ndragged x, y does\n    speed = x\nreleased x, y does\n    speed = y\nend", "canvas 100 by 100\n    circle(missing, 1, 2)\nreleased x, y does\n    missing = x\nend", "canvas 100 by 100\nscrolled x, y, x does\nend",
    "dialog \"Sure?\"\n    label \"x\"\n    button \"OK\" does\n        done = true\n    end\nend", "dialog 5\nend", "dialog \"A\"\n    dialog \"B\"\n    end\nend", "dialog \"A\"\nend\ndialog \"B\"\nend", "dialog \"A\"\n    canvas fills\n    end\nend",
    "dialog \"A\"\n    closing does\n    end\n    opened p does\n    end\n    typed k does\n    end\nend", "dialog \"A\"\n    dialog \"B\"\n    end\n    dialog \"C\"\n    end\nend", "if done then\n    dialog \"A\"\n        label name\n    end\nend",
    "dialog \"A\"\n    dialog \"B\"\n    end\n    canvas fills\n    end\n    closing does\n    end\nend",
    "menu \"File\"\n    item \"Open\" does\n        n = 1\n    end\n    item \"Close\" does\n        n = 2\n    end\nend", "menu \"File\"\nend", "menu \"File\"\n    label \"x\"\nend", "menu 5\n    item 6 does\n    end\nend", "item \"Loose\" does\nend",
    "menu \"File\"\n    item \"A\" does\n        leave\n    end\n    let a = missing\nend", "menu \"{n}\"\n    item name does\n        name = \"\"\n    end\nend", "menu \"M\"\n    item \"A\" does\n        let z = 1\n    end\n    item \"B\" does\n        let z = 2\n        n = z\n    end\nend",
];

/// Where a thing on the screen can stand (`{}`).
const WHERE: &[&str] = &["column\n{}\nend", "dialog \"D\"\n{}\nend", "if done then\n{}\nend", "for each w9 in words\n{}\nend", "row\n{}\n{}\nend", "if have p9 = held then\n{}\nelse\n{}\nend", "repeat 2 times\n{}\nend"];

/// An app: its `use` lines, what's before its window, and its windows (each its first
/// line and what's in it).
fn app_made_up(uses: &str, before: &str, windows: &[(&str, &str)]) -> String {
    let mut out = format!("{}{}{}{}", uses, VALUES_BEGIN, LINES_BEGIN, before);
    for (first, body) in windows {
        out += &format!("\n{}\n{}\nend\n", first, pushed_in(body, 4));
    }
    out
}

fn same_apps() -> Result<ValuesCounts, String> {
    let mut d = Dice(0xa99_0f_a_5c_4ee_17);
    let (mut made, mut wrong) = (0, 0);
    let mut sentences = std::collections::BTreeSet::new();
    let mut programs = Sampled::new();
    let graphics = "use graphics\n\n";
    let usual = format!("app \"Test\"\n\n{}", APP_STATE);
    let first = "window \"Title\" size 400 by 300";
    let other = "window \"Help\" when showing";
    for (i, a) in SCREEN_THINGS.iter().enumerate() {
        programs.push(app_made_up(graphics, &usual, &[(first, a)]));
        programs.push(app_made_up("", &usual, &[(first, a)]));
        programs.push(app_made_up(graphics, &usual, &[(first, "label \"a\""), (other, a)]));
        programs.push(app_made_up(graphics, &usual, &[(first, a), (other, a), ("window \"More\" size 200 by 100 when done", a)]));
        // (The same names in another order: each of the state's first three the first, so
        // that the place a window, a tick or a pick goes by is the frame's very first.)
        for state in [
            "state\n    showing: truth = false\n    n: whole = 0\n    done: truth = false\n    name: text = \"\"\n    speed: number = 5\n    words: list of text = [\"a\", \"b\"]\n    fresh seen: whole = 0\n    held: maybe P = nothing\nend\n",
            "state\n    n: whole = 0\n    done: truth = false\n    showing: truth = false\n    speed: number = 5\n    name: text = \"\"\n    words: list of text = [\"a\", \"b\"]\n    fresh seen: whole = 0\n    held: maybe P = nothing\nend\n",
            "state\n    done: truth = false\n    speed: number = 5\n    showing: truth = false\n    n: whole = 0\n    name: text = \"\"\n    words: list of text = [\"a\", \"b\"]\n    fresh seen: whole = 0\n    held: maybe P = nothing\nend\n",
        ] {
            programs.push(app_made_up(graphics, &format!("app \"Test\"\n\n{}", state), &[(first, a), (other, a), ("window \"More\" when done", "space")]));
        }
        for around in WHERE {
            programs.push(app_made_up(graphics, &usual, &[(first, &inside(around, a))]));
            programs.push(app_made_up(graphics, &usual, &[(first, "space"), (other, &inside(around, a))]));
        }
        for (j, b) in SCREEN_THINGS.iter().enumerate() {
            let second = if (i + j) % 3 == 0 { String::from(*b) } else { other_names(b) };
            programs.push(app_made_up(graphics, &usual, &[(first, &format!("{}\n{}", a, second))]));
        }
    }
    // An app's parts, right and wrong: its name, its state, its windows.
    let names = ["app \"Test\"\n\n", "app \"\"\n\n", "app \"  \"\n\n", "app \"A\"\n\napp \"B\"\n\n", "", "app \"\u{a0}\"\n\n", "app \"Test\"\n\nfunction main()\nend\n\n", "function main()\nend\n\n", "app \"T\"\n\nfunction main(a: whole) returns whole\n    return a\nend\n\n"];
    let states = [
        APP_STATE,
        "",
        "state\nend\n",
        "state\n    n: whole = 0\nend\n\nstate\n    done: truth = false\nend\n",
        "state\n    n: whole\n    done: truth = false\n    showing: truth = false\n    name: text\nend\n",
        "state\n    n: whole = \"a\"\n    done: truth = 1\n    showing: truth = false\nend\n",
        "state\n    n: whole = 0\n    m: whole = n\n    done: truth = false\n    showing: truth = done\nend\n",
        "state\n    n: whole = h(1)\n    m: whole = f()\n    k: whole = try f() else 0\n    done: truth = false\n    showing: truth = false\nend\n",
        "state\n    v2: whole = 0\n    n: whole = 0\n    n: whole = 1\n    spot: whole = 0\n    done: truth = false\n    showing: truth = false\nend\n",
        "state\n    fresh n: whole = 0\n    fresh done: truth = false\n    showing: truth = false\n    fresh: whole = 0\nend\n",
        "state\n    n: missing = 0\n    problem: text = \"\"\n    done: maybe truth = nothing\n    showing: truth = false\n    circle: whole = 1\nend\n",
        "state\n    n: whole = v2\n    name: text = \"{v2}\"\n    done: truth = v2 > 1\n    showing: truth = false\n    words: list of text = []\n    held: P = v4\n    shape: Shape = hoop(1)\n    t: table of text to whole = [:]\nend\n",
    ];
    let firsts = [
        "window \"Title\"", "window \"Title\" size 120 by 80", "window \"Title\" size 119 by 80", "window \"Title\" size 120 by 79", "window \"Title\" size 2000 by 2000", "window \"Title\" size 2001 by 2000", "window \"Title\" size 2000 by 2001", "window \"Title\" size 0 by 0",
        "window \"Title\" size 99999999999 by 5", "window \"T{n}\"", "window \"T{missing}\"", "window \"Title\" when showing", "window \"Title\" size 300 by 300 when missing",
    ];
    let others = [
        "window \"Help\" when showing", "window \"Help\"", "window \"Help\" when n", "window \"Help\" when missing", "window \"Help\" when not showing", "window \"Help\" when (showing)", "window \"Help\" size 119 by 80 when showing", "window \"Help\" size 2000 by 2000 when showing",
        "window \"Help {n}\" when done", "window \"Help\" when v2", "window \"Help\" size 2001 by 79", "window \"Help\" when showing and done",
    ];
    let few = ["label \"a\"", "button \"Add\" does\n    n = n + 1\nend", "tick \"Done\" into done", "canvas fills\n    circle(1, 2, 3)\nend", "closing does\nend", "let a = n\nlabel \"{a}\"", "dialog \"D\"\n    typed key does\n    end\nend"];
    for (i, name) in names.iter().enumerate() {
        for (j, state) in states.iter().enumerate() {
            for (k, thing) in few.iter().enumerate() {
                let before = format!("{}{}", name, state);
                programs.push(app_made_up(graphics, &before, &[(firsts[(i + j + k) % firsts.len()], thing)]));
                programs.push(app_made_up(graphics, &before, &[(first, thing), (others[(i + j + k) % others.len()], few[(k + 1) % few.len()])]));
                programs.push(app_made_up(if k % 2 == 0 { graphics } else { "" }, &before, &[]));
            }
        }
    }
    for a in firsts {
        for b in others {
            for (k, thing) in few.iter().enumerate() {
                programs.push(app_made_up(graphics, &usual, &[(a, thing), (b, few[(k + 2) % few.len()])]));
            }
        }
        programs.push(app_made_up(graphics, &usual, &[(a, "space")]));
    }
    // One window more and more, up to ten (eight is the most).
    for many in 2..=10 {
        for (k, thing) in few.iter().enumerate() {
            let mut windows = vec![(first, *thing)];
            for n in 1..many {
                windows.push((others[if k % 2 == 0 { 0 } else { (n + k) % others.len() }], few[(n + k) % few.len()]));
            }
            programs.push(app_made_up(graphics, &usual, &windows));
        }
    }
    // Several things, some inside others, in several windows.
    for n in 0..7_000 {
        let mut windows: Vec<(&str, String)> = Vec::new();
        for w in 0..1 + d.below(3) {
            let mut body = Vec::new();
            for k in 0..1 + d.below(4) {
                let mut one = if n % 2 == 0 { names_with(d.pick(SCREEN_THINGS), &format!("{}", k + 2)) } else { String::from(*d.pick(SCREEN_THINGS)) };
                for _ in 0..d.below(3) {
                    one = inside(d.pick(WHERE), &one).replace("w9", &format!("w{}", d.below(5))).replace("p9", &format!("p{}", d.below(5)));
                }
                body.push(one);
            }
            windows.push((if w == 0 { *d.pick(&firsts) } else { *d.pick(&others) }, body.join("\n")));
        }
        let borrowed: Vec<(&str, &str)> = windows.iter().map(|(a, b)| (*a, b.as_str())).collect();
        programs.push(app_made_up(if d.below(5) == 0 { "" } else { graphics }, &usual, &borrowed));
    }
    for text in programs.kept {
        let was = rust_lines(&text, "main", &[], false).unwrap_or_default();
        if only_images() && was.starts_with("problem ") {
            continue;
        }
        let is_made = bravo_everything(&text, "main", &[]).map_err(|e| format!("a made-up app:\n{}\n{}", &text[text.len().saturating_sub(600)..], e))?;
        let is = &is_made.listing;
        if was != *is {
            let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), is.lines().collect());
            let k = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
            let cut = |l: Option<&&str>| l.map_or(String::from("(nothing more)"), |l| l.chars().take(1200).collect::<String>());
            let from = text.find("\napp ").or(text.find("\nstate")).or(text.find("\nwindow")).unwrap_or(text.len().saturating_sub(300));
            return Err(format!("a made-up app, which ends:\n{}\n  line {} of what they say:\n    the Rust:  {}\n    the Bravo: {}", text[from..].chars().take(1800).collect::<String>(), k + 1, cut(a.get(k)), cut(b.get(k))));
        }
        made += 1;
        if was.starts_with("problem ") {
            wrong += 1;
            for line in was.lines() {
                sentences.insert(line.splitn(3, ':').nth(2).unwrap_or("").split(['`', '"']).step_by(2).collect::<Vec<_>>().join("`").chars().filter(|c| !c.is_ascii_digit()).collect::<String>());
            }
        } else {
            made_same(&text, "main", &[], &is_made)?;
        }
    }
    // Every Bravo file in the repository with the files beside it, right or wrong (and
    // every program of the files of wrong ones, which hold several): the whole checker.
    let root = crate::host_parts::home().join("../..");
    let mut files = Vec::new();
    for inside in ["src", "apps", "tools/bravotest/tests", "docs"] {
        files_under(&root.join(inside), &mut files);
    }
    let (mut compared, mut found_wrong) = (0, 0);
    for (at, f) in files.iter().enumerate() {
        if !ours(at) {
            continue;
        }
        let Ok(text) = crate::seen::text(f) else { continue };
        let folder = f.parent().unwrap_or(Path::new("."));
        let mut beside: Vec<(String, String)> = Vec::new();
        for other in files.iter().filter(|o| o.parent() == Some(folder)) {
            if let (Some(name), Ok(text)) = (other.file_stem().and_then(|n| n.to_str()), crate::seen::text(other)) {
                beside.push((name.to_lowercase(), text));
            }
        }
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let several = text.lines().any(|l| l.trim() == "---");
        for (k, program) in if several { crate::parts(&text) } else { vec![text.clone()] }.iter().enumerate() {
            let was = rust_lines(program, name, &beside, false).unwrap_or_default();
            let is_made = bravo_everything(program, name, &beside).map_err(|e| format!("{}: {}", f.display(), e))?;
            let is = &is_made.listing;
            if was != *is {
                let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), is.lines().collect());
                let k2 = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
                let (x, y) = (a.get(k2).copied().unwrap_or("(nothing more)"), b.get(k2).copied().unwrap_or("(nothing more)"));
                let same = x.chars().zip(y.chars()).take_while(|(p, q)| p == q).count().saturating_sub(200);
                let cut = |l: &str| l.chars().skip(same).take(700).collect::<String>();
                return Err(format!("{} (program {})\n  line {} of what they say (from letter {}):\n    the Rust:  {}\n    the Bravo: {}", f.strip_prefix(&root).unwrap_or(f).display(), k + 1, k2 + 1, same, cut(x), cut(y)));
            }
            compared += 1;
            if was.starts_with("problem ") {
                found_wrong += 1;
            } else {
                made_same(program, name, &beside, &is_made).map_err(|e| format!("{}: {}", f.strip_prefix(&root).unwrap_or(f).display(), e))?;
            }
        }
    }
    Ok((made, wrong, sentences.len(), compared, found_wrong))
}

pub fn exact_apps(score: &mut Score) {
    if !wanted("apps") {
        return;
    }
    let quiet = std::panic::take_hook();
    if std::env::var("COMPILER_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(same_apps).unwrap_or_else(|e| Err(format!("something stopped the tool: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (made, wrong, sentences, compared, found_wrong) = *done.as_ref().unwrap_or(&(0, 0, 0, 0, 0));
    score.check(
        &format!(
            "the compiler in Bravo, apps and the whole checker: {} made-up apps ({} with something wrong, in {} different sentences): every sentence, and what the state, the windows and everything on them are made into, the Rust's; and the same for all {} programs in the repository's Bravo files, right ({}) and wrong ({})",
            made,
            wrong,
            sentences,
            compared,
            compared - found_wrong,
            found_wrong
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}

/// How many programs' images have been compared (by the checks of values, of lines and of
/// apps, for each program with nothing wrong), and how many functions, parts of apps and
/// questions there were in them.
static IMAGES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static CHUNKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn exact_image(score: &mut Score) {
    let images = IMAGES.load(std::sync::atomic::Ordering::Relaxed);
    if images == 0 {
        return;
    }
    score.check(
        &format!(
            "the compiler in Bravo, a program made ready: the whole of its image the same bytes as the Rust's, made to be stepped through and made quick, for each of the {} programs above with nothing wrong ({} functions, parts of apps and questions, both ways)",
            images,
            CHUNKS.load(std::sync::atomic::Ordering::Relaxed)
        ),
        true,
        String::new,
    );
    let machine = |n: &std::sync::atomic::AtomicUsize| n.load(std::sync::atomic::Ordering::Relaxed);
    if machine(&MACHINE_CHUNKS) > 0 {
        score.check(
            &format!(
                "the compiler in Bravo, machine code: for ARM's processors and for PCs', the whole of a program's image with its machine code the same bytes as the Rust's, for each of the {} programs above with nothing wrong ({} functions, parts of apps and questions given machine code, {} bytes of it)",
                images,
                machine(&MACHINE_CHUNKS),
                machine(&MACHINE_BYTES)
            ),
            true,
            String::new,
        );
    }
}

/// What the instruction maker in Rust asks of a program before it makes anything
/// (`pure.rs`, and `lower.rs`'s questions), listed as the part's `asked_said` lists its own.
mod asked {
    use bravotest::bravo::code::{Arg, Block, Code, Cond, Expr, Kind, Op, Place, Stmt, TextPiece, Type};
    use bravotest::bravo::{lower, pure};

    fn place(p: &Place, f: &mut dyn FnMut(&Expr)) {
        match p {
            Place::Local(_) => {}
            Place::Field(inner, _) => place(inner, f),
            Place::Item(inner, e, _) | Place::Entry(inner, e) => {
                place(inner, f);
                expr(e, f);
            }
        }
    }
    /// Every value, a value before what's inside it.
    fn expr(e: &Expr, f: &mut dyn FnMut(&Expr)) {
        f(e);
        match e {
            Expr::Field(a, _) | Expr::Not(a) | Expr::Neg(a, ..) | Expr::Kept(a, ..) => expr(a, f),
            Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) | Expr::Binary(_, a, b, _) | Expr::Try(a, b, _) => {
                expr(a, f);
                expr(b, f);
            }
            Expr::Call(_, args, _) | Expr::Builtin(_, args, _) => {
                for a in args {
                    match a {
                        Arg::Value(e) => expr(e, f),
                        Arg::Change(p) => place(p, f),
                    }
                }
            }
            Expr::Kit(_, _, v, _) | Expr::Record(_, v) | Expr::Case(_, _, v) | Expr::List(v) => v.iter().for_each(|e| expr(e, f)),
            Expr::Table(pairs) => pairs.iter().for_each(|(k, v)| {
                expr(k, f);
                expr(v, f);
            }),
            Expr::Pieces(pieces) => pieces.iter().for_each(|p| {
                if let TextPiece::Code(e) = p {
                    expr(e, f);
                }
            }),
            Expr::From(q) => {
                expr(&q.over, f);
                [&q.filter, &q.sort, &q.select].into_iter().flatten().for_each(|e| expr(e, f));
            }
            _ => {}
        }
    }
    fn block(b: &Block, f: &mut dyn FnMut(&Expr)) {
        for (_, s) in b {
            match s {
                Stmt::Let(_, e) | Stmt::Show(e) | Stmt::Fail(e) | Stmt::Expr(e) | Stmt::Label(e) | Stmt::Pick(e, _) | Stmt::Tick(e, _) | Stmt::Field(e, ..) | Stmt::Button(e, ..) | Stmt::Every(e, ..) => expr(e, f),
                Stmt::Assign(p, e) => {
                    place(p, f);
                    expr(e, f);
                }
                Stmt::If(arms, otherwise) => {
                    for (c, b) in arms {
                        let (Cond::Expr(e) | Cond::Have(_, e)) = c;
                        expr(e, f);
                        block(b, f);
                    }
                    if let Some(b) = otherwise {
                        block(b, f);
                    }
                }
                Stmt::While(e, b) | Stmt::Repeat(e, b, _) | Stmt::ForEach(_, e, b) | Stmt::ForEachEntry(_, _, e, b) | Stmt::Try(e, _, b) | Stmt::Dialog(e, b) | Stmt::Window(e, _, _, b, ..) => {
                    expr(e, f);
                    block(b, f);
                }
                Stmt::ForEachChange(_, p, b) => {
                    place(p, f);
                    block(b, f);
                }
                Stmt::ForRange(_, a, z, step, b, _) => {
                    expr(a, f);
                    expr(z, f);
                    if let Some(e) = step {
                        expr(e, f);
                    }
                    block(b, f);
                }
                Stmt::When(e, arms, otherwise) => {
                    expr(e, f);
                    arms.iter().for_each(|(_, b)| block(b, f));
                    if let Some(b) = otherwise {
                        block(b, f);
                    }
                }
                Stmt::Return(Some(e)) => expr(e, f),
                Stmt::Together(started) => started.iter().for_each(|s| s.args.iter().for_each(|e| expr(e, f))),
                Stmt::Column(b) | Stmt::Row(b) | Stmt::Canvas(_, _, b, _) => block(b, f),
                Stmt::Slider(e, least, most, ..) => {
                    expr(e, f);
                    expr(least, f);
                    expr(most, f);
                }
                Stmt::Menu(e, items) => {
                    expr(e, f);
                    items.iter().for_each(|(_, words, ..)| expr(words, f));
                }
                Stmt::Return(None) | Stmt::Leave | Stmt::Skip | Stmt::Space | Stmt::Typed(..) | Stmt::Opened(..) | Stmt::Closing(..) => {}
            }
        }
    }

    fn kind(k: Kind) -> u8 {
        match k {
            Kind::Other => 0,
            Kind::Whole => 1,
            Kind::Number => 2,
            Kind::Truth => 3,
            Kind::Counted => 4,
            _ => 5,
        }
    }

    /// What's asked of every value in a block, in a line.
    fn values(code: &Code, b: &Block, locals: u32, types: &[Type], fields: &[Vec<Type>], known_pure: &[bool]) -> String {
        let mut out: Vec<String> = Vec::new();
        block(b, &mut |e| {
            let mut t: String = [lower::busy(e), lower::changes(e), lower::plain(e), lower::simple(e), lower::empty_list(e), lower::reachable(e), lower::counted(e), lower::made_of(e), lower::apart(e, 0), lower::plain_index(e)].iter().map(|x| if *x { '1' } else { '0' }).collect();
            t += &format!("k{}", kind(lower::tree_kind(e, locals, types, fields, &code.constant_types)));
            if let Some(n) = lower::small(e) {
                t += &format!("s{}", n);
            }
            if let Some(n) = lower::short(e) {
                t += &format!("f{:08X}", n.to_bits());
            }
            match e {
                Expr::Kit(k, f, args, _) => {
                    if let Some((op, other)) = lower::bit_op(*k, *f) {
                        t += &format!("o{:?}/{}", op, other.map_or(String::from("-"), |n| n.to_string()));
                    }
                    if let Some(op) = lower::read_op(*k, *f, args) {
                        t += &format!("r{:?}", op);
                    }
                    if let Some(op) = lower::read_many_op(*k, *f, args) {
                        t += &format!("R{:?}", op);
                    }
                    t += &format!("K{}", kind(lower::kit_kind(*k, *f)));
                }
                Expr::From(q) => t += &format!("q{}w{}[{}]", pure::question(q, known_pure) as u8, pure::weight(q), pure::reads(q).iter().map(|s| s.to_string()).collect::<Vec<_>>().join(",")),
                _ => {}
            }
            out.push(t);
        });
        out.join(" ")
    }

    pub fn listed(code: &Code) -> String {
        let fields: Vec<Vec<Type>> = code.records.iter().map(|r| r.fields.iter().map(|f| f.1.clone()).collect()).collect();
        let known_pure = pure::functions(code);
        let inline: Vec<Option<lower::Callee>> = code.functions.iter().enumerate().map(|(k, f)| lower::inlinable(f, k as u32)).collect();
        let numbers = |v: &[u32]| v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",");
        let mut out = String::new();
        for (k, f) in code.functions.iter().enumerate() {
            let mut changed = Vec::new();
            lower::changed_names(&f.body, &mut changed);
            let mut calls = Vec::new();
            lower::each_call(&f.body, &mut |g| calls.push(g));
            out += &format!(
                "f {} pure={} inline={} changed=[{}] room={} calls=[{}]\n",
                f.name,
                known_pure[k] as u8,
                inline[k].as_ref().map_or(String::from("-"), |c| c.size.to_string()),
                numbers(&changed),
                lower::inline_room(&f.body, &inline, 0),
                numbers(&calls)
            );
            out += &values(code, &f.body, f.slots, &f.types, &fields, &known_pure);
            out.push('\n');
        }
        if let Some(app) = &code.app {
            out += "a body\n";
            out += &values(code, &app.body, app.slots, &app.types, &fields, &known_pure);
            out.push('\n');
            for (k, does) in app.does.iter().enumerate() {
                out += &format!("a does {}\n", k);
                out += &values(code, does, app.slots, &app.types, &fields, &known_pure);
                out.push('\n');
            }
        }
        out
    }

    /// Every sum and comparison there is, in the order the image numbers them, with what's
    /// asked of each.
    pub fn sums() -> String {
        use Op::*;
        let all = [
            AddW, SubW, MulW, DivW, ModW, DivWN, AddN, SubN, MulN, DivN, Join, Eq, Ne, LtW, LeW, GtW, GeW, LtN, LeN, GtN, GeN, LtT, LeT, GtT, GeT, AndW, OrW, XorW, ShlW, ShrW, LowW, AddU, SubU, MulU, LtU, ShrU, OnesW, FirstW, LastW, Un1, Un2, Un4, Un8, Big2, Big4, Big8, SingleN,
            Maths(0), FiniteN, EqC, NeC, LtC, LeC, GtC, GeC, AbsN, NegN, Si1, Si2, Si4, SiBig2, SiBig4, UnN, BigN, SiN, SiBigN, TextN, WordAt, WordTo,
        ];
        let mut out = String::new();
        for op in all {
            let flags: String = [lower::sums(op), lower::compares(op), lower::of_wholes(op), lower::of_numbers(op)].iter().map(|x| if *x { '1' } else { '0' }).collect();
            let named = |o: Option<Op>| o.map_or(String::from("-"), |o| format!("{:?}", o));
            out += &format!("op {:?} {:?} {} {} {}\n", op, lower::op_kind(op), flags, named(op.with_constant()), named(op.turned()));
        }
        out
    }
}

/// How many programs have had what's asked of them compared.
static ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A program with nothing wrong: what the instruction maker asks of it before it makes
/// anything, the Rust's answers and the part's, the same.
fn asked_same(code: &bravotest::bravo::code::Code, is: &str, source: &str) -> Result<(), String> {
    let was = asked::listed(code);
    if was != is {
        let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), is.lines().collect());
        let k = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
        let (x, y) = (a.get(k).copied().unwrap_or("(nothing more)"), b.get(k).copied().unwrap_or("(nothing more)"));
        // (Which value on the line, counted from 1, and the answers for it and its neighbours.)
        let (xs, ys): (Vec<&str>, Vec<&str>) = (x.split(' ').collect(), y.split(' ').collect());
        let at = xs.iter().zip(&ys).position(|(p, q)| p != q).unwrap_or(xs.len().min(ys.len()));
        let near = |v: &[&str]| v.iter().skip(at.saturating_sub(3)).take(7).copied().collect::<Vec<_>>().join(" ");
        let before = if k > 0 { a[k - 1] } else { "" };
        return Err(format!(
            "what's asked of a program differs at line {} of the listing (after `{}`), value {} of {} and {}:\n    the Rust:  {}\n    the Bravo: {}\n  the program ends:\n{}",
            k + 1,
            before.chars().take(160).collect::<String>(),
            at + 1,
            xs.len(),
            ys.len(),
            near(&xs),
            near(&ys),
            source.chars().rev().take(700).collect::<String>().chars().rev().collect::<String>()
        ));
    }
    ASKED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

pub fn exact_asked(score: &mut Score) {
    let programs = ASKED.load(std::sync::atomic::Ordering::Relaxed);
    if programs == 0 {
        return;
    }
    let sums = crate::host_parts::run_with("compiler_said", "sums_said", Vec::new(), &mut Quiet).map(|v| String::from(v.text()));
    let was = asked::sums();
    score.check(&format!("the compiler in Bravo, what's asked of each of the {} sums and comparisons there are (the kind it gives, whether it has an instruction of its own, compares, is of whole numbers or of numbers, and what it is with a text written out or its sides changed over): the Rust's", was.lines().count()), sums.as_ref() == Ok(&was), || {
        let is = sums.clone().unwrap_or_else(|e| e);
        let k = was.lines().zip(is.lines()).position(|(a, b)| a != b).unwrap_or(0);
        format!("the Rust:  {}\nthe Bravo: {}", was.lines().nth(k).unwrap_or(""), is.lines().nth(k).unwrap_or("(nothing)"))
    });
    score.check(
        &format!("the compiler in Bravo, what's asked before instructions are made: of every function (does it only work values out, can it be written into its callers and how big is it, the names it changes, the room what's written into it takes, whom it calls) and of every value (ten answers, its kind, and more for a number, a sub-language's word and a question), the Rust's, for each of the {} programs above with nothing wrong", programs),
        true,
        String::new,
    );
}

/// The instructions the Rust makes for a program made to be stepped through, listed as the
/// part's `steps_said` lists its own: every function's, the app's parts' and the
/// questions' own.
mod steps {
    use bravotest::bravo::code::{Chunk, Code, Ins};

    fn ins(i: &Ins) -> String {
        match i {
            Ins::Number(d, n) => format!("Number({}, #{:016X})", d, n.to_bits()),
            Ins::BinaryF(op, d, a, k) => format!("BinaryF({:?}, {}, {}, #{:08X})", op, d, a, k.to_bits()),
            Ins::IfOpF(op, a, k, t) => format!("IfOpF({:?}, {}, #{:08X}, {})", op, a, k.to_bits(), t),
            Ins::UnlessOpF(op, a, k, t) => format!("UnlessOpF({:?}, {}, #{:08X}, {})", op, a, k.to_bits(), t),
            other => format!("{:?}", other),
        }
    }

    pub fn chunk(code: &Code, c: &Chunk) -> String {
        let mut out = format!(
            "chunk {} slots={} locals={} params={} changes=[{}] gives={} part={}\n",
            c.name,
            c.slots,
            c.locals,
            c.params,
            c.changes.iter().map(|x| if *x { "1" } else { "0" }).collect::<Vec<_>>().join(", "),
            c.gives.map_or(String::from("-"), |k| format!("{:?}", k)),
            c.part as u8
        );
        for (k, i) in c.ops.iter().enumerate() {
            out += &format!("  {} {}\n", c.lines[k], ins(i));
        }
        for (k, e) in c.exprs.iter().enumerate() {
            out += &format!("  tree {} {}\n", k, super::made::expr(code, e));
        }
        for (k, p) in c.places.iter().enumerate() {
            out += &format!("  place {} {}\n", k, super::made::place(code, p));
        }
        for q in &c.shares {
            out += &format!("  share {} {} [{}] {} {} {}\n", q.chunk, q.slot, q.reads.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(","), q.sorted as u8, q.weight, q.to);
        }
        for n in &c.names {
            out += &format!("  name {} {} {} {}\n", n.name, n.slot, n.from, n.to);
        }
        out
    }
}

/// Two images of a program that aren't the same: where their instructions first differ, or,
/// if those are the same, their bytes.
fn steps_differ(code: &bravotest::bravo::code::Code, source: &str, name: &str, beside: &[(String, String)], stepping: bool, was_bytes: &[u8], is_bytes: &[u8]) -> String {
    let how = if stepping { "made to be stepped through" } else { "made quick" };
    let mut was: String = code.chunks.iter().map(|c| steps::chunk(code, c)).collect();
    if let Some(app) = &code.app {
        was += &format!("app {} frame {}\n", app.start, app.frame);
    }
    let texts = |of: fn(&(String, String)) -> &String| Value::List(Counted::new(crate::host_parts::Items(beside.iter().map(|f| Value::Text(Counted::new(of(f).clone()))).collect())));
    let given = vec![Value::Text(Counted::new(String::from(source))), Value::Text(Counted::new(String::from(name))), texts(|f| &f.0), texts(|f| &f.1), Value::Truth(stepping), Value::Truth(code.alone)];
    let is = crate::host_parts::run_with("compiler_said", "steps_said", given, &mut Quiet).map_or_else(|e| e, |v| String::from(v.text()));
    let ends: String = source.chars().rev().take(600).collect::<String>().chars().rev().collect();
    if was == is {
        let at = was_bytes.iter().zip(is_bytes).position(|(a, b)| a != b).unwrap_or(was_bytes.len().min(is_bytes.len()));
        let from = at.saturating_sub(24);
        let shown = |b: &[u8]| b.iter().skip(from).take(48).map(|x| format!("{:02X}", x)).collect::<Vec<_>>().join(" ");
        return format!("{}: the instructions are the same, but the image's bytes differ at byte {} (of {} and {}); from byte {}:\n    the Rust:  {}\n    the Bravo: {}\n  the program ends:\n{}", how, at, was_bytes.len(), is_bytes.len(), from, shown(was_bytes), shown(is_bytes), ends);
    }
    let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), is.lines().collect());
    let k = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
    let from = k.saturating_sub(8);
    let shown = |v: &[&str]| v.iter().skip(from).take(14).map(|l| format!("      {}", l.chars().take(260).collect::<String>())).collect::<Vec<_>>().join("\n");
    // (Which function it's in: the last line before it that begins one.)
    let which = a[..k.min(a.len())].iter().rev().find(|l| l.starts_with("chunk ")).copied().unwrap_or("");
    format!("{}: the instructions differ at line {} of their listing (in `{}`); from line {}:\n    the Rust:\n{}\n    the Bravo:\n{}\n  the program ends:\n{}", how, k + 1, which, from + 1, shown(&a), shown(&b), ends)
}

/// What the programs made for the instruction maker begin with: a record of nine whole
/// numbers and more besides, a choice, and functions of every kind that can be written
/// into its callers, and that can't: tiny, small, one that fails, that changes what it's
/// handed, that gives nothing back, that has loops with ways out of them, that calls
/// another that calls another, that calls itself.
const QUICK_BEGIN: &str = "use machine\nuse maths\n\nrecord W\n    a: whole = 0\n    b: whole = 1\n    c: whole = 2\n    d: whole = 3\n    e: whole = 4\n    f: whole = 5\n    g: whole = 6\n    h: whole = 7\n    i: whole = 8\n    n: number = 1.5\n    s: text = \"s\"\n    l: list of whole = []\nend\n\nchoice Way\n    here\n    there(x: whole, y: text)\nend\n\nlet known = [3, 1, 2]\nlet named = \"enter\"\nlet five = 5\nlet lowest = -2147483648\nlet below_lowest = -2147483649\nlet grid = [[1, 2, 3], [3, 1, 2]]\n\nfunction tiny(x: whole) returns whole\n    return x + 1\nend\n\nfunction small(x: whole, y: whole) returns whole\n    var z = x * y\n    if z > 10 then\n        return z - 10\n    else if z is y then\n        return 0\n    end\n    return z\nend\n\nfunction moved(change v: whole, by: whole)\n    v = v + by\nend\n\nfunction swapped(change v: whole, change w: whole) returns whole\n    let t = v\n    v = w\n    w = t\n    return t\nend\n\nfunction taken(change r: W, k: whole) returns whole\n    r.a = r.a + k\n    r.s = r.s & \"!\"\n    return r.b\nend\n\nfunction fails(x: whole) returns whole can fail\n    if x > 100 then\n        fail \"too big: {x}\"\n    end\n    return x\nend\n\nfunction row_of(x: whole) returns list of whole can fail\n    if x > 2 then\n        fail \"no row {x}\"\n    end\n    return grid[x]\nend\n\nfunction row_maybe(x: whole) returns maybe list of whole\n    if x > 2 then\n        return nothing\n    end\n    return grid[x]\nend\n\nfunction perhaps(x: whole) returns maybe whole\n    if x > 3 then\n        return x\n    end\n    return nothing\nend\n\nfunction worded(t: text, n: whole) returns text\n    var out = \"\"\n    repeat n times\n        out = out & t & \", \"\n        if count(out) > 40 then\n            leave\n        end\n    end\n    return out\nend\n\nfunction searched(l: list of whole, x: whole) returns whole\n    for each y in l\n        if y is x then\n            return y\n        end\n    end\n    for k from 1 to count(l)\n        if k * k > x then\n            return k\n        end\n    end\n    return -1\nend\n\nfunction said(t: text)\n    if t is \"\" then\n        return\n    end\n    show t\nend\n\nfunction two_deep(x: whole) returns whole\n    let y = tiny(x) * 2\n    return small(y, x) + tiny(y)\nend\n\nfunction three_deep(x: whole) returns whole\n    return two_deep(x) + two_deep(tiny(x))\nend\n\nfunction again(n: whole) returns whole\n    if n < 1 then\n        return 0\n    end\n    return again(n - 1) + 1\nend\n\nfunction summed(r: W) returns whole\n    var t = 0\n    while t < r.a\n        t = t + r.b * r.c\n    end\n    return t\nend\n\nfunction each_more(change l: list of whole, by: whole)\n    for each change x in l\n        x = x + by\n    end\nend\n\nfunction tabled(t: table of text to whole, x: whole) returns whole\n    var most = x\n    for each key, value in t\n        if value > most and key is not \"enter\" then\n            most = value\n        end\n    end\n    return most\nend\n\nfunction asked_of(l: list of whole, x: whole) returns whole\n    return count(from n in l where n > x select n * 2)\nend\n\nfunction chosen(w: Way) returns text\n    when w\n        is here\n            return \"here\"\n        is there(x, y)\n            return \"{x}{y}\"\n    end\nend\n\n";

/// A program made by chance that's right: what the instruction maker has cases for, in
/// places picked by chance (nothing is run, so it needn't make sense).
struct Quick<'a> {
    d: &'a mut Dice,
    names: usize,
    loops: usize,
    /// (What an app's button does gives nothing back.)
    in_app: bool,
    out: String,
}

impl Quick<'_> {
    fn pick(&mut self, of: &[&str]) -> String {
        String::from(*self.d.pick(of))
    }
    fn new_name(&mut self) -> String {
        self.names += 1;
        format!("n{}", self.names)
    }
    fn whole(&mut self, deep: usize) -> String {
        let less = deep.saturating_sub(1);
        if deep == 0 {
            return self.pick(&["0", "1", "7", "16", "-1", "-3", "300", "4000000000", "-2147483648", "2147483647", "-2147483649", "i", "i", "j", "k", "j", "five", "r.a", "r.b", "r.c", "r.d", "q.a", "q.h", "p", "count(l)", "count(s)"]);
        }
        match self.d.below(32) {
            29 => format!("(try row_of({}) else {}[{}])[{}]", self.whole(less), self.d.pick(&["grid", "g", "g"]), self.whole(0), self.whole(0)),
            30 => format!("(row_maybe({}) or else {}[{}])[{}]", self.whole(less), self.d.pick(&["grid", "g", "g"]), self.whole(0), self.whole(0)),
            31 => format!("{}[{}][{}]", self.d.pick(&["grid", "g", "g"]), self.whole(less), self.whole(0)),
            27 => format!("tabled([\"a\": {}, \"enter\": j], {})", self.whole(less), self.whole(0)),
            28 => format!("asked_of({}, {})", self.list(less), self.whole(0)),
            0..=4 => format!("{} {} {}", self.whole(less), self.d.pick(&["+", "-", "*"]), self.whole(0)),
            5 => format!("({}) {} {}", self.whole(less), self.d.pick(&["div", "mod"]), self.d.pick(&["1", "2", "8", "10", "1024", "j", "-4"])),
            6..=8 => format!("tiny({})", self.whole(less)),
            9 | 10 => format!("small({}, {})", self.whole(less), self.whole(0)),
            11 => format!("two_deep({})", self.whole(less)),
            12 => format!("three_deep({})", self.whole(0)),
            13 => format!("again({})", self.whole(0)),
            14 => format!("taken(change {}, {})", self.d.pick(&["r", "q"]), self.whole(less)),
            15 => format!("swapped(change {}, change {})", self.d.pick(&["i", "j"]), self.d.pick(&["k", "l[1]", "r.a", "k"])),
            16 => format!("(try fails({}) else {})", self.whole(less), self.whole(0)),
            17 => format!("(perhaps({}) or else {})", self.whole(less), self.whole(0)),
            18 => format!("searched({}, {})", self.list(less), self.whole(0)),
            19 => format!("{}({}, {})", self.d.pick(&["min", "max"]), self.whole(less), self.whole(0)),
            20 => format!("abs({})", self.whole(less)),
            21 => format!("bits_and({}, {})", self.whole(less), self.whole(0)),
            22 => format!("shift_left({}, {})", self.whole(0), self.whole(0)),
            23 => format!("l[{}]", self.whole(less)),
            24 => format!("r.l[{}]", self.whole(0)),
            25 => format!("summed({})", self.d.pick(&["r", "q"])),
            _ => {
                let n = self.new_name();
                let (a, b) = (self.whole(0), self.whole(less.min(1)));
                format!("count(from {n} in {} where {n} > {a} {})", self.d.pick(&["l", "known", "r.l"]), if self.d.below(2) == 0 { format!("select {n} + {b}") } else { format!("sort by {n} * {b}") })
            }
        }
    }
    fn number(&mut self, deep: usize) -> String {
        if deep == 0 {
            return self.pick(&["x", "1.5", "0.1", "-2.0", "r.n", "q.n", "16777217.0"]);
        }
        match self.d.below(8) {
            0..=2 => format!("{} {} {}", self.number(deep - 1), self.d.pick(&["+", "-", "*", "/"]), self.number(0)),
            3 => format!("({}) / {}", self.whole(deep - 1), self.whole(0)),
            4 => format!("abs({})", self.number(deep - 1)),
            5 => format!("-({})", self.number(deep - 1)),
            6 => format!("exp({})", self.number(deep - 1)),
            _ => format!("number({})", self.whole(deep - 1)),
        }
    }
    fn words(&mut self, deep: usize) -> String {
        if deep == 0 {
            return self.pick(&["s", "t", "\"a\"", "\"enter\"", "\"enter\"", "\"\"", "r.s", "named", "\"a longer text, said more than once\""]);
        }
        match self.d.below(8) {
            0..=2 => format!("{} & {}", self.words(deep - 1), self.words(0)),
            3 => format!("\"{{{}}} and {{{}}}\"", self.whole(deep - 1).replace("\"a\"", "s").replace("\"enter\"", "t"), self.whole(0)),
            4 => format!("worded({}, {})", self.words(deep - 1), self.whole(0)),
            5 => format!("upper({})", self.words(deep - 1)),
            6 => format!("chosen({})", self.d.pick(&["here", "there(i, s)", "there(tiny(j), \"a\")"])),
            _ => format!("s & {} & {}", self.words(0), self.words(deep - 1)),
        }
    }
    fn list(&mut self, deep: usize) -> String {
        match self.d.below(if deep == 0 { 7 } else { 9 }) {
            0 | 1 => String::from("l"),
            2 => String::from("[1, 2, 3]"),
            3 => String::from("[3, 1, 2]"),
            4 => String::from("known"),
            5 => String::from("r.l"),
            6 => String::from("[1]"),
            7 => format!("[{}, {}]", self.whole(deep - 1), self.whole(0)),
            _ => format!("l & {}", self.list(deep - 1)),
        }
    }
    fn truth(&mut self, deep: usize) -> String {
        let less = deep.saturating_sub(1);
        match self.d.below(if deep == 0 { 9 } else { 15 }) {
            0..=2 => format!("{} {} {}", self.whole(less), self.d.pick(&["<", "<=", ">", ">=", "is", "is not"]), self.whole(0)),
            3 => format!("s {} \"enter\"", self.d.pick(&["is", "is not", "<", "<=", ">", ">="])),
            4 => format!("\"m\" {} {}", self.d.pick(&["is", "is not", "<", "<=", ">", ">="]), self.words(0)),
            5 => format!("{} is {}", self.words(less), self.words(0)),
            6 => format!("{} {} {}", self.number(less), self.d.pick(&["<", "<=", ">", ">="]), self.number(0)),
            7 => self.pick(&["y", "true", "false", "y", "l is [1, 2, 3]", "r is q", "contains(l, i)", "perhaps(i) is nothing"]),
            8 => format!("r.s is {}", self.words(0)),
            9 | 10 => format!("{} and {}", self.truth(less), self.truth(0)),
            11 | 12 => format!("({}) or {}", self.truth(less), self.truth(0)),
            13 => format!("not ({})", self.truth(less)),
            _ => format!("({}) is ({})", self.truth(less), self.truth(0)),
        }
    }
    fn line(&mut self, by: usize, said: &str) {
        self.out.push_str(&" ".repeat(by));
        self.out.push_str(said);
        self.out.push('\n');
    }
    fn lines(&mut self, by: usize, many: usize, deep: usize) {
        for _ in 0..many {
            self.statement(by, deep);
        }
    }
    /// A loop that uses records by their whole-number fields alone (or nearly).
    fn field_loop(&mut self, by: usize) {
        let fields = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
        let r = self.pick(&["r", "q"]);
        let many = 1 + self.d.below(9) as usize;
        let first = self.d.below(9) as usize;
        let of = |k: usize| format!("{}.{}", r, fields[(first + k) % 9]);
        match self.d.below(4) {
            0 | 1 => {
                let said = format!("while {} < {}", of(0), if self.d.below(2) == 0 { of(many - 1) } else { String::from("j") });
                self.line(by, &said);
            }
            2 => {
                let n = self.new_name();
                let said = format!("for {} from 1 to {}", n, of(0));
                self.line(by, &said);
            }
            _ => {
                let said = format!("repeat {} times", of(0));
                self.line(by, &said);
            }
        }
        for k in 0..many {
            let said = match self.d.below(6) {
                0 | 1 => format!("{} = {} + {}", of(k), of(k), of(k + 1)),
                2 => format!("i = i + {} * {}", of(k), of(k + 2)),
                3 => format!("if {} > {} then\n{}    {} = 0\n{}end", of(k), of(k + 1), " ".repeat(by + 4), of(k), " ".repeat(by + 4)),
                4 => format!("l[{}] = bits_xor({}, {})", of(k), of(k), of(k + 3)),
                _ => format!("show \"{{{}}}\"", of(k)),
            };
            self.line(by + 4, &said);
        }
        if self.d.below(4) == 0 {
            // (Something that rules it out, or uses the record as a whole, or a loop inside.)
            let said = self.pick(&["let t9 = [r.s: r.a, \"k\": r.b]", "let t9 = [\"{r.a}\": r.b, \"k\": r.c]", "r.a = random(1, 6)", "i = random(1, r.b)", "show copied()", "copy(\"x\")", "show ask(\"y\")", "show r.s", "r.s = \"x\"", "let whole_one = r", "i = tiny(i)", "l = []", "for each y9 in l\n    r.a = r.a + y9\nend", "while q.b > 0\n    q.b = q.b - q.c\nend", "leave", "skip", "r.l[r.a] = 2", "add(change r.l, r.b)", "i = random(1, r.a)",
                "when r.c\n    is 1, 2\n        r.s = \"x\"\n    else\n        r.d = r.e\nend", "when r.c\n    is 1\n        r.d = r.e\n    is 2\n        r.f = r.d\n    else\n        let whole_two = q\nend", "when i\n    is 1\n        q.d = q.e\n    else\n        r.g = r.h\nend",
                "if have h9 = perhaps(2) then\n    r.a = h9\nend", "if have h9 = first(l) then\n    r.a = h9 + r.b\nend", "for k9 from r.d to r.e step 1\n    r.f = r.g + k9\nend", "for k9 from 1 to 3\n    q.f = q.g + k9\n    r.h = r.i\nend", "repeat r.d times\n    r.e = r.f\nend",
                "if r.a > 2 then\n    r.b = 1\nelse if q.s is \"a\" then\n    r.c = 2\nelse\n    r.d = r.e\nend", "for each y9 in r.l\n    q.a = q.a + y9\nend", "i = bits_and(r.a, count(l)) + max(r.b, r.c) + abs(r.d)", "show \"{r.a} {q.n}\"", "l[r.a] = r.b", "let c9 = there(r.a, \"{r.b}\")"]);
            for l in said.lines() {
                self.line(by + 4, l);
            }
        }
        self.line(by, "end");
    }
    fn statement(&mut self, by: usize, deep: usize) {
        let e = 1 + self.d.below(3) as usize;
        let choice = self.d.below(if deep == 0 { 17 } else { 31 });
        match choice {
            0 => {
                let (n, v) = (self.new_name(), self.whole(e));
                self.line(by, &format!("let {} = {}", n, v));
            }
            1 => {
                let (n, v) = (self.new_name(), self.words(e));
                self.line(by, &format!("let {} = {}", n, v));
            }
            2 | 3 => {
                let v = self.whole(e);
                let to = self.pick(&["i", "j", "k", "r.a", "r.b", "q.h", "l[i]", "r.l[j]", "l[tiny(k)]"]);
                self.line(by, &format!("{} = {}", to, v));
            }
            4 => {
                let v = self.words(e);
                let to = self.pick(&["s", "t", "r.s"]);
                self.line(by, &format!("{} = {}", to, v));
            }
            5 => {
                let v = self.number(e);
                let to = self.pick(&["x", "r.n"]);
                self.line(by, &format!("{} = {}", to, v));
            }
            6 => {
                let v = self.truth(e);
                self.line(by, &format!("y = {}", v));
            }
            7 => {
                let v = self.list(e);
                let to = self.pick(&["l", "r.l", "q.l"]);
                self.line(by, &format!("{} = {}", to, v));
            }
            8 => {
                let v = self.whole(e);
                let to = self.pick(&["l", "r.l"]);
                self.line(by, &format!("add(change {}, {})", to, v));
            }
            9 => {
                let v = self.whole(e);
                let to = self.pick(&["i", "j", "k", "r.a", "l[2]"]);
                self.line(by, &format!("moved(change {}, {})", to, v));
            }
            10 => {
                let v = self.words(e);
                self.line(by, &format!("said({})", v));
            }
            11 => {
                let v = self.words(e);
                self.line(by, &format!("show {}", v));
            }
            12 => {
                let v = self.whole(e);
                let to = self.pick(&["l", "r.l"]);
                self.line(by, &format!("each_more(change {}, {})", to, v));
            }
            13 => {
                let v = self.pick(&["[]", "\"\"", "[1, 2, 3]", "[1.5, 0.1]", "[true, false]", "[\"a\", \"enter\"]", "[1, 2]", "W(a: 3, s: \"a\")", "W(l: [1, 2, 3])", "[r, q]", "[\"a\": 1]", "there(i, \"a\")", "[[1, 2], [1, 2]]", "[-1, -2]", "\"enter\""]);
                let (n, v) = (self.new_name(), if v == "[]" { String::from("[0]") } else { v });
                self.line(by, &format!("let {} = {}", n, v));
            }
            14 => {
                let said = self.pick(&["i = -2147483648", "j = 2147483647", "k = -2147483649", "i = lowest", "j = below_lowest", "remove(change l, count(l))", "remove(change l, i)", "remove(change r.l, 1)", "l = []", "r.l = []", "s = \"\"", "r = q", "q = W()", "tiny(3)", "summed(r)"]);
                // (A call that gives something back can't stand by itself with nothing done.)
                let said = if said.starts_with("tiny") || said.starts_with("summed") { format!("i = {}", said) } else { said };
                self.line(by, &said);
            }
            15 if self.loops > 0 => {
                let said = self.pick(&["leave", "skip"]);
                let asked = self.truth(1);
                self.line(by, &format!("if {} then\n{}{}\n{}end", asked, " ".repeat(by + 4), said, " ".repeat(by)));
            }
            15 | 16 => {
                let (asked, v) = (self.truth(1), if self.in_app { String::new() } else { self.whole(e) });
                self.line(by, &format!("if {} then\n{}{}\n{}end", asked, " ".repeat(by + 4), format!("return {}", v).trim_end(), " ".repeat(by)));
            }
            17..=19 => self.field_loop(by),
            20 | 21 => {
                let asked = self.truth(e);
                self.line(by, &format!("if {} then", asked));
                self.lines(by + 4, 1 + e % 2, deep - 1);
                if self.d.below(2) == 0 {
                    let asked = self.truth(e);
                    self.line(by, &format!("else if {} then", asked));
                    self.lines(by + 4, 1, deep - 1);
                }
                if self.d.below(2) == 0 {
                    self.line(by, "else");
                    self.lines(by + 4, 1, deep - 1);
                }
                self.line(by, "end");
            }
            22 => {
                let (n, v) = (self.new_name(), self.whole(e));
                self.line(by, &format!("if have {} = perhaps({}) then", n, v));
                self.line(by + 4, &format!("i = {} + i", n));
                self.lines(by + 4, 1, deep - 1);
                self.line(by, "end");
            }
            23..=26 => {
                let n = self.new_name();
                let said = match self.d.below(6) {
                    0 => format!("while {}", self.truth(e)),
                    1 => format!("repeat {} times", self.whole(e)),
                    2 => format!("for each {} in {}", n, self.list(e)),
                    3 => format!("for each change {} in {}", n, self.d.pick(&["l", "r.l"])),
                    4 => format!("for {} from {} to {} step {}", n, self.whole(1), self.whole(1), self.d.pick(&["2", "-1", "j"])),
                    _ => format!("for {} from {} to {}", n, self.whole(e), self.whole(1)),
                };
                self.line(by, &said);
                self.loops += 1;
                // (Not the list being gone through, inside a `for each change`: that's wrong.)
                let from = self.out.len();
                self.lines(by + 4, 1 + self.names % 3, deep - 1);
                if said.starts_with("for each change") {
                    let held = if said.ends_with("r.l") { "r" } else { "l" };
                    let inside = self.out.split_off(from);
                    let uses = inside.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|w| w == held);
                    if uses {
                        self.line(by + 4, &format!("{} = {} + j", n, n));
                        self.line(by + 4, "if j > 3 then\n                skip\n            end\n            if j > 4 then\n                leave\n            end".trim_end());
                    } else {
                        self.out.push_str(&inside);
                    }
                }
                self.loops -= 1;
                self.line(by, "end");
            }
            27 => {
                let v = self.whole(e);
                self.line(by, &format!("when {}", v));
                self.line(by + 4, "is 1, 2");
                self.lines(by + 8, 1, deep - 1);
                self.line(by + 4, "is 5000000000");
                self.lines(by + 8, 1, deep - 1);
                self.line(by + 4, "else");
                self.lines(by + 8, 1, deep - 1);
                self.line(by, "end");
            }
            28 => {
                let v = self.words(e);
                self.line(by, &format!("when {}", v));
                self.line(by + 4, "is \"enter\", \"a\"");
                self.lines(by + 8, 1, deep - 1);
                self.line(by + 4, "else");
                self.lines(by + 8, 1, deep - 1);
                self.line(by, "end");
            }
            29 => {
                let v = self.whole(e);
                self.line(by, &format!("try fails({}) else", v));
                self.line(by + 4, "show problem");
                self.lines(by + 4, 1, deep - 1);
                self.line(by, "end");
            }
            _ => {
                let (a, b, n) = (self.whole(1), self.whole(1), self.new_name());
                self.line(by, &format!("together\n{0}let {1} = tiny({2})\n{0}said(\"a\")\n{0}let {1}b = two_deep({3})\n{4}end", " ".repeat(by + 4), n, a, b, " ".repeat(by)));
            }
        }
    }
}

/// One such program: a function of lines picked by chance, and `main`; sometimes with a
/// function near one of the sizes that decide whether it's written into its callers, and
/// with a great many names.
fn quick_program(d: &mut Dice, which: usize) -> String {
    let mut out = String::from(QUICK_BEGIN);
    let near = which % 5 == 0;
    if near {
        // (Statements and values: 160 at the most; places: 40 at the most; and 12 for one
        // written in as often as it's called. Each line here is five or four or three of
        // the first and one of the second, or none.)
        let (lines, names) = match which % 3 {
            0 => (28 + d.below(8) as usize, 3),
            1 => (2, 36 + d.below(6) as usize),
            _ => (d.below(4) as usize, 0),
        };
        out += "function near(x: whole) returns whole\n    var y = x\n";
        for k in 0..names {
            out += &format!("    let m{} = y\n", k);
        }
        for _ in 0..lines {
            out += "    y = y + x * 2\n";
        }
        for _ in 0..d.below(5) {
            out += "    y = -y\n";
        }
        out += "    return y\nend\n\n";
    }
    if which % 6 == 1 {
        return quick_app(d, out);
    }
    let mut q = Quick { d, names: 0, loops: 0, in_app: false, out: String::new() };
    let many = if which % 50 == 7 { 40 } else { 2 + q.d.below(9) as usize };
    if which % 40 == 3 {
        // (As many names as leave little of a frame's 250 places for what's written in.)
        for k in 0..110 + q.d.below(100) {
            q.line(4, &format!("let w{} = i + {}", k, k));
        }
    }
    if near {
        for _ in 0..1 + q.d.below(6) {
            let v = q.whole(1);
            q.line(4, &format!("i = near({}) + near(i)", v));
        }
        q.line(4, "while i < 3\n        i = near(i)\n    end");
    }
    q.lines(4, many, 3);
    let body = q.out;
    out += "function t(p: whole, change l: list of whole, first: W) returns whole\n    var i = p\n    var j = 2\n    var k = 3\n    var x = 0.5\n    var y = p > 2\n    var s = \"s\"\n    var t = named\n    var r = first\n    var q = W(b: p)\n    var g = grid\n";
    out += &body;
    out += "    return i\nend\n\nfunction main()\n    var l = [1, 2, 3]\n    show t(1, change l, W())\n    said(\"enter\")\nend\n";
    out
}

/// The same as an app: a state of the same names, a window that asks questions of its
/// list and calls functions, and buttons and a canvas that do lines picked by chance.
fn quick_app(d: &mut Dice, mut out: String) -> String {
    let mut q = Quick { d, names: 0, loops: 0, in_app: true, out: String::new() };
    let question = |q: &mut Quick, k: usize| {
        let v = q.pick(&["i", "j", "2", "count(l)", "tiny(i)", "r.a"]);
        match q.d.below(4) {
            0 => format!("count(from w{k} in l where w{k} > {v})"),
            1 => format!("count(from w{k} in known select w{k} + {v})"),
            2 => format!("count(from w{k} in r.l where w{k} is not {v} sort by -w{k})"),
            _ => format!("small({v}, {k})"),
        }
    };
    let first = question(&mut q, 90);
    let starts = if q.d.below(3) == 0 { String::from("count(from s1 in [1, 2, 3] where s1 > 1)") } else { String::from("3") };
    // (A question by itself has instructions of its own, numbered on from those before it.)
    let listed = if q.d.below(2) == 0 { "    m: list of whole = from s2 in known where s2 > 1 select s2 * 2\n    m2: list of whole = from s3 in [3, 1, 2] sort by -s3\n" } else { "" };
    out = out.replacen("use maths\n", "use maths\nuse graphics\n\napp \"Quick\"\n", 1);
    out += &format!("state\n    i: whole = {}\n    j: whole = small(2, 3)\n    k: whole = 1\n    p: whole = 2\n    x: number = 0.5\n    y: truth = false\n    s: text = \"s\"\n    t: text = \"enter\"\n    l: list of whole = [1, 2, 3]\n{}    g: list of list of whole = [[1, 2], [3]]\n    r: W = W()\n    q: W = W(b: 2)\n    help: truth = false\nend\n\nwindow \"Quick {{{}}}\"\n", starts, listed, first);
    for k in 0..1 + q.d.below(4) as usize {
        let asked = question(&mut q, k);
        match q.d.below(8) {
            6 => q.line(4, &format!("let u{k} = from w{k} in l where w{k} > i select w{k} + j\n    label \"{{count(u{k})}}\"")),
            7 => q.line(4, &format!("for each z{k} in from b{k} in r.l where b{k} is not {asked}\n        label \"{{z{k}}}\"\n    end")),
            0 => q.line(4, &format!("let v{k} = {asked}\n    label \"{{v{k}}}\"")),
            1 => q.line(4, &format!("if s is \"enter\" or {asked} > 1 then\n        label s & \"a\" & t\n    end")),
            2 => q.line(4, &format!("for each z{k} in l\n        label \"{{z{k}}} {{{asked}}}\"\n    end")),
            3 => q.line(4, &format!("row\n        label worded(s, {asked})\n        tick \"y\" into y\n    end")),
            4 => {
                q.line(4, &format!("canvas 100 by 100\n        circle({asked}, r.a, r.b)"));
                q.line(4, "pressed a1, b1 does");
                q.lines(8, 2, 2);
                q.line(4, "end");
            }
            _ => q.line(4, &format!("label \"{{{asked}}}\"")),
        }
        if q.d.below(2) == 0 {
            q.line(4, &format!("button \"Go {k}\" does"));
            let many = 1 + q.d.below(4) as usize;
            q.lines(8, many, 3);
            q.line(4, "end");
        }
    }
    let body = q.out;
    out += &body;
    out += "end\n\nwindow \"Help\" when help\n    label \"{count(from h1 in l where h1 > 1)}\"\nend\n";
    out
}

/// A function of more than 65,536 instructions, which machine code says the long way when it
/// asks Rust for something, and not the first of its program.
fn long_program() -> String {
    let mut out = String::from("function main()\n    show long(3, \"a\")\nend\n\nfunction long(n: whole, t: text) returns text\n    var x = n\n    var out: list of text = []\n");
    for i in 0..66_000 {
        out += &format!("    x = x + {}\n", i % 50 + 1);
    }
    for i in 0..40 {
        out += &format!("    add(change out, \"{{t}} {{x}} {}\")\n    if contains(out, t) then\n        x = x + count(out)\n    end\n", i);
    }
    out + "    return \"{x} {count(out)}\"\nend\n"
}

fn same_quick() -> Result<(usize, usize), String> {
    let mut d = Dice(0x9_01c_4_1a_5e5);
    let mut programs = Sampled::new();
    for n in 0..12_000 {
        programs.push(quick_program(&mut d, n));
    }
    programs.push(long_program());
    let (mut made, mut wrong) = (0, 0);
    for text in programs.kept {
        let was = rust_lines(&text, "main", &[], false).unwrap_or_default();
        if was.starts_with("problem ") {
            // (Made to be right; the few that aren't are held as any wrong program is.)
            wrong += 1;
            if std::env::var("COMPILER_LOUD").is_ok() {
                let said = was.lines().next().unwrap_or("");
                let line: usize = said.split([' ', ':']).nth(1).and_then(|n| n.parse().ok()).unwrap_or(1);
                eprintln!("{}   |{}", said.splitn(4, ':').skip(2).collect::<String>(), text.lines().nth(line - 1).unwrap_or(""));
            }
            if only_images() {
                continue;
            }
        }
        let is_made = bravo_everything(&text, "main", &[]).map_err(|e| format!("a made-up program:\n{}\n{}", &text[text.len().saturating_sub(900)..], e))?;
        if was != is_made.listing {
            let k = was.lines().zip(is_made.listing.lines()).position(|(a, b)| a != b).unwrap_or(0);
            return Err(format!("a made-up program, which ends:\n{}\n    the Rust:  {}\n    the Bravo: {}", &text[text.len().saturating_sub(900)..], was.lines().nth(k).unwrap_or("").chars().take(700).collect::<String>(), is_made.listing.lines().nth(k).unwrap_or("").chars().take(700).collect::<String>()));
        }
        if !was.starts_with("problem ") {
            made_same(&text, "main", &[], &is_made)?;
        }
        made += 1;
    }
    Ok((made, wrong))
}

/// Machine code alone, for looking for planted mistakes in what makes it: the finished
/// images, for both processors, of the language's tests whose names begin with one of
/// `COMPILER_FILES` (`native_` unless said, the ones written for machine code; `all`: every
/// program in the repository, the smallest first) and of a few made-up programs
/// (`COMPILER_ROUNDS`). The whole of them is in the other pieces already, so this one runs
/// only when it's asked for (`COMPILER_ONLY=machine`).
fn same_machine() -> Result<usize, String> {
    let begins = std::env::var("COMPILER_FILES").unwrap_or_else(|_| String::from("native_"));
    let root = crate::host_parts::home().join("../..");
    let (tests, mut programs): (PathBuf, Vec<(String, String, usize)>) = (crate::host_parts::home().join("tests"), Vec::new());
    // What may stand beside a program: for each folder, its files' names and texts.
    let mut besides: Vec<Vec<(String, String)>> = Vec::new();
    let folder = |of: &Path| -> Vec<(String, String)> {
        let mut inside = Vec::new();
        files_under(of, &mut inside);
        inside.iter().filter(|f| f.parent() == Some(of)).filter_map(|f| Some((f.file_stem()?.to_str()?.to_lowercase(), crate::seen::text(f).ok()?))).collect()
    };
    besides.push(folder(&tests.join("used")));
    let mut files = Vec::new();
    files_under(&tests.join("run"), &mut files);
    for f in &files {
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if begins == "all" || begins.split(',').any(|b| name.starts_with(b)) {
            programs.push((String::from(name), crate::seen::text(f).unwrap_or_default(), 0));
        }
    }
    if begins == "all" {
        for inside in ["src/parts", "apps/bravo", "apps/docs/src"] {
            let of = root.join(inside);
            besides.push(folder(&of));
            let at = besides.len() - 1;
            programs.extend(besides[at].iter().map(|(name, text)| (format!("{}.bravo", name), text.clone(), at)));
        }
        programs.sort_by_key(|p| p.1.len());
    }
    let mut d = Dice(0x9_01c_4_1a_5e5);
    for n in 0..std::env::var("COMPILER_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(40) {
        programs.push((format!("made-up {}", n), quick_program(&mut d, n), 0));
    }
    let handed: Vec<(Value, Value)> = besides
        .iter()
        .map(|beside| {
            let listed = |of: fn(&(String, String)) -> &String| Value::List(Counted::new(crate::host_parts::Items(beside.iter().map(|f| Value::Text(Counted::new(of(f).clone()))).collect())));
            (listed(|f| &f.0), listed(|f| &f.1))
        })
        .collect();
    let numbers = Value::List(Counted::new(crate::host_parts::Items(laid_out().into_iter().map(Value::Whole).collect())));
    let mut compared = 0;
    for (at, (name, text, which)) in programs.iter().enumerate() {
        if !ours(at) {
            continue;
        }
        let (beside, (names, texts)) = (&besides[*which], &handed[*which]);
        let mut find = |key: &str| beside.iter().find(|f| f.0 == key).map(|f| f.1.clone()).ok_or_else(|| String::from("no such file"));
        let Ok(code) = bravotest::bravo::compile_for(text, name, &mut find, false) else { continue };
        let made = |processor: i64| -> Result<Vec<u8>, String> {
            let given = vec![Value::Text(Counted::new(text.clone())), Value::Text(Counted::new(name.clone())), names.clone(), texts.clone(), Value::Whole(processor), Value::Truth(false), Value::Truth(false), numbers.clone()];
            crate::host_parts::run_with("compiler_said", "made_ready", given, &mut Quiet).map_err(|e| format!("{}: {}", name, e)).map(|v| match v {
                Value::Bytes(b) => b.0.clone(),
                _ => Vec::new(),
            })
        };
        machine_same(&code, &[made(1)?, made(2)?]).map_err(|e| format!("{}: {}", name, e))?;
        compared += 1;
    }
    Ok(compared)
}

pub fn exact_machine(score: &mut Score) {
    if !std::env::var("COMPILER_ONLY").is_ok_and(|only| only.split(',').any(|one| one == "machine")) {
        return;
    }
    let quiet = std::panic::take_hook();
    if std::env::var("COMPILER_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(same_machine).unwrap_or_else(|_| Err(String::from("something stopped the tool")));
    std::panic::set_hook(quiet);
    score.check(
        &format!(
            "the compiler in Bravo, from text to kept machine code in one go: the same bytes as the Rust's for {} programs, for ARM's processors and for PCs' ({} bytes of machine code)",
            done.as_ref().unwrap_or(&0),
            MACHINE_BYTES.load(std::sync::atomic::Ordering::Relaxed)
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}

/// The language's tests run as the compiler in Bravo makes them, machine code and all, which is
/// how Theos runs every program: what they show is what it has to be, and nothing is left held
/// when they're over; and told "no" at every one of its askings, a program that makes and lets go
/// of everything there is stops and gives it all back. (`COMPILER_FILES`: those whose names begin
/// with one of these. That both compilers make the same bytes is another piece's; this one is for
/// what those bytes do, and for whether that shows a mistake planted in the one in Bravo.)
pub fn exact_runs(score: &mut Score) {
    if !wanted("runs") {
        return;
    }
    let begins = std::env::var("COMPILER_FILES").unwrap_or_else(|_| String::from("all"));
    crate::MADE_BY_BRAVO.store(true, std::sync::atomic::Ordering::Relaxed);
    let (mut ran, mut wrong) = (0, Vec::new());
    for (name, path, source) in crate::programs("run") {
        let short = name.trim_start_matches("run/");
        if begins != "all" && !begins.split(',').any(|b| short.starts_with(b)) {
            continue;
        }
        let answers = crate::seen::text(path.with_extension("in")).unwrap_or_default();
        let want = crate::seen::text(path.with_extension("out")).unwrap_or_default();
        let got = crate::told(&source, true, &answers);
        let left = crate::held_after(&source, &answers);
        ran += 1;
        if got != want {
            wrong.push(format!("{}: {}", name, crate::differ(&want, &got)));
        } else if left != 0 {
            wrong.push(format!("{}: {} bytes more are held after it", name, left));
        }
    }
    score.check(&format!("the compiler in Bravo, what it makes run: {} of the language's tests, each doing what it has to and nothing left held", ran), wrong.is_empty() && ran > 0, || wrong.join("\n"));
    crate::told_no_anywhere(score, std::env::var("COMPILER_FEWER").ok().and_then(|n| n.parse().ok()).unwrap_or(1));
    crate::MADE_BY_BRAVO.store(false, std::sync::atomic::Ordering::Relaxed);
}

pub fn exact_quick(score: &mut Score) {
    if !wanted("quick") {
        return;
    }
    let quiet = std::panic::take_hook();
    if std::env::var("COMPILER_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(same_quick).unwrap_or_else(|e| Err(format!("something stopped the tool: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (made, wrong) = *done.as_ref().unwrap_or(&(0, 0));
    score.check(&format!("the compiler in Bravo, made quick: {} programs made to be right ({} weren't) of what the instruction maker has cases for (records used by their fields in loops, functions of every kind and size called everywhere, texts and lists written out again and again, frames near the most a frame may have): everything about them the Rust's", made, wrong), done.is_ok(), || done.clone().err().unwrap_or_default());
}

/// The makers of machine code (`asmcheck.rs`).
pub fn exact_asm(score: &mut Score) {
    if wanted("asm") {
        crate::asmcheck::exact(score);
    }
}
