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
//! `COMPILER_LOUD=1`: what stopped the tool, if something did. `COMPILER_ONLY=words`,
//! `tree` or `form`: that piece's check alone. `COMPILER_FEWER=N`: every Nth made-up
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

/// Whether a piece's check is to be run (`COMPILER_ONLY`).
fn wanted(piece: &str) -> bool {
    std::env::var("COMPILER_ONLY").map_or(true, |only| only == piece)
}

/// Every Nth of the made-up programs (`COMPILER_FEWER`; all of them as a rule).
fn fewer(all: Vec<String>) -> Vec<String> {
    let every = std::env::var("COMPILER_FEWER").ok().and_then(|n| n.parse().ok()).unwrap_or(1).max(1);
    all.into_iter().step_by(every).collect()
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
    // The tree: how many things each file holds, by each.
    let tree = |by_bravo: bool| -> (usize, f64) {
        let mut best = f64::MAX;
        let mut items = 0;
        for _ in 0..3 {
            let began = std::time::Instant::now();
            items = 0;
            for t in &texts {
                items += if by_bravo {
                    crate::host_parts::run_with("compiler", "tree_counted", vec![Value::Text(Counted::new(t.clone()))], &mut Quiet).map_or(0, |v| v.whole() as usize)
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
    let v = crate::host_parts::run_with("compiler", "tree_said", vec![Value::Text(Counted::new(String::from(source)))], &mut Quiet)?;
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
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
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
    let v = crate::host_parts::run_with("compiler", "form_said", vec![Value::Text(Counted::new(String::from(source)))], &mut Quiet)?;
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
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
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
    out += "]\n\n-- And of each one's values (the colours).\nlet kit_values: list of list of text = [\n";
    for k in kit::KITS {
        out += &format!("    [{}],\n", quoted(k.values.iter().map(|v| v.0).collect()));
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
    let v = crate::host_parts::run_with("compiler", "declared_said", vec![Value::Text(Counted::new(String::from(source)))], &mut Quiet)?;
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
    for name in ["graphics", "data", "store", "time", "sound", "game", "game3d", "machine", "maths", "firmware", "drive", "shade", "nets", "nothing_such", "robots"] {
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
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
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
    let kits = crate::seen::text(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/parts/compiler_kits.bravo")).unwrap_or_default();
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
    let v = crate::host_parts::run_with("compiler", "program_said", given, &mut Quiet)?;
    Ok(String::from(v.text()))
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
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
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
            "the compiler in Bravo, a program in several files: {} made-up programs of declarations with up to sixty-four files beside them ({} with something wrong, in {} different sentences): every sentence the Rust's, with its file's name; and what {} Bravo files declare with the files beside them brought in ({} more are wrong further in)",
            made, wrong, sentences, compared, left_out
        ),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}
