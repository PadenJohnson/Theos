//! bravotest: Bravo, Theos's language for apps (src/bravo), checked on the host PC.
//!
//! Usage (from this folder):
//!
//!   cargo run --release --target <this computer>                    every check
//!   cargo run --release --target <this computer> -- run FILE        run a program
//!   cargo run --release --target <this computer> -- check FILE      say what's wrong with it
//!   cargo run --release --target <this computer> -- format FILE     print it in the standard form
//!   cargo run --release --target <this computer> -- bench           time the programs in tests/bench
//!   cargo run --release --target <this computer> -- fuzz [ROUNDS]   more rounds of the damaged-program check
//!   cargo run --release --target <this computer> -- bless           write the expected results anew
//!
//! What "every check" is:
//!
//! - `tests/run/*.bravo` each run and what they show (and how they stop, if they do) held
//!   against the `.out` file beside them (a `.in` file's lines are what the program is told
//!   when it asks; what it keeps is kept in memory and shown; the clock always says the same); the same program in the standard form must do the
//!   same, and the standard form of the standard form must be itself;
//! - `tests/reject/*.bravo` each turned down by the checker with exactly the problems in
//!   the `.problems` file beside them (a file can hold several programs, a line of `---`
//!   between them);
//! - `tests/format/*.bravo` each put in the standard form and held against `.formatted`;
//! - every word of every sub-language (`src/bravo/kit.rs`) found in `docs/language.md`;
//! - programs nested far too deeply, written here, turned down rather than followed down;
//! - programs that call themselves for ever, stopped; and how much stack that took;
//! - the test programs damaged at random, thousands of times: whatever comes out is turned
//!   down by the checker or runs and ends or stops with a line and a sentence, never anything
//!   else.
//!
//! Everything runs on a thread with the stack a Theos app has (1 MiB), with a ceiling on the
//! memory a program may take, as the host on Theos will set one.

use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use bravotest::bravo::{
    self,
    run::{Host, Items, Limits, Line, Stopped, Value},
    step::{Go, Stepper},
    Problem,
};
use bravotest::bravo::ui::{Event, Widget};

/// The stack a Theos app has (src/appabi.rs, `layout::STACK`).
const APP_STACK: usize = 1024 * 1024;

/// A part's answer handed to Rust as it is must be its holder's alone when it leaves the
/// part's lock (`Value::own`, `parts::ask_values`): made up values with pieces held
/// elsewhere too, each of which must come out a copy with the other holder's left as it
/// was; pieces held nowhere else, which must be left where they lie; one nested too deep,
/// which must be refused; and answers of the ext part asked that way.
fn owned(score: &mut Score) {
    use bravotest::bravo::run::Packed;
    use bravotest::bravo::share::{Counted, Row};
    let mut wrong: Vec<String> = Vec::new();
    // (Everything a value holds, by where each counted piece lies, and whether all of it
    // is held by nothing else.)
    fn pieces(v: &Value, at: &mut Vec<usize>, alone: &mut bool) {
        match v {
            Value::Text(t) => {
                at.push(Counted::address(t));
                *alone &= Counted::alone(t);
            }
            Value::Bytes(b) => {
                at.push(Counted::address(b));
                *alone &= Counted::alone(b);
            }
            Value::List(items) => {
                at.push(Counted::address(items));
                *alone &= Counted::alone(items);
                items.iter().for_each(|i| pieces(i, at, alone));
            }
            Value::Record(_, fields) => {
                at.push(Row::address(fields));
                *alone &= Row::alone(fields);
                fields.iter().for_each(|i| pieces(i, at, alone));
            }
            _ => {}
        }
    }
    // (What a value says, written out.)
    fn said(v: &Value) -> String {
        match v {
            Value::Whole(w) => w.to_string(),
            Value::Text(t) => format!("{:?}", t.as_str()),
            Value::Bytes(b) => format!("{:?}", b.as_slice()),
            Value::List(items) => format!("[{}]", items.iter().map(said).collect::<Vec<_>>().join(", ")),
            Value::Record(_, fields) => format!("[{}]", fields.iter().map(said).collect::<Vec<_>>().join(", ")),
            _ => String::from("?"),
        }
    }
    let text = Value::Text(Counted::new(String::from("kept by the program")));
    let bytes = Value::Bytes(Counted::new(Packed(vec![1u8, 2, 3])));
    let inner = Value::List(Counted::new(Items(vec![text.clone(), Value::Whole(7), bytes.clone()])));
    let fresh = Value::List(Counted::new(Items(vec![Value::Text(Counted::new(String::from("new"))), Value::Record(0, Row::from(vec![Value::Whole(1), Value::Bytes(Counted::new(Packed(vec![9u8])))]))])));
    // A value with a list held elsewhere too, which holds a text and bytes held elsewhere.
    let mut answer = Value::List(Counted::new(Items(vec![inner.clone(), fresh.clone(), text.clone()])));
    drop(fresh);
    let before = said(&answer);
    let (mut was, mut is, mut alone) = (Vec::new(), Vec::new(), true);
    pieces(&answer, &mut was, &mut alone);
    if alone {
        wrong.push(String::from("the made-up value wasn't held elsewhere to begin with"));
    }
    let fine = answer.own(0);
    alone = true;
    pieces(&answer, &mut is, &mut alone);
    if !fine || !alone {
        wrong.push(format!("after `own`, something in the value is still held elsewhere (it said {})", fine));
    }
    if said(&answer) != before {
        wrong.push(format!("`own` changed what the value says: {} became {}", before, said(&answer)));
    }
    // (The outer list was the answer's alone: left where it lay. The pieces held elsewhere:
    // copies, elsewhere in memory. The fresh ones inside: where they lay.)
    if was.len() != is.len() || was[0] != is[0] {
        wrong.push(String::from("`own` moved a piece nothing else held"));
    }
    let moved = was.iter().zip(&is).filter(|(a, b)| a != b).count();
    if moved != 4 {
        wrong.push(format!("`own` copied {} pieces, where four were held elsewhere (a list, its text and bytes, the same text again)", moved));
    }
    // (The other holders have theirs as they were, and are their only holders again.)
    let (mut at, mut theirs) = (Vec::new(), true);
    pieces(&inner, &mut at, &mut theirs);
    let (Value::Text(t), Value::Bytes(b)) = (&text, &bytes) else { return };
    if at[0] != was[1] || t.as_str() != "kept by the program" || b.as_slice() != [1, 2, 3] || !Counted::alone(match &inner { Value::List(i) => i, _ => return }) {
        wrong.push(String::from("`own` disturbed what the other holders hold"));
    }
    drop(answer);
    drop(inner);
    if !Counted::alone(t) || !Counted::alone(b) {
        wrong.push(String::from("after the answer was let go, the other holders aren't their values' only holders"));
    }
    // Deeper than any answer should be: refused.
    let mut deep = Value::Whole(1);
    for _ in 0..300 {
        deep = Value::List(Counted::new(Items(vec![deep])));
    }
    if deep.own(0) {
        wrong.push(String::from("a value nested 300 deep was taken"));
    }
    // And the ext part asked that way: a volume's sizes (whose name, when it has none, is
    // a text the program keeps) and a group's place asked with them handed back twice.
    let mut sb = vec![0u8; 1024];
    sb[56..58].copy_from_slice(&0xEF53u16.to_le_bytes());
    sb[4..8].copy_from_slice(&8192u32.to_le_bytes());
    sb[32..36].copy_from_slice(&8192u32.to_le_bytes());
    sb[40..44].copy_from_slice(&2048u32.to_le_bytes());
    sb[20..24].copy_from_slice(&1u32.to_le_bytes());
    match crate::host_parts::ask_values("ext", "ext_geometry", vec![Value::Bytes(Counted::new(Packed(sb)))]) {
        Some(geo) => {
            let (mut at, mut alone) = (Vec::new(), true);
            pieces(&geo, &mut at, &mut alone);
            if !alone || !matches!(geo, Value::Record(..)) {
                wrong.push(String::from("a volume's sizes asked of the ext part aren't their holder's alone"));
            }
            for _ in 0..2 {
                let place = crate::host_parts::ask_values("ext", "descriptor_place", vec![geo.clone(), Value::Whole(0)]);
                if !matches!(place, Some(Value::Whole(2048))) {
                    wrong.push(format!("where group 0's descriptor is, asked with the sizes handed back: {:?}", place.as_ref().map(said)));
                }
            }
            alone = true;
            pieces(&geo, &mut at, &mut alone);
            if !alone {
                wrong.push(String::from("after the sizes were handed back to the part, something else holds them still"));
            }
        }
        None => wrong.push(String::from("the ext part didn't give a made-up volume's sizes")),
    }
    score.check(
        "parts: an answer handed to Rust as it is is its holder's alone (pieces held elsewhere copied and their holders left as they were, the rest left where it lay, one nested too deep refused; the ext part's answers, and the sizes it's handed back)",
        wrong.is_empty(),
        || wrong.join("\n"),
    );
}

/// What a record's fields and a case's contents are held in (`share::Row`: one piece of
/// memory, its count and its things together), tried by itself: let go of however deep one
/// is inside another, with a small app's stack; one that can't be finished, which must let
/// go of what's in it already; one held twice, which must be copied before it's changed;
/// one marked for other cores; and nothing taken that isn't given back.
fn rows(score: &mut Score) {
    use bravotest::bravo::share::{Counted, Row};
    let mut wrong: Vec<String> = Vec::new();
    let text = Counted::new(String::from("kept"));
    let kept = || Value::Text(text.clone());
    let before = live();
    // A record in a record, two hundred thousand deep, a text held elsewhere beside each;
    // and the same with a list and a case between them.
    for between in [false, true] {
        let mut deep = Value::Whole(1);
        for k in 0..200_000 {
            deep = match (between, k % 3) {
                (true, 0) => Value::List(Counted::new(Items(vec![kept(), deep]))),
                (true, 1) => Value::Case(1, 2, Some(Row::from(vec![deep, kept()]))),
                _ => Value::Record(0, Row::from(vec![kept(), deep, kept()])),
            };
        }
        // (Held by another too, at the top: letting go of one does nothing.)
        let other = deep.clone();
        drop(deep);
        if Counted::alone(&text) {
            wrong.push(String::from("letting go of one holder let go of what the other holds"));
        }
        let done = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || drop(other)).map(|t| t.join().is_ok());
        if !matches!(done, Ok(true)) || !Counted::alone(&text) {
            wrong.push(format!("a value two hundred thousand deep wasn't all let go of (lists and cases between: {})", between));
        }
    }
    // The third of four can't be worked out.
    let part = Row::try_of(4, |k| if k == 2 { Err("the third") } else { Ok(kept()) });
    if !matches!(part, Err("the third")) || !Counted::alone(&text) {
        wrong.push(String::from("a row that couldn't be finished kept what was in it"));
    }
    drop(part);
    // Held twice: the one that's changed is a copy, and the other as it was.
    let mut one = Row::from(vec![Value::Whole(1), kept(), Value::Whole(3)]);
    let two = one.clone();
    let at = Row::address(&one);
    Row::make_mut(&mut one)[0] = Value::Whole(9);
    let first = |r: &Row<Value>| if let Value::Whole(w) = r[0] { w } else { 0 };
    if Row::address(&two) != at || Row::address(&one) == at || (first(&one), first(&two)) != (9, 1) || !Row::alone(&one) || !Row::alone(&two) || one.len() != 3 {
        wrong.push(String::from("a row held twice wasn't copied before it was changed"));
    }
    // Held once: changed where it lies, marked for other cores or not.
    let mut two = two;
    if !Row::show(&two) || Row::show(&two) {
        wrong.push(String::from("a row shown to other cores didn't say it hadn't been before"));
    }
    let again = two.clone();
    if Row::alone(&two) || !Row::ptr_eq(&two, &again) {
        wrong.push(String::from("a shown row held twice says it's held once"));
    }
    drop(again);
    Row::make_mut(&mut two)[0] = Value::Whole(7);
    if Row::address(&two) != at || first(&two) != 7 || !Row::show(&two) {
        wrong.push(String::from("a shown row held once wasn't changed where it lies, or stayed shown"));
    }
    // Taken out as a list: what's in it moved, or copied if another holds it.
    let three = two.clone();
    if Row::into_vec(two).len() != 3 || first(&three) != 7 || Row::into_vec(three).len() != 3 || Row::<Value>::from(Vec::new()).len() != 0 {
        wrong.push(String::from("a row taken out as a list isn't what was in it"));
    }
    drop(one);
    if !Counted::alone(&text) {
        wrong.push(String::from("a text is still held by a row that's gone"));
    }
    // (The messages above are memory too: only looked at when there are none.)
    if wrong.is_empty() && live() != before {
        wrong.push(format!("{} bytes taken and not given back", live() - before));
    }
    score.check(
        "records: their fields and what a case holds, in one piece of memory each (let go of two hundred thousand deep on a small stack, copied before they're changed when held twice, nothing lost or kept)",
        wrong.is_empty(),
        || wrong.join("\n"),
    );
}

// ---- memory, counted ------------------------------------------------------------------------

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
/// The memory held now, as a number that may be under nought: memory taken while nothing was
/// counted (a timing) and given back while it was takes the count down with nothing having
/// taken it up, so only what it changes by means anything.
fn live() -> isize {
    LIVE.load(Relaxed) as isize
}
/// Whether memory is counted: off for `bravotest engine`, which times things as the kernel
/// runs them, counting nothing of the kind (an atomic sum on every piece of memory cost the
/// fuzzy matching a twentieth of its time).
static COUNTED: AtomicBool = AtomicBool::new(true);
/// How many times memory has been taken (a piece asked for, or one made bigger) while
/// `TALLY` was on: `taken` says it of a piece of work. A count doesn't wobble as a timing
/// does, and taking memory and giving it back is most of what a part's listing of a
/// folder costs.
static TIMES: AtomicUsize = AtomicUsize::new(0);
static TALLY: AtomicBool = AtomicBool::new(false);

/// What `work` gives, and how many times it took memory.
pub(crate) fn taken<T>(work: impl FnOnce() -> T) -> (T, usize) {
    let before = TIMES.load(Relaxed);
    TALLY.store(true, Relaxed);
    let out = work();
    TALLY.store(false, Relaxed);
    (out, TIMES.load(Relaxed) - before)
}

/// Who takes memory, by how often (`BRAVO_TAKERS=N`, for finding what a piece of work makes
/// so many of): while `taken` counts, every Nth taking's chain of callers is noted, and
/// `takers_said` prints the commonest. (The counts `taken` gives are too big meanwhile:
/// noting a chain takes memory itself.)
static EVERY: AtomicUsize = AtomicUsize::new(0);
static SEEN: AtomicUsize = AtomicUsize::new(0);
static NOTED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
thread_local! {
    static NOTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn note() {
    let every = EVERY.load(Relaxed);
    if every == 0 {
        return;
    }
    let _ = NOTING.try_with(|noting| {
        if noting.get() {
            return;
        }
        if SEEN.fetch_add(1, Relaxed) % every == 0 {
            noting.set(true);
            let chain = std::backtrace::Backtrace::force_capture().to_string();
            if let Ok(mut noted) = NOTED.lock() {
                noted.push(chain);
            }
            noting.set(false);
        }
    });
}

/// Noting begun afresh, if `BRAVO_TAKERS` says how often; whether it is.
pub(crate) fn takers_on() -> bool {
    let every = std::env::var("BRAVO_TAKERS").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    if let Ok(mut noted) = NOTED.lock() {
        noted.clear();
    }
    SEEN.store(0, Relaxed);
    EVERY.store(every, Relaxed);
    every != 0
}

/// What was noted since, the commonest chains first (each: the callers nearest the taking
/// that aren't memory's own code or Rust's collections), and noting ended.
pub(crate) fn takers_said(what: &str, most: usize) {
    EVERY.store(0, Relaxed);
    let seen = SEEN.load(Relaxed);
    let noted = NOTED.lock().map(|mut n| std::mem::take(&mut *n)).unwrap_or_default();
    let own = |f: &str| {
        ["Counting", "__rust", "__rustc", "alloc::", "<alloc::", "core::", "<core::", "std::", "<std::", "bravotest::note", "hashbrown::"].iter().any(|p| f.starts_with(p))
            || f.contains(" as core::") && f.contains("alloc::")
            || f.contains("share::Counted") && f.ends_with("::new")
    };
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for chain in &noted {
        let frames: Vec<&str> = chain.lines().filter_map(|l| l.trim_start().split_once(": ").filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit())).map(|(_, f)| f)).collect();
        let kept: Vec<String> = frames.iter().skip_while(|f| own(f)).take(4).map(|f| f.replace("bravotest::bravo::", "").replace("bravotest::", "")).collect();
        *counts.entry(kept.join(" <- ")).or_default() += 1;
    }
    let mut order: Vec<(String, usize)> = counts.into_iter().collect();
    order.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    println!("{}: memory taken {} times; of {} looked at:", what, seen, noted.len());
    for (chain, n) in order.into_iter().take(most) {
        println!("  {:5.1}%  about {:6} times  {}", 100.0 * n as f64 / noted.len().max(1) as f64, n * seen / noted.len().max(1), chain);
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() && COUNTED.load(Relaxed) {
            LIVE.fetch_add(l.size(), Relaxed);
        }
        if TALLY.load(Relaxed) {
            TIMES.fetch_add(1, Relaxed);
            note();
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        if COUNTED.load(Relaxed) {
            LIVE.fetch_sub(l.size(), Relaxed);
        }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() && COUNTED.load(Relaxed) {
            LIVE.fetch_add(new, Relaxed);
            LIVE.fetch_sub(l.size(), Relaxed);
        }
        if TALLY.load(Relaxed) {
            TIMES.fetch_add(1, Relaxed);
            note();
        }
        q
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

// ---- the host a test program runs under --------------------------------------------------------

struct Out {
    lines: Vec<String>,
    echo: bool,
    /// An app has switched dictation on (`sound`'s `dictate`): there's no microphone here,
    /// so it stays on until the app switches it off.
    dictating: bool,
    /// Stop the program then (it's taking too long).
    until: Option<Instant>,
    /// Stop the program after it has been asked this many more times whether to carry on.
    asks: Option<u32>,
    /// The most memory this whole tool may hold while the program runs.
    memory: isize,
    /// The lowest the stack was seen to reach (and the most memory held).
    lowest: usize,
    most: isize,
    /// Frames a program that draws has asked for, and its paper's size.
    frames: u32,
    paper: (i64, i64),
    /// What the program will be told when it asks (a line each time), and the files it has
    /// kept, by their files' names.
    answers: std::collections::VecDeque<String>,
    files: std::collections::BTreeMap<String, String>,
    byte_files: std::collections::BTreeMap<String, Vec<u8>>,
    /// A game's world: flat, and in space.
    world: bravotest::game::World,
    space: bravotest::game::space::Space,
    /// The pretend clock, in millionths of a second (a frame is a fiftieth of a second, and
    /// a wait takes as long as it says), and what each waiting task is waiting for: a
    /// time, or a frame.
    clock: u64,
    due: std::collections::BTreeMap<u32, u64>,
    frame_due: std::collections::BTreeMap<u32, u32>,
    /// How many pieces of work went to the cores.
    shared: u32,
    /// An app's window: how many canvases this description has drawn, when each of its
    /// `every`s next comes round, and how long a `wait` in the test's lines has to go.
    /// The clock when the app was opened last; how long it has been closed for in all
    /// (seconds); and, if Theos was started again meanwhile, both as they were then.
    opened: u64,
    away: u64,
    started_again: Option<(u64, u64)>,
    pictures: u32,
    clock_due: Vec<Option<u64>>,
    waiting: Option<u64>,
    /// An app that says what closing its window does has been told it's closing.
    closing_told: bool,
    /// Whether apps' states are kept here (a test's first line: `keeps state`), and whether
    /// the app has said its state waits to be kept (the next look at the window answers
    /// that a moment has passed).
    keeps: bool,
    settle: bool,
    /// The room an app's window has for a canvas that fills it (a test's `size W H` line
    /// changes it); how tall letters are just now, for saying how wide words are; and the
    /// program's own paper's size, while a canvas is what's drawn on.
    room: (u32, u32),
    copied: String,
    letters: i64,
    paper_aside: Option<(i64, i64)>,
    /// A program that's stepped through: where it's to stop, and what's done each time it
    /// has (a test's lines; `by_hand`: asked for at the keyboard when those run out), with
    /// the names of the program's files, for saying where it is.
    stepper: Option<Stepper>,
    script: std::collections::VecDeque<String>,
    by_hand: bool,
    file_names: Vec<String>,
    /// Look at everything there is to see at this many more lines (nothing may go wrong
    /// for the looking, and the program does what it does unlooked at), and how much was
    /// seen.
    look: u32,
    looked: u64,
}

impl Out {
    /// The app opened again, its files as it left them: what's done in it this time, less a
    /// first line that says how long it was closed for (`away N`: so many seconds; `away N
    /// restarted`: and Theos was started again in them).
    fn opened_after<'a, 'b>(&mut self, run: &'a [&'b str]) -> &'a [&'b str] {
        (self.waiting, self.closing_told, self.settle) = (None, false, false);
        self.clock_due.clear();
        self.opened = self.clock;
        let Some(n) = run.first().and_then(|l| l.strip_prefix("away ")) else { return run };
        let (n, again) = n.strip_suffix(" restarted").map_or((n, false), |n| (n, true));
        self.away += n.parse::<u64>().unwrap_or(0);
        if again {
            self.started_again = Some((self.clock, self.away));
        }
        &run[1..]
    }

    fn new(memory: usize) -> Out {
        Out { lines: Vec::new(), echo: false, dictating: false, until: None, asks: None, memory: live().saturating_add(memory as isize), lowest: usize::MAX, most: isize::MIN, frames: 0, paper: (640, 400), answers: Default::default(), files: Default::default(), byte_files: Default::default(), world: Default::default(), space: Default::default(), clock: 0, due: Default::default(), frame_due: Default::default(), shared: 0, opened: 0, away: 0, started_again: None, pictures: 0, clock_due: Vec::new(), waiting: None, closing_told: false, keeps: false, settle: false, room: (480, 320), copied: String::new(), letters: 16, paper_aside: None, stepper: None, script: Default::default(), by_hand: false, file_names: Vec::new(), look: 0, looked: 0 }
    }
    #[inline(never)]
    fn mark(&mut self) {
        let here = 0u8;
        self.lowest = self.lowest.min(std::hint::black_box(&here) as *const u8 as usize);
        self.most = self.most.max(live());
    }
}

impl Host for Out {
    fn show(&mut self, line: &str) {
        self.mark();
        if self.echo {
            println!("{}", line);
        } else {
            self.lines.push(line.to_string());
        }
    }
    fn carry_on(&mut self) -> bool {
        self.mark();
        if let Some(asks) = &mut self.asks {
            if *asks == 0 {
                return false;
            }
            *asks -= 1;
        }
        self.until.is_none_or(|t| Instant::now() < t)
    }
    fn room(&mut self, bytes: usize) -> bool {
        self.mark();
        live().saturating_add(bytes as isize) <= self.memory
    }
    /// A sub-language's function that a host does (`graphics`): there's no picture here, so
    /// what was asked for is written down as a line among what the program shows, and
    /// answered as a still, empty world would (no key held, the pointer at the corner,
    /// time going by a fiftieth of a second a frame, two hundred frames and then "stopped").
    fn ask(&mut self, question: &str) -> Result<String, String> {
        self.mark();
        match self.answers.pop_front() {
            Some(answer) => {
                self.show(&format!("[asked {:?}, answered {:?}]", question, answer));
                Ok(answer)
            }
            // (Run by hand: whoever's at the keyboard answers.)
            None if self.echo => {
                use std::io::Write;
                print!("{}{}", question, if question.is_empty() || question.ends_with(' ') { "" } else { " " });
                let _ = std::io::stdout().flush();
                let mut line = String::new();
                match std::io::stdin().read_line(&mut line) {
                    Ok(n) if n > 0 => Ok(line.trim_end_matches(['\n', '\r']).to_string()),
                    _ => Err(String::from("the program asked something, and there's nobody here to answer")),
                }
            }
            None => Err(String::from("the program asked something, and there's nobody here to answer")),
        }
    }
    /// An app's window: written down as it is, among what the program shows; what the
    /// person does next is the next line of the `.in` file (`press Add one`, `type Name:
    /// Ann`, `tick Paid`, `close`), and with no line left the window is closed.
    fn keeps_state(&mut self) -> bool {
        self.keeps
    }

    fn state_waits(&mut self) {
        self.settle = true;
    }

    fn window(&mut self, title: &str, size: (u32, u32), inside: &[Widget]) -> Result<Event, String> {
        // (The moment after which what the app remembers is kept: here, at once.)
        if core::mem::take(&mut self.settle) {
            self.show("[a moment passes]");
            return Ok(Event::Settled);
        }
        self.mark();
        self.show(&format!("[window {:?} {} by {}]", title, size.0, size.1));
        fn write(out: &mut Out, things: &[Widget], level: usize) {
            let pad = "    ".repeat(level);
            for t in things {
                match t {
                    Widget::Column(inside) | Widget::Row(inside) => {
                        out.show(&format!("{}{}", pad, if matches!(t, Widget::Column(_)) { "column" } else { "row" }));
                        write(out, inside, level + 1);
                    }
                    Widget::Label(words) => out.show(&format!("{}label {:?}", pad, words.as_str())),
                    Widget::Button(words, _) => out.show(&format!("{}button {:?}", pad, words.as_str())),
                    Widget::Field(words, now, _, 1) => out.show(&format!("{}field {:?}: {:?}", pad, words.as_str(), now.as_str())),
                    Widget::Field(words, now, _, lines) => out.show(&format!("{}field {:?} ({} lines): {:?}", pad, words.as_str(), lines, now.as_str())),
                    Widget::Slider(words, least, most, now, whole, _) => out.show(&format!("{}slider {:?} from {} to {}{}: {}", pad, words.as_str(), least, most, if *whole { " (whole numbers)" } else { "" }, now)),
                    Widget::Tick(words, on, _) => out.show(&format!("{}tick {:?}: {}", pad, words.as_str(), if *on { "ticked" } else { "not ticked" })),
                    Widget::Space => out.show(&format!("{}space", pad)),
                    Widget::Pick(words, chosen, _) => {
                        out.show(&format!("{}pick (picked: {})", pad, if *chosen == 0 { String::from("none") } else { chosen.to_string() }));
                        for (k, w) in words.iter().enumerate() {
                            out.show(&format!("{}    {} {:?}", pad, if k as i64 + 1 == *chosen { ">" } else { " " }, w.as_str()));
                        }
                    }
                    Widget::Every(seconds, _) => out.show(&format!("{}every {} seconds", pad, seconds)),
                    Widget::Keys(_) => out.show(&format!("{}keys are heard", pad)),
                    Widget::Opened(_) => out.show(&format!("{}opening it at one of its things is heard", pad)),
                    Widget::Closing(_) => out.show(&format!("{}its closing is heard", pad)),
                    Widget::Canvas(wide, tall, picture, held) => out.show(&format!(
                        "{}canvas {} by {} (picture {}){}{}{}{}{}",
                        pad,
                        wide,
                        tall,
                        picture,
                        if held.fills { ", fills the window" } else { "" },
                        if held.pressed.is_some() { ", can be pressed" } else { "" },
                        if held.dragged.is_some() { ", follows the pointer held down" } else { "" },
                        if held.released.is_some() { ", is told when it's let go" } else { "" },
                        if held.scrolled.is_some() { ", is told of the wheel" } else { "" }
                    )),
                    Widget::Window(title, size, inside, ..) => {
                        out.show(&format!("{}window {:?} {} by {}", pad, title.as_str(), size.0, size.1));
                        write(out, inside, level + 1);
                    }
                    Widget::Dialog(title, inside) => {
                        out.show(&format!("{}dialog {:?}", pad, title.as_str()));
                        write(out, inside, level + 1);
                    }
                    Widget::Menu(name, items) => {
                        out.show(&format!("{}menu {:?}", pad, name.as_str()));
                        write(out, items, level + 1);
                    }
                }
            }
        }
        write(self, inside, 1);
        self.pictures = 0;
        // Everything that can be used, in the order it's on the screen. (With a dialog up,
        // only what's in the dialog; the clock goes on all the same.)
        fn usable<'a>(things: &'a [Widget], out: &mut Vec<&'a Widget>) {
            for t in things {
                match t {
                    Widget::Column(inside) | Widget::Row(inside) | Widget::Menu(_, inside) | Widget::Dialog(_, inside) => usable(inside, out),
                    // (Another window: itself, to be closed, and what's in it.)
                    Widget::Window(_, _, inside, ..) => {
                        out.push(t);
                        usable(inside, out);
                    }
                    Widget::Button(..) | Widget::Field(..) | Widget::Tick(..) | Widget::Pick(..) | Widget::Canvas(..) | Widget::Every(..) | Widget::Slider(..) | Widget::Keys(..) | Widget::Opened(..) | Widget::Closing(..) => out.push(t),
                    _ => {}
                }
            }
        }
        fn dialog(things: &[Widget]) -> Option<&[Widget]> {
            things.iter().find_map(|t| match t {
                Widget::Dialog(_, inside) => Some(&inside[..]),
                Widget::Column(inside) | Widget::Row(inside) => dialog(inside),
                _ => None,
            })
        }
        let mut everything = Vec::new();
        usable(inside, &mut everything);
        let mut all = Vec::new();
        usable(dialog(inside).unwrap_or(inside), &mut all);
        // The clocks: each `every` in the order they come, due so long after it was first
        // seen or last came round.
        let clocks: Vec<(f64, u32)> = everything.iter().filter_map(|t| if let Widget::Every(s, id) = t { Some((*s, *id)) } else { None }).collect();
        self.clock_due.resize(clocks.len(), None);
        for (k, (seconds, _)) in clocks.iter().enumerate() {
            if self.clock_due[k].is_none() {
                self.clock_due[k] = Some(self.clock + (seconds * 1e6) as u64);
            }
        }
        // (`wait 2.5` in the test's lines: time goes by, and whatever comes round in it
        // is done, the soonest first; the line is used up when the time is.)
        if self.waiting.is_none() {
            if let Some(seconds) = self.answers.front().and_then(|l| l.strip_prefix("wait ")).and_then(|s| s.trim().parse::<f64>().ok()) {
                let line = self.answers.pop_front().unwrap_or_default();
                self.show(&format!("[{}]", line));
                self.waiting = Some(self.clock + (seconds.clamp(0.0, 1e6) * 1e6) as u64);
            }
        }
        if let Some(until) = self.waiting {
            let soonest = clocks.iter().enumerate().filter_map(|(k, c)| self.clock_due[k].map(|due| (due, k, c))).min_by_key(|d| d.0);
            match soonest {
                Some((due, k, (seconds, id))) if due <= until => {
                    self.clock = self.clock.max(due);
                    self.clock_due[k] = Some(due + (seconds * 1e6).max(1.0) as u64);
                    self.show(&format!("[the clock comes round: every {} seconds]", seconds));
                    return Ok(Event::Tick(*id));
                }
                _ => {
                    self.clock = self.clock.max(until);
                    self.waiting = None;
                }
            }
        }
        // (Closed, by the script or at its end: an app that says what closing does is
        // told first, and closed the time after.)
        if self.answers.front().is_none_or(|l| l == "close") && !self.closing_told {
            if let Some(id) = everything.iter().find_map(|t| if let Widget::Closing(id) = t { Some(*id) } else { None }) {
                self.closing_told = true;
                self.show("[closing]");
                return Ok(Event::Closing(id));
            }
        }
        let Some(line) = self.answers.pop_front() else {
            self.show("[closed]");
            return Ok(Event::Closed);
        };
        self.show(&format!("[{}]", line));
        if line.starts_with("wait ") {
            // (Two waits in a row: the next time round takes it.)
            self.answers.push_front(line);
            return self.window(title, size, inside);
        }
        let (what, rest) = line.split_once(' ').unwrap_or((line.as_str(), ""));
        // (The nth with those words, if the line ends ` #n`: buttons in a list are alike.)
        let (rest, nth) = match rest.rsplit_once(" #") {
            Some((r, n)) if n.parse::<usize>().is_ok() => (r, n.parse::<usize>().unwrap_or(1)),
            _ => (rest, 1),
        };
        let found = match what {
            "press" => all.iter().filter(|t| matches!(t, Widget::Button(w, _) if w.as_str() == rest)).nth(nth - 1).map(|t| match t {
                Widget::Button(_, id) => Event::Pressed(*id),
                _ => Event::Closed,
            }),
            "type" => {
                let (words, typed) = rest.split_once(": ").unwrap_or((rest, ""));
                // (`\n` in what's typed: a new line, for a field of several lines.)
                all.iter().filter(|t| matches!(t, Widget::Field(w, ..) if w.as_str() == words)).nth(nth - 1).map(|t| match t {
                    Widget::Field(_, _, id, lines) => Event::Typed(*id, if *lines > 1 { typed.replace("\\n", "\n") } else { typed.to_string() }),
                    _ => Event::Closed,
                })
            }
            // `slide Speed: 7.5`: a slider's knob put there.
            "slide" => {
                let (words, to) = rest.split_once(": ").unwrap_or((rest, ""));
                to.trim().parse::<f64>().ok().and_then(|to| {
                    all.iter().filter(|t| matches!(t, Widget::Slider(w, ..) if w.as_str() == words)).nth(nth - 1).map(|t| match t {
                        Widget::Slider(.., id) => Event::Slid(*id, to),
                        _ => Event::Closed,
                    })
                })
            }
            // `shut Help`: one of the app's other windows closed.
            "shut" => all.iter().filter(|t| matches!(t, Widget::Window(w, ..) if w.as_str() == rest)).nth(nth - 1).map(|t| match t {
                Widget::Window(_, _, _, id, _) => Event::Shut(*id),
                _ => Event::Closed,
            }),
            "tick" => all.iter().filter(|t| matches!(t, Widget::Tick(w, _, _) if w.as_str() == rest)).nth(nth - 1).map(|t| match t {
                Widget::Tick(_, on, id) => Event::Ticked(*id, !*on),
                _ => Event::Closed,
            }),
            // `choose 2`: the second of a list's words (` #2`: of the second list).
            "choose" => rest.trim().parse::<i64>().ok().and_then(|which| {
                all.iter().filter(|t| matches!(t, Widget::Pick(..))).nth(nth - 1).map(|t| match t {
                    Widget::Pick(_, _, id) => Event::Picked(*id, which),
                    _ => Event::Closed,
                })
            }),
            // `at 10 20`: a canvas pressed there; `drag 30 40`: the pointer moved there with
            // the button down; `release 30 40`: the button let go there.
            "at" | "drag" | "release" => {
                let mut numbers = rest.split_whitespace().filter_map(|n| n.parse::<f64>().ok());
                let which = |held: &bravo::ui::Held| match what {
                    "at" => held.pressed,
                    "drag" => held.dragged,
                    _ => held.released,
                };
                match (numbers.next(), numbers.next()) {
                    (Some(x), Some(y)) => all.iter().filter_map(|t| if let Widget::Canvas(_, _, _, held) = t { which(held) } else { None }).nth(nth - 1).map(|id| Event::PressedAt(id, x, y)),
                    _ => None,
                }
            }
            // `wheel 10 20 3`: the wheel turned three steps down the page with the pointer
            // there over a canvas (`-3`: up).
            "wheel" => {
                let mut numbers = rest.split_whitespace().filter_map(|n| n.parse::<f64>().ok());
                match (numbers.next(), numbers.next(), numbers.next()) {
                    (Some(x), Some(y), Some(steps)) => all.iter().filter_map(|t| if let Widget::Canvas(_, _, _, held) = t { held.scrolled } else { None }).nth(nth - 1).map(|id| Event::Scrolled(id, x, y, steps as i64)),
                    _ => None,
                }
            }
            // `open 3`: Theos opens the app at the third of its things (as the Applications
            // menu's search does).
            "open" => rest.trim().parse::<i64>().ok().and_then(|place| everything.iter().find_map(|t| if let Widget::Opened(id) = t { Some(Event::Opened(*id, place)) } else { None })),
            // `key 7`, `key enter`: a key pressed in the window, heard if it says what keys do.
            "key" => all.iter().find_map(|t| if let Widget::Keys(id) = t { Some(Event::Key(*id, rest.to_string())) } else { None }),
            // `size 300 400`: the room a canvas that fills the window has from now on.
            "size" => {
                let mut numbers = rest.split_whitespace().filter_map(|n| n.parse::<u32>().ok());
                match (numbers.next(), numbers.next()) {
                    (Some(w), Some(h)) => {
                        self.room = (w, h);
                        Some(Event::Sized)
                    }
                    _ => None,
                }
            }
            "close" => Some(Event::Closed),
            _ => None,
        };
        found.ok_or_else(|| format!("the test asked to `{}`, and there's no such thing in the window", line))
    }
    fn canvas(&mut self, wide: u32, tall: u32) -> Result<u32, String> {
        self.pictures += 1;
        self.show(&format!("[canvas {}: {} by {}]", self.pictures, wide, tall));
        // (What's drawn goes on the canvas meanwhile: it's the paper, as far as the
        // program can tell.)
        self.paper_aside = Some(core::mem::replace(&mut self.paper, (wide as i64, tall as i64)));
        Ok(self.pictures)
    }
    fn canvas_done(&mut self) {
        self.show("[canvas done]");
        if let Some(paper) = self.paper_aside.take() {
            self.paper = paper;
        }
    }
    fn canvas_room(&mut self) -> (u32, u32) {
        self.room
    }
    /// (What's copied is written down, and is what `copied` gives until something else is.)
    fn copy(&mut self, words: &str) {
        self.show(&format!("[copy {:?}]", words));
        self.copied = words.to_string();
    }
    fn copied(&mut self) -> String {
        self.copied.clone()
    }
    fn kit(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        self.mark();
        // A game's world. There's nothing to draw on here, so `draw` writes down what there
        // is to see: each thing's kind, where it is (to a tenth of a dot) and how it's turned.
        if kit == "game" || kit == "game3d" {
            use bravotest::game::{space::Space, Form, Outline};
            let tenth = |v: f64| {
                let r = (v * 10.0).round() / 10.0;
                if r == 0.0 { 0.0 } else { r }
            };
            if function != "draw" {
                return if kit == "game" { bravo::play::flat(&mut self.world, function, args) } else { bravo::play::space(&mut self.space, function, args) };
            }
            if kit == "game" {
                let (w, h) = (self.paper.0 as f64, self.paper.1 as f64);
                let draws = self.world.draws(w, h);
                self.show(&format!("[game draw: {} to see]", draws.len()));
                for d in draws {
                    let kind = self.world.thing(d.id).map(|t| t.kind.clone()).unwrap_or_default();
                    let caption = if d.caption.is_empty() { String::new() } else { format!(" {:?}", d.caption) };
                    // (And the picture shown on it, if it has one.)
                    let caption = if d.picture.is_empty() { caption } else { format!("{} picture {:?}", caption, d.picture) };
                    let line = match d.outline {
                        Outline::Line(from, to) => format!("    line from ({}, {}) to ({}, {})", tenth(from[0]), tenth(from[1]), tenth(to[0]), tenth(to[1])),
                        // (A hinge's mark: no thing of its own.)
                        Outline::Round(at, _, _) if d.id == 0 => format!("    hinge at ({}, {})", tenth(at[0]), tenth(at[1])),
                        Outline::Round(at, r, turned) => format!("    ball {:?} at ({}, {}) radius {} turned {} #{:06x}{}", kind, tenth(at[0]), tenth(at[1]), tenth(r), tenth(turned), d.colour, caption),
                        Outline::Corners(c) => {
                            let (wide, tall) = (((c[1][0] - c[0][0]).powi(2) + (c[1][1] - c[0][1]).powi(2)).sqrt(), ((c[2][0] - c[1][0]).powi(2) + (c[2][1] - c[1][1]).powi(2)).sqrt());
                            let turned = (c[1][1] - c[0][1]).atan2(c[1][0] - c[0][0]).to_degrees();
                            format!("    block {:?} at ({}, {}) {} by {} turned {} #{:06x}{}", kind, tenth(d.middle[0]), tenth(d.middle[1]), tenth(wide), tenth(tall), tenth(turned), d.colour, caption)
                        }
                    };
                    self.show(&line);
                }
            } else {
                let space: &Space = &self.space;
                let (eye, at) = space.view();
                let mut lines = vec![format!("[game3d draw: {} to see, from ({}, {}, {}) towards ({}, {}, {})]", space.draws().len(), tenth(eye[0]), tenth(eye[1]), tenth(eye[2]), tenth(at[0]), tenth(at[1]), tenth(at[2]))];
                for d in space.draws() {
                    let kind = space.thing(d.id).map(|t| t.kind.clone()).unwrap_or_default();
                    let what = match d.form {
                        Form::Ball { radius } => format!("ball {:?} radius {}", kind, tenth(radius)),
                        Form::Solid { wide, deep, tall } => format!("block {:?} {} by {} by {}", kind, tenth(wide), tenth(deep), tenth(tall)),
                        Form::Block { wide, tall } => format!("block {:?} {} by {}", kind, tenth(wide), tenth(tall)),
                    };
                    lines.push(format!("    {} at ({}, {}, {}) #{:06x}", what, tenth(d.at[0]), tenth(d.at[1]), tenth(d.at[2]), d.colour));
                }
                for l in lines {
                    self.show(&l);
                }
            }
            return Ok(Value::Nothing);
        }
        // Kept things and files: in memory here, and what's written shown as it's written.
        // (The names are files' names by now: Bravo has looked them over.)
        if kit == "store" {
            let text = |k: usize| match args.get(k) {
                Some(Value::Text(t)) => t.to_string(),
                _ => String::new(),
            };
            let name = text(0);
            return Ok(match function {
                "write_file" => {
                    self.show(&format!("[store write_file {:?}]", name));
                    for line in text(1).lines() {
                        self.show(&format!("    | {}", line));
                    }
                    self.files.insert(name, text(1));
                    Value::Nothing
                }
                "read_file" => self.files.get(&name).map_or(Value::Nothing, |t| Value::Text(bravo::share::Counted::new(t.clone()))),
                "forget" => {
                    // (An app's state set aside is said: no program can forget that file.)
                    if name == bravo::keep::STATE_FILE {
                        self.show(&format!("[store forget {:?}]", name));
                    }
                    self.files.remove(&name);
                    Value::Nothing
                }
                // (Past the program's folder there are always the same few files here: two
                // photos, a film, a sound, a PDF of a web page and a list.)
                "files_of" => {
                    let names: &[&str] = match name.as_str() {
                        "pictures" => &["Apple pie.jpg", "Sunday roast.jpg"],
                        "films" => &["Rolling the pastry.mp4"],
                        "sounds" => &["Grandma tells it.wav"],
                        "documents" => &["Apple pie from the web.pdf", "Shopping list.txt"],
                        "pdfs" => &["Apple pie from the web.pdf"],
                        _ => return Err(format!("`files_of` knows \"pictures\", \"films\", \"sounds\", \"documents\" and \"pdfs\", not `{}`", name)),
                    };
                    Value::List(bravo::share::Counted::new(Items(names.iter().map(|n| Value::Text(bravo::share::Counted::new(n.to_string()))).collect())))
                }
                "open_file" => {
                    self.show(&format!("[store open_file {:?}]", name));
                    Value::Truth(!name.starts_with("missing"))
                }
                "pdf_words" => {
                    if name.ends_with(".pdf") && !name.starts_with("missing") {
                        Value::Text(bravo::share::Counted::new(WEB_PAGE.concat()))
                    } else {
                        Value::Nothing
                    }
                }
                _ => Value::List(bravo::share::Counted::new(Items(self.files.keys().map(|k| Value::Text(bravo::share::Counted::new(k.clone()))).collect()))),
            });
        }
        // The computer itself: files as bytes are kept with the others (a file written as
        // words reads back as those words' bytes); and what the computer says of itself
        // is always the same here: four cores, four thousand million bytes of memory with
        // three free, a battery at 87 in the hundred.
        if kit == "machine" {
            let name = match args.first() {
                Some(Value::Text(t)) => t.to_string(),
                _ => String::new(),
            };
            return match function {
                "write_bytes" => {
                    let bytes = bravo::kit::bytes_in(args.get(1))?;
                    self.show(&format!("[machine write_bytes {:?}: {} bytes]", name, bytes.len()));
                    self.byte_files.insert(name, bytes);
                    Ok(Value::Nothing)
                }
                "read_bytes" => Ok(match (self.byte_files.get(&name), self.files.get(&name)) {
                    (Some(bytes), _) => bravo::kit::bytes_out(bytes),
                    (None, Some(words)) => bravo::kit::bytes_out(words.as_bytes()),
                    (None, None) => Value::Nothing,
                }),
                "cores" => Ok(Value::Whole(4)),
                "memory" => Ok(Value::Whole(4_000_000_000)),
                "memory_free" => Ok(Value::Whole(3_000_000_000)),
                "battery" => Ok(Value::Whole(87)),
                _ => Err(format!("Bravo itself went wrong here (`machine` has no `{}` for whoever runs the program)", function)),
            };
        }
        // The clock: always the same moment here (a Monday afternoon), on a 12-hour clock,
        // in a town where the sun rose at 7:59 and sets at 4:31 under a waxing moon. (An
        // alarm rung and an app said to be busy are written down, below.)
        if kit == "time" && !matches!(function, "wait" | "sound_alarm" | "busy") {
            // (Once a test has let time pass between two openings, `away`, the clock moves:
            // by that, and by what goes by in the app.)
            let at = 15 * 3600 + 4 * 60 + 5 + if self.away > 0 { self.away + self.clock / 1_000_000 } else { 0 };
            return Ok(match function {
                "year" => Value::Whole(2026),
                "month" => Value::Whole(12),
                "day" => Value::Whole(14 + (at / 86_400) as i64),
                "hour" => Value::Whole((at / 3600 % 24) as i64),
                "minute" => Value::Whole((at / 60 % 60) as i64),
                "second" => Value::Whole((at % 60) as i64),
                // (Theos had been running for a thousand seconds; or, started again since,
                // for twenty when the app was opened.)
                "uptime" => Value::Number(match self.started_again {
                    Some((at, away)) => 20.0 + (self.away - away) as f64 + (self.clock - at) as f64 / 1e6,
                    None => 1000.0 + self.away as f64 + self.clock as f64 / 1e6,
                }),
                "hours24" => Value::Truth(false),
                "sunrise" => Value::Whole(7 * 60 + 59),
                "sunset" => Value::Whole(16 * 60 + 31),
                "daylight" => Value::Whole(8 * 60 + 32),
                "moon" => Value::Text(bravo::share::Counted::new(String::from("Waxing crescent"))),
                "moon_lit" => Value::Whole(24),
                // (A few days with a holiday, the moon's changes on four days of every
                // month, and the same sun and moon in words every day.)
                "holiday_on" | "moon_change_on" | "sun_on" | "moon_on" => {
                    let w = |k: usize| if let Some(Value::Whole(w)) = args.get(k) { *w } else { 0 };
                    let text = |t: &str| Value::Text(bravo::share::Counted::new(String::from(t)));
                    match function {
                        "holiday_on" => text(match (w(1), w(2)) {
                            (1, 1) => "New Year's Day",
                            (12, 24) => "Christmas Eve",
                            (12, 25) => "Christmas Day",
                            _ => "",
                        }),
                        "moon_change_on" => Value::Whole(match w(2) {
                            9 => 0,
                            17 => 1,
                            24 => 2,
                            1 => 3,
                            _ => -1,
                        }),
                        "sun_on" => text("Sunrise 7:59 AM, sunset 4:31 PM"),
                        _ => text("Waxing crescent moon, 24% lit"),
                    }
                }
                _ => Value::Text(bravo::share::Counted::new(bravo::kit::weekday(2026, 12, 14).to_string())),
            });
        }
        let said: Vec<String> = args
            .iter()
            .map(|a| match a {
                Value::Whole(w) => w.to_string(),
                Value::Number(n) => format!("{}", (n * 1000.0).round() / 1000.0),
                Value::Truth(b) => b.to_string(),
                Value::Text(t) => format!("{:?}", t.as_str()),
                Value::Colour(c) => format!("#{:06x}", c),
                _ => String::from("?"),
            })
            .collect();
        self.show(&format!("[{} {}({})]", kit, function, said.join(", ")));
        Ok(match (function, args) {
            ("paper", [Value::Whole(w), Value::Whole(h)]) => {
                if *w < 1 || *h < 1 || *w > 4000 || *h > 4000 {
                    return Err(format!("a paper {} by {} was asked for (it can be from 1 to 4,000 each way)", w, h));
                }
                self.paper = (*w, *h);
                Value::Nothing
            }
            ("letters", [Value::Whole(tall)]) => {
                self.letters = (*tall).clamp(6, 400);
                Value::Nothing
            }
            // (There are no letters to measure here: each is taken to be half as wide as
            // it's tall.)
            ("written_wide", [Value::Text(words)]) => Value::Number(words.chars().count() as f64 * self.letters as f64 * 0.5),
            ("room_wide", _) => Value::Whole(self.room.0 as i64),
            ("room_tall", _) => Value::Whole(self.room.1 as i64),
            ("paper_wide", _) => Value::Whole(self.paper.0),
            ("paper_tall", _) => Value::Whole(self.paper.1),
            ("colour", [Value::Whole(r), Value::Whole(g), Value::Whole(b)]) => Value::Colour(((*r).clamp(0, 255) as u32) << 16 | ((*g).clamp(0, 255) as u32) << 8 | (*b).clamp(0, 255) as u32),
            ("seconds", _) => Value::Number((self.clock - self.opened) as f64 / 1e6),
            ("wait", [Value::Number(s)]) => {
                self.clock += (s.clamp(0.0, 1e9) * 1e6) as u64;
                Value::Nothing
            }
            // (Every picture here is 64 by 48, but one whose name begins "missing".)
            ("picture_wide" | "picture_tall", [Value::Text(name)]) => Value::Whole(if name.starts_with("missing") { 0 } else if function == "picture_wide" { 64 } else { 48 }),
            ("picture_filling", [Value::Text(name), ..]) => Value::Truth(!name.starts_with("missing")),
            ("picture" | "picture_sized", [Value::Text(name), ..]) if name.starts_with("missing") => return Err(format!("there's no picture called `{}` in the program's folder or beside the program", name)),
            ("key" | "pointer_down" | "sounding" | "saying", _) => Value::Truth(false),
            ("can_dictate", _) => Value::Truth(true),
            ("dictating", _) => Value::Truth(self.dictating),
            ("dictate" | "stop_dictating", _) => {
                self.dictating = function == "dictate";
                Value::Nothing
            }
            ("pointer_x" | "pointer_y", _) => Value::Number(0.0),
            ("next_frame", _) => {
                self.frames += 1;
                self.clock += 20_000;
                if self.frames > 200 {
                    return Err(String::from("stopped"));
                }
                Value::Nothing
            }
            _ => Value::Nothing,
        })
    }
    /// One task of several comes to a word that waits: it's told "not yet" until the
    /// pretend clock (which `idle` moves on when every task is waiting) says so.
    fn kit_soon(&mut self, task: u32, again: bool, kit: &str, function: &str, args: &[Value]) -> Result<Option<Value>, String> {
        self.mark();
        match (function, args) {
            ("wait", [Value::Number(s)]) => {
                if !again {
                    self.show(&format!("[time wait({})]", (s * 1000.0).round() / 1000.0));
                    self.due.insert(task, self.clock + (s.clamp(0.0, 1e9) * 1e6) as u64);
                    return Ok(None);
                }
                if self.due.get(&task).is_none_or(|due| *due <= self.clock) {
                    self.due.remove(&task);
                    return Ok(Some(Value::Nothing));
                }
                Ok(None)
            }
            ("next_frame", _) => {
                if !again {
                    self.show("[graphics next_frame()]");
                    self.frame_due.insert(task, self.frames + 1);
                    return Ok(None);
                }
                if self.frame_due.get(&task).is_none_or(|due| *due <= self.frames) {
                    self.frame_due.remove(&task);
                    return Ok(Some(Value::Nothing));
                }
                Ok(None)
            }
            _ => self.kit(kit, function, args).map(Some),
        }
    }
    fn shared(&mut self, _things: usize, _cores: usize) {
        self.shared += 1;
    }
    /// Every task is waiting: the pretend clock goes on to the next thing any of them is
    /// waiting for (the next frame, or the soonest wait's end).
    fn idle(&mut self) -> bool {
        self.mark();
        let frame = if self.frame_due.is_empty() { u64::MAX } else { (self.frames as u64 + 1) * 20_000 };
        let wait = self.due.values().min().copied().unwrap_or(u64::MAX);
        if frame == u64::MAX && wait == u64::MAX {
            return false;
        }
        if frame <= wait {
            self.frames += 1;
            if self.frames > 200 {
                return false;
            }
        }
        self.clock = self.clock.max(frame.min(wait));
        self.carry_on()
    }
    /// A program that's stepped through has come to a line.
    fn line(&mut self, at: &Line) -> Result<(), String> {
        self.mark();
        if self.look > 0 {
            self.look -= 1;
            let calls = at.calls();
            let mut seen = at.values().len() + calls.len();
            for up in 1..calls.len() as u32 {
                seen += at.values_of(up).len();
            }
            self.looked += seen as u64;
        }
        let Some(stepper) = &mut self.stepper else { return Ok(()) };
        if !stepper.stops(at) {
            return Ok(());
        }
        let file = |line: u32| self.file_names.get(bravo::file_of(line)).filter(|_| bravo::file_of(line) > 0).map(|f| format!("{}.bravo", f));
        let calls = at.calls();
        let mut said = format!("[at {} in {}", place(&file(at.line), bravo::line_of(at.line)), calls.first().map_or("?", |c| c.0.as_str()));
        if at.task != 1 {
            let _ = write!(said, ", task {}", at.task);
        }
        said.push(']');
        let mut say = |lines: &mut Vec<String>, line: String| {
            if self.echo {
                println!("{}", line);
            } else {
                lines.push(line);
            }
        };
        say(&mut self.lines, said);
        loop {
            let next = match self.script.pop_front() {
                Some(line) => line,
                None if self.by_hand => {
                    let mut line = String::new();
                    if std::io::stdin().read_line(&mut line).unwrap_or(0) == 0 {
                        return Err(String::from("stopped"));
                    }
                    line
                }
                // (Nothing more to do: it goes on to its end.)
                None => {
                    stepper.set_marks(&[]);
                    stepper.go(Go::On);
                    return Ok(());
                }
            };
            let words: Vec<&str> = next.split_whitespace().collect();
            let values = |lines: &mut Vec<String>, values: Vec<(String, String)>, say: &mut dyn FnMut(&mut Vec<String>, String)| {
                if values.is_empty() {
                    say(lines, String::from("    (no names here yet)"));
                }
                for (name, holds) in values {
                    say(lines, format!("    {} = {}", name, holds));
                }
            };
            match words[..] {
                [] => {}
                ["step"] => stepper.go(Go::Over),
                ["into"] => stepper.go(Go::Into),
                ["out"] => stepper.go(Go::Out),
                ["go"] => stepper.go(Go::On),
                ["stop"] => return Err(String::from("stopped")),
                ["see"] => values(&mut self.lines, at.values(), &mut say),
                ["see", up] => values(&mut self.lines, at.values_of(up.parse().unwrap_or(0)), &mut say),
                ["calls"] => {
                    for (name, line) in &calls {
                        say(&mut self.lines, format!("    {}, {}", name, place(&file(*line), bravo::line_of(*line))));
                    }
                }
                ["mark", line] | ["mark", _, line] => {
                    // (`mark 7`: the program's own line; `mark shapes 7`: a file it uses.)
                    let in_file = if words.len() == 3 { self.file_names.iter().position(|f| f == words[1]).unwrap_or(0) as u32 } else { 0 };
                    let line: u32 = line.parse().unwrap_or(0);
                    let now = stepper.mark((in_file << bravo::LINE_BITS) | line);
                    say(&mut self.lines, format!("    (line {} {})", line, if now { "is marked" } else { "isn't marked any more" }));
                }
                _ => say(&mut self.lines, format!("    (`{}`: step, into, out, go, stop, see, see N, calls, mark LINE)", next.trim())),
            }
            if matches!(words[..], ["step"] | ["into"] | ["out"] | ["go"]) {
                return Ok(());
            }
        }
    }
}

/// The folder of the program named on the command line (`run FILE`, `check FILE`).
static BESIDE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
static NAMED: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Where a program's other files are: beside the program named on the command line; for the
/// tests, `tests/used` (`use "shapes"` in a test is `tests/used/shapes.bravo`).
fn used() -> PathBuf {
    BESIDE.get().cloned().unwrap_or_else(|| crate::host_parts::home().join("tests/used"))
}

/// A program's text made ready to run, its other files looked for in `folder`.
fn compiled(source: &str, folder: &Path) -> Result<bravo::code::Code, Vec<Problem>> {
    compiled_for(source, folder, false)
}

/// The same, and `stepping`: made to be stepped through a line at a time.
fn compiled_for(source: &str, folder: &Path, stepping: bool) -> Result<bravo::code::Code, Vec<Problem>> {
    // (The program's own name, when it's one named on the command line: a file it uses
    // may use it back.)
    compiled_as(source, &NAMED.get().cloned().unwrap_or_default(), folder, stepping)
}

/// A file a program uses: the one beside it; or, for one of Theos's own programs that isn't a
/// part of the kernel, among the kernel's parts, which Theos carries for them as well: the
/// Clock uses `alarms`, the PDF reader `unpacking`.
fn beside(folder: &Path, name: &str) -> std::io::Result<String> {
    let file = format!("{}.bravo", name);
    crate::seen::text(folder.join(&file)).or_else(|e| {
        let theos = ["apps/bravo", "apps/docs/src", "pdf", "media"].iter().any(|f| folder.ends_with(f));
        if theos { crate::seen::text(crate::host_parts::home().join("../../src/parts").join(&file)) } else { Err(e) }
    })
}

/// The same for a program whose name is `own` (one of the kernel's parts, by its name: a
/// file it uses may use it back, as the listening part's second file does).
fn compiled_as(source: &str, own: &str, folder: &Path, stepping: bool) -> Result<bravo::code::Code, Vec<Problem>> {
    let own = if own.is_empty() { questioncheck::named(source).unwrap_or_default() } else { own.to_string() };
    let mut files: Vec<(String, String)> = Vec::new();
    let mut find = |name: &str| {
        let text = beside(folder, name).map_err(|_| format!("there's no `{}.bravo` beside the program", name))?;
        files.push((name.to_string(), text.clone()));
        Ok(text)
    };
    // (`BRAVO_ALONE=1`: as one of Theos's parts that stand alone is, for `ins`.)
    let mut code = if std::env::var_os("BRAVO_ALONE").is_some() { bravo::compile_alone(source, &own, &mut find) } else { bravo::compile_for(source, &own, &mut find, stepping) }?;
    // (`BRAVO_MADE_BY=bravo`: what runs is what the compiler in Bravo makes of it, as on Theos:
    // for seeing whether what programs do shows a mistake planted in that compiler.)
    if MADE_BY_BRAVO.load(Relaxed) || std::env::var("BRAVO_MADE_BY").is_ok_and(|by| by == "bravo") {
        let image = compilercheck::made_ready(source, &own, &files, stepping);
        return Ok(image.and_then(|bytes| bravo::image::from_bytes(&bytes, &mut |m| runnable(m)).ok_or_else(|| String::from("the image can't be read back"))).unwrap_or_else(|e| panic!("the compiler in Bravo: {}", e)));
    }
    // Machine code for it, where this computer can run some (`BRAVO_NATIVE=0`: none).
    let mut machine: Option<Vec<u8>> = None;
    if std::env::var("BRAVO_NATIVE").map_or(true, |v| v != "0") {
        bravo::native::make(&mut code, &mut |bytes| {
            machine = Some(bytes.to_vec());
            runnable(bytes)
        });
        // (`BRAVO_MAP=FILE`: where each instruction's machine code is, for a profiler.)
        host_parts::map(&code, if own.is_empty() { "program" } else { &own });
    }
    // Kept as bytes and read back, as Theos keeps a program made ready for the next time
    // (`THROUGH_IMAGE`; `BRAVO_IMAGE=1`: every program so); the bytes the read-back program
    // makes must be the bytes again.
    if THROUGH_IMAGE.load(Relaxed) || std::env::var("BRAVO_IMAGE").is_ok_and(|v| v == "1") {
        let bytes = bravo::image::to_bytes(&code, machine.as_deref());
        let placed = std::cell::Cell::new(false);
        let again = bravo::image::from_bytes(&bytes, &mut |m| {
            placed.set(true);
            runnable(m)
        });
        match again {
            Some(again) => {
                if placed.get() && bravo::image::to_bytes(&again, machine.as_deref()) != bytes {
                    IMAGE_UNSTABLE.fetch_add(1, Relaxed);
                }
                code = again;
            }
            None => {
                IMAGE_UNSTABLE.fetch_add(1, Relaxed);
            }
        }
    }
    Ok(code)
}

/// Programs are made by the compiler in Bravo (`compiled_as`).
static MADE_BY_BRAVO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Programs are kept as bytes and read back before they run (`compiled_for`).
static THROUGH_IMAGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// How many programs' bytes didn't read back, or read back to other bytes.
static IMAGE_UNSTABLE: AtomicUsize = AtomicUsize::new(0);

/// Memory that may be run, for machine code (shared with acpitest).
mod runnable;
use runnable::runnable;

/// Where something is, as it's said: a line, with its file if that's not the program itself.
fn place(file: &Option<String>, line: u32) -> String {
    match file {
        Some(file) => format!("{}, line {}", file, line),
        None => format!("line {}", line),
    }
}

/// A program run: what it showed and how it stopped, or what the checker said.
fn outcome(source: &str, limits: Limits, out: &mut Out) -> Result<Option<Stopped>, Vec<Problem>> {
    // (One that's stepped through, or looked at as it goes, is made for that.)
    let code = if out.stepper.is_some() || out.look > 0 { compiled_for(source, &used(), true)? } else { compiled(source, &used())? };
    out.file_names = code.files.clone();
    Ok(bravo::run::run(&code, out, limits).err())
}

/// The same as the `.out` and `.problems` files have it (`answers`: what the program is
/// told when it asks, a line each time).
fn told(source: &str, lines: bool, answers: &str) -> String {
    told_on(source, lines, answers, true).0
}

/// The same, with work shared out over the cores or not; and how many pieces of work went
/// to them.
fn told_on(source: &str, lines: bool, answers: &str, share: bool) -> (String, u32) {
    told_how(source, lines, answers, Limits { share, ..Limits::default() })
}

fn told_how(source: &str, lines: bool, answers: &str, limits: Limits) -> (String, u32) {
    let mut out = Out::new(256 << 20);
    told_by(source, lines, answers, limits, &mut out)
}

/// The same for a program that's stepped through: stopped at its first line, and then
/// what the `steps` say, a line each (`step`, `into`, `out`, `go`, `stop`; `see`, `see N`
/// and `calls` to look; `mark LINE`), going on to its end when they run out. If the first
/// of them is `run`, it isn't stopped at its first line: it goes until a marked line.
/// (Lines of `mark` before that mark lines before it starts.)
fn told_stepped(source: &str, answers: &str, steps: &str) -> String {
    let mut out = Out::new(256 << 20);
    let mut stepper = Stepper::new(Go::Into);
    out.script = steps.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect();
    while let Some(first) = out.script.front() {
        match first.split_whitespace().collect::<Vec<_>>()[..] {
            ["mark", line] => {
                stepper.mark(line.parse().unwrap_or(0));
            }
            ["run"] => stepper.go(Go::On),
            _ => break,
        }
        out.script.pop_front();
    }
    out.stepper = Some(stepper);
    told_by(source, true, answers, Limits::default(), &mut out).0
}

/// An app run as its `.in` file says, told the short way: each thing done to it, and
/// after it the words the window has written that it hadn't the time before (an app that
/// draws itself writes everything again each time: only what's new says what happened).
/// What it copies and how it ends are told too.
fn told_app(source: &str, answers: &str, folder: &Path) -> String {
    let mut out = Out::new(256 << 20);
    let mut text = String::new();
    let stopped = match compiled(source, folder) {
        Err(problems) => {
            for p in problems {
                let _ = writeln!(text, "{}: {}", place(&p.file, p.line), p.message);
            }
            return text;
        }
        Ok(code) => {
            // (`open again` on a line of its own: closed, and opened with the files it left.)
            let mut said: Vec<&str> = answers.lines().collect();
            // (Files that are there before it's first opened: `file NAME`, then the file's
            // lines, each after "| ".)
            while let Some(name) = said.first().and_then(|l| l.strip_prefix("file ")) {
                let name = name.to_string();
                said.remove(0);
                let mut words = String::new();
                while let Some(l) = said.first().and_then(|l| l.strip_prefix("| ").or((*l == "|").then_some(""))) {
                    words.push_str(l);
                    words.push('\n');
                    said.remove(0);
                }
                out.files.insert(name, words);
            }
            let mut stopped = None;
            for (k, run) in said.split(|l| *l == "open again").enumerate() {
                let run = if k > 0 {
                    out.lines.push(String::from("[opened again]"));
                    out.opened_after(run)
                } else {
                    run
                };
                out.answers = run.iter().map(|l| l.to_string()).collect();
                out.until = Some(Instant::now() + patience());
                stopped = bravo::run::run(&code, &mut out, Limits::default()).err();
                if stopped.is_some() {
                    break;
                }
            }
            stopped
        }
    };
    let (mut before, mut now): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    // (A game's world drawn: each thing it showed is told as words written are, so that
    // only what's new or has changed is.)
    let mut world = false;
    for line in &out.lines {
        if world && line.starts_with("    ") {
            now.push(line.trim().to_string());
            continue;
        }
        world = line.starts_with("[game draw");
        if world {
            continue;
        }
        if let Some(rest) = line.strip_prefix("[graphics write(") {
            // (The words, without where they were written.)
            let words = rest.rsplitn(3, ", ").nth(2).unwrap_or(rest);
            now.push(words.to_string());
        } else if line.starts_with("[window ") {
            // (A description is over: what it wrote that the one before didn't.)
            // (Counted: a figure shown that's also a button's face is there once more.)
            let mut had = before.clone();
            for words in &now {
                match had.iter().position(|w| w == words) {
                    Some(k) => {
                        had.swap_remove(k);
                    }
                    None => {
                        let _ = writeln!(text, "    {}", words);
                    }
                }
            }
            before = core::mem::take(&mut now);
        } else if (line.starts_with('[') && !line.starts_with("[graphics ") && !line.starts_with("[canvas ") && !line.starts_with("[game ")) || line.starts_with("    | ") {
            // (And what's written in a file, a line at a time.)
            let _ = writeln!(text, "{}", line);
        }
    }
    if let Some(s) = stopped {
        let _ = writeln!(text, "(stopped at {}: {})", place(&s.file, s.line), s.message);
    }
    text
}

/// The same for a program that's looked at as it goes: everything there is to see, at
/// each of its first `look` lines. And how much was seen.
fn told_looked_at(source: &str, answers: &str, look: u32) -> (String, u64) {
    let mut out = Out::new(256 << 20);
    out.look = look;
    let told = told_by(source, true, answers, Limits::default(), &mut out).0;
    (told, out.looked)
}

fn told_by(source: &str, lines: bool, answers: &str, mut limits: Limits, out: &mut Out) -> (String, u32) {
    // A test's lines may begin by saying that apps' states are kept here (`keeps state`) and
    // by putting files in the program's folder (`file NAME`, then its lines, each after
    // `| `); and `open again` on a line of its own runs the program once more, with the
    // files as the run before left them: an app closed and opened again (also after a run
    // that stopped). After `keeps state` may come `gives up after N` (an app that was
    // opened as it was is stopped at N steps in one go with nothing done in it,
    // `Limits::trial`) and `closed after K asks` (the first run is stopped from outside,
    // as by its window being closed, the K-th time it asks whether to carry on).
    let mut said: Vec<&str> = answers.lines().collect();
    let mut closed_after = None;
    if said.first() == Some(&"keeps state") {
        out.keeps = true;
        said.remove(0);
        if let Some(n) = said.first().and_then(|l| l.strip_prefix("gives up after ")).and_then(|n| n.parse().ok()) {
            limits.trial = n;
            said.remove(0);
        }
        if let Some(k) = said.first().and_then(|l| l.strip_prefix("closed after ")).and_then(|l| l.strip_suffix(" asks")).and_then(|k| k.parse().ok()) {
            closed_after = Some(k);
            said.remove(0);
        }
    }
    while let Some(name) = said.first().and_then(|l| l.strip_prefix("file ")) {
        let name = name.to_string();
        said.remove(0);
        let mut words = String::new();
        while let Some(l) = said.first().and_then(|l| l.strip_prefix("| ").or((*l == "|").then_some(""))) {
            words.push_str(l);
            words.push('\n');
            said.remove(0);
        }
        out.files.insert(name, words);
    }
    let mut text = String::new();
    let mut shown = 0;
    for (k, run) in said.split(|l| *l == "open again").enumerate() {
        if k > 0 {
            out.lines.push(String::from("[opened again]"));
        }
        let run = if k > 0 { out.opened_after(run) } else { run };
        out.answers = run.iter().map(|l| l.to_string()).collect();
        out.until = Some(Instant::now() + patience());
        if out.keeps {
            out.asks = closed_after.take();
        }
        match outcome(source, limits, out) {
            Err(problems) => {
                for p in problems {
                    let _ = writeln!(text, "{}: {}", place(&p.file, p.line), p.message);
                }
                break;
            }
            Ok(stopped) => {
                for l in &out.lines[shown..] {
                    let _ = writeln!(text, "{}", l);
                }
                shown = out.lines.len();
                // (A stop ends that run; an app can be opened again after one.)
                match stopped {
                    Some(s) if lines => {
                        let _ = writeln!(text, "(stopped at {}: {})", place(&s.file, s.line), s.message);
                    }
                    Some(s) => {
                        let _ = writeln!(text, "(stopped: {})", s.message);
                    }
                    None => {}
                }
            }
        }
    }
    (text, out.shared)
}

// ---- keeping score ------------------------------------------------------------------------------

struct Score {
    checks: u32,
    bad: u32,
    bless: bool,
}

impl Score {
    fn check(&mut self, name: &str, ok: bool, detail: impl FnOnce() -> String) {
        self.checks += 1;
        if ok {
            seen::passed(name);
            println!("ok    {}", name);
        } else {
            self.bad += 1;
            println!("FAIL  {}", name);
            for l in detail().lines().take(40) {
                println!("        {}", l);
            }
        }
    }
    /// What happened held against a file (or written there, when blessing).
    fn held(&mut self, name: &str, got: &str, file: &Path) {
        if self.bless {
            std::fs::write(file, got).expect("writing an expected result");
            println!("wrote {}", file.display());
            return;
        }
        let want = crate::seen::text(file).unwrap_or_default();
        self.check(name, got == want, || differ(&want, got));
    }
}

/// Checks that needn't be made again: what a group of checks read and what came of it is
/// remembered, and the next time, if nothing it read has changed, what came of it is said
/// again without the work (23 December 2026's "checks rerun only for what changed"; built
/// 29 December). The whole suite is half an hour on a Raspberry Pi 5, most of it file
/// systems' volumes that a change to another part can't touch.
///
/// A group is remembered against: this tool itself (every byte of it: the checks' own Rust,
/// the references, Bravo's compiler and interpreter are all in it); every text file it read
/// while it ran, by what's in it (`seen::text`, which everything here reads text through:
/// the parts' sources and the files they use, expected results); the made-up volumes,
/// libraries and fonts it may read as bytes, by their names, sizes and dates (all of
/// them, for every group: they seldom change); and what the environment says to any name
/// this tool looks up (`PDFUI_ROUNDS` and the like). Only a group in which nothing failed
/// is remembered. `BRAVOTEST_FRESH=1`: nothing remembered is used (or kept).
mod seen {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, OnceLock};

    /// The text files read since a group began (each with what was in it, as a sum), and
    /// the checks that passed in it; None while no group is being noted.
    static READ: Mutex<Option<BTreeMap<PathBuf, u64>>> = Mutex::new(None);
    static PASSED: Mutex<Option<Vec<String>>> = Mutex::new(None);

    fn sum(bytes: &[u8], from: u64) -> u64 {
        // (FNV-1a, 64 bits.)
        bytes.iter().fold(from ^ 0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x0000_0100_0000_01b3))
    }

    /// A text file read, as `std::fs::read_to_string` reads it; noted for the group.
    pub fn text(path: impl AsRef<Path>) -> std::io::Result<String> {
        let read = std::fs::read_to_string(path.as_ref());
        if let Some(seen) = READ.lock().unwrap().as_mut() {
            let what = read.as_ref().map_or(0, |t| sum(t.as_bytes(), 1));
            seen.insert(path.as_ref().to_path_buf(), what);
        }
        read
    }

    pub fn passed(name: &str) {
        if let Some(names) = PASSED.lock().unwrap().as_mut() {
            names.push(String::from(name));
        }
    }

    /// Everything a group might read that isn't a text read through `text`, as one sum:
    /// this tool, what the environment says to the names it looks up, and the names, sizes
    /// and dates of the made-up volumes, libraries and fonts.
    fn around() -> u64 {
        static AROUND: OnceLock<u64> = OnceLock::new();
        *AROUND.get_or_init(|| {
            let tool = std::env::current_exe().ok().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
            let mut all = sum(&tool, 2);
            // (The names it looks up are in it as they're written: runs of capitals,
            // figures and `_`, which a name set in the environment is looked for in.)
            let mut runs: Vec<&[u8]> = Vec::new();
            let mut from = None;
            for (k, b) in tool.iter().enumerate() {
                let capital = b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_';
                match (capital, from) {
                    (true, None) => from = Some(k),
                    (false, Some(f)) => {
                        if k - f >= 4 {
                            runs.push(&tool[f..k]);
                        }
                        from = None;
                    }
                    _ => {}
                }
            }
            let mut said: Vec<(String, String)> = std::env::vars().filter(|(name, _)| name.len() >= 4 && runs.iter().any(|r| r.windows(name.len()).any(|w| w == name.as_bytes()))).collect();
            said.sort();
            for (name, value) in said {
                // (Whether to remember isn't something a group goes by.)
                if name != "BRAVOTEST_FRESH" {
                    all = sum(value.as_bytes(), sum(name.as_bytes(), all));
                }
            }
            // The files read as bytes: under ~/.cache/theos-*, the system's fonts, and this
            // project's fonts, samples and pictures.
            let mut trees: Vec<PathBuf> = vec![PathBuf::from("/usr/share/fonts")];
            for inside in ["fonts", "samples", "assets"] {
                trees.push(crate::host_parts::home().join("../..").join(inside));
            }
            if let Some(home) = std::env::var_os("HOME") {
                if let Ok(read) = std::fs::read_dir(Path::new(&home).join(".cache")) {
                    let mut caches: Vec<PathBuf> = read.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("theos-"))).collect();
                    caches.sort();
                    trees.extend(caches);
                }
            }
            for tree in trees {
                let mut todo = vec![tree];
                while let Some(folder) = todo.pop() {
                    let Ok(read) = std::fs::read_dir(&folder) else { continue };
                    let mut inside: Vec<PathBuf> = read.filter_map(|e| e.ok()).map(|e| e.path()).collect();
                    inside.sort();
                    for path in inside {
                        // (Through links: the caches may be kept on another drive.)
                        let Ok(about) = std::fs::metadata(&path) else { continue };
                        all = sum(path.to_string_lossy().as_bytes(), all);
                        if about.is_dir() {
                            todo.push(path);
                        } else {
                            let dated = about.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
                            all = sum(&about.len().to_le_bytes(), sum(&dated.to_le_bytes(), all));
                        }
                    }
                }
            }
            all
        })
    }

    fn kept(group: &str) -> PathBuf {
        crate::host_parts::home().join("target/remembered").join(format!("{}.txt", group.replace(|c: char| !c.is_ascii_alphanumeric(), "-")))
    }

    /// The checks that passed in a group the last time, if nothing it read has changed
    /// since.
    fn remembered(group: &str) -> Option<Vec<String>> {
        let said = std::fs::read_to_string(kept(group)).ok()?;
        let mut lines = said.lines();
        if lines.next()? != format!("around {:016x}", around()) {
            return None;
        }
        let mut passed = Vec::new();
        for line in lines {
            if let Some(read) = line.strip_prefix("read ") {
                let (what, path) = read.split_once(' ')?;
                let now = match std::fs::read_to_string(path) {
                    Ok(t) => sum(t.as_bytes(), 1),
                    Err(_) => 0,
                };
                if u64::from_str_radix(what, 16).ok()? != now {
                    return None;
                }
            } else {
                passed.push(String::from(line.strip_prefix("ok ")?));
            }
        }
        Some(passed)
    }

    /// A group of checks: made, unless what came of it the last time is remembered and
    /// nothing it read has changed, in which case that's said again. (Not when expected
    /// results are being written anew.)
    ///
    /// `BRAVOTEST_GROUPS=fat,media`: only those of the groups (`tools/lists/suite`,
    /// which runs them side by side).
    pub fn group(score: &mut super::Score, group: &str, work: impl FnOnce(&mut super::Score)) {
        if std::env::var("BRAVOTEST_GROUPS").is_ok_and(|only| !only.split(',').any(|one| one == group)) {
            return;
        }
        let fresh = score.bless || std::env::var_os("BRAVOTEST_FRESH").is_some();
        if !fresh {
            if let Some(passed) = remembered(group) {
                for name in &passed {
                    score.checks += 1;
                    println!("ok    {}", name);
                }
                println!("      ({}: {} checks as they were the last time; nothing they read has changed)", group, passed.len());
                return;
            }
        }
        let (bad, began) = (score.bad, std::time::Instant::now());
        *READ.lock().unwrap() = Some(BTreeMap::new());
        *PASSED.lock().unwrap() = Some(Vec::new());
        work(score);
        let (read, passed) = (READ.lock().unwrap().take().unwrap_or_default(), PASSED.lock().unwrap().take().unwrap_or_default());
        println!("      ({}: {} checks in {:.1} s)", group, passed.len(), began.elapsed().as_secs_f64());
        let file = kept(group);
        if fresh || score.bad != bad || passed.is_empty() {
            let _ = std::fs::remove_file(file);
            return;
        }
        // (What each text holds now, not what it held when it was read: one written while
        // the group ran is then other than what the group went by, and the group is made
        // again the next time.)
        let mut said = format!("around {:016x}\n", around());
        for (path, what) in &read {
            if std::fs::read_to_string(path).map_or(0, |t| sum(t.as_bytes(), 1)) != *what {
                let _ = std::fs::remove_file(file);
                return;
            }
            said.push_str(&format!("read {:016x} {}\n", what, path.display()));
        }
        for name in &passed {
            // (A name is one line.)
            if name.contains('\n') {
                let _ = std::fs::remove_file(file);
                return;
            }
            said.push_str(&format!("ok {}\n", name));
        }
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(file, said);
    }
}

/// Where two texts first differ, said.
fn differ(want: &str, got: &str) -> String {
    let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
    for i in 0..w.len().max(g.len()) {
        let (a, b) = (w.get(i), g.get(i));
        if a != b {
            return format!("line {} of the result:\nwanted: {}\ngot:    {}", i + 1, a.unwrap_or(&"(nothing more)"), b.unwrap_or(&"(nothing more)"));
        }
    }
    String::from("(they differ only in how they end)")
}

fn tests() -> PathBuf {
    crate::host_parts::home().join("tests")
}

/// The `.bravo` files of one of the test folders, in order.
fn programs(folder: &str) -> Vec<(String, PathBuf, String)> {
    let dir = tests().join(folder);
    let mut found: Vec<PathBuf> = std::fs::read_dir(&dir).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "bravo")).collect()).unwrap_or_default();
    found.sort();
    found.into_iter().map(|p| (format!("{}/{}", folder, p.file_stem().unwrap().to_string_lossy()), p.clone(), crate::seen::text(&p).expect("reading a test program"))).collect()
}

/// A test file's programs: one, or several with a line of `---` between them.
fn parts(source: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for line in source.lines() {
        if line.trim() == "---" {
            out.push(String::new());
        } else {
            let part = out.last_mut().unwrap();
            part.push_str(line);
            part.push('\n');
        }
    }
    out
}

// ---- the checks ---------------------------------------------------------------------------------

/// How long a program that ought to end is given before it's stopped: 20 seconds, times
/// `BRAVO_SLOW` where the tool itself is being played by an emulator (a PC's machine code tried
/// on another kind of computer: docs/development.md).
fn patience() -> Duration {
    Duration::from_secs(20 * std::env::var("BRAVO_SLOW").ok().and_then(|n| n.parse().ok()).unwrap_or(1))
}

fn from_files(score: &mut Score) {
    for (name, path, source) in programs("run") {
        // (What it's told when it asks: the lines of the `.in` file beside it, if there's one.)
        let answers = crate::seen::text(path.with_extension("in")).unwrap_or_default();
        let (got, shared) = told_on(&source, true, &answers, true);
        score.held(&name, &got, &path.with_extension("out"));
        // With machine code made for some of it, it does what the interpreter alone does.
        let alone = told_how(&source, true, &answers, Limits { native: false, ..Limits::default() }).0;
        score.check(&format!("{}: the same with machine code as without", name), alone == got, || differ(&alone, &got));
        // Kept as bytes and read back (machine code and all, put somewhere else), as Theos
        // keeps a program made ready for the next time it's opened, it does the same.
        THROUGH_IMAGE.store(true, Relaxed);
        let kept = told_on(&source, true, &answers, true).0;
        THROUGH_IMAGE.store(false, Relaxed);
        score.check(&format!("{}: the same kept as bytes and read back", name), kept == got, || differ(&got, &kept));
        // What went to the cores came out as it does on one. (A program named `shared...`
        // is there to try that: some of it has to have gone, where there are cores.)
        if shared > 0 || name.contains("shared") {
            let cores = bravotest::math::par::threads();
            let alone = told_on(&source, true, &answers, false).0;
            score.check(&format!("{}: the same on one core as on {} ({} pieces of work shared out)", name, cores, shared), alone == got && (shared > 0 || cores < 2), || differ(&alone, &got));
        }
        // With machine code or without, everything the program made is let go of by the
        // time it's over: as much memory is held after it as before. (Machine code does
        // some of the counting of who holds what; a count gone wrong would show here, or
        // as memory given back twice. Run once before, for whatever is made once.)
        let held = |limits: Limits| {
            let before = live();
            drop(told_how(&source, true, &answers, limits));
            live() - before
        };
        let (with, without) = (held(Limits::default()), held(Limits { native: false, ..Limits::default() }));
        score.check(&format!("{}: nothing is left held when it's over", name), with == 0 && without == 0, || format!("{} bytes more are held after it with machine code, {} without", with, without));
        // Made to be stepped through and looked at as it goes (everything in sight, at
        // each of its first few thousand lines), it does what it does anyway.
        let (looked_at, seen) = told_looked_at(&source, &answers, 4000);
        score.check(&format!("{}: the same looked at line by line ({} things seen)", name, seen), looked_at == got, || differ(&got, &looked_at));
        // In the standard form it's the same program, and the standard form is settled.
        match bravo::format(&source) {
            Err(p) => score.check(&format!("{} in the standard form", name), false, || format!("{}", p)),
            Ok(formatted) => {
                let again = bravo::format(&formatted).unwrap_or_else(|p| format!("{}", p));
                score.check(&format!("{}: the standard form is settled", name), again == formatted, || differ(&formatted, &again));
                let (a, b) = (told(&source, false, &answers), told(&formatted, false, &answers));
                score.check(&format!("{}: the same program in the standard form", name), a == b, || differ(&a, &b));
            }
        }
    }
    // The apps Theos ships that are written in Bravo (`apps/bravo`): each is right, is in
    // the standard form, does what its script in `tests/apps` says (told the short way),
    // does the same with machine code as without, and leaves nothing held.
    let shipped = crate::host_parts::home().join("../../apps/bravo");
    let mut apps: Vec<PathBuf> = std::fs::read_dir(&shipped).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "bravo")).collect()).unwrap_or_default();
    apps.sort();
    for path in apps {
        let stem = path.file_stem().unwrap().to_string_lossy().to_string();
        let name = format!("apps/{}", stem);
        let source = crate::seen::text(&path).expect("reading an app");
        // (A file the apps use, not an app of its own, as the box Notes writes in: it's
        // right, and in the standard form.)
        if !source.lines().any(|l| l.starts_with("app ")) {
            if score.bless {
                continue;
            }
            let wrapped = format!("use \"{}\"\n\nfunction main()\nend\n", stem);
            score.check(&format!("{} is right", name), compiled(&wrapped, &shipped).is_ok(), || format!("{:?}", compiled(&wrapped, &shipped).err().map(|p| p.iter().map(|p| p.to_string()).collect::<Vec<_>>())));
            match bravo::format(&source) {
                Err(p) => score.check(&format!("{} is in the standard form", name), false, || format!("{}", p)),
                Ok(formatted) => score.check(&format!("{} is in the standard form", name), formatted == source, || differ(&source, &formatted)),
            }
            continue;
        }
        let script = tests().join("apps").join(format!("{}.in", stem));
        let answers = crate::seen::text(&script).unwrap_or_default();
        score.held(&name, &told_app(&source, &answers, &shipped), &script.with_extension("out"));
        // (And a second script, if it has one: the app closed and opened again.)
        let again = tests().join("apps").join(format!("{}.again.in", stem));
        if let Ok(answers) = crate::seen::text(&again) {
            score.held(&format!("{} opened again", name), &told_app(&source, &answers, &shipped), &again.with_extension("out"));
        }
        if score.bless {
            continue;
        }
        match bravo::format(&source) {
            Err(p) => score.check(&format!("{} is in the standard form", name), false, || format!("{}", p)),
            Ok(formatted) => score.check(&format!("{} is in the standard form", name), formatted == source, || differ(&source, &formatted)),
        }
        let (with, without) = (told_how(&source, true, &answers, Limits::default()).0, told_how(&source, true, &answers, Limits { native: false, ..Limits::default() }).0);
        score.check(&format!("{}: the same with machine code as without", name), with == without, || differ(&without, &with));
        let before = live();
        drop(told_how(&source, true, &answers, Limits::default()));
        let held = live() - before;
        score.check(&format!("{}: nothing is left held when it's over", name), held == 0, || format!("{} bytes more are held after it", held));
    }
    for (name, path, source) in programs("step") {
        // Stepped through as the `.steps` file beside it says (and told what the `.in`
        // file says, if it asks or has a window).
        let answers = crate::seen::text(path.with_extension("in")).unwrap_or_default();
        let steps = crate::seen::text(path.with_extension("steps")).unwrap_or_default();
        score.held(&name, &told_stepped(&source, &answers, &steps), &path.with_extension("stepped"));
    }
    // Where a stepped program can stop, and where a mark beside a line that isn't one of
    // those holds: the next line that is.
    if !score.bless {
        let source = "-- a note\nfunction main()\n    let a = 1\n\n    -- another\n    while a < 0\n        show a\n    end\n    show \"done\"\nend\n";
        let got = compiled_for(source, &used(), true).map(|code| {
            let lines = bravo::step::lines(&code);
            (lines.clone(), (1..=11).map(|l| bravo::step::holds_at(&lines, l)).collect::<Vec<_>>())
        });
        let want = (vec![3, 6, 7, 9], vec![Some(3), Some(3), Some(3), Some(6), Some(6), Some(6), Some(7), Some(9), Some(9), None, None]);
        score.check("step: the lines a program can stop at, and where a mark holds", got.as_ref().ok() == Some(&want), || format!("{:?}", got.map_err(|_| "it wasn't taken")));
    }
    for (name, path, source) in programs("reject") {
        // Each part of the file is a program of its own; every problem with the line it's about.
        let mut got = String::new();
        let parts = parts(&source);
        for (k, part) in parts.iter().enumerate() {
            if parts.len() > 1 {
                let _ = writeln!(got, "# {}", k + 1);
            }
            // (Every problem, not only the first twenty-five.)
            // (A program that uses other files goes the way programs do on Theos; one by
            // itself has every problem said, not only the first twenty-five.)
            let checked = if part.contains("\nuse \"") || part.starts_with("use \"") { compiled(part, &used()).map(|_| ()) } else { bravo::read(part).map_err(|p| vec![p]).and_then(|tree| bravo::check::check_up_to(&tree, 1000)).map(|_| ()) };
            match checked {
                Ok(_) => got.push_str("(the checker found nothing wrong)\n"),
                Err(problems) => {
                    for p in problems {
                        let _ = writeln!(got, "{}: {}", place(&p.file, p.line), p.message);
                        let text = match &p.file {
                            Some(file) => crate::seen::text(used().join(file)).unwrap_or_default(),
                            None => part.to_string(),
                        };
                        let _ = writeln!(got, "    | {}", text.lines().nth(p.line.saturating_sub(1) as usize).unwrap_or("").trim());
                    }
                }
            }
        }
        score.held(&name, &got, &path.with_extension("problems"));
    }
    for (name, path, source) in programs("format") {
        let got = bravo::format(&source).unwrap_or_else(|p| format!("{}\n", p));
        score.held(&name, &got, &path.with_extension("formatted"));
        let again = bravo::format(&got).unwrap_or_else(|p| format!("{}\n", p));
        score.check(&format!("{}: the standard form is settled", name), again == got, || differ(&got, &again));
    }
}

/// Programs nested far deeper than anything follows: each must be turned down with a
/// sentence (running out of stack on the way would end this tool).
fn too_deep(score: &mut Score) {
    let n = 200_000;
    let wrap = |body: String| format!("function main()\n    {}\nend\n", body);
    let shapes: Vec<(&str, String)> = vec![
        ("brackets in brackets", wrap(format!("show {}1{}", "(".repeat(n), ")".repeat(n)))),
        ("lists in lists", wrap(format!("show {}1{}", "[".repeat(n), "]".repeat(n)))),
        ("a long row of +", wrap(format!("show 1{}", " + 1".repeat(n)))),
        ("a long row of and", wrap(format!("show true{}", " and true".repeat(n)))),
        ("a long row of &", wrap(format!("show \"a\"{}", " & \"a\"".repeat(n)))),
        ("not not not ...", wrap(format!("show {}true", "not ".repeat(n)))),
        ("- - - ...", wrap(format!("show {}1", "- ".repeat(n)))),
        ("fields of fields", wrap(format!("show a{}", ".b".repeat(n)))),
        ("items of items", wrap(format!("show a{}", "[1]".repeat(n)))),
        ("calls in calls", wrap(format!("show {}1{}", "abs(".repeat(n), ")".repeat(n)))),
        ("texts in texts", wrap(format!("show {}1{}", "\"{".repeat(2000), "}\"".repeat(2000)))),
        ("or else or else ...", wrap(format!("show {}1", "nothing or else (".repeat(n)) + &")".repeat(n))),
        ("blocks in blocks", wrap(format!("{}show 1\n{}", "if true then\n".repeat(n), "end\n".repeat(n)))),
        ("whens in whens", wrap(format!("{}show 1\n{}", "when 1\nis 1\n".repeat(n), "end\n".repeat(n)))),
        ("a list of lists of ...", format!("function f(a: {}whole)\nend\n", "list of ".repeat(n))),
        ("a maybe of lists of ...", format!("record R\n    a: {}whole\nend\n", "maybe list of ".repeat(n))),
    ];
    for (name, source) in shapes {
        let got = bravo::compile(&source);
        let turned_down = matches!(&got, Err(p) if !p.is_empty());
        score.check(&format!("too deep to follow: {}", name), turned_down, || String::from("it was let through"));
        let _ = bravo::format(&source);
    }
    // As deep as is allowed, everything still works: read, put in the standard form, checked, run.
    let fine = wrap(format!("show {}1{}", "(".repeat(100), ")".repeat(100)));
    let got = told(&fine, true, "");
    score.check("a hundred brackets deep is fine", got == "1\n", || got.clone());
    let formatted = bravo::format(&fine).unwrap_or_default();
    score.check("and comes out of the standard form without them", formatted.contains("show 1\n") || formatted.contains("show (1)\n") || formatted.contains("(((1)))"), || formatted.clone());
}

/// Programs that call themselves for ever, in the shapes that cost the interpreter the most
/// stack for what they count: each must stop with a sentence, well inside an app's stack.
fn for_ever(score: &mut Score, base: usize) {
    let shapes: [(&str, &str); 8] = [
        ("a call as a statement", "function f(n: whole)\n    f(n + 1)\nend\nfunction main()\n    f(1)\nend\n"),
        ("a call in a sum", "function f(n: whole) returns whole\n    return 1 + f(n + 1)\nend\nfunction main()\n    show f(1)\nend\n"),
        ("a call under nots", "function f(n: whole) returns truth\n    return not not not not not not not not f(n + 1)\nend\nfunction main()\n    show f(1)\nend\n"),
        ("a call in one of Theos's own", "function f(n: whole) returns whole\n    return abs(min(f(n + 1), 2))\nend\nfunction main()\n    show f(1)\nend\n"),
        ("a call in a text", "function f(n: whole) returns text\n    return \"a{f(n + 1)}b\"\nend\nfunction main()\n    show f(1)\nend\n"),
        ("a call in an item's number", "function f(n: whole) returns whole\n    var a = [1]\n    a[f(n + 1)] = 2\n    return 1\nend\nfunction main()\n    show f(1)\nend\n"),
        ("a call in blocks in blocks", "function f(n: whole)\n    if n > 0 then\n        while true\n            for i from 1 to 2\n                repeat 2 times\n                    when n\n                        is 0\n                            show 0\n                        else\n                            f(n + 1)\n                    end\n                end\n            end\n        end\n    end\nend\nfunction main()\n    f(1)\nend\n"),
        ("a call handed something to change", "record R\n    a: list of whole\nend\nfunction f(change r: R, n: whole) can fail\n    try f(change r, n + 1)\n    r.a[1] = n\nend\nfunction main() can fail\n    var r = R(a: [1])\n    try f(change r, 1)\nend\n"),
    ];
    let mut worst = 0usize;
    for (name, source) in shapes {
        // (The host is asked at every call, so it sees how far down the stack has got.)
        let mut out = Out::new(256 << 20);
        let got = outcome(source, Limits { ask_every: 1, ..Limits::default() }, &mut out);
        let used = base.saturating_sub(out.lowest.min(base));
        let stopped = matches!(&got, Ok(Some(s)) if s.message.contains("no room for more") && s.line > 0);
        // ("... was called with N calls already inside each other ...")
        let calls = match &got {
            Ok(Some(s)) => s.message.split(" with ").nth(1).and_then(|rest| rest.split(' ').next()).unwrap_or("?").to_string(),
            _ => String::from("?"),
        };
        score.check(&format!("for ever: {} (stopped {} calls deep; stack reached {} KiB)", name, calls, used / 1024), stopped, || match got {
            Ok(Some(s)) => format!("line {}: {}", s.line, s.message),
            Ok(None) => String::from("it ended"),
            Err(p) => p.iter().map(|p| format!("{}\n", p)).collect(),
        });
        worst = worst.max(used);
    }
    score.check(&format!("the deepest a program may go fits an app's stack twice over ({} of {} KiB)", worst / 1024, APP_STACK / 1024), worst > 0 && worst <= APP_STACK / 2, String::new);
}

/// A program that takes memory until there's none must stop with a sentence too.
fn no_room(score: &mut Score) {
    let shapes: [(&str, &str); 5] = [
        ("a text doubled for ever", "function main()\n    var t = \"abcdefgh\"\n    while true\n        t = t & t\n    end\nend\n"),
        ("a list added to for ever", "function main()\n    var a = [1]\n    while true\n        add(change a, 1)\n    end\nend\n"),
        ("a table filled for ever", "function main()\n    var t = [1: \"a\"]\n    var n = 1\n    while true\n        n = n + 1\n        t[n] = \"some words to keep\"\n    end\nend\n"),
        ("a tree grown for ever", "record Tree\n    kids: list of Tree\nend\nfunction main()\n    var t = Tree(kids: [])\n    while true\n        t = Tree(kids: [t, t])\n        t.kids[1].kids = [t]\n    end\nend\n"),
        ("texts in texts for ever", "function main()\n    var t = \"abcdefgh\"\n    while true\n        t = \"{t}{t}\"\n    end\nend\n"),
    ];
    for (name, source) in shapes {
        let mut out = Out::new(24 << 20);
        out.until = Some(Instant::now() + Duration::from_secs(30));
        let before = live();
        let got = outcome(source, Limits::default(), &mut out);
        let took = (out.most.saturating_sub(before)).max(0) as usize;
        let ok = matches!(&got, Ok(Some(s)) if s.message.contains("no memory left") && s.line > 0) && took <= (26 << 20);
        score.check(&format!("no memory left: {} (took {} MiB of 24)", name, took >> 20), ok, || match got {
            Ok(Some(s)) => format!("line {}: {}", s.line, s.message),
            Ok(None) => String::from("it ended"),
            Err(p) => p.iter().map(|p| format!("{}\n", p)).collect(),
        });
    }
    // And one that never ends is stopped when the host says so.
    let mut out = Out::new(24 << 20);
    out.asks = Some(3);
    let got = outcome("function main()\n    var n = 0\n    while true\n        n = n + 1\n        if n > 1000 then\n            n = 0\n        end\n    end\nend\n", Limits::default(), &mut out);
    score.check("never ending: stopped when the host says so", matches!(&got, Ok(Some(s)) if s.message == "stopped" && s.line == 3), || format!("{:?}", got.map_err(|p| p.len())));
    // (A loop of which only part is machine code: each time round goes into the machine
    // code and out again, and the rounds have to be counted, and the host asked, all the
    // same.)
    let mut out = Out::new(24 << 20);
    out.asks = Some(3);
    out.until = Some(Instant::now() + Duration::from_secs(20));
    let got = outcome("function main()\n    var n = 0\n    var word = \"\"\n    while true\n        n = n + 1\n        if n > 1000 then\n            n = 0\n        end\n        word = upper(\"a\")\n    end\nend\n", Limits::default(), &mut out);
    score.check("never ending: a loop that's partly machine code stops when the host says so", matches!(&got, Ok(Some(s)) if s.message == "stopped" && s.line > 0), || format!("{:?}", got.map_err(|p| p.len())));
    // The same of work shared out over the cores: too much made is stopped with the
    // sentence, without the memory having been taken; and it stops when the host says so.
    let cores = bravotest::math::par::threads();
    let numbers = "    var numbers: list of whole = []\n    for i from 1 to 30000\n        add(change numbers, i)\n    end\n";
    let big = format!("function big(n: whole) returns text\n    var t = \"abcdefgh\"\n    repeat 12 times\n        t = t & t\n    end\n    return t\nend\nfunction main()\n{}    let all = from n in numbers select big(n)\n    show count(all)\nend\n", numbers);
    let mut out = Out::new(24 << 20);
    out.until = Some(Instant::now() + Duration::from_secs(60));
    let before = live();
    let got = outcome(&big, Limits::default(), &mut out);
    let took = (out.most.saturating_sub(before)).max(0) as usize;
    let ok = matches!(&got, Ok(Some(s)) if s.message.contains("no memory left") && s.line > 0) && took <= (30 << 20) && (out.shared > 0 || cores < 2);
    score.check(&format!("no memory left: a question shared out over {} cores (took {} MiB of 24)", cores, took >> 20), ok, || match got {
        Ok(Some(s)) => format!("line {}: {} ({} shared)", s.line, s.message, out.shared),
        Ok(None) => String::from("it ended"),
        Err(p) => p.iter().map(|p| format!("{}\n", p)).collect(),
    });
    let long = "function slow(n: whole) returns whole\n    var total = 0\n    for i from 1 to 20000\n        total = total + (n * i) mod 7\n    end\n    return total\nend\n";
    let asked = format!("{}function main()\n{}    let all = from n in numbers select slow(n)\n    show count(all)\nend\n", long, numbers);
    let mut out = Out::new(64 << 20);
    out.asks = Some(4);
    let got = outcome(&asked, Limits::default(), &mut out);
    score.check(&format!("never ending: a question shared out over {} cores stops when the host says so", cores), matches!(&got, Ok(Some(s)) if s.message == "stopped" && s.line > 0) && (out.shared > 0 || cores < 2), || format!("{:?} ({} shared)", got.map_err(|p| p.len()), out.shared));
    let tasks = format!("function spin(n: whole) returns whole\n    var total = 0\n    while true\n        total = (total + n) mod 1000\n    end\n    return total\nend\nfunction main()\n    together\n        let a = spin(1)\n        let b = spin(2)\n    end\n    show a + b\nend\n");
    let mut out = Out::new(64 << 20);
    out.asks = Some(4);
    let got = outcome(&tasks, Limits::default(), &mut out);
    score.check(&format!("never ending: tasks on {} cores stop when the host says so", cores), matches!(&got, Ok(Some(s)) if s.message == "stopped" && s.line > 0) && (out.shared > 0 || cores < 2), || format!("{:?} ({} shared)", got.map_err(|p| p.len()), out.shared));
}

/// Every word of every sub-language is in the language's document (`docs/language.md`): a
/// word nobody is told about might as well not be there.
fn words_are_written_down(score: &mut Score) {
    let docs = crate::host_parts::home().join("../../docs");
    for file in ["language.md", "bravo-guide.md"] {
        let doc = crate::seen::text(docs.join(file)).unwrap_or_default();
        let there = |name: &str| doc.contains(&format!("`{}(", name)) || doc.contains(&format!("`{}`", name));
        for kit in bravo::kit::KITS {
            let mut missing: Vec<&str> = kit.functions.iter().map(|f| f.name).filter(|name| !there(name)).collect();
            missing.extend(kit.values.iter().map(|v| v.0).filter(|name| !doc.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == *name)));
            score.check(&format!("docs/{} has every word of `{}` ({} of them)", file, kit.name, kit.functions.len() + kit.values.len()), missing.is_empty(), || format!("not there: {}", missing.join(", ")));
        }
        // (The guide is what people on Theos read: every one of Theos's own functions is in it too.)
        if file == "bravo-guide.md" {
            let missing: Vec<&str> = bravo::check::BUILTINS.iter().copied().filter(|name| !there(name)).collect();
            score.check(&format!("docs/{} has every one of Theos's own functions ({} of them)", file, bravo::check::BUILTINS.len()), missing.is_empty(), || format!("not there: {}", missing.join(", ")));
        }
    }
}

/// The guide people read on Theos (`docs/bravo-guide.md`, shown by Bravo's Help): every
/// whole program in it (the parts fenced with ```bravo) passes the checker, and is in the
/// standard form already, so what the guide shows is what Tidy would leave.
fn the_guide_is_right(score: &mut Score) {
    let guide = crate::seen::text(crate::host_parts::home().join("../../docs/bravo-guide.md")).unwrap_or_default();
    let mut programs: Vec<(usize, String)> = Vec::new();
    let mut inside: Option<(usize, String)> = None;
    for (k, line) in guide.lines().enumerate() {
        match &mut inside {
            None if line.trim() == "```bravo" => inside = Some((k + 2, String::new())),
            None => {}
            Some(_) if line.trim() == "```" => programs.extend(inside.take()),
            Some((_, text)) => {
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    let mut wrong: Vec<String> = Vec::new();
    let mut shaders = 0;
    for (line, text) in &programs {
        // (A program in the guide may use Bravo's library of space; one with a `corner` and
        // a `colour` is a shader, and has to be made into one too.)
        let made = if text.contains("function corner(") && text.contains("function colour(") {
            shaders += 1;
            bravo::shader(text, "", &mut library).map(|_| ())
        } else {
            bravo::compile_with(text, "", &mut library).map(|_| ())
        };
        match made {
            Err(problems) => wrong.push(format!("the program at line {} of the guide: {}", line, problems[0])),
            Ok(()) => match bravo::format(text) {
                Ok(tidy) if tidy == *text => {}
                Ok(tidy) => wrong.push(format!("the program at line {} of the guide isn't in the standard form:\n{}", line, differ(text, &tidy))),
                Err(p) => wrong.push(format!("the program at line {} of the guide: {}", line, p)),
            },
        }
    }
    score.check(&format!("docs/bravo-guide.md: every program in it is right ({} of them, {} a shader)", programs.len(), shaders), !programs.is_empty() && wrong.is_empty(), || wrong.join("\n"));
}

/// Bravo's own library files, by name: what a program's `use "space"` finds.
fn library(name: &str) -> Result<String, String> {
    match name {
        "space" => crate::seen::text(crate::host_parts::home().join("../../src/g3d/shaders/space.bravo")).map_err(|e| e.to_string()),
        _ => Err(format!("there's no `{}` here", name)),
    }
}

/// The shaders written in Bravo that Theos has (`src/g3d/shaders`), and the library of
/// space they use: each in the standard form, the library a program by itself, and each
/// shader made into the instructions a graphics chip's driver is handed (what those draw
/// is held to the Rust shaders' pictures by `tools/g3dtest shade`).
fn shaders_are_right(score: &mut Score) {
    let dir = crate::host_parts::home().join("../../src/g3d/shaders");
    let mut names: Vec<String> = std::fs::read_dir(&dir).map(|d| d.filter_map(|e| e.ok()).filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".bravo")).map(String::from)).collect()).unwrap_or_default();
    names.sort();
    score.check("shaders: the library of space and the lit shader are there", names.iter().any(|n| n == "space") && names.iter().any(|n| n == "lit"), || format!("{:?}", names));
    // The code makers, written in Bravo too (`src/g3d/makers`: a shader's instructions made
    // a processor's own code; what their code works out is `g3dtest shade`'s to hold to the
    // instructions): each in the standard form and passing the checker, and each making
    // nothing of what it has no instruction for.
    let makers = crate::host_parts::home().join("../../src/g3d/makers");
    let mut maker_names: Vec<String> = std::fs::read_dir(&makers).map(|d| d.filter_map(|e| e.ok()).filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".bravo")).map(String::from)).collect()).unwrap_or_default();
    maker_names.sort();
    score.check("shaders: the code maker for ARM is there", maker_names.iter().any(|n| n == "arm64"), || format!("{:?}", maker_names));
    for name in &maker_names {
        let source = crate::seen::text(makers.join(format!("{}.bravo", name))).unwrap_or_default();
        match bravo::format(&source) {
            Err(p) => score.check(&format!("makers/{} is in the standard form", name), false, || format!("{}", p)),
            Ok(formatted) => score.check(&format!("makers/{} is in the standard form", name), formatted == source, || differ(&source, &formatted)),
        }
        match bravo::compile(&source) {
            Err(problems) => score.check(&format!("makers: {} passes the checker", name), false, || problems[0].to_string()),
            Ok(code) => {
                score.check(&format!("makers: {} passes the checker", name), true, String::new);
                // One instruction it has code for (two numbers added and given as the first
                // answer), and the same with a sine in it, which it has none for.
                let ask = |placed: Vec<i64>| {
                    let args = vec![Value::List(bravo::share::Counted::new(Items(placed.into_iter().map(Value::Whole).collect()))), Value::Whole(3)];
                    let mut out = Out::new(1 << 28);
                    match bravo::run::call(&code, "made", args, &mut out, Limits::default()) {
                        Ok(Value::Bytes(b)) => Ok(b.0.len()),
                        Ok(_) => Err(String::from("it gave something that isn't bytes")),
                        Err(s) => Err(format!("stopped at line {}: {}", s.line, s.message)),
                    }
                };
                let plain = vec![1, 0, 0, 0, 0, 0, 1, 0, 1, 1, 0, 0, 10, 0, 2, 0, 1, 0, 60, 0, 0, 0, 2, 0];
                let mut with_sine = plain.clone();
                with_sine.splice(18..18, [25, 0, 2, 2, 0, 0]);
                let (made, none) = (ask(plain), ask(with_sine));
                score.check(&format!("makers: {} makes code for a sum, and none for a sine", name), matches!((&made, &none), (Ok(n), Ok(0)) if *n > 0 && *n % 4 == 0), || format!("{:?} {:?}", made, none));
            }
        }
    }
    for name in &names {
        let source = crate::seen::text(dir.join(format!("{}.bravo", name))).unwrap_or_default();
        match bravo::format(&source) {
            Err(p) => score.check(&format!("shaders/{} is in the standard form", name), false, || format!("{}", p)),
            Ok(formatted) => score.check(&format!("shaders/{} is in the standard form", name), formatted == source, || differ(&source, &formatted)),
        }
        if name == "space" {
            let made = bravo::compile_with(&source, name, &mut library);
            score.check("shaders: the library of space passes the checker", made.is_ok(), || format!("{}", made.err().map(|p| p[0].to_string()).unwrap_or_default()));
            continue;
        }
        match bravo::shader(&source, name, &mut library) {
            Err(problems) => score.check(&format!("shaders: {} is made into a shader's instructions", name), false, || problems[0].to_string()),
            Ok((shader, code)) => {
                score.check(
                    &format!("shaders: {} is made into a shader's instructions ({} words; given {} numbers, a corner brings {}, {} carried, {} pictures)", name, shader.words.len(), shader.given_len, shader.brings_len, shader.carried, shader.pictures),
                    shader.words.len() > 10 && shader.words[0] == bravo::shade::MAGIC,
                    String::new,
                );
                // (And it's a program like any other still: its functions are there to be asked.)
                score.check(&format!("shaders: {} is a program too", name), code.functions.iter().any(|f| f.name == "colour") && code.functions.iter().any(|f| f.name == "corner"), String::new);
            }
        }
    }
}

// ---- damaged programs ---------------------------------------------------------------------------

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

/// A program's words: names, numbers, texts, signs, each with what's before it.
fn words(source: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = source.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let c = bytes[i];
        if c.is_ascii_alphanumeric() || c == b'_' {
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.') {
                i += 1;
            }
        } else {
            i += 1;
            while i < bytes.len() && !source.is_char_boundary(i) {
                i += 1;
            }
        }
        out.push(&source[start..i]);
    }
    out
}

const SPARE: [&str; 60] = [
    "and", "change", "choice", "div", "each", "else", "end", "fail", "false", "for", "function", "have", "if", "in", "is", "leave", "let", "maybe", "mod", "not", "nothing", "of", "or", "record", "repeat", "return",
    "returns", "show", "skip", "then", "to", "true", "try", "var", "when", "while", "from", "step", "times", "list", "table", "can", "whole", "number", "text", "truth", "(", ")", "[", "]", "{", "}", "\"", ",", ":", "=", "\n",
    "0", "9223372036854775807", "1e308",
];

fn damaged(source: &str, rng: &mut Rng) -> String {
    let mut text = source.to_string();
    for _ in 0..1 + rng.below(3) {
        let mut lines: Vec<&str> = text.lines().collect();
        let w = words(&text);
        let pick = |rng: &mut Rng| if rng.below(3) == 0 { SPARE[rng.below(SPARE.len())] } else { w[rng.below(w.len())] };
        let next = match rng.below(9) {
            0 if lines.len() > 1 => {
                lines.remove(rng.below(lines.len()));
                lines.join("\n")
            }
            1 if !lines.is_empty() => {
                let l = lines[rng.below(lines.len())];
                lines.insert(rng.below(lines.len() + 1), l);
                lines.join("\n")
            }
            2 if lines.len() > 1 => {
                let (a, b) = (rng.below(lines.len()), rng.below(lines.len()));
                lines.swap(a, b);
                lines.join("\n")
            }
            3 | 4 if !w.is_empty() => {
                // A word for another.
                let at = rng.below(w.len());
                let with = pick(rng);
                w.iter().enumerate().map(|(k, x)| if k == at { with } else { *x }).collect()
            }
            5 if !w.is_empty() => {
                let at = rng.below(w.len());
                w.iter().enumerate().filter(|(k, _)| *k != at).map(|(_, x)| *x).collect()
            }
            6 if !w.is_empty() => {
                // A word put in.
                let at = rng.below(w.len());
                let with = pick(rng);
                w.iter().enumerate().flat_map(|(k, x)| if k == at { vec![with, " ", *x] } else { vec![*x] }).collect()
            }
            7 if !w.is_empty() => {
                // Cut short.
                let at = rng.below(w.len());
                w[..at].concat()
            }
            _ if !w.is_empty() => {
                // Two words changed over.
                let (a, b) = (rng.below(w.len()), rng.below(w.len()));
                let mut v = w.clone();
                v.swap(a, b);
                v.concat()
            }
            _ => text.clone(),
        };
        text = next;
    }
    text
}

/// Whoever runs a program is asked whether it may carry on, and whether it may make more, as
/// often whether it runs in machine code or not (which asks for more of both itself, and goes
/// on: `native::HELP_ROUND`, `native::may`); and a "no" stops it in the same place with the
/// same words.
fn asked_alike(score: &mut Score) {
    #[derive(Default)]
    struct Asked {
        rounds: u64,
        rooms: u64,
        bytes: u64,
        /// Which asking is answered "no" (0: none).
        no_more_rounds: u64,
        no_more_room: u64,
        shown: Vec<String>,
    }
    impl Host for Asked {
        fn show(&mut self, line: &str) {
            self.shown.push(line.to_string());
        }
        fn carry_on(&mut self) -> bool {
            self.rounds += 1;
            self.rounds != self.no_more_rounds
        }
        fn room(&mut self, bytes: usize) -> bool {
            self.rooms += 1;
            self.bytes += bytes as u64;
            self.rooms != self.no_more_room
        }
    }
    let shapes = [
        ("loops in a loop", "function main()\n    var total = 0\n    for i from 1 to 600\n        var n = i\n        while n > 0\n            total = (total + n * i) mod 1000003\n            n = n - 1\n        end\n    end\n    show total\nend\n"),
        ("calls", "function fib(n: whole) returns whole\n    if n < 2 then\n        return n\n    end\n    return fib(n - 1) + fib(n - 2)\nend\nfunction main()\n    show fib(24)\nend\n"),
        ("records made and kept", "record P\n    x: whole\n    y: whole\nend\nfunction main()\n    var all: list of P = []\n    for i from 1 to 60000\n        add(change all, P(x: i, y: i * 2))\n    end\n    var total = 0\n    for each p in all\n        total = total + p.x + p.y\n    end\n    show total\nend\n"),
        ("lists held twice and changed", "function main()\n    var total = 0\n    var l: list of whole = []\n    for i from 1 to 200\n        add(change l, i)\n    end\n    for i from 1 to 3000\n        let was = l\n        for each change n in l\n            n = n + 1\n        end\n        total = total + l[1] - was[1]\n    end\n    show total\nend\n"),
        ("bytes, and texts of them", "use machine\nfunction main()\n    var b: list of byte = []\n    for i from 1 to 400000\n        add(change b, i mod 90 + 33)\n    end\n    var long = 0\n    for i from 1 to 20000\n        long = long + count(text_at(b, i, 8) & \"!\")\n    end\n    show long\nend\n"),
    ];
    let made = |source: &str, machine: bool| {
        let mut code = bravo::compile(source).unwrap_or_else(|p| panic!("{:?}", p));
        if machine {
            bravo::native::make(&mut code, &mut |bytes| runnable(bytes));
        }
        code
    };
    let run = |code: &bravo::code::Code, no_more_rounds: u64, no_more_room: u64| {
        let mut host = Asked { no_more_rounds, no_more_room, ..Asked::default() };
        let got = bravo::run::run(code, &mut host, Limits { ask_every: 5_000, ..Limits::default() }).err().map(|s| (s.line, s.message.clone()));
        (host, got)
    };
    for (name, source) in shapes {
        let (plain, machine) = (made(source, false), made(source, true));
        let ((was, ended), (is, ended_too)) = (run(&plain, 0, 0), run(&machine, 0, 0));
        // (Rounds are counted one by one, the same ones; what's made is asked about when it
        // comes to so much, and is added up in other pieces: the sum is what has to agree.)
        let near = |a: u64, b: u64, by: u64| a.abs_diff(b) <= by;
        let same = was.shown == is.shown && ended.is_none() && ended_too.is_none() && was.rounds > 5 && near(was.rounds, is.rounds, 1) && near(was.rooms, is.rooms, 1 + was.rooms / 50) && near(was.bytes, is.bytes, (128 << 10) + was.bytes / 50);
        score.check(&format!("asked as often in machine code: {} ({} times whether to carry on, {} about {} KiB)", name, is.rounds, is.rooms, is.bytes >> 10), same, || format!("interpreted: {} times, {} about {} bytes, {:?} {:?}; machine code: {} times, {} about {} bytes, {:?} {:?}", was.rounds, was.rooms, was.bytes, was.shown, ended, is.rounds, is.rooms, is.bytes, is.shown, ended_too));
        for (no_rounds, no_room, words) in [(was.rounds / 2, 0, "stopped"), (0, was.rooms / 2, "no memory left")] {
            if no_rounds + no_room == 0 {
                continue;
            }
            let ((_, was), (host, is)) = (run(&plain, no_rounds, no_room), run(&machine, no_rounds, no_room));
            // (Which round it was may differ by a few: the line is one of the program's all the
            // same, and it's asked nothing more.)
            let fine = is.as_ref().is_some_and(|(line, said)| *line > 0 && said.contains(words)) && was.as_ref().map(|w| &w.1) == is.as_ref().map(|i| &i.1) && host.rounds.max(no_rounds) == host.rounds && (no_rounds == 0 || host.rounds == no_rounds) && (no_room == 0 || host.rooms == no_room) && host.shown.is_empty();
            score.check(&format!("told no in machine code: {} ({})", name, words), fine, || format!("interpreted: {:?}; machine code: {:?}, asked {} times and {} about room", was, is, host.rounds, host.rooms));
        }
    }
}

/// How many bytes more are held after a program has run than before it (made ready first: what
/// makes it may keep something for the next).
fn held_after(source: &str, answers: &str) -> isize {
    let Ok(code) = compiled(source, &used()) else { return 0 };
    let run = || {
        let mut out = Out::new(256 << 20);
        out.answers = answers.lines().map(String::from).collect();
        out.until = Some(Instant::now() + patience());
        let _ = bravo::run::run(&code, &mut out, Limits::default());
    };
    run();
    let before = live();
    run();
    live() - before
}

/// A program that makes and lets go of every kind of thing (`run/native_making.bravo`), told "no
/// more memory" the first time it asks, the second, and so on to the last: it stops with those
/// words wherever that is, and everything it had made is let go of, in machine code's own stock of
/// memory too. And the same with "no further", and run to its end.
fn told_no_anywhere(score: &mut Score, every: usize) {
    struct Counting {
        rooms: u64,
        rounds: u64,
        no_more: (u64, u64),
    }
    impl Host for Counting {
        fn show(&mut self, _line: &str) {}
        fn carry_on(&mut self) -> bool {
            self.rounds += 1;
            self.rounds != self.no_more.0
        }
        fn room(&mut self, _bytes: usize) -> bool {
            self.rooms += 1;
            self.rooms != self.no_more.1
        }
    }
    let file = tests().join("run").join("native_making.bravo");
    let Ok(source) = std::fs::read_to_string(&file) else { return score.check("told no anywhere: the program is there", false, || file.display().to_string()) };
    let code = match compiled(&source, &used()) {
        Ok(code) => code,
        Err(p) => return score.check("told no anywhere: the program passes the checker", false, || format!("{:?}", p)),
    };
    let run = |no_more: (u64, u64)| {
        let before = live();
        let mut host = Counting { rooms: 0, rounds: 0, no_more };
        let got = bravo::run::run(&code, &mut host, Limits { ask_every: 50_000, ..Limits::default() }).err().map(|s| s.message.clone());
        let left = live() - before - got.as_ref().map_or(0, |m| m.capacity() as isize);
        (host.rounds, host.rooms, got, left)
    };
    let (rounds, rooms, got, left) = run((0, 0));
    let mut wrong = Vec::new();
    if got.is_some() || left != 0 {
        wrong.push(format!("run to its end: {:?}, {} bytes not given back", got, left));
    }
    for (no_more, words) in (1..=rooms).step_by(every).map(|k| ((0, k), "no memory left")).chain((1..=rounds).map(|k| ((k, 0), "stopped"))) {
        let (_, _, got, left) = run(no_more);
        if !got.as_ref().is_some_and(|m| m.contains(words)) || left != 0 {
            wrong.push(format!("told no at {:?}: {:?}, {} bytes not given back", no_more, got, left));
        }
    }
    score.check(&format!("told no anywhere: {} times about memory and {} about going on, it stops and everything is let go of", rooms, rounds), wrong.is_empty() && rooms > 20, || wrong.join("\n"));
}

/// What one damaged program did, or why that's not allowed.
fn trial(source: &str) -> Result<&'static str, String> {
    // Whatever reads, reads again from the standard form, and that form is settled.
    if let Ok(formatted) = bravo::format(source) {
        match bravo::format(&formatted) {
            Ok(again) if again == formatted => {}
            Ok(again) => return Err(format!("the standard form isn't settled:\n{}", differ(&formatted, &again))),
            Err(p) => return Err(format!("the standard form doesn't read back: {}", p)),
        }
        let (a, b) = (bravo::compile(source).is_ok(), bravo::compile(&formatted).is_ok());
        if a != b {
            return Err(String::from("the checker says one thing of the program and another of its standard form"));
        }
    }
    let mut out = Out::new(16 << 20);
    out.asks = Some(4);
    let limits = Limits { ask_every: 5_000, ..Limits::default() };
    match outcome(source, limits, &mut out) {
        Err(problems) if problems.is_empty() => Err(String::from("turned down without a word")),
        Err(problems) => match problems.iter().find(|p| p.message.is_empty() || p.line == 0) {
            Some(p) => Err(format!("a problem without a line or without words: {:?}", p)),
            None => Ok("turned down"),
        },
        Ok(None) => Ok("ran"),
        Ok(Some(s)) if s.message.contains("Bravo itself") => Err(format!("line {}: {}", s.line, s.message)),
        Ok(Some(s)) if s.line == 0 && !s.message.contains("no `function main()`") => Err(format!("stopped without a line: {}", s.message)),
        Ok(Some(_)) => Ok("stopped"),
    }
}

fn fuzz(score: &mut Score, rounds: usize) {
    let mut sources: Vec<(String, String)> = Vec::new();
    for folder in ["run", "reject", "format", "bench"] {
        for (name, _, source) in programs(folder) {
            sources.extend(parts(&source).into_iter().map(|part| (name.clone(), part)));
        }
    }
    if sources.is_empty() {
        return;
    }
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let (mut down, mut ran, mut stopped) = (0u32, 0u32, 0u32);
    let mut failures: Vec<String> = Vec::new();
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    for round in 0..rounds {
        let (name, source) = &sources[round % sources.len()];
        let bad = damaged(source, &mut rng);
        let got = std::panic::catch_unwind(|| trial(&bad)).unwrap_or_else(|panic| {
            let said = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            Err(format!("Bravo's own code gave up: {}", said))
        });
        match got {
            Ok("turned down") => down += 1,
            Ok("ran") => ran += 1,
            Ok(_) => stopped += 1,
            Err(why) => {
                if failures.len() < 5 {
                    let file = std::env::temp_dir().join(format!("bravotest-damaged-{}.bravo", failures.len() + 1));
                    let _ = std::fs::write(&file, &bad);
                    failures.push(format!("from {} (kept as {}):\n{}", name, file.display(), why));
                }
            }
        }
    }
    std::panic::set_hook(quiet);
    score.check(&format!("{} damaged programs: {} turned down, {} ran to their end, {} stopped with a line and a sentence", rounds, down, ran, stopped), failures.is_empty() && ran + stopped > 0, || failures.join("\n"));
}

// ---- speed ----------------------------------------------------------------------------------

mod native {
    //! The bench programs written in Rust, to set the interpreter's times against.
    pub fn fib(n: i64) -> i64 {
        if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
    }
    pub fn primes(limit: usize) -> i64 {
        let mut gone = vec![false; limit + 1];
        let mut found = 0;
        for i in 2..=limit {
            if !gone[i] {
                found += 1;
                let mut j = i * i;
                while j <= limit {
                    gone[j] = true;
                    j += i;
                }
            }
        }
        found
    }
    pub fn balls(steps: usize) -> f64 {
        struct Ball {
            x: f64,
            y: f64,
            vx: f64,
            vy: f64,
        }
        let mut balls: Vec<Ball> = (1..=100).map(|i| Ball { x: i as f64, y: (i * 2) as f64, vx: (i % 7) as f64 - 3.0, vy: (i % 5) as f64 - 2.0 }).collect();
        for _ in 0..steps {
            for b in balls.iter_mut() {
                b.vy += 0.1;
                b.x += b.vx * 0.5;
                b.y += b.vy * 0.5;
                if b.x < 0.0 || b.x > 200.0 {
                    b.vx = -b.vx;
                }
                if b.y > 200.0 {
                    b.y = 200.0;
                    b.vy = -b.vy * 0.9;
                }
            }
        }
        balls.iter().map(|b| b.x + b.y).sum()
    }
    pub fn words(rounds: usize) -> i64 {
        use std::collections::BTreeMap;
        let text = "the quick brown fox jumps over the lazy dog and the dog sleeps while the fox runs";
        let mut seen: BTreeMap<String, i64> = BTreeMap::new();
        for _ in 0..rounds {
            for w in text.split(' ') {
                *seen.entry(w.to_uppercase()).or_insert(0) += 1;
            }
        }
        seen.values().sum::<i64>() + seen.len() as i64
    }
}

fn bench() {
    let natives: [(&str, fn() -> String); 4] = [
        ("bench/fib", || native::fib(27).to_string()),
        ("bench/primes", || native::primes(300_000).to_string()),
        ("bench/balls", || format!("{}", native::balls(2000).round() as i64)),
        ("bench/words", || native::words(20_000).to_string()),
    ];
    println!("{:<16} {:>12} {:>12} {:>12} {:>10} {:>8}", "", "Bravo, ms", "no m.code", "stepped", "Rust, ms", "times");
    for (name, _, source) in programs("bench") {
        let code = match compiled(&source, &used()) {
            Ok(code) => code,
            Err(problems) => {
                println!("{}: {}", name, problems[0]);
                continue;
            }
        };
        // With the machine code made for it, with the interpreter alone, and made to be
        // stepped through (told at every line, with nobody stopping it).
        let stepped = compiled_for(&source, &used(), true).ok();
        let mut best = [f64::MAX; 3];
        let mut shown = String::new();
        for (k, native) in [true, false, false].into_iter().enumerate() {
            for _ in 0..3 {
                let mut out = Out::new(512 << 20);
                let code = if k == 2 { stepped.as_ref().unwrap_or(&code) } else { &code };
                let t = Instant::now();
                if let Err(s) = bravo::run::run(code, &mut out, Limits { native, ..Limits::default() }) {
                    println!("{}: stopped at line {}: {}", name, s.line, s.message);
                }
                best[k] = best[k].min(t.elapsed().as_secs_f64() * 1000.0);
                shown = out.lines.join(" ");
            }
        }
        match natives.iter().find(|n| n.0 == name) {
            Some((_, native)) => {
                let mut rust = f64::MAX;
                let mut same = String::new();
                for _ in 0..3 {
                    let t = Instant::now();
                    same = std::hint::black_box(native());
                    rust = rust.min(t.elapsed().as_secs_f64() * 1000.0);
                }
                let agree = if same == shown { String::new() } else { format!("  (Bravo shows {}, Rust {})", shown, same) };
                println!("{:<16} {:>12.1} {:>12.1} {:>12.1} {:>10.2} {:>8.0}{}", name, best[0], best[1], best[2], rust, best[0] / rust.max(1e-6), agree);
            }
            None => println!("{:<16} {:>12.1} {:>12.1} {:>12.1}   (shows {})", name, best[0], best[1], best[2], shown),
        }
    }
}

/// How long the programs in `tests/cores` take with their work shared out over the cores,
/// and on one.
fn cores() {
    let threads = bravotest::math::par::threads();
    println!("{:<16} {:>14} {:>12} {:>8}", "", format!("{} cores, ms", threads), "one, ms", "times");
    for (name, _, source) in programs("cores") {
        let code = match bravo::compile(&source) {
            Ok(code) => code,
            Err(problems) => {
                println!("{}: {}", name, problems[0]);
                continue;
            }
        };
        let mut times = [f64::MAX; 2];
        let mut shown = [String::new(), String::new()];
        let mut shared = 0;
        for (k, share) in [true, false].into_iter().enumerate() {
            for _ in 0..3 {
                let mut out = Out::new(1 << 30);
                let t = Instant::now();
                if let Err(s) = bravo::run::run(&code, &mut out, Limits { share, ..Limits::default() }) {
                    println!("{}: stopped at line {}: {}", name, s.line, s.message);
                }
                times[k] = times[k].min(t.elapsed().as_secs_f64() * 1000.0);
                shown[k] = out.lines.join(" ");
                shared = shared.max(out.shared);
            }
        }
        let note = if shown[0] != shown[1] { format!("  (DIFFERENT: {} and {})", shown[0], shown[1]) } else if shared == 0 { String::from("  (nothing was shared out)") } else { String::new() };
        println!("{:<16} {:>14.1} {:>12.1} {:>8.2}{}", name, times[0], times[1], times[1] / times[0].max(1e-6), note);
    }
}

/// What `pdf_words` says of the one PDF there is here: a small web page with a recipe on it,
/// as Chromium printed it and `src/pdf/pagewords.bravo` read it.
const WEB_PAGE: [&str; 29] = [
    "title\tGrandma's Apple Pie Recipe - Tasty Kitchen\n",
    "page\t1\n",
    "80\t240\t972\t12/26/26, 7:48 PM\n",
    "80\t2709\t4443\tGrandma's Apple Pie Recipe - Tasty Kitchen\n",
    "120\t360\t2000\tHome · Recipes · About · Contact\n",
    "255\t360\t2698\tGrandma's Apple Pie\n",
    "120\t360\t5758\tThis is the pie my grandmother made every autumn when the apples came in from the orchard behind the house,\n",
    "120\t360\t3256\tand the smell of it still takes me straight back to her kitchen.\n",
    "\n",
    "180\t487\t1364\tIngredients\n",
    "120\t787\t2338\t6 large apples, peeled and sliced\n",
    "120\t787\t1591\t200 g plain flour\n",
    "120\t787\t1604\t100 g cold butter\n",
    "120\t787\t1371\t½ cup sugar\n",
    "120\t787\t1521\t1 tsp cinnamon\n",
    "180\t487\t1418\tInstructions\n",
    "120\t667\t5488\t1. Heat the oven to 180°C. Rub the butter into the flour until it looks like breadcrumbs, then add just\n",
    "120\t787\t3260\tenough cold water to bring it together into a dough.\n",
    "120\t667\t3167\t2. Roll out half the pastry and line a pie dish with it.\n",
    "120\t667\t5528\t3. Toss the apples with the sugar and cinnamon, pile them into the dish, and cover with the rest of the\n",
    "120\t787\t1103\tpastry.\n",
    "120\t667\t2401\t4. Bake for 40 minutes until golden.\n",
    "180\t487\t917\tNotes\n",
    "120\t487\t2923\tBramley apples are best. Serve warm with custard.\n",
    "\n",
    "120\t360\t1417\t© 2026 Tasty Kitchen\n",
    "\n",
    "80\t240\t1711\thttps://tastykitchen.example/grandmas-apple-pie\n",
    "80\t5751\t5880\t1/1\n",
];

// ---- main ---------------------------------------------------------------------------------------

fn file(args: &[String]) -> String {
    let Some(path) = args.get(1) else {
        eprintln!("which file?");
        std::process::exit(2);
    };
    let _ = BESIDE.set(Path::new(path).parent().map(PathBuf::from).unwrap_or_default());
    let _ = NAMED.set(Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
    crate::seen::text(path).unwrap_or_else(|e| {
        eprintln!("{}: {}", path, e);
        std::process::exit(2);
    })
}

fn work(args: Vec<String>) -> i32 {
    let base = {
        let here = 0u8;
        std::hint::black_box(&here) as *const u8 as usize
    };
    match args.first().map(String::as_str) {
        Some("run") => {
            let source = file(&args);
            let mut out = Out::new(1 << 30);
            out.echo = true;
            match outcome(&source, Limits::default(), &mut out) {
                Err(problems) => {
                    problems.iter().for_each(|p| eprintln!("{}", p));
                    1
                }
                Ok(Some(s)) => {
                    eprintln!("stopped at {}: {}", place(&s.file, s.line), s.message);
                    1
                }
                Ok(None) => 0,
            }
        }
        // The program a line at a time, told at the keyboard how to go on.
        Some("step") => {
            let source = file(&args);
            let mut out = Out::new(1 << 30);
            (out.echo, out.by_hand, out.stepper) = (true, true, Some(Stepper::new(Go::Into)));
            eprintln!("(step, into, out, go, stop; see, see N, calls; mark LINE)");
            match outcome(&source, Limits::default(), &mut out) {
                Err(problems) => {
                    problems.iter().for_each(|p| eprintln!("{}", p));
                    1
                }
                Ok(Some(s)) => {
                    eprintln!("stopped at {}: {}", place(&s.file, s.line), s.message);
                    1
                }
                Ok(None) => 0,
            }
        }
        Some("check") => match compiled(&file(&args), &used()) {
            Err(problems) => {
                problems.iter().for_each(|p| println!("{}", p));
                1
            }
            Ok(_) => {
                println!("nothing wrong");
                0
            }
        },
        Some("format") => match bravo::format(&file(&args)) {
            Err(p) => {
                eprintln!("{}", p);
                1
            }
            Ok(text) => {
                print!("{}", text);
                0
            }
        },
        // The EDID reader in Bravo and nothing else, its functions called on each made EDID
        // a hundred thousand times over: for a profiler.
        Some("engine") if args.get(1).is_some_and(|a| a == "edid") => {
            COUNTED.store(false, Relaxed);
            let folder = crate::host_parts::home().join("../../src/parts");
            let source = crate::seen::text(folder.join("edid.bravo")).unwrap_or_default();
            let Ok(code) = compiled(&source, &folder) else { return 1 };
            let made = made_edids();
            let mut kept = bravo::run::Kept::default();
            let t = Instant::now();
            for _ in 0..100_000 / made.len() {
                for (_, e) in &made {
                    let _ = std::hint::black_box(edid_keeping(&code, e, true, &mut kept));
                }
            }
            println!("{:.1} us an EDID", t.elapsed().as_secs_f64() * 1e6 / 100_000.0);
            0
        }
        Some("engine") => engine(args.get(1).is_some_and(|a| a == "native")),
        // The six parts of 20 December against the Rust by themselves.
        Some("six") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            six::exact(&mut score, &crate::host_parts::home().join("../../src/parts"));
            score.bad as i32
        }
        // The FAT family's reading (21 December), by itself.
        Some("fat") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            six::part(&mut score, &folder, "fat");
            // (`bravotest fat files IMAGE`: every file's length and CRC-32 as the Rust that
            // was replaced reads them, for the kernel's `selftest=files` to be held to.)
            if let (Some("files"), Some(image)) = (args.get(1).map(|s| s.as_str()), args.get(2)) {
                return fatcheck::files(Path::new(image));
            }
            // (`bravotest fat speed`: only how long the reading and the writing take.)
            if args.get(1).map(|s| s.as_str()) == Some("speed") {
                six::part(&mut score, &folder, "fatwrite");
                fatcheck::speed_only();
                return score.bad as i32;
            }
            for p in ["fatwrite", "fatdrive", "exfat"] {
                six::part(&mut score, &folder, p);
            }
            // (`bravotest fat more`: only volumes of every shape, filled, hurt and worn.)
            if args.get(1).map(|s| s.as_str()) != Some("more") {
                fatcheck::exact(&mut score);
                fatcheck::writes(&mut score);
            }
            fatmore::more(&mut score);
            score.bad as i32
        }
        // Keyboards, mice, pads and controllers (24 December), by themselves. (`hid speed`: only
        // how long a report takes.)
        Some("hid") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            six::part(&mut score, &folder, "hid");
            if args.get(1).map(|s| s.as_str()) == Some("speed") {
                host_parts::with_machine_code(|code| {
                    bravo::native::make(code, &mut |b| runnable(b));
                });
                input::speed();
            } else {
                input::exact(&mut score);
            }
            score.bad as i32
        }
        // Fax pictures (25 December), by themselves. (`fax speed`: only how long a page takes;
        // `FAX_ROUNDS=N`: how many pictures; `FAX_LOUD=1`: where the old Rust stopped, if it did.)
        Some("fax") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            match args.get(1).map(|s| s.as_str()) {
                Some("speed") => faxcheck::speed(),
                _ => faxcheck::exact(&mut score),
            }
            score.bad as i32
        }
        // Films' and songs' files (26 December), by themselves. (`MEDIA_FILES=folder`: the
        // files to try; `MEDIA_ROUNDS=N`: how many times each is damaged; `MEDIA_LOUD=1`:
        // each damaged one the Rust stopped on. `media speed`: how long each way takes.)
        Some("media") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/media");
            for name in ["film", "mp4", "mkv", "avi", "song", "flac", "caf", "ogg", "mpeg", "media"] {
                six::part(&mut score, &folder, name);
            }
            match args.get(1).map(|s| s.as_str()) {
                Some("speed") => mediacheck::speed(),
                _ => mediacheck::exact(&mut score),
            }
            score.bad as i32
        }
        // (One way's reading of one file, for `media`, which runs it in a process of its own.)
        Some("media-said") => {
            mediacheck::said_apart(args.get(1).map_or("", |s| s.as_str()), args.get(2).map_or("", |s| s.as_str()));
            0
        }
        // The Files window (25 December), by itself. (`FILES_ROUNDS=N`: how many windows are
        // made up; `FILES_PLAIN=1`: the part as instructions; `FILES_LOUD=1`: where the old Rust
        // stopped, if it did.)
        Some("files") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            six::part(&mut score, &folder, "filesui");
            match args.get(1).map(|s| s.as_str()) {
                Some("speed") => filescheck::speed(),
                _ => filescheck::exact(&mut score),
            }
            score.bad as i32
        }
        // The Settings window's pages (25 December), by themselves. (`SETTINGS_ROUNDS=N`: how
        // many windows are made up; `SETTINGS_LOUD=1`: where the old Rust stopped, if it did.)
        Some("settings") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            six::part(&mut score, &folder, "settingsui");
            match args.get(1).map(|s| s.as_str()) {
                Some("speed") => settingscheck::speed(),
                _ => settingscheck::exact(&mut score),
            }
            score.bad as i32
        }
        // The PDF window's frame (29 December), by itself. (`PDFUI_ROUNDS=N`: how many windows
        // are made up; `PDFUI_PLAIN=1`: the part as instructions; `PDFUI_LOUD=1`: where the
        // old Rust stopped, if it did.)
        Some("pdfui") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../apps/docs/src");
            six::part(&mut score, &folder, "pdfui");
            pdfuicheck::exact(&mut score);
            score.bad as i32
        }
        // The taskbar (29 December), by itself. (`DOCK_ROUNDS=N`: how many are made up;
        // `DOCK_PLAIN=1`: the part as instructions; `DOCK_LOUD=1`: where the old Rust
        // stopped, if it did.)
        Some("dock") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            six::part(&mut score, &folder, "dockui");
            dockcheck::exact(&mut score);
            score.bad as i32
        }
        // The Applications menu (30 December), by itself. (`MENU_ROUNDS`, `MENU_PLAIN`,
        // `MENU_LOUD`, as the taskbar's.)
        Some("menu") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            six::part(&mut score, &folder, "menuui");
            menucheck::exact(&mut score);
            score.bad as i32
        }
        // Bravo's compiler in Bravo (30 December), by itself. (`COMPILER_ROUNDS`,
        // `COMPILER_PLAIN`, `COMPILER_LOUD`.)
        Some("compiler") if args.get(1).map(String::as_str) == Some("kits") => {
            print!("{}", compilercheck::kits_file());
            0
        }
        Some("compiler") if args.get(1).map(String::as_str) == Some("speed") => {
            compilercheck::speed();
            0
        }
        Some("compiler") if args.get(1).map(String::as_str) == Some("parts") => {
            compilercheck::parts_speed(&args[2..]);
            0
        }
        Some("compiler") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            compilercheck::all(&mut score, &folder);
            score.bad as i32
        }
        // Audio CDs (25 December), by themselves.
        Some("audiocd") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            six::part(&mut score, &folder, "audiocd");
            cdaudio::exact(&mut score);
            score.bad as i32
        }
        // BitLocker (25 December), by itself. (`bitlocker all`: Windows' volumes opened every
        // way they can be, a few seconds each; `bitlocker speed`: only how long it takes.)
        Some("bitlocker") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            six::part(&mut score, &folder, "bitlocker");
            match args.get(1).map(|s| s.as_str()) {
                Some("speed") => {
                    host_parts::with_machine_code(|code| {
                        bravo::native::make(code, &mut |b| runnable(b));
                    });
                    bitlk::speed();
                }
                all => bitlk::exact(&mut score, all == Some("all")),
            }
            score.bad as i32
        }
        // The PDF reader's way round a file (24 December), by itself. (`pdf speed`: only how
        // long it takes.)
        // A TrueType font cut down to the shapes a new PDF uses (28 December), held to the
        // Rust it was: `ttf [ROUNDS]`. (`ttf speed`: only how long it takes.)
        Some("ttf") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            if args.get(1).map(|s| s.as_str()) == Some("speed") {
                ttfcheck::speed();
            } else {
                ttfcheck::exact(&mut score, args.get(1).and_then(|n| n.parse().ok()).unwrap_or(200));
            }
            score.bad as i32
        }
        Some("pdf") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            if args.get(1).map(|s| s.as_str()) == Some("speed") {
                host_parts::with_machine_code(|code| {
                    bravo::native::make(code, &mut |b| runnable(b));
                });
                pdfcheck::speed();
            } else if args.get(1).map(|s| s.as_str()) == Some("words") {
                // (Only what the made-up pages say.)
                pdfcheck::words_only(&mut score);
            } else if args.get(1).map(|s| s.as_str()) == Some("functions") {
                // (Only the colour functions: `pdf functions [ROUNDS]`, or `pdf functions speed`.)
                if args.get(2).map(|s| s.as_str()) == Some("speed") {
                    pdfcheck::functions_speed();
                } else {
                    pdfcheck::functions_only(&mut score, args.get(2).and_then(|n| n.parse().ok()).unwrap_or(400));
                }
            } else if args.get(1).map(|s| s.as_str()) == Some("fonts") {
                // (Only what a font's dictionary says: `pdf fonts [ROUNDS]`, or `pdf fonts speed`.)
                if args.get(2).map(|s| s.as_str()) == Some("speed") {
                    fontscheck::speed();
                } else {
                    fontscheck::exact(&mut score, args.get(2).and_then(|n| n.parse().ok()).unwrap_or(600));
                }
            } else if args.get(1).map(|s| s.as_str()) == Some("type1") {
                // (Only the Type 1 fonts: `pdf type1 [ROUNDS]`, or `pdf type1 speed`.)
                if args.get(2).map(|s| s.as_str()) == Some("speed") {
                    type1check::speed();
                } else {
                    type1check::exact(&mut score, args.get(2).and_then(|n| n.parse().ok()).unwrap_or(600));
                }
            } else {
                pdfcheck::exact(&mut score, 400);
            }
            score.bad as i32
        }
        // An app run as a script says (`bravotest app FILE.bravo SCRIPT.in`), told the short
        // way, as the apps of Theos's own are held to theirs: for writing such a script.
        Some("app") => {
            let source = file(&args);
            let answers = args.get(2).and_then(|p| crate::seen::text(p).ok()).unwrap_or_default();
            print!("{}", told_app(&source, &answers, &used()));
            0
        }
        // Listening: what's said in sound files, or the words wrong in so many utterances.
        Some("listen") => {
            if args.len() > 1 {
                return listencheck::hear(&args[1..]);
            }
            let mut score = Score { checks: 0, bad: 0, bless: false };
            six::part(&mut score, &crate::host_parts::home().join("../../src/parts"), "listen");
            six::part(&mut score, &crate::host_parts::home().join("../../src/parts"), "listen_writer");
            listencheck::exact(&mut score);
            six::part(&mut score, &crate::host_parts::home().join("../../src/parts"), "dictation");
            listencheck::exact_dictation(&mut score);
            score.bad as i32
        }
        // What PDFs' pages say, as `pagewords.bravo` reads them.
        Some("pdf-words") => pdfcheck::words(&args[1..]),
        // NTFS's reading (22 December), by itself.
        Some("ntfs") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            six::part(&mut score, &folder, "ntfs");
            // (`bravotest ntfs speed`: only how long it takes.)
            // (`bravotest ntfs speed`: only how long it takes. `bravotest ntfs files IMAGE`:
            // every file's length and CRC-32 as the Rust that was replaced reads them, for
            // the kernel's `selftest=files` in the test machine to be held to.)
            match (args.get(1).map(|s| s.as_str()), args.get(2)) {
                (Some("speed"), _) => ntfscheck::speed(),
                (Some("profile"), _) => ntfscheck::profile(),
                (Some("files"), Some(image)) => return ntfscheck::files(Path::new(image)),
                _ => ntfscheck::exact(&mut score),
            }
            score.bad as i32
        }
        // Reading aloud's text side (24 December), by itself.
        Some("speaking") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            six::part(&mut score, &folder, "speaking");
            match args.get(1).map(|s| s.as_str()) {
                Some("speed") => speaking::speed(),
                _ => speaking::exact(&mut score),
            }
            score.bad as i32
        }
        // Partition tables (23 December), by themselves.
        Some("partitions") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            six::part(&mut score, &folder, "partitions");
            tables_check::exact(&mut score);
            score.bad as i32
        }
        // CDs, DVDs and the Mac's drives (23 December), by themselves.
        Some("discs") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            for p in ["iso", "udf", "mac"] {
                six::part(&mut score, &folder, p);
            }
            // (`bravotest discs speed`: only how long they take, beside the Rust.)
            // (`discs files IMAGE`: every file's length and CRC-32 as the Rust that was
            // replaced reads them, for the kernel's `selftest=files`.)
            match (args.get(1).map(|s| s.as_str()), args.get(2)) {
                (Some("speed"), _) => discs::speed(),
                (Some("files"), Some(image)) => return discs::files(Path::new(image)),
                _ => discs::exact(&mut score),
            }
            println!("{} checks, {} failed", score.checks, score.bad);
            score.bad as i32
        }
        // ext2/3/4's reading (22 December), by itself.
        Some("ext") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let folder = crate::host_parts::home().join("../../src/parts");
            six::part(&mut score, &folder, "ext");
            six::part(&mut score, &folder, "linux");
            // (`bravotest ext speed`: only how long it takes. `ext profile`: the part's
            // reader listing a big folder a hundred times. `ext files IMAGE`: every file's
            // length and CRC-32 as the Rust that was replaced reads them, for the kernel's
            // `selftest=files` in the test machine to be held to.)
            match (args.get(1).map(|s| s.as_str()), args.get(2)) {
                (Some("speed"), _) => extcheck::speed(),
                (Some("profile"), _) => extcheck::profile(),
                (Some("files"), Some(image)) => return extcheck::files(Path::new(image)),
                // (`bravotest ext owned`: only that an answer handed over as it is is its
                // holder's alone.)
                (Some("owned"), _) => {
                    owned(&mut score);
                    rows(&mut score);
                }
                // (`bravotest ext writes`: only the writing, both ways, step by step.
                // `EXTW_ONLY=name` for the volumes whose file's name has that in it,
                // `EXTW_ROUNDS=n` for more dice, `EXTW_FIRST=1` to stop at the first
                // difference.)
                (Some("writes"), _) => extwcheck::writes(&mut score),
                _ => {
                    extcheck::exact(&mut score);
                    owned(&mut score);
                    rows(&mut score);
                }
            }
            score.bad as i32
        }
        // The history of Theos's sources (1 January 2027): `bravotest history [pack|lines|door|git]`;
        // `bravotest history theos`: what it says of Theos's own repository, and how fast.
        Some("history") if args.get(1).is_some_and(|a| a == "theos") => match historycheck::on_theos() {
            Ok(()) => 0,
            Err(why) => {
                println!("{}", why);
                1
            }
        },
        Some("history") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            historycheck::exact(&mut score, args.get(1).map_or("", |s| s.as_str()));
            println!("{} checks, {} failed", score.checks, score.bad);
            score.bad as i32
        }
        // The heap's big blocks (2 January 2027), by themselves.
        Some("heap") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            heapcheck::exact(&mut score);
            println!("{} checks, {} failed", score.checks, score.bad);
            score.bad as i32
        }
        // Songs' tags and photos' EXIF (21 December), by themselves.
        Some("tags") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            tags::exact(&mut score, &crate::host_parts::home().join("../../src/parts"));
            score.bad as i32
        }
        // The five of 20 December, last, by themselves.
        Some("five") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            five::exact(&mut score, &crate::host_parts::home().join("../../src/parts"));
            score.bad as i32
        }
        // The seven of 20 December, later, by themselves.
        Some("seven") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            seven::exact(&mut score, &crate::host_parts::home().join("../../src/parts"));
            score.bad as i32
        }
        // The days and the sky against the Rust by themselves (for a profiler).
        Some("days") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            days_exact(&mut score, &crate::host_parts::home().join("../../src/parts"));
            score.bad as i32
        }
        // Every key of every layout in every state against the Rust (some minutes).
        Some("keys") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            let parts = crate::host_parts::home().join("../../src/parts");
            keys_exact(&mut score, &parts, 1);
            keys_typed(&mut score, &parts);
            score.bad as i32
        }
        Some("bench") => {
            bench();
            0
        }
        Some("cores") => {
            cores();
            0
        }
        // The program as the instructions it's carried out as (for whoever works on Bravo).
        Some("ins") => match compiled(&file(&args), &used()) {
            Err(problems) => {
                problems.iter().for_each(|p| println!("{}", p));
                1
            }
            Ok(code) => {
                // (`*`: an instruction with machine code of its own.)
                let covered = bravo::native::covered(&code);
                for (k, chunk) in code.chunks.iter().enumerate() {
                    let name = code.functions.get(k).map_or_else(|| format!("(the app's part {})", k - code.functions.len()), |f| f.name.clone());
                    let mine = covered.get(k).cloned().unwrap_or_default();
                    println!("{}: {} places, {} of them its names; {} of {} instructions with machine code", name, chunk.slots, chunk.locals, mine.iter().filter(|m| **m).count(), chunk.ops.len());
                    for (at, ins) in chunk.ops.iter().enumerate() {
                        // (`>`: where the interpreter goes into machine code.)
                        let way_in = matches!(chunk.fast.get(at), Some(bravo::code::Ins::Native(_)));
                        // (And the kind of what it reads or works out, where the types say.)
                        let reads = chunk.reads.get(at).filter(|k| !matches!(k, bravo::code::Kind::Other)).map_or(String::new(), |k| format!("  -> {:?}", k));
                        println!("  {}{}{:4}  line {:<4} {:?}{}", if way_in { '>' } else { ' ' }, if mine.get(at) == Some(&true) { '*' } else { ' ' }, at, bravo::line_of(chunk.lines[at]), ins, reads);
                    }
                    for (at, tree) in chunk.exprs.iter().enumerate() {
                        println!("  tree {}: {:?}", at, tree);
                    }
                }
                0
            }
        },
        // How much machine code each function makes, for a processor (this one's unless
        // named): to see where a program's machine code goes.
        Some("sizes") => {
            let source = file(&args);
            let folder = used();
            let processor = args.get(2).cloned().unwrap_or_else(|| String::from(if cfg!(target_arch = "aarch64") { "aarch64" } else { "x86_64" }));
            let own = NAMED.get().cloned().unwrap_or_default();
            match (bravo::compile_for(&source, &own, &mut |name| beside(&folder, name).map_err(|e| e.to_string()), false), bravo::native::layout()) {
                (Err(problems), _) => {
                    problems.iter().for_each(|p| println!("{}", p));
                    1
                }
                (_, None) => 1,
                (Ok(mut code), Some(lay)) => {
                    let mut total = 0;
                    bravo::native::make_named(&processor, lay, &mut code, &mut |b| {
                        total = b.len();
                        Some(0x1000_0000)
                    });
                    let covered = bravo::native::covered(&code);
                    let mut begins: Vec<(usize, usize)> = code.chunks.iter().enumerate().filter(|(_, c)| c.native != 0).map(|(k, c)| (c.native - 0x1000_0000, k)).collect();
                    begins.sort();
                    let mut rows = Vec::new();
                    for (i, &(at, k)) in begins.iter().enumerate() {
                        let size = begins.get(i + 1).map_or(total, |n| n.0) - at;
                        let chunk = &code.chunks[k];
                        let name = code.functions.get(k).map_or_else(|| format!("(the app's part {})", k - code.functions.len()), |f| f.name.clone());
                        let made = covered.get(k).map_or(0, |c| c.iter().filter(|m| **m).count());
                        rows.push((size, format!("{} (at {:#x})", name, at), chunk.ops.len(), made));
                    }
                    rows.sort_by(|a, b| b.0.cmp(&a.0));
                    println!("{} bytes of machine code for {}", total, processor);
                    for (size, name, ops, made) in rows {
                        println!("{:8} bytes  {:5} instructions, {:5} with machine code, {:5.1} bytes each  {}", size, ops, made, size as f64 / made.max(1) as f64, name);
                    }
                    0
                }
            }
        }
        Some("fuzz") => {
            let mut score = Score { checks: 0, bad: 0, bless: false };
            fuzz(&mut score, args.get(1).and_then(|n| n.parse().ok()).unwrap_or(200_000));
            score.bad as i32
        }
        // (`bravotest language`: everything but the parts, which take most of the time: for
        // the machine code of a processor that's played here, `docs/development.md`.)
        // (`bravotest questions`: what each part is asked where it runs: `questioncheck.rs`.)
        Some("questions") => {
            questioncheck::main(&args[1..]);
            0
        }
        // (`bravotest parts`: the kernel's parts and nothing else.)
        Some("parts") => {
            questioncheck::listen();
            let mut score = Score { checks: 0, bad: 0, bless: false };
            parts_exact(&mut score);
            println!();
            println!("{} checks, {} failed", score.checks, score.bad);
            (score.bad > 0) as i32
        }
        Some("bless" | "language") | None => {
            let parts = args.is_empty();
            let mut score = Score { checks: 0, bad: 0, bless: args.first().is_some_and(|a| a == "bless") };
            from_files(&mut score);
            if !score.bless {
                let unstable = IMAGE_UNSTABLE.load(Relaxed);
                score.check("every program kept as bytes reads back, and to the same bytes", unstable == 0, || format!("{} didn't", unstable));
                words_are_written_down(&mut score);
                the_guide_is_right(&mut score);
                shaders_are_right(&mut score);
                too_deep(&mut score);
                for_ever(&mut score, base);
                no_room(&mut score);
                asked_alike(&mut score);
                told_no_anywhere(&mut score, 1);
                engine_exact(&mut score);
                if parts {
                    parts_exact(&mut score);
                }
                fuzz(&mut score, 30_000);
                println!();
                println!("{} checks, {} failed", score.checks, score.bad);
            }
            (score.bad > 0) as i32
        }
        Some(other) => {
            eprintln!("bravotest: there's no `{}` (run, step, check, format, ins, bench, cores, fuzz, language, bless)", other);
            2
        }
    }
}

/// The cores, for work Bravo shares out: a thread for each piece but the first, which this
/// thread does itself (as Theos's own runner does).
/// `work(0)` to `work(n - 1)` shared out over the computer's cores: as many threads as
/// there are cores (this one among them), each taking the next piece that nobody has. (Not
/// a thread for every piece: a sum of a few hundred pieces is then a few hundred threads,
/// each with a stack of its own, which the suite's limit on memory doesn't allow.)
fn on_cores(n: usize, work: &(dyn Fn(usize) + Sync)) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let take = || loop {
        let k = next.fetch_add(1, Relaxed);
        if k >= n {
            break;
        }
        work(k);
    };
    std::thread::scope(|s| {
        let others: Vec<_> = (1..bravotest::math::par::threads().min(n)).map(|_| s.spawn(take)).collect();
        take();
        // (Each waited for until it's gone altogether: left to the scope, only its work is
        // sure to be done, and what a thread keeps for itself may be given back a moment
        // later, which a check of the memory still held sees when the cores are busy.)
        for other in others {
            if let Err(stopped) = other.join() {
                std::panic::resume_unwind(stopped);
            }
        }
    });
}

/// (A build that counts, `--features counted`: what machine code asked of Rust the most.)
#[cfg(feature = "counted")]
fn asked_said() {
    let (all, let_go) = bravotest::bravo::native::asked::taken();
    let most = std::env::var("ASKED").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    let times: u64 = all.iter().map(|a| a.0).sum();
    println!("asked of Rust by machine code {} times, by {} instructions; values let go of by Rust {} times; more rounds {} times", times, all.len(), let_go, bravotest::bravo::native::asked::rounds());
    let mut kinds = std::collections::BTreeMap::new();
    for (n, what) in &all {
        *kinds.entry(what.split(' ').next().unwrap_or("")).or_insert(0u64) += n;
    }
    println!("by kind: {:?}", kinds);
    let [none, time] = bravotest::bravo::native::asked::stocks();
    println!("memory for machine code's stock asked for {} times, and {} times because it was time to ask", none, time);
    for (n, what) in bravotest::bravo::native::asked::went().iter().take(most) {
        println!("{:>9}  let go: {}", n, what);
    }
    for (n, what) in all.iter().take(most) {
        println!("{:>9}  {}", n, what.chars().take(260).collect::<String>());
    }
}

fn main() {
    // (The parts' sources are read through `seen`, so a group is made again when one changes.)
    let _ = host_parts::READER.set(|path| seen::text(path));
    host_parts::processor();
    // As many cores as the computer has (`BRAVO_CORES=1` for none but this one).
    let cores = std::env::var("BRAVO_CORES").ok().and_then(|c| c.parse().ok()).unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()));
    if cores > 1 {
        bravotest::math::par::set_runner(on_cores, cores.min(16));
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    // (`BRAVO_SURE=1`: every program made sure of each time its machine code comes back.)
    host_parts::sure();
    // Everything on a thread with the stack a Theos app has.
    let worker = std::thread::Builder::new().stack_size(APP_STACK).spawn(move || work(args)).expect("starting a thread");
    let done = worker.join().unwrap_or(101);
    #[cfg(feature = "counted")]
    asked_said();
    std::process::exit(done);
}

/// `bravotest engine`: the first part of Theos's kernel written in Bravo, the deflate
/// unpacker (`tests/engine/inflate.bravo`), held against Theos's own in Rust (`src/flate.rs`):
/// bytes packed by the Rust packer are unpacked by the Bravo program, which must give back
/// the very bytes they were packed from; each is timed, the Bravo with machine code and with
/// the interpreter alone.
/// `bravotest engine`: the deflate unpacker in Bravo timed against the Rust one (each the
/// quickest of five runs). `bravotest engine native`: only with machine code, the text
/// fifty times over, for a profiler to look at.
fn engine(only_native: bool) -> i32 {
    // (Timed as the kernel runs: with no count of memory kept. Nothing here checks it.)
    COUNTED.store(false, Relaxed);
    let here = crate::host_parts::home();
    let source = crate::seen::text(here.join("tests/engine/inflate.bravo")).expect("tests/engine/inflate.bravo");
    // How long a program takes to be made ready (as Theos does each time one starts: read
    // and checked, turned into instructions, then machine code), best of five.
    for (name, path) in [("the unpacker", here.join("tests/engine/inflate.bravo")), ("the Calculator", here.join("../../apps/bravo/calculator.bravo"))].into_iter().filter(|_| !only_native) {
        let text = crate::seen::text(&path).expect("a program");
        let (mut checked, mut machine, mut bytes, mut kept, mut read_back) = (Duration::MAX, Duration::MAX, 0, 0, Duration::MAX);
        for _ in 0..5 {
            let t = Instant::now();
            let Ok(mut code) = bravo::compile_for(&text, "", &mut |_| Err(String::from("none")), false) else { break };
            checked = checked.min(t.elapsed());
            let t = Instant::now();
            let mut made = Vec::new();
            bytes = bravo::native::make(&mut code, &mut |b| {
                made = b.to_vec();
                runnable(b)
            });
            machine = machine.min(t.elapsed());
            // And kept as bytes, then read back with its machine code put in place (as
            // Theos does for a program opened again).
            let image = bravo::image::to_bytes(&code, Some(&made));
            kept = image.len();
            let t = Instant::now();
            let again = bravo::image::from_bytes(&image, &mut runnable);
            read_back = read_back.min(t.elapsed());
            assert!(again.is_some_and(|c| c.enter != 0), "the program kept as bytes read back with its machine code");
        }
        println!("{} ({} lines): read and checked in {:.2} ms, machine code ({} bytes) in {:.2} ms; kept as {} bytes, read back in {:.2} ms", name, text.lines().count(), checked.as_secs_f64() * 1e3, bytes, machine.as_secs_f64() * 1e3, kept, read_back.as_secs_f64() * 1e3);
    }
    // A call from Rust, as the kernel calls its parts: of a function that only gives back a
    // number, and of one that adds up a list of 48 it's handed (the quickest of ten thousand).
    if !only_native {
        let text = "function one() returns whole\n    return 1\nend\n\nfunction total(xs: list of whole) returns whole\n    var sum = 0\n    for each x in xs\n        sum = sum + x\n    end\n    return sum\nend\n";
        if let Ok(code) = compiled(text, &here.join("tests/engine")) {
            let mut kept = bravo::run::Kept::default();
            let mut out = Out::new(1 << 20);
            let xs = Value::List(bravo::share::Counted::new(bravo::run::Items((1..=48).map(Value::Whole).collect())));
            for (name, args) in [("one", Vec::new()), ("total", vec![xs])] {
                let mut best = Duration::MAX;
                for _ in 0..10_000 {
                    let t = Instant::now();
                    let _ = bravo::run::call_keeping(&code, name, args.clone(), &mut out, Limits { share: false, ..Limits::default() }, &mut kept);
                    best = best.min(t.elapsed());
                }
                println!("a call from Rust of `{}`: {:.2} us", name, best.as_secs_f64() * 1e6);
            }
        }
        // A key pressed, as the kernel's keys in Bravo type it: é on a French keyboard.
        let parts = here.join("../../src/parts");
        if let Ok(code) = compiled(&crate::seen::text(parts.join("keys.bravo")).unwrap_or_default(), &parts) {
            let mut kept = bravo::run::Kept::default();
            let mut best = Duration::MAX;
            for _ in 0..10_000 {
                let args = vec![Value::Whole(0), Value::Text(bravo::share::Counted::new(String::new())), Value::Whole(3), Value::Whole(10)];
                let t = Instant::now();
                let _ = std::hint::black_box(part_call(&code, "feed", args, &mut kept));
                best = best.min(t.elapsed());
            }
            println!("a key typed by the keys in Bravo: {:.2} us", best.as_secs_f64() * 1e6);
        }
        // What was meant despite a slip, looked for among 5,000 names (as `bravotest seven`
        // holds it against the Rust), each the quickest of five.
        if let Ok(code) = compiled(&crate::seen::text(parts.join("fuzzy.bravo")).unwrap_or_default(), &parts) {
            let mut r = 5u64;
            let mut next = || {
                r ^= r << 13;
                r ^= r >> 7;
                r ^= r << 17;
                r
            };
            let names: Vec<String> = (0..5000).map(|_| (0..3).map(|_| (0..4 + next() % 6).map(|_| (b'a' + (next() % 26) as u8) as char).collect::<String>()).collect::<Vec<_>>().join(" ")).collect();
            let typed = vec![String::from("holidyas")];
            let (mut rust, mut bravo) = (Duration::MAX, Duration::MAX);
            let mut kept = bravo::run::Kept::default();
            for _ in 0..5 {
                let t = Instant::now();
                let _ = std::hint::black_box(names.iter().filter(|n| reference::fuzzy::near_all(n, &typed).is_some()).count());
                rust = rust.min(t.elapsed());
                let list = |v: &[String]| Value::List(bravo::share::Counted::new(bravo::run::Items(v.iter().map(|s| Value::Text(bravo::share::Counted::new(s.clone()))).collect())));
                let args = vec![list(&names), list(&typed)];
                let t = Instant::now();
                let _ = std::hint::black_box(part_call(&code, "near_alls", args, &mut kept));
                bravo = bravo.min(t.elapsed());
            }
            println!("5,000 names looked through for a slip: Rust {:.1} ms; Bravo with machine code {:.1} ms ({:.1} times Rust)", rust.as_secs_f64() * 1e3, bravo.as_secs_f64() * 1e3, bravo.as_secs_f64() / rust.as_secs_f64());
        }
    }
    let code = match compiled(&source, &here.join("tests/engine")) {
        Ok(c) => c,
        Err(problems) => {
            problems.iter().for_each(|p| eprintln!("{}", p));
            return 1;
        }
    };
    // What's packed: text (this language's own description), bytes that don't pack (as a
    // file already packed), a short phrase (the fixed codes), and long runs (matches that
    // run into themselves).
    let text = std::fs::read(here.join("../../docs/language.md")).expect("docs/language.md");
    let mut noise = Vec::new();
    let mut x = 0x2545_F491u32;
    for _ in 0..20_000 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        noise.push((x >> 24) as u8);
    }
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("docs/language.md", text),
        ("bytes that don't pack", noise),
        ("a short phrase", b"hello hello hello, said the parrot".to_vec()),
        ("long runs", (0..60_000).map(|i| if i % 5000 < 4000 { 0 } else { (i % 7) as u8 }).collect()),
    ];
    let mut bad = 0;
    for (name, data) in &cases {
        let packed = bravotest::flate::deflate(data);
        let t = Instant::now();
        let mut rust = Duration::MAX;
        for _ in 0..5 {
            let t = Instant::now();
            let back = bravotest::flate::inflate(&packed, usize::MAX).expect("Rust unpacks its own");
            rust = rust.min(t.elapsed());
            assert_eq!(&back, data);
        }
        let _ = t;
        if only_native {
            for _ in 0..if name.starts_with("docs") { 50 } else { 0 } {
                let mut out = Out::new(1 << 30);
                out.byte_files.insert(String::from("packed.bin"), packed.clone());
                let _ = bravo::run::run(&code, &mut out, Limits { native: true, ..Limits::default() });
            }
            continue;
        }
        let mut line = format!("{}: {} bytes packed to {}; Rust {:.2} ms", name, data.len(), packed.len(), rust.as_secs_f64() * 1000.0);
        for native in [true, false] {
            let mut took = Duration::MAX;
            let (mut stopped, mut same) = (None, true);
            for _ in 0..5 {
                let mut out = Out::new(1 << 30);
                out.byte_files.insert(String::from("packed.bin"), packed.clone());
                let t = Instant::now();
                stopped = stopped.or(bravo::run::run(&code, &mut out, Limits { native, ..Limits::default() }).err());
                took = took.min(t.elapsed());
                same &= out.byte_files.get("out.bin").is_some_and(|b| b == data);
            }
            if let Some(s) = stopped {
                line += &format!("; Bravo stopped at line {}: {}", s.line, s.message);
                bad += 1;
                continue;
            }
            if !same {
                bad += 1;
            }
            line += &format!("; Bravo {} {:.1} ms ({:.0} times Rust){}", if native { "with machine code" } else { "interpreted" }, took.as_secs_f64() * 1000.0, took.as_secs_f64() / rust.as_secs_f64(), if same { "" } else { " NOT THE SAME BYTES" });
        }
        println!("{}", line);
    }
    // The kernel's EDID reader in Bravo (`src/parts/edid.bravo`) against `src/edid.rs`: an
    // EDID read (its timings, HDMI or not, the range), each the quickest of five, on the
    // made ones.
    if !only_native {
        let folder = here.join("../../src/parts");
        if let Ok(code) = crate::seen::text(folder.join("edid.bravo")).map_err(|_| ()).and_then(|s| compiled(&s, &folder).map_err(|_| ())) {
            for (name, e) in made_edids() {
                let rust = (0..5).map(|_| {
                    let t = Instant::now();
                    std::hint::black_box(edid_in_rust(std::hint::black_box(&e)));
                    t.elapsed()
                }).min().unwrap_or_default();
                let mut line = format!("the EDID reader on {} EDID: Rust {:.1} us", name, rust.as_secs_f64() * 1e6);
                for native in [true, false] {
                    let mut kept = bravo::run::Kept::default();
                    let _ = edid_keeping(&code, &e, native, &mut kept);
                    let took = (0..5).map(|_| {
                        let t = Instant::now();
                        let _ = std::hint::black_box(edid_keeping(&code, &e, native, &mut kept));
                        t.elapsed()
                    }).min().unwrap_or_default();
                    line += &format!("; Bravo {} {:.1} us ({:.0} times Rust)", if native { "with machine code" } else { "interpreted" }, took.as_secs_f64() * 1e6, took.as_secs_f64() / rust.as_secs_f64());
                }
                // (And each of its three functions by itself, with machine code.)
                let mut each = Vec::new();
                let mut kept = bravo::run::Kept::default();
                for function in ["timings", "is_hdmi", "range_selectable"] {
                    let took = (0..6).map(|_| {
                        let mut out = Out::new(64 << 20);
                        let given = vec![Value::Bytes(bravo::share::Counted::new(bravo::run::Packed(e.clone())))];
                        let t = Instant::now();
                        let _ = std::hint::black_box(bravo::run::call_keeping(&code, function, given, &mut out, Limits { share: false, ..Limits::default() }, &mut kept));
                        t.elapsed()
                    }).skip(1).min().unwrap_or_default();
                    each.push(format!("{} {:.1}", function, took.as_secs_f64() * 1e6));
                }
                line += &format!(" ({} us)", each.join(", "));
                println!("{}", line);
            }
        }
    }
    if bad == 0 {
        println!("ok    the Bravo unpacker gave back every byte, as the Rust one does");
        0
    } else {
        println!("FAIL  {} runs of the Bravo unpacker went wrong", bad);
        1
    }
}

/// The kernel's parts written in Bravo give the very bytes their Rust ones give, with machine
/// code and without (the times are `bravotest engine`'s).
/// Monitors' EDIDs made as monitors have them (`edid::examples`).
fn made_edids() -> Vec<(String, Vec<u8>)> {
    bravotest::edid::examples().into_iter().map(|(name, e)| (String::from(name), e)).collect()
}

/// Real monitors' EDIDs, where this computer has some: those Theos saved in its logs on
/// real PCs (copied into ~/.cache by whoever looks at them). They're the person's, and
/// aren't kept in the repository.
fn real_edids() -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let Some(home) = std::env::var_os("HOME") else { return out };
    let mut folders: Vec<PathBuf> = ["theos-stick-logs", "theos-nv", "solon-nv"].iter().map(|f| Path::new(&home).join(".cache").join(f)).collect();
    while let Some(dir) = folders.pop() {
        let Ok(list) = std::fs::read_dir(&dir) else { continue };
        for entry in list.flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.file_name().is_some_and(|n| n.to_string_lossy().to_uppercase().contains("EDID")) {
                if let Ok(bytes) = std::fs::read(&path) {
                    if !bytes.is_empty() && bytes.len() <= 4096 {
                        out.push((path.display().to_string(), bytes));
                    }
                }
            }
        }
    }
    // (Each monitor once: the same one is in many logs.)
    out.sort();
    let mut seen = std::collections::HashSet::new();
    out.retain(|(_, bytes)| seen.insert(bytes.clone()));
    out
}

/// What the EDID reader in Bravo says of one EDID, as the Rust one says it: every timing
/// (its clock, the nine numbers, the two truths), whether it's HDMI, whether the range can
/// be chosen.
type Said = (Vec<(u32, u32, u32, u32, u32, u32, u32, u32, u32, bool, bool)>, bool, bool);

fn edid_in_rust(e: &[u8]) -> Said {
    use bravotest::edid;
    let ts = edid::timings(e).into_iter().map(|t| (t.clock_khz, t.hact, t.hss, t.hse, t.htot, t.vact, t.vss, t.vse, t.vtot, t.hpos, t.vpos)).collect();
    (ts, edid::is_hdmi(e), edid::range_selectable(e))
}

fn edid_in_bravo(code: &bravo::code::Code, e: &[u8], native: bool) -> Result<Said, String> {
    edid_keeping(code, e, native, &mut bravo::run::Kept::default())
}

/// The same with the program's constants kept from one call to the next, as the kernel
/// keeps them (`src/parts.rs`).
fn edid_keeping(code: &bravo::code::Code, e: &[u8], native: bool, kept: &mut bravo::run::Kept) -> Result<Said, String> {
    let bytes = || Value::Bytes(bravo::share::Counted::new(bravo::run::Packed(e.to_vec())));
    let mut out = Out::new(64 << 20);
    let limits = Limits { native, share: false, ..Limits::default() };
    let mut call = |out: &mut Out, name: &str| bravo::run::call_keeping(code, name, vec![bytes()], out, limits, kept).map_err(|s| format!("{} stopped at line {}: {}", name, s.line, s.message));
    let Value::List(items) = call(&mut out, "timings")? else { return Err(String::from("timings gave back something that isn't a list")) };
    let mut ts = Vec::new();
    for item in items.iter() {
        let Value::Record(_, f) = item else { return Err(String::from("a timing that isn't a record")) };
        let n = |k: usize| match f.get(k) {
            Some(Value::Whole(w)) => *w as u32,
            _ => u32::MAX,
        };
        let yes = |k: usize| matches!(f.get(k), Some(Value::Truth(true)));
        ts.push((n(0), n(1), n(2), n(3), n(4), n(5), n(6), n(7), n(8), yes(9), yes(10)));
    }
    let truth = |v: Value| matches!(v, Value::Truth(true));
    Ok((ts, truth(call(&mut out, "is_hdmi")?), truth(call(&mut out, "range_selectable")?)))
}

/// What Theos's kernel worked out in Rust before its parts in Bravo did (kept here to hold
/// them against): the holidays (`src/holidays.rs`), the sun and the moon (`src/math/sun.rs`),
/// and the towns with their daylight saving (`src/places.rs`), until 19 December 2026.
mod five;
mod tags;

// The FAT family's readers, old and new, side by side on the host (`fatcheck`).
extern crate alloc;
/// (The kernel's log, which the readers write to now and then: not wanted here.)
macro_rules! kprintln {
    ($($t:tt)*) => {{
        crate::logged(format_args!($($t)*));
    }};
}
thread_local! {
    /// What the file systems wrote to the kernel's log while it was listened to (`listen`).
    static LOG: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}
/// (A line for the kernel's log: kept if it's being listened to.)
fn logged(line: std::fmt::Arguments) {
    LOG.with(|l| {
        if let Some(lines) = l.borrow_mut().as_mut() {
            lines.push(line.to_string());
        }
    });
}
/// What `work` writes to the kernel's log, with what it gives.
#[allow(dead_code)]
fn listen<T>(work: impl FnOnce() -> T) -> (T, Vec<String>) {
    LOG.with(|l| *l.borrow_mut() = Some(Vec::new()));
    let out = work();
    (out, LOG.with(|l| l.borrow_mut().take()).unwrap_or_default())
}
mod fatcheck;
mod ntfscheck;
mod extcheck;
mod extwcheck;
mod fatmore;
mod input;
mod discs;
mod bitlk;
mod cdaudio;
mod faxcheck;
mod filescheck;
// The films' and songs' files: the program in Bravo asked as the kernel asks it, and the Rust
// that read them (`media`, `video`), held together by `mediacheck`.
mod media;
mod mediacheck;
mod listencheck;
#[path = "mediapart_host.rs"]
mod mediapart;
mod video;
/// (The records of the Files window's part, and which rows are handed to it.)
#[path = "../../../src/filesfacts.rs"]
mod filesfacts;
#[path = "../../../src/filesacts.rs"]
mod filesacts;
mod pdfuicheck;
mod dockcheck;
#[path = "../../../src/dockfacts.rs"]
mod dockfacts;
mod menucheck;
mod asmcheck;
mod compilercheck;
#[path = "../../../src/menufacts.rs"]
mod menufacts;
/// (The records of the PDF window's part, as the docs program hands them over.)
#[path = "../../../apps/docs/src/pdfuifacts.rs"]
mod pdfuifacts;
mod settingscheck;
/// (The window's own kinds of things, and each made from what the part gives.)
#[path = "../../../src/settingsacts.rs"]
#[allow(dead_code)]
mod settingsacts;
/// (The records of the Settings window's part, as the kernel hands them over.)
#[path = "../../../src/settingsfacts.rs"]
mod settingsfacts;
mod speaking;
#[allow(dead_code)]
mod speech_old;
#[allow(dead_code)]
mod speech_new;
mod tables_check;
#[allow(dead_code)]
#[path = "../../../src/xz.rs"]
mod xz;
/// (How many times a one-at-a-time check of the ext writer goes round: none once something
/// has been found different and only the first difference is wanted, `EXTW_FIRST`.)
fn extcheck_rounds(n: usize, wrong: &[String]) -> usize {
    if !wrong.is_empty() && std::env::var_os("EXTW_FIRST").is_some() {
        0
    } else {
        n
    }
}
mod fsshim;
mod host_parts;
mod questioncheck;
/// What the PDF reader asks its program in Bravo through.
mod pdfpart {
    pub use crate::host_parts::{Counted, Row, Value};
    pub fn ask(function: &str, args: Vec<Value>) -> Option<Value> {
        change(function, args).0
    }
    pub fn change(function: &str, args: Vec<Value>) -> (Option<Value>, Option<Value>) {
        crate::host_parts::change_here("pdf", function, args)
    }
    pub fn record_of(name: &str) -> Option<u32> {
        crate::host_parts::record_of("pdf", name)
    }
    pub fn choice_of(name: &str) -> Option<u16> {
        crate::host_parts::choice_of("pdf", name)
    }
}
#[allow(dead_code)]
mod pdf_new;
mod pdfcheck;
mod type1check;
mod fontscheck;
mod ttfcheck;
/// (The kernel's own reader of TrueType, OpenType and compact fonts, in which the PDF
/// reader looks up a font's glyphs: as it is in the kernel.)
#[path = "../../../src/fontfile/mod.rs"]
#[allow(dead_code, unused_imports)]
mod fontfile;
/// (Theos's own fonts, as far as the PDF reader names them: which of them stands in for a
/// font a file doesn't carry. The tool has none of their files, and nothing it checks asks
/// for a stand-in's width or its outline.)
#[allow(dead_code)]
mod font {
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Face {
        Sans,
        SansBold,
        SansItalic,
        SansBoldItalic,
        Serif,
        SerifBold,
        SerifItalic,
        SerifBoldItalic,
        Math,
        Mono,
    }
    impl Face {
        const ALL: [Face; 8] = [Face::Sans, Face::SansBold, Face::SansItalic, Face::SansBoldItalic, Face::Serif, Face::SerifBold, Face::SerifItalic, Face::SerifBoldItalic];
        pub fn new(serif: bool, bold: bool, italic: bool) -> Face {
            Self::ALL[(serif as usize) * 4 + (italic as usize) * 2 + bold as usize]
        }
    }
    pub struct Fonts;
    impl Fonts {
        pub fn face(&mut self, _: Face) -> &crate::fontfile::Face<'static> {
            unimplemented!("the tool has none of Theos's own fonts")
        }
        pub fn char_units(&mut self, _: Face, _: char) -> i32 {
            unimplemented!("the tool has none of Theos's own fonts")
        }
        pub fn vmetrics(&mut self, _: Face) -> (i32, i32, i32, i32) {
            unimplemented!("the tool has none of Theos's own fonts")
        }
    }
    /// (A lock that hands over what it holds, as the kernel's does.)
    pub struct Lock(std::sync::Mutex<Fonts>);
    impl Lock {
        pub fn lock(&self) -> std::sync::MutexGuard<'_, Fonts> {
            self.0.lock().unwrap_or_else(|e| e.into_inner())
        }
    }
    pub static FONTS: Lock = Lock(std::sync::Mutex::new(Fonts));
}
/// (Theos's unpacker in Rust, which the PDF reader's filters use.)
mod flate {
    pub use bravotest::flate::*;
}
/// (What `src/fs/fat.rs` asks the kernel's parts through, here run on the host.)
mod parts {
    pub use crate::host_parts::{ask, ask_values, ask_with, change_with, run_changing, Val, Value};
}
mod rtc {
    pub fn fat_timestamp() -> u32 {
        0x5A8B_6000
    }
}
/// (The checksums `src/fs/ext4w.rs` takes from the mathematics core.)
mod math {
    pub mod check {
        pub use bravotest::math::check::*;
    }
    pub mod aes {
        pub use bravotest::math::aes::*;
    }
}
mod msc {
    pub const BIG_XFER: usize = 1 << 20;
}
#[allow(dead_code)]
mod fs_new;
#[allow(dead_code)]
mod fs_old;
mod seven;
mod historybase;
mod heapcheck;
mod historycheck;
mod six;

mod reference {
    #[allow(dead_code)]
    pub mod pdf;
    #[allow(dead_code)]
    pub mod pdfui;
    #[allow(dead_code)]
    pub mod pdfpages;
    #[allow(dead_code)]
    pub mod dockui;
    #[allow(dead_code)]
    pub mod menuui;
    #[allow(dead_code)]
    pub mod pdfadded;
    #[allow(dead_code)]
    pub mod holidays;
    #[allow(dead_code)]
    pub mod tags;
    #[allow(dead_code)]
    pub mod places;
    #[allow(dead_code)]
    pub mod sun;
    #[allow(dead_code)]
    pub mod keymaps;
    #[allow(dead_code)]
    pub mod keys;
    pub mod smbios;
    #[allow(dead_code)]
    pub mod later;
    #[allow(dead_code)]
    pub mod people;
    #[allow(dead_code)]
    pub mod contacts;
    #[allow(dead_code)]
    pub mod hwmon;
    #[allow(dead_code)]
    pub mod battery;
    #[allow(dead_code)]
    pub mod spell;
    #[allow(dead_code)]
    pub mod fuzzy;
    pub mod search;
    pub mod notes;
    #[allow(dead_code)]
    pub mod calendar;
    #[allow(dead_code)]
    pub mod processor;
    pub mod thermal;
    pub mod brightness;
    pub mod devices;
    #[allow(dead_code)]
    pub mod tables;
    pub mod network;
    #[allow(dead_code)]
    pub mod mail;
    pub mod settings;
    pub mod settingsui;
    pub mod filesui;
}

/// One of a part's functions called with these values.
fn part_call(code: &bravo::code::Code, name: &str, args: Vec<Value>, kept: &mut bravo::run::Kept) -> Result<Value, String> {
    let mut out = Out::new(256 << 20);
    bravo::run::call_keeping(code, name, args, &mut out, Limits { share: false, ..Limits::default() }, kept).map_err(|s| format!("{} stopped at line {}: {}", name, s.line, s.message))
}

fn text_of(v: &Value) -> String {
    if let Value::Text(t) = v { t.to_string() } else { String::from("?") }
}

/// A part's answer as a truth or a whole number (None: it isn't one, or it stopped).
fn truth_got(v: &Result<Value, String>) -> Option<bool> {
    if let Ok(Value::Truth(t)) = v { Some(*t) } else { None }
}

fn whole_got(v: &Result<Value, String>) -> Option<i64> {
    if let Ok(Value::Whole(w)) = v { Some(*w) } else { None }
}

fn number_of(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => Some(*n),
        Value::Whole(w) => Some(*w as f64),
        _ => None,
    }
}

/// The days of the year (`src/parts/dates.bravo`) and the towns, the sun and the moon
/// (`sky.bravo`) against the Rust they replaced: every day's holiday in every country from
/// 1950 to 2149, daylight saving on every day of those years and every hour of the days
/// the clocks change, and the sun and moon over every town on two days of every month for
/// eleven years, to the last bit; and the dates and PyEphem's times `tools/mathtest` held
/// the Rust to.
fn days_exact(score: &mut Score, folder: &Path) {
    use reference::{holidays, places, sun};
    let mut codes = Vec::new();
    for name in ["dates", "sky"] {
        let Ok(source) = crate::seen::text(folder.join(format!("{}.bravo", name))) else {
            score.check(&format!("parts: src/parts/{}.bravo is there", name), false, String::new);
            return;
        };
        match bravo::format(&source) {
            Err(p) => score.check(&format!("parts/{} is in the standard form", name), false, || format!("{}", p)),
            Ok(formatted) => score.check(&format!("parts/{} is in the standard form", name), formatted == source, || differ(&source, &formatted)),
        }
        let code = compiled(&source, folder);
        score.check(&format!("parts: {} in Bravo passes the checker", name), code.is_ok(), || format!("{:?}", code.as_ref().err()));
        let Ok(code) = code else { return };
        codes.push(code);
    }
    let (dates, sky) = (&codes[0], &codes[1]);
    let (mut kd, mut ks) = (bravo::run::Kept::default(), bravo::run::Kept::default());
    let w = |n: i64| Value::Whole(n);
    // Every day's holiday, in every country.
    const COUNTRIES: [holidays::Country; 18] = {
        use holidays::Country::*;
        [Us, Ca, Mx, Gb, Ie, Fr, De, Nl, Es, It, Pt, Se, Fi, Pl, Gr, Au, Nz, Other]
    };
    let mut wrong = Vec::new();
    let mut days = 0;
    for (c, country) in COUNTRIES.iter().enumerate() {
        for y in 1950..2150u16 {
            for m in 1..=12u8 {
                let got = part_call(dates, "month_holidays", vec![w(c as i64), w(y as i64), w(m as i64)], &mut kd);
                let Ok(Value::List(items)) = got else {
                    wrong.push(format!("{:?} {}-{}: {:?}", country, y, m, got.as_ref().err()));
                    break;
                };
                for d in 1..=places::days_in_month(y, m) {
                    days += 1;
                    let want = holidays::holiday_in(*country, y, m, d).unwrap_or("");
                    let have = items.get(d as usize - 1).map(text_of).unwrap_or_default();
                    if have != want && wrong.len() < 3 {
                        wrong.push(format!("{:?} {}-{:02}-{:02}: Rust {:?}, Bravo {:?}", country, y, m, d, want, have));
                    }
                }
            }
        }
    }
    score.check(&format!("parts: the holidays in Bravo are Rust's on every day from 1950 to 2149 in all 18 countries ({} days)", days), wrong.is_empty(), || wrong.join("\n"));
    // Daylight saving: every kind, every day; and the US's change days hour by hour.
    let mut wrong = Vec::new();
    let mut asked = 0;
    let rules = [places::Dst::None, places::Dst::Us, places::Dst::Eu, places::Dst::Au, places::Dst::Nz];
    for (k, rule) in rules.iter().enumerate() {
        for y in 1950..2150u16 {
            for m in 1..=12u8 {
                for d in 1..=places::days_in_month(y, m) {
                    asked += 1;
                    let want = places::in_dst(*rule, y, m, d);
                    let have = part_call(dates, "in_dst", vec![w(k as i64), w(y as i64), w(m as i64), w(d as i64)], &mut kd);
                    if truth_got(&have) != Some(want) && wrong.len() < 3 {
                        wrong.push(format!("{:?} {}-{}-{}: Rust {}, Bravo {:?}", rule, y, m, d, want, truth_got(&have)));
                    }
                }
            }
        }
    }
    for y in 1950..2150u16 {
        for (m, d) in [(3u8, 1 + (7 - places::weekday(y, 3, 1) as u8) % 7 + 7), (11, 1 + (7 - places::weekday(y, 11, 1) as u8) % 7)] {
            for dd in [d - 1, d, d + 1] {
                for h in 0..24u8 {
                    for clock in [false, true] {
                        asked += 1;
                        let want = places::us_dst(y, m, dd, h, clock);
                        let have = part_call(dates, "us_dst", vec![w(y as i64), w(m as i64), w(dd as i64), w(h as i64), Value::Truth(clock)], &mut kd);
                        if truth_got(&have) != Some(want) && wrong.len() < 3 {
                            wrong.push(format!("US {}-{}-{} {}h ({}): Rust {}, Bravo {:?}", y, m, dd, h, clock, want, truth_got(&have)));
                        }
                    }
                }
            }
        }
    }
    score.check(&format!("parts: daylight saving in Bravo is Rust's for all five kinds on every day from 1950 to 2149, and every hour of the US's change days ({} times asked)", asked), wrong.is_empty(), || wrong.join("\n"));
    // The sun and the moon over every town, to the last bit.
    let mut wrong = Vec::new();
    let mut asked = 0;
    let bits = |v: Option<f64>| v.map(f64::to_bits);
    for (t, pl) in places::PLACES.iter().enumerate() {
        for y in 2020..2031u16 {
            for m in 1..=12u8 {
                for d in [1u8, 15] {
                    asked += 1;
                    let want = places::today(pl, y, m, d);
                    let got = part_call(sky, "sky", vec![w(t as i64 + 1), w(y as i64), w(m as i64), w(d as i64)], &mut ks);
                    let Ok(Value::Record(_, f)) = &got else {
                        wrong.push(format!("{} {}-{}-{}: {:?}", pl.name, y, m, d, got.as_ref().err()));
                        continue;
                    };
                    let maybe = |k: usize| match f.get(k) {
                        Some(Value::Nothing) => None,
                        Some(v) => number_of(v),
                        None => Some(f64::NAN),
                    };
                    let have = (bits(maybe(0)), bits(maybe(1)), bits(maybe(2)), bits(maybe(3)), bits(maybe(4)), matches!(f.get(5), Some(Value::Truth(true))), bits(maybe(6)), bits(maybe(7)));
                    let rust = (bits(want.sun.rise), bits(want.sun.set), bits(Some(want.sun.noon)), bits(want.sun.dawn), bits(want.sun.dusk), want.sun.up_all_day, bits(Some(want.moon.elongation)), bits(Some(want.moon.lit)));
                    if have != rust && wrong.len() < 3 {
                        wrong.push(format!("{} {}-{}-{}: Rust {:?} {:?}, Bravo {:?}", pl.name, y, m, d, want.sun, want.moon, f.iter().map(|v| format!("{:?}", number_of(v))).collect::<Vec<_>>()));
                    }
                    if d == 1 && m == 6 && t % 20 == 0 {
                        for hours24 in [false, true] {
                            let lines = part_call(sky, "month_days", vec![w(t as i64 + 1), w(y as i64), w(m as i64), Value::Truth(hours24)], &mut ks);
                            let first = match &lines {
                                Ok(Value::List(days)) => days.first().cloned(),
                                _ => None,
                            };
                            let Some(Value::Record(_, day)) = first else { continue };
                            let (sun_line, moon_line) = (day.get(2).map(text_of).unwrap_or_default(), day.get(3).map(text_of).unwrap_or_default());
                            if (sun_line.as_str(), moon_line.as_str()) != (places::sun_line(hours24, &want).as_str(), places::moon_line(&want).as_str()) && wrong.len() < 3 {
                                wrong.push(format!("{} lines: {:?} {:?}", pl.name, sun_line, moon_line));
                            }
                        }
                    }
                }
            }
        }
    }
    score.check(&format!("parts: the sun and the moon in Bravo are Rust's to the last bit over all {} towns on two days of every month from 2020 to 2030 ({} days), and their lines in words", places::PLACES.len(), asked), wrong.is_empty(), || wrong.join("\n"));
    // The moon's phases on their days, and the towns' countries and clocks.
    let mut wrong = Vec::new();
    for t in [1usize, 57, 70, 90, 110] {
        let pl = &places::PLACES[t - 1];
        for m in 1..=12u8 {
            for d in 1..=places::days_in_month(2026, m) {
                let want = places::moon_event(2026, m, d, places::offset(pl, 2026, m, d)).map_or(-1, |k| k as i64);
                let have = part_call(sky, "moon_event", vec![w(t as i64), w(2026), w(m as i64), w(d as i64)], &mut ks);
                if whole_got(&have) != Some(want) && wrong.len() < 3 {
                    wrong.push(format!("{} 2026-{}-{}: Rust {}, Bravo {:?}", pl.name, m, d, want, whole_got(&have)));
                }
            }
        }
    }
    for t in 0..=places::PLACES.len() {
        let want = places::country(t as u16) as i64;
        let have = part_call(sky, "country_of", vec![w(t as i64)], &mut ks);
        let want = if t == 0 { 0 } else { want };
        if whole_got(&have) != Some(want) && wrong.len() < 3 {
            wrong.push(format!("town {}: country Rust {}, Bravo {:?}", t, want, whole_got(&have)));
        }
    }
    score.check("parts: the moon's phases on their days over five towns through 2026, and every town's country, as Rust had them", wrong.is_empty(), || wrong.join("\n"));
    // What tools/mathtest held the Rust to: dates in thirteen countries, Orthodox Easter,
    // and PyEphem's sunrises, sunsets, midnight sun and moon.
    let cases: &[(i64, i64, i64, i64, &str)] = &[
        (0, 2026, 11, 26, "Thanksgiving"), (0, 2026, 5, 25, "Memorial Day"), (3, 2026, 3, 15, "Mothering Sunday"), (3, 2026, 4, 6, "Easter Monday"),
        (3, 2026, 5, 4, "Early May bank holiday"), (3, 2026, 5, 25, "Spring bank holiday"), (3, 2026, 8, 31, "Summer bank holiday"), (3, 2026, 12, 28, "Boxing Day (day off)"),
        (3, 2021, 12, 27, "Christmas Day (day off)"), (3, 2021, 12, 28, "Boxing Day (day off)"), (3, 2022, 12, 27, "Christmas Day (day off)"), (3, 2022, 1, 3, "New Year's Day (day off)"),
        (1, 2026, 5, 18, "Victoria Day"), (1, 2026, 10, 12, "Thanksgiving"), (1, 2026, 2, 16, "Family Day"), (15, 2026, 1, 26, "Australia Day"),
        (15, 2026, 6, 8, "King's Birthday"), (15, 2026, 9, 6, "Father's Day"), (16, 2026, 10, 26, "Labour Day"), (16, 2026, 6, 1, "King's Birthday"),
        (6, 2026, 5, 14, "Ascension Day and Father's Day"), (6, 2026, 5, 25, "Whit Monday"), (5, 2026, 5, 31, "Mother's Day"), (5, 2023, 6, 4, "Mother's Day"),
        (7, 2025, 4, 26, "King's Day"), (14, 2026, 2, 23, "Clean Monday"), (14, 2026, 4, 12, "Easter"), (11, 2026, 6, 19, "Midsummer Eve"),
        (11, 2026, 10, 31, "All Saints' Day"), (4, 2026, 2, 2, "St. Brigid's Day"), (4, 2030, 2, 1, "St. Brigid's Day"), (2, 2026, 2, 2, "Constitution Day"),
        (2, 2026, 11, 16, "Revolution Day"),
    ];
    let bad: Vec<String> = cases.iter().filter_map(|&(c, y, m, d, want)| {
        let have = part_call(dates, "holiday", vec![w(c), w(y), w(m), w(d)], &mut kd).map(|v| text_of(&v));
        (have.as_deref() != Ok(want)).then(|| format!("{} {}-{}-{}: {:?}, wanted {:?}", c, y, m, d, have, want))
    }).collect();
    score.check(&format!("parts: the holidays in Bravo fall on their dates ({} days in 13 countries: bank holidays, Victoria Day, King's Day, the UK's days off when Christmas falls at a weekend, Orthodox Easter)", cases.len()), bad.is_empty(), || bad.join("\n"));
    let refs: [(f64, f64, (i64, i64, i64), f64, f64); 7] = [
        (38.9072, -77.0369, (2026, 6, 21), 583.05, 1476.97),
        (38.9072, -77.0369, (2026, 12, 21), 743.17, 1309.47),
        (38.9072, -77.0369, (2026, 3, 20), 671.50, 1400.18),
        (51.5074, -0.1278, (2026, 6, 21), 223.13, 1221.52),
        (51.5074, -0.1278, (2026, 12, 21), 483.72, 953.43),
        (61.2181, -149.9003, (2026, 6, 21), 740.35, 1902.62),
        (61.2181, -149.9003, (2026, 12, 21), 1154.32, 1481.42),
    ];
    let mut worst = 0.0f64;
    let mut all = true;
    for (lat, lon, (y, m, d), rise, set) in refs {
        let mut at = |side: f64| part_call(sky, "event", vec![w(y), w(m), w(d), Value::Number(lat), Value::Number(lon), Value::Number(90.833), Value::Number(side)], &mut ks).ok().and_then(|v| number_of(&v));
        let (r, t) = (at(-1.0), at(1.0));
        match (r, t) {
            (Some(r), Some(t)) => worst = worst.max((r - rise).abs()).max((t - set).abs()),
            _ => all = false,
        }
    }
    score.check(&format!("parts: sunrise and sunset in Bravo in Washington, London and Anchorage (midsummer, midwinter, equinox) within 2 minutes of PyEphem (worst {:.2} min)", worst), all && worst < 2.0, || String::new());
    let lit = |y: i64, m: i64, d: i64, ks: &mut bravo::run::Kept| {
        let jd = part_call(sky, "julian_day", vec![w(y), w(m), w(d), Value::Number(0.0)], ks).ok().and_then(|v| number_of(&v)).unwrap_or(0.0);
        let e = part_call(sky, "elongation", vec![Value::Number(jd)], ks).ok().and_then(|v| number_of(&v)).unwrap_or(0.0);
        (1.0 - real::cos(e * core::f64::consts::PI / 180.0)) / 2.0 * 100.0
    };
    let (a, b, c) = (lit(2026, 12, 7, &mut ks), lit(2026, 1, 3, &mut ks), lit(2026, 6, 15, &mut ks));
    score.check(&format!("parts: the moon's part lit in Bravo within 1.5% of PyEphem (4.0%, 99.6%, 0.2%: {:.1}%, {:.1}%, {:.1}%)", a, b, c), (a - 4.0).abs() < 1.5 && (b - 99.6).abs() < 1.5 && (c - 0.2).abs() < 1.5, String::new);
    let names: Vec<String> = [0.0, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0].iter().map(|&e| part_call(sky, "moon_name", vec![Value::Number(e)], &mut ks).map(|v| text_of(&v)).unwrap_or_default()).collect();
    score.check("parts: the moon's eight phases named in order", names == ["New moon", "Waxing crescent", "First quarter", "Waxing gibbous", "Full moon", "Waning gibbous", "Last quarter", "Waning crescent"], || format!("{:?}", names));
    let _ = sun::julian_day;
}

/// The keys in Bravo (`src/parts/keys.bravo`, with the layouts in `layouts.bravo`) against
/// the Rust they replaced: in every one of the 40 layouts, every key (presses and the
/// modifiers' releases, the extended and "as labelled" marks) in every state of Shift,
/// Ctrl, Alt, Caps Lock, AltGr and the two marks, with nothing waiting and with each of the
/// layout's accents waiting: the state after and what the key made, the same.
fn keys_exact(score: &mut Score, folder: &Path, every: u64) {
    use reference::keys::{self as rk, Key, Keys};
    for name in ["layouts", "keys"] {
        let Ok(source) = crate::seen::text(folder.join(format!("{}.bravo", name))) else {
            score.check(&format!("parts: src/parts/{}.bravo is there", name), false, String::new);
            return;
        };
        match bravo::format(&source) {
            Err(p) => score.check(&format!("parts/{} is in the standard form", name), false, || format!("{}", p)),
            Ok(formatted) => score.check(&format!("parts/{} is in the standard form", name), formatted == source, || differ(&source, &formatted)),
        }
    }
    let source = crate::seen::text(folder.join("keys.bravo")).unwrap_or_default();
    let code = compiled(&source, folder);
    score.check("parts: the keys in Bravo pass the checker", code.is_ok(), || format!("{:?}", code.as_ref().err()));
    let Ok(code) = code else { return };
    let mut kept = bravo::run::Kept::default();
    let said = |k: Option<Key>| -> (i64, String, i64) {
        match k {
            None => (0, String::new(), 0),
            Some(Key::Char(c)) => (1, String::from(c), 0),
            Some(Key::Enter) => (2, String::new(), 0),
            Some(Key::Backspace) => (3, String::new(), 0),
            Some(Key::Delete) => (4, String::new(), 0),
            Some(Key::Tab) => (5, String::new(), 0),
            Some(Key::Esc) => (6, String::new(), 0),
            Some(Key::Left) => (7, String::new(), 0),
            Some(Key::Right) => (8, String::new(), 0),
            Some(Key::Up) => (9, String::new(), 0),
            Some(Key::Down) => (10, String::new(), 0),
            Some(Key::Home) => (11, String::new(), 0),
            Some(Key::End) => (12, String::new(), 0),
            Some(Key::PageUp) => (13, String::new(), 0),
            Some(Key::PageDown) => (14, String::new(), 0),
            Some(Key::Ctrl(c)) => (15, if c == '\0' { String::new() } else { String::from(c) }, 0),
            Some(Key::F(n)) => (16, String::new(), n as i64),
            Some(Key::Menu) => (17, String::new(), 0),
        }
    };
    let mut codes: Vec<u8> = (0..0x80).collect();
    codes.extend([0xAA, 0xB6, 0x9D, 0xB8, 0x9E, 0xBA, 0xB9, 0xE0, 0xF1]);
    let mut wrong = Vec::new();
    let mut asked = 0;
    for layout in 0..reference::keymaps::LAYOUTS.len() {
        rk::set_layouts(layout, None);
        let mut waiting: Vec<char> = vec!['\0'];
        for key in &reference::keymaps::LAYOUTS[layout].keys {
            for &c in key {
                if ('\u{300}'..'\u{370}').contains(&c) && !waiting.contains(&c) {
                    waiting.push(c);
                }
            }
        }
        // (Every state for `bravotest keys`; one in so many in the usual run, which would
        // otherwise take minutes.)
        for state in (0..128u64).step_by(every as usize) {
            for &dead in &waiting {
                for &sc in &codes {
                    asked += 1;
                    let mut keys = Keys::from_bits(state | (dead as u64) << 8);
                    let want = said(keys.feed(sc));
                    let after = keys.bits();
                    let dead_text = if dead == '\0' { String::new() } else { String::from(dead) };
                    let got = part_call(&code, "feed", vec![Value::Whole(state as i64), Value::Text(bravo::share::Counted::new(dead_text)), Value::Whole(sc as i64), Value::Whole(layout as i64 + 1)], &mut kept);
                    let have = match &got {
                        Ok(Value::Record(_, f)) => {
                            let w = |k: usize| if let Some(Value::Whole(n)) = f.get(k) { *n } else { -1 };
                            let t = |k: usize| f.get(k).map(text_of).unwrap_or_default();
                            let waits = t(1).chars().next().map_or(0, |c| c as u64);
                            Some((w(0) as u64 | waits << 8, (w(2), t(3), w(4))))
                        }
                        _ => None,
                    };
                    if have.as_ref() != Some(&(after, want.clone())) && wrong.len() < 3 {
                        wrong.push(format!("layout {} state {} waiting {:?} key {:#x}: Rust {:#x} {:?}, Bravo {:?}{}", layout, state, dead, sc, after, want, have, got.as_ref().err().map_or(String::new(), |e| format!(" ({})", e))));
                    }
                }
            }
        }
    }
    let states = if every == 1 { String::from("every state") } else { format!("one state in {}", every) };
    score.check(&format!("parts: the keys in Bravo type what Rust's typed, in all 40 layouts, every key in {} of Shift, Ctrl, Alt, Caps Lock, AltGr and the two marks, with each accent waiting ({} keys pressed)", states, asked), wrong.is_empty(), || wrong.join("\n"));
}

/// SMBIOS tables made as firmware makes them: each structure its type, the length of its
/// formatted part, a handle, the rest of the part, then its strings, each ended by a zero,
/// and a zero after them (two where there are none).
struct Smbios(Vec<u8>, u16);

impl Smbios {
    fn new() -> Smbios {
        Smbios(Vec::new(), 0)
    }

    /// A structure: its type, the formatted part after the handle (the length is worked
    /// out), and its strings (none of them empty: a string not there is numbered 0).
    fn add(&mut self, kind: u8, part: &[u8], strings: &[&[u8]]) -> &mut Smbios {
        self.0.push(kind);
        self.0.push(4 + part.len() as u8);
        self.0.extend(self.1.to_le_bytes());
        self.1 += 1;
        self.0.extend(part);
        for s in strings {
            self.0.extend(*s);
            self.0.push(0);
        }
        if strings.is_empty() {
            self.0.push(0);
        }
        self.0.push(0);
        self
    }

    fn end(&mut self) -> Vec<u8> {
        self.add(127, &[], &[]);
        self.0.clone()
    }
}

/// A formatted part laid out as the standard has it: so many bytes (counted from the
/// structure's start, as the standard counts them), with these values put in.
fn part(length: usize, put: &[(usize, &[u8])]) -> Vec<u8> {
    let mut p = vec![0u8; length - 4];
    for (at, bytes) in put {
        for (k, b) in bytes.iter().enumerate() {
            if at + k >= 4 && at + k < length {
                p[at + k - 4] = *b;
            }
        }
    }
    p
}

fn le16(n: u16) -> [u8; 2] {
    n.to_le_bytes()
}

fn le32(n: u32) -> [u8; 4] {
    n.to_le_bytes()
}

/// A memory slot's structure (type 17) of a length, with its size word, kind, speeds and
/// strings 1 (slot), 2 (bank), 3 (maker), 4 (part number); and the extended size.
fn dimm_part(length: usize, size: u16, kind: u8, speed: u16, configured: u16, extended: u32) -> Vec<u8> {
    dimm_named(length, size, kind, speed, configured, extended, [1, 2, 3, 4])
}

/// The same with the slot's, bank's, maker's and part number's strings named (0: none).
fn dimm_named(length: usize, size: u16, kind: u8, speed: u16, configured: u16, extended: u32, names: [u8; 4]) -> Vec<u8> {
    part(length, &[(0x0C, &le16(size)), (0x10, &[names[0], names[1], kind]), (0x15, &le16(speed)), (0x17, &[names[2], 0, 0, names[3]]), (0x1C, &le32(extended)), (0x20, &le16(configured))])
}

/// The tables of five kinds of computer, as their firmware lays them out.
fn made_smbios() -> Vec<(&'static str, Vec<u8>)> {
    let mut out = Vec::new();
    // The test machine (QEMU with EDK II), SMBIOS 3.
    let mut t = Smbios::new();
    t.add(0, &part(0x1A, &[(4, &[1, 2]), (8, &[3])]), &[b"Debian distribution of EDK II", b"2025.02-8+deb13u1", b"11/08/2025"])
        .add(1, &part(0x1B, &[(4, &[1, 2, 3])]), &[b"QEMU", b"Standard PC (Q35 + ICH9, 2009)", b"pc-q35-9.2"])
        .add(3, &part(0x16, &[(4, &[1, 1])]), &[b"QEMU"])
        .add(4, &part(0x30, &[(4, &[1, 3, 2]), (0x14, &le16(2000)), (0x16, &le16(2000))]), &[b"CPU 0", b"QEMU", b"pc-q35-9.2"])
        .add(16, &part(0x17, &[(4, &[3, 3, 6])]), &[])
        .add(17, &dimm_named(0x28, 1024, 0x07, 0, 0, 0, [1, 0, 2, 0]), &[b"DIMM 0", b"QEMU"])
        .add(19, &part(0x1F, &[]), &[])
        .add(32, &part(0x0B, &[]), &[]);
    out.push(("the test machine's", t.end()));
    // A Dell laptop, SMBIOS 2.7: DDR3 in two slots, a part number padded with spaces.
    let mut t = Smbios::new();
    t.add(0, &part(0x18, &[(4, &[1, 2]), (8, &[3])]), &[b"Dell Inc.", b"A22", b"11/30/2018"])
        .add(1, &part(0x1B, &[(4, &[1, 2, 3, 4])]), &[b"Dell Inc.", b"Latitude E6530", b"01", b"XXXXXXX"])
        .add(2, &part(0x11, &[(4, &[1, 2, 3, 4])]), &[b"Dell Inc.", b"058JJW", b"A00", b"/XXXXXXX/"])
        .add(4, &part(0x2A, &[(4, &[1, 3, 2]), (0x14, &le16(3800)), (0x16, &le16(2700))]), &[b"SOCKET 0", b"Intel", b"Intel(R) Core(TM) i7-3740QM"])
        .add(4, &part(0x2A, &[(4, &[1]), (0x14, &le16(1))]), &[b"SOCKET 1"])
        .add(17, &dimm_named(0x28, 8192, 0x18, 1600, 1600, 0, [1, 0, 2, 3]), &[b"DIMM A", b"Hynix/Hyundai", b"HMT41GS6AFR8A-PB  "])
        .add(17, &dimm_named(0x28, 8192, 0x18, 1600, 1600, 0, [1, 0, 2, 3]), &[b"DIMM B", b"Hynix/Hyundai", b"HMT41GS6AFR8A-PB  "]);
    out.push(("a Dell laptop's", t.end()));
    // An ASUS desktop, SMBIOS 3.3: the system left as placeholders, the first socket too,
    // four slots with two empty, DDR4 in 84-byte structures.
    let mut t = Smbios::new();
    t.add(0, &part(0x1A, &[(4, &[1, 2]), (8, &[3])]), &[b"American Megatrends Inc.", b"2803", b"04/27/2022"])
        .add(1, &part(0x1B, &[(4, &[1, 2, 3])]), &[b"System manufacturer", b"System Product Name", b"System Version"])
        .add(2, &part(0x0F, &[(4, &[1, 2, 3])]), &[b"ASUSTeK COMPUTER INC.", b"ROG STRIX B550-F GAMING", b"Rev X.0x"])
        .add(4, &part(0x30, &[(4, &[1]), (0x14, &le16(1))]), &[b"To Be Filled By O.E.M."])
        .add(4, &part(0x30, &[(4, &[1, 3, 2]), (0x14, &le16(4650))]), &[b"AM4", b"Advanced Micro Devices, Inc.", b"AMD Ryzen 7 5800X"])
        .add(17, &dimm_part(0x54, 0, 0x02, 0, 0, 0), &[b"DIMM 0", b"P0 CHANNEL A", b"Unknown", b"Unknown"])
        .add(17, &dimm_part(0x54, 16384, 0x1A, 3200, 2133, 0), &[b"DIMM 1", b"P0 CHANNEL A", b"Corsair", b"CMK32GX4M2E3200C16"])
        .add(17, &dimm_part(0x54, 0, 0x02, 0, 0, 0), &[b"DIMM 0", b"P0 CHANNEL B", b"Unknown", b"Unknown"])
        .add(17, &dimm_part(0x54, 16384, 0x1A, 3200, 2133, 0), &[b"DIMM 1", b"P0 CHANNEL B", b"Corsair", b"CMK32GX4M2E3200C16"]);
    out.push(("an ASUS desktop's", t.end()));
    // A server and its oddities: a 64 GB stick (its size further on), one counted in KiB,
    // one of unknown size, DDR5 and LPDDR5, a short structure of SMBIOS 2.3 (no running
    // speed; 0x7FFF read as it is), names with letters beyond ASCII and a tab, a string
    // asked for that isn't there, kinds of structure not read, one with no strings.
    let mut t = Smbios::new();
    t.add(0, &part(0x18, &[(4, &[1, 2]), (8, &[3])]), &[b"Default string", b"  1.2  ", b"not specified"])
        .add(1, &part(0x1B, &[(4, &[1, 9])]), &[b"Caf\xC3\xA9 Systems\tLtd"])
        .add(2, &part(0x11, &[(4, &[1, 2, 0])]), &[b"Supermicro", b"X13SAE"])
        .add(7, &part(0x1B, &[(4, &[1])]), &[b"L1 Cache"])
        .add(9, &part(0x11, &[(4, &[1])]), &[b"PCIE1"])
        .add(0x88, &part(0x06, &[(4, &[0x5A, 0xA5])]), &[])
        .add(17, &dimm_part(0x54, 0x7FFF, 0x22, 4800, 4400, 65536), &[b"DIMMA1", b"BANK 0", b"Samsung", b"M321R8GA0BB0-CQKZJ"])
        .add(17, &dimm_part(0x54, 0x8000 | 2048, 0x23, 6400, 6400, 0), &[b"ONBOARD", b"BANK 1", b"Micron", b"MT62F1G32D4DR"])
        .add(17, &dimm_part(0x28, 0xFFFF, 0x1E, 4266, 4266, 0), &[b"DIMMB1", b"BANK 2", b"undefined", b"NONE"])
        .add(17, &dimm_part(0x1B, 0x7FFF, 0x1B, 1333, 0, 0), &[b"DIMMC1", b"BANK 3", b"Kingston", b"KVR13N9S8/4"])
        .add(17, &dimm_part(0x22, 4096, 0x1D, 1866, 1600, 0), &[b"DIMMD1", b"BANK 4", b"Elpida", b"EDJ4208EFBG"]);
    out.push(("a server's", t.end()));
    // An old one, SMBIOS 2.0: short structures, and no end structure (the tables just stop).
    let mut t = Smbios::new();
    t.add(0, &part(0x12, &[(4, &[1, 2]), (8, &[3])]), &[b"Award Software International, Inc.", b"6.00 PG", b"12/31/2003"])
        .add(1, &part(0x08, &[(4, &[1, 2])]), &[b"Gigabyte", b"GA-8IPE1000"])
        .add(4, &part(0x1A, &[(4, &[1]), (0x14, &le16(3000))]), &[b"Socket 478"])
        .add(17, &dimm_part(0x15, 512, 0x12, 400, 0, 0), &[b"A0", b"Bank0/1"]);
    out.push(("an old desktop's", t.0.clone()));
    out
}

/// An entry point's first 32 bytes: SMBIOS 3's or the older one's, for tables at a place.
fn smbios_entry(three: bool, place: u64, size: u32) -> Vec<u8> {
    let mut h = vec![0u8; 32];
    if three {
        h[..5].copy_from_slice(b"_SM3_");
        h[12..16].copy_from_slice(&size.to_le_bytes());
        h[16..24].copy_from_slice(&place.to_le_bytes());
    } else {
        h[..4].copy_from_slice(b"_SM_");
        h[0x10..0x15].copy_from_slice(b"_DMI_");
        h[0x16..0x18].copy_from_slice(&(size as u16).to_le_bytes());
        h[0x18..0x1C].copy_from_slice(&(place as u32).to_le_bytes());
    }
    h
}

/// A board as one line, each value in its place: what Rust read...
fn board_in_rust(b: &reference::smbios::Board) -> String {
    let mut out = format!("{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{}", b.bios_vendor, b.bios_version, b.bios_date, b.system_maker, b.system_product, b.board_maker, b.board_product, b.board_version, b.socket, b.cpu_max_mhz);
    for d in &b.dimms {
        out += &format!("\n{:?}|{:?}|{}|{:?}|{}|{}|{:?}|{:?}", d.slot, d.bank, d.mib, d.kind, d.speed, d.configured, d.maker, d.part);
    }
    for line in reference::smbios::said(b) {
        out += &format!("\n{}", line);
    }
    out
}

/// ...and what Bravo did, in the same form.
fn board_in_bravo(code: &bravo::code::Code, t: &[u8], native: bool, kept: &mut bravo::run::Kept) -> Result<String, String> {
    let mut out = Out::new(64 << 20);
    let limits = Limits { native, share: false, ..Limits::default() };
    let bytes = Value::Bytes(bravo::share::Counted::new(bravo::run::Packed(t.to_vec())));
    let board = bravo::run::call_keeping(code, "read_board", vec![bytes], &mut out, limits, kept).map_err(|s| format!("read_board stopped at line {}: {}", s.line, s.message))?;
    let Value::Record(_, f) = &board else { return Err(String::from("read_board gave back something that isn't a record")) };
    let txt = |v: Option<&Value>| match v {
        Some(Value::Text(t)) => format!("{:?}", t.to_string()),
        _ => String::from("?"),
    };
    let num = |v: Option<&Value>| match v {
        Some(Value::Whole(w)) => w.to_string(),
        _ => String::from("?"),
    };
    let mut s = (0..9).map(|k| txt(f.get(k))).collect::<Vec<_>>().join("|") + "|" + &num(f.get(9));
    if let Some(Value::List(dimms)) = f.get(10) {
        for d in dimms.iter() {
            let Value::Record(_, g) = d else { return Err(String::from("a memory slot that isn't a record")) };
            s += &format!("\n{}|{}|{}|{}|{}|{}|{}|{}", txt(g.first()), txt(g.get(1)), num(g.get(2)), txt(g.get(3)), num(g.get(4)), num(g.get(5)), txt(g.get(6)), txt(g.get(7)));
        }
    }
    let Value::List(lines) = bravo::run::call_keeping(code, "said", vec![board.clone()], &mut out, limits, kept).map_err(|s| format!("said stopped at line {}: {}", s.line, s.message))? else {
        return Err(String::from("said gave back something that isn't a list"));
    };
    for line in lines.iter() {
        s += &format!("\n{}", text_of(line));
    }
    Ok(s)
}

/// The SMBIOS reader in Bravo (`src/parts/smbios.bravo`) against the Rust that read the
/// tables until 20 December 2026 (`src/reference/smbios.rs`): tables made as five kinds of
/// computer's firmware makes them, each damaged at random, and entry points.
fn smbios_exact(score: &mut Score, folder: &Path) {
    let Ok(source) = crate::seen::text(folder.join("smbios.bravo")) else {
        score.check("parts: src/parts/smbios.bravo is there", false, String::new);
        return;
    };
    match bravo::format(&source) {
        Err(p) => score.check("parts/smbios is in the standard form", false, || format!("{}", p)),
        Ok(formatted) => score.check("parts/smbios is in the standard form", formatted == source, || differ(&source, &formatted)),
    }
    let code = compiled(&source, folder);
    score.check("parts: the SMBIOS reader in Bravo passes the checker", code.is_ok(), || format!("{:?}", code.as_ref().err()));
    let Ok(code) = code else { return };
    let made = made_smbios();
    let mut x = 0x2545_F491u32;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    let mut damaged = Vec::new();
    for (_, t) in &made {
        for _ in 0..1000 {
            let mut d = t.clone();
            for _ in 0..1 + next() % 8 {
                let at = next() as usize % d.len();
                // (Often a zero, which ends strings early; else anything.)
                d[at] = if next() % 4 == 0 { 0 } else { next() as u8 };
            }
            match next() % 8 {
                0 => d.truncate(next() as usize % d.len()),
                1 => d.extend((0..next() % 300).map(|_| next() as u8)),
                _ => {}
            }
            damaged.push(d);
        }
    }
    // (Two of them are laid out as real firmware gave them: the Rust read them as Theos's log
    // said of the test machine as a PC, and of a Dell Latitude E6530.)
    let logged = [
        (0, ["system \"QEMU Standard PC (Q35 + ICH9, 2009)\", board \"\", BIOS \"Debian distribution of EDK II 2025.02-8+deb13u1\" (11/08/2025), socket \"CPU 0\"", "   DIMM 0: 1024 MiB  0 MT/s (running at 0), QEMU ", ""]),
        (1, ["system \"Dell Inc. Latitude E6530\", board \"Dell Inc. 058JJW A00\", BIOS \"Dell Inc. A22\" (11/30/2018), socket \"SOCKET 0\"", "   DIMM A: 8192 MiB DDR3 1600 MT/s (running at 1600), Hynix/Hyundai HMT41GS6AFR8A-PB", "   DIMM B: 8192 MiB DDR3 1600 MT/s (running at 1600), Hynix/Hyundai HMT41GS6AFR8A-PB"]),
    ];
    for (k, lines) in logged {
        let want: Vec<&str> = lines.iter().copied().filter(|l| !l.is_empty()).collect();
        let got = reference::smbios::said(&reference::smbios::parse(&made[k].1));
        score.check(&format!("parts: {} made tables read as the real ones were logged", made[k].0), got == want, || format!("{:#?}", got));
    }
    for native in [true, false] {
        let how = if native { "with machine code" } else { "interpreted" };
        let mut kept = bravo::run::Kept::default();
        for (name, t) in &made {
            let b = reference::smbios::parse(t);
            let (want, got) = (board_in_rust(&b), board_in_bravo(&code, t, native, &mut kept));
            score.check(&format!("parts: the SMBIOS reader in Bravo reads {} tables as Rust does ({}, {} memory slots)", name, how, b.dimms.len()), got.as_ref() == Ok(&want), || format!("Rust:\n{}\nBravo:\n{:?}", want, got));
        }
        let wrong: Vec<String> = damaged.iter().filter_map(|t| {
            let (want, got) = (board_in_rust(&reference::smbios::parse(t)), board_in_bravo(&code, t, native, &mut kept));
            (got.as_ref() != Ok(&want)).then(|| format!("{:02x?}\nRust:\n{}\nBravo:\n{:?}", t, want, got))
        }).take(1).collect();
        score.check(&format!("parts: the SMBIOS reader in Bravo reads {} damaged tables as Rust does ({})", damaged.len(), how), wrong.is_empty(), || wrong.join("\n"));
    }
    // Where the tables are: both kinds of entry point, their places and sizes worth reading
    // or not, and damaged ones.
    let mut heads = Vec::new();
    for three in [true, false] {
        for (place, size) in [(0x7F8E_1000u64, 0x2F6), (0xF0000, 0x1234), (0, 100), (0x1000, 0), (0x1000, 1 << 20), (0x1000, (1 << 20) + 1), (0x1_2345_6000, 4096), (0x8000_0000_0000_1000, 4096)] {
            let h = smbios_entry(three, place, size);
            for _ in 0..100 {
                let mut d = h.clone();
                for _ in 0..1 + next() % 3 {
                    let at = next() as usize % 32;
                    d[at] = next() as u8;
                }
                heads.push(d);
            }
            heads.push(h);
        }
    }
    heads.push(vec![0u8; 32]);
    let mut kept = bravo::run::Kept::default();
    let mut out = Out::new(1 << 20);
    let wrong: Vec<String> = heads.iter().filter_map(|h| {
        // (A place with the top bit set the Rust would have tried; the Bravo calls it none.)
        let want = reference::smbios::tables_at(h).map(|(k, place, size)| (k as i64, place as i64, size as i64, reference::smbios::usable(place, size) && place < 1 << 63)).unwrap_or((0, 0, 0, false));
        let bytes = Value::Bytes(bravo::share::Counted::new(bravo::run::Packed(h.clone())));
        let got = bravo::run::call_keeping(&code, "tables_at", vec![bytes], &mut out, Limits { share: false, ..Limits::default() }, &mut kept).ok().and_then(|t| {
            let Value::Record(_, f) = &t else { return None };
            let n = |k: usize| if let Some(Value::Whole(w)) = f.get(k) { *w } else { -1 };
            let usable = matches!(bravo::run::call_keeping(&code, "usable", vec![t.clone()], &mut out, Limits { share: false, ..Limits::default() }, &mut kept), Ok(Value::Truth(true)));
            Some((n(0), n(1), n(2), usable))
        });
        let want_seen = if want.0 == 0 { (0, 0, 0, false) } else { want };
        (got != Some(want_seen)).then(|| format!("{:02x?}: Rust {:?}, Bravo {:?}", h, want_seen, got))
    }).take(3).collect();
    score.check(&format!("parts: the SMBIOS reader in Bravo finds the tables from {} entry points as Rust did", heads.len()), wrong.is_empty(), || wrong.join("\n"));
}

/// Not scancodes: hold AltGr (the right Alt, 224 then 56), let it go (224 then 184).
const ALTGR: u8 = 0xF8;
const NO_ALTGR: u8 = 0xF9;

/// The keys in Bravo as an editor gets them: the state and the accent waiting kept from key
/// to key, in a layout (1 the first).
struct Typist<'a> {
    code: &'a bravo::code::Code,
    kept: bravo::run::Kept,
    state: i64,
    waiting: String,
}

impl Typist<'_> {
    /// One key: what it made (0 nothing, 1 a character, 15 Ctrl with a letter...) and its text.
    fn key(&mut self, layout: i64, sc: u8) -> (i64, String) {
        let args = vec![Value::Whole(self.state), Value::Text(bravo::share::Counted::new(self.waiting.clone())), Value::Whole(sc as i64), Value::Whole(layout)];
        let Ok(Value::Record(_, f)) = part_call(self.code, "feed", args, &mut self.kept) else { return (-1, String::new()) };
        self.state = if let Some(Value::Whole(n)) = f.first() { *n } else { -1 };
        self.waiting = f.get(1).map(text_of).unwrap_or_default();
        (if let Some(Value::Whole(n)) = f.get(2) { *n } else { -1 }, f.get(3).map(text_of).unwrap_or_default())
    }

    /// What a row of key presses types (a key is let go before the next, but Shift, Ctrl and
    /// AltGr are held until released: give their release codes). Ctrl shortcuts come out as ^c.
    fn types(&mut self, layout: i64, seq: &[u8]) -> String {
        let mut out = String::new();
        for &sc in seq {
            let (kind, letter) = match sc {
                ALTGR => {
                    self.key(layout, 0xE0);
                    self.key(layout, 0x38)
                }
                NO_ALTGR => {
                    self.key(layout, 0xE0);
                    self.key(layout, 0xB8)
                }
                _ => self.key(layout, sc),
            };
            match kind {
                1 => out += &letter,
                15 => out += &format!("^{}", letter),
                _ => {}
            }
        }
        out
    }
}

/// The keys in Bravo (`src/parts/keys.bravo`) typing what those keyboards type, under a
/// dozen of the layouts (the checks `tools/edittest` made of the keys in Rust, until 20
/// December 2026).
fn keys_typed(score: &mut Score, folder: &Path) {
    let source = crate::seen::text(folder.join("keys.bravo")).unwrap_or_default();
    let Ok(code) = compiled(&source, folder) else { return };
    let mut t = Typist { code: &code, kept: bravo::run::Kept::default(), state: 0, waiting: String::new() };
    let names: Vec<String> = match part_call(&code, "layout_names", Vec::new(), &mut t.kept) {
        Ok(Value::List(l)) => l.iter().map(text_of).collect(),
        _ => Vec::new(),
    };
    let index = |name: &str| names.iter().position(|n| n == name).map_or(0, |i| i as i64 + 1);
    let on = |layout: &str, seq: &[u8]| -> String {
        let mut t = Typist { code: &code, kept: bravo::run::Kept::default(), state: 0, waiting: String::new() };
        t.types(index(layout), seq)
    };
    let (shift, caps, space) = (0x2Au8, 0x3Au8, 0x39u8);
    let un = shift | 0x80;
    let checks: [(&str, String, &str); 15] = [
        ("US: letters, Shift, Caps Lock for letters only", on("English (US)", &[0x23, 0x12, 0x26, 0x26, 0x18, shift, 0x02, un, caps, 0x1E, 0x02, caps]), "hello!A1"),
        ("German: z and y swapped, ü ö ä ß, ? on Shift", on("German", &[0x15, 0x2C, 0x1A, 0x27, 0x28, 0x0C, shift, 0x0C, un]), "zyüöäß?"),
        ("German: AltGr types @ € {", on("German", &[ALTGR, 0x10, 0x12, 0x08, NO_ALTGR, 0x10]), "@€{q"),
        ("German: an accent, then its letter (ê é à), with a space the accent", on("German", &[0x29, 0x12, 0x0D, 0x12, shift, 0x0D, un, 0x1E, 0x0D, space]), "êéà´"),
        ("German: Caps Lock gives Ö but leaves ß", on("German", &[caps, 0x27, 0x0C, caps]), "Öß"),
        ("German: the number pad's / is still /, the key by Shift is -", on("German", &[0xE0, 0x35, 0x35]), "/-"),
        ("French: a and q swapped, digits on Shift, é on 2, m and , moved", on("French", &[0x10, 0x1E, 0x02, shift, 0x02, un, 0x03, 0x27, 0x32]), "aq&1ém,"),
        ("French: AltGr 0 is @; circumflex and diaeresis wait for their letter", on("French", &[ALTGR, 0x0B, NO_ALTGR, 0x1A, 0x12, shift, 0x1A, un, 0x17]), "@êï"),
        ("Spanish: ñ Ñ, á from the accent key, ¡ and AltGr 2 for @", on("Spanish", &[0x27, shift, 0x27, un, 0x28, 0x1E, 0x0D, ALTGR, 0x03, NO_ALTGR]), "ñÑá¡@"),
        ("US international: ' then e is é, \" then u is ü, ~ then n is ñ, ' twice is the accent", on("English (US intl.)", &[0x28, 0x12, shift, 0x28, un, 0x16, shift, 0x29, un, 0x31, 0x28, 0x28]), "éüñ´"),
        ("UK: £ on Shift 3, \" on Shift 2, @ by Enter, # and \\ on their own keys", on("English (UK)", &[shift, 0x04, 0x03, 0x28, un, 0x2B, 0x56]), "£\"@#\\"),
        ("Polish: AltGr a, x and Shift l", on("Polish", &[ALTGR, 0x1E, 0x2D, shift, 0x26, un, NO_ALTGR]), "ąźŁ"),
        ("Greek: letters, the final sigma, tonos and dialytika wait for their vowel", on("Greek", &[0x1E, 0x11, 0x27, 0x1E, shift, 0x27, un, 0x17]), "αςάϊ"),
        ("Russian: letters, and Ctrl+C is still the key that says C", on("Russian", &[0x10, shift, 0x1E, un, 0x1D, 0x2E, 0x9D]), "йФ^c"),
        ("French: Ctrl+A is the key that says A", on("French", &[0x1D, 0x10, 0x9D]), "^a"),
    ];
    for (what, got, want) in checks {
        score.check(&format!("keys in Bravo: {}", what), got == want, || format!("typed {:?}, not {:?}", got, want));
    }
    // Two layouts, switched as Alt+Shift does (src/keys.rs keeps which is in use), and the
    // on-screen keyboard's keys (241 first) typing what they're labelled with.
    let (us, russian) = (index("English (US)"), index("Russian"));
    let mut both = t.types(us, &[0x10]);
    both += &t.types(russian, &[0x10]);
    both += &t.types(russian, &[0xF1, 0x10]);
    both += &t.types(us, &[0x10]);
    score.check("keys in Bravo: two layouts: q, then й on the same key, q from the on-screen keyboard, q again", both == "qйqq", || both.clone());
    // The right Alt stays an Alt on a US keyboard (its shortcuts), and is AltGr on a German.
    let (alt, altgr) = (4, 16);
    let mut t = Typist { code: &code, kept: bravo::run::Kept::default(), state: 0, waiting: String::new() };
    t.types(us, &[ALTGR]);
    score.check("keys in Bravo: US: the right Alt is an Alt", t.state & (alt | altgr) == alt, || format!("state {}", t.state));
    let mut t = Typist { code: &code, kept: bravo::run::Kept::default(), state: 0, waiting: String::new() };
    t.types(index("German"), &[ALTGR]);
    score.check("keys in Bravo: German: the right Alt is AltGr, not Alt", t.state & (alt | altgr) == altgr, || format!("state {}", t.state));
    // Every layout types the alphabet of its script and the digits somewhere.
    let mut poor = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let mut letters = std::collections::BTreeSet::new();
        let mut digits = std::collections::BTreeSet::new();
        for sc in 0x02..=0x56u8 {
            // (Lithuanian keeps its digits on AltGr: the top row is letters.)
            for state in [0, 1, altgr, 1 | altgr] {
                let mut t = Typist { code: &code, kept: bravo::run::Kept::default(), state, waiting: String::new() };
                let (kind, letter) = t.key(i as i64 + 1, sc);
                if let (1, Some(c)) = (kind, letter.chars().next()) {
                    if c.is_alphabetic() {
                        letters.insert(c.to_lowercase().next().unwrap());
                    }
                    if c.is_ascii_digit() {
                        digits.insert(c);
                    }
                }
            }
        }
        if letters.len() < 24 || digits.len() < 10 {
            poor.push(format!("{} ({} letters, {} digits)", name, letters.len(), digits.len()));
        }
    }
    score.check("keys in Bravo: all 40 layouts type at least 24 letters and the ten digits (with AltGr if need be)", poor.is_empty() && names.len() == 40, || format!("{} layouts; {}", names.len(), poor.join("; ")));
}

/// Theos's alarms as its kernel read and rang them in Rust (`src/clock.rs`, until 19
/// December 2026), kept here to hold the alarms in Bravo (`src/parts/alarms.bravo`) against.
mod alarms_in_rust {
    pub struct Alarm {
        pub h: u8,
        pub m: u8,
        pub label: String,
        pub repeat: u8,
        pub on: bool,
    }

    pub fn parse(text: &str) -> Vec<Alarm> {
        let mut out = Vec::new();
        for line in text.lines() {
            let mut p = line.splitn(5, ' ');
            if p.next() != Some("alarm") {
                continue;
            }
            let time = p.next().unwrap_or("");
            let (h, m) = time.split_once(':').map(|(h, m)| (h.parse().unwrap_or(7), m.parse().unwrap_or(0))).unwrap_or((7, 0));
            let repeat = p.next().and_then(|s| s.parse().ok()).unwrap_or(0u8).min(3);
            let on = p.next() == Some("on");
            let label = String::from(p.next().unwrap_or(""));
            out.push(Alarm { h: h % 24, m: m % 60, label, repeat, on });
        }
        out
    }

    pub fn to_text(alarms: &[Alarm]) -> String {
        alarms.iter().map(|a| format!("alarm {:02}:{:02} {} {} {}\n", a.h, a.m, a.repeat, if a.on { "on" } else { "off" }, a.label)).collect()
    }

    /// What rings at this time on this day of the week (0 Sunday), and the text to save if an
    /// alarm for once switched itself off.
    pub fn due(text: &str, wd: usize, h: u8, m: u8) -> (Vec<String>, Option<String>) {
        let mut alarms = parse(text);
        let mut rung = Vec::new();
        let mut save = false;
        for a in alarms.iter_mut() {
            let today = match a.repeat {
                2 => (1..=5).contains(&wd),
                3 => wd == 0 || wd == 6,
                _ => true,
            };
            if a.on && a.h == h && a.m == m && today {
                rung.push(String::from(if a.label.trim().is_empty() { "Alarm" } else { a.label.trim() }));
                if a.repeat == 0 {
                    a.on = false;
                    save = true;
                }
            }
        }
        (rung, save.then(|| to_text(&alarms)))
    }
}

/// What the alarms in Bravo say is due, as the Rust said it.
fn due_in_bravo(code: &bravo::code::Code, text: &str, wd: i64, h: i64, m: i64, native: bool) -> Result<(Vec<String>, Option<String>), String> {
    let mut out = Out::new(64 << 20);
    let words = |t: &str| Value::Text(bravo::share::Counted::new(String::from(t)));
    let limits = Limits { native, share: false, ..Limits::default() };
    let v = bravo::run::call(code, "due", vec![words(text), Value::Whole(wd), Value::Whole(h), Value::Whole(m)], &mut out, limits).map_err(|s| format!("due stopped at line {}: {}", s.line, s.message))?;
    let Value::Record(_, f) = v else { return Err(String::from("due gave back something that isn't a record")) };
    let names = match f.first() {
        Some(Value::List(items)) => items.iter().map(|n| if let Value::Text(t) = n { t.to_string() } else { String::from("?") }).collect(),
        _ => return Err(String::from("no names")),
    };
    let file = match (f.get(1), f.get(2)) {
        (Some(Value::Text(t)), Some(Value::Truth(true))) => Some(t.to_string()),
        (_, Some(Value::Truth(false))) => None,
        _ => return Err(String::from("no file")),
    };
    Ok((names, file))
}

/// Clock.txt files to try the alarms on: as the Clock writes them; with lines of other
/// kinds, carriage returns, and names with spaces; and as a person might put them right by
/// hand, numbers missing or too big.
fn made_clock_files() -> Vec<String> {
    vec![
        String::new(),
        String::from("alarm 07:00 1 on \n"),
        String::from("alarm 06:30 2 on Work\nalarm 07:15 1 off Gym\nalarm 08:00 0 on Pills\nalarm 08:00 3 on Lie in\n"),
        String::from("alarm 23:59 0 on Last thing\r\nalarm 00:00 1 on Midnight  \r\n"),
        String::from("# my alarms\n\nalarm 7:5 1 on\nalarm 25:70 9 on Odd\nalarm x:y z on Bad\nalarm 300:-5 1 on Big\nalarm 12 1 on No minutes\nalarm\nalarm 07:30:00 1 on Seconds\n alarm 09:00 1 on Indented\nalarmed 09:00 1 on Not one\n"),
        String::from("alarm 08:00 0 on One\nalarm 08:00 0 on Two\nalarm 08:00 0 off Three\nalarm 08:00 2 on Four"),
    ]
}

/// The kernel's parts written in Bravo (`src/parts`), each held against the Rust it stands
/// for: the EDID reader against `src/edid.rs`, on monitors' EDIDs made here, on each of
/// them damaged at random, and on real monitors' EDIDs where this computer has some; with
/// machine code and without. And each part in the standard form.
fn parts_exact(score: &mut Score) {
    let folder = crate::host_parts::home().join("../../src/parts");
    let Ok(source) = crate::seen::text(folder.join("edid.bravo")) else {
        score.check("parts: src/parts/edid.bravo is there", false, String::new);
        return;
    };
    match bravo::format(&source) {
        Err(p) => score.check("parts/edid is in the standard form", false, || format!("{}", p)),
        Ok(formatted) => score.check("parts/edid is in the standard form", formatted == source, || differ(&source, &formatted)),
    }
    let code = compiled(&source, &folder);
    score.check("parts: the EDID reader in Bravo passes the checker", code.is_ok(), || format!("{:?}", code.as_ref().err()));
    let Ok(code) = code else { return };
    let made = made_edids();
    let real = real_edids();
    // Each made one damaged at random a thousand times: bytes changed, cut short, made longer.
    let mut damaged = Vec::new();
    let mut x = 0x9E37_79B9u32;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    for (_, e) in &made {
        for _ in 0..1000 {
            let mut d = e.clone();
            for _ in 0..1 + next() % 8 {
                let at = next() as usize % d.len();
                d[at] = next() as u8;
            }
            match next() % 8 {
                0 => d.truncate(next() as usize % d.len()),
                1 => d.extend((0..next() % 300).map(|_| next() as u8)),
                _ => {}
            }
            damaged.push(d);
        }
    }
    for native in [true, false] {
        let how = if native { "with machine code" } else { "interpreted" };
        for (name, e) in &made {
            let (want, got) = (edid_in_rust(e), edid_in_bravo(&code, e, native));
            score.check(&format!("parts: the EDID reader in Bravo reads {} EDID as Rust does ({}, {} timings)", name, how, want.0.len()), got.as_ref() == Ok(&want), || format!("Rust: {:?}\nBravo: {:?}", want, got));
        }
        if !real.is_empty() {
            let timings: usize = real.iter().map(|(_, e)| edid_in_rust(e).0.len()).sum();
            let wrong: Vec<String> = real.iter().filter_map(|(name, e)| {
                let (want, got) = (edid_in_rust(e), edid_in_bravo(&code, e, native));
                (got.as_ref() != Ok(&want)).then(|| format!("{}\nRust: {:?}\nBravo: {:?}", name, want, got))
            }).collect();
            score.check(&format!("parts: the EDID reader in Bravo reads the {} real monitors' EDIDs on this computer as Rust does ({}, {} timings)", real.len(), how, timings), wrong.is_empty(), || wrong.join("\n"));
        }
        let wrong: Vec<String> = damaged.iter().filter_map(|e| {
            let (want, got) = (edid_in_rust(e), edid_in_bravo(&code, e, native));
            (got.as_ref() != Ok(&want)).then(|| format!("{:02x?}\nRust: {:?}\nBravo: {:?}", e, want, got))
        }).take(1).collect();
        score.check(&format!("parts: the EDID reader in Bravo reads {} damaged EDIDs as Rust does ({})", damaged.len(), how), wrong.is_empty(), || wrong.join("\n"));
    }
    if real.is_empty() {
        println!("      (no real monitors' EDIDs on this computer: ~/.cache/theos-stick-logs has none)");
    }
    // The rest in groups, each made again only if something it reads has changed since it
    // last passed (`seen::group`). (A group goes by nothing an earlier one left set: the
    // three that don't ask for machine code themselves ask for it here, as they had it
    // from the groups before them when every group ran.)
    let with_machine_code = || {
        host_parts::with_machine_code(|code| {
            bravo::native::make(code, &mut |b| runnable(b));
        })
    };
    seen::group(score, "alarms", |score| alarms_exact(score, &folder));
    seen::group(score, "days", |score| days_exact(score, &folder));
    seen::group(score, "keys", |score| {
        keys_exact(score, &folder, 9);
        keys_typed(score, &folder);
    });
    seen::group(score, "smbios", |score| smbios_exact(score, &folder));
    seen::group(score, "six", |score| six::exact(score, &folder));
    seen::group(score, "seven", |score| seven::exact(score, &folder));
    seen::group(score, "five", |score| five::exact(score, &folder));
    seen::group(score, "tags", |score| tags::exact(score, &folder));
    seen::group(score, "fat", |score| {
        six::part(score, &folder, "fat");
        fatcheck::exact(score);
        for p in ["fatwrite", "fatdrive", "exfat"] {
            six::part(score, &folder, p);
        }
        fatcheck::writes(score);
        fatmore::more(score);
    });
    seen::group(score, "hid", |score| {
        six::part(score, &folder, "hid");
        input::exact(score);
    });
    // PDF files opened and saved: the docs program's, not the kernel's.
    seen::group(score, "pdf", |score| pdfcheck::exact(score, 150));
    seen::group(score, "type1", |score| type1check::exact(score, 300));
    seen::group(score, "fonts", |score| fontscheck::exact(score, 300));
    // A TrueType font cut down to the shapes a new PDF uses: the kernel's part.
    seen::group(score, "ttf", |score| ttfcheck::exact(score, 60));
    seen::group(score, "ntfs", |score| {
        six::part(score, &folder, "ntfs");
        ntfscheck::exact(score);
    });
    seen::group(score, "ext", |score| {
        six::part(score, &folder, "ext");
        extcheck::exact(score);
        owned(score);
        rows(score);
    });
    seen::group(score, "extwrite", |score| {
        six::part(score, &folder, "ext_sums");
        six::part(score, &folder, "extwrite");
        six::part(score, &folder, "linux");
        extwcheck::writes(score);
    });
    seen::group(score, "discs", |score| {
        with_machine_code();
        for p in ["iso", "udf", "mac", "partitions"] {
            six::part(score, &folder, p);
        }
        discs::exact(score);
        tables_check::exact(score);
    });
    seen::group(score, "speaking", |score| {
        with_machine_code();
        six::part(score, &folder, "speaking");
        speaking::exact(score);
    });
    seen::group(score, "bitlocker", |score| {
        six::part(score, &folder, "bitlocker");
        bitlk::exact(score, false);
    });
    seen::group(score, "audiocd", |score| {
        six::part(score, &folder, "audiocd");
        cdaudio::exact(score);
    });
    seen::group(score, "heap", |score| heapcheck::exact(score));
    seen::group(score, "history", |score| historycheck::exact(score, ""));
    seen::group(score, "settings", |score| settingscheck::exact(score));
    seen::group(score, "fax", |score| faxcheck::exact(score));
    seen::group(score, "files", |score| filescheck::exact(score));
    seen::group(score, "dock", |score| {
        six::part(score, &folder, "dockui");
        dockcheck::exact(score);
    });
    seen::group(score, "menu", |score| {
        six::part(score, &folder, "menuui");
        menucheck::exact(score);
    });
    seen::group(score, "compiler", |score| {
        compilercheck::all(score, &folder);
    });
    seen::group(score, "pdfui", |score| {
        six::part(score, &crate::host_parts::home().join("../../apps/docs/src"), "pdfui");
        pdfuicheck::exact(score);
    });
    seen::group(score, "media", |score| {
        let films = crate::host_parts::home().join("../../src/media");
        for name in ["film", "mp4", "mkv", "avi", "song", "flac", "caf", "ogg", "mpeg", "media"] {
            six::part(score, &films, name);
        }
        mediacheck::exact(score);
    });
    seen::group(score, "listen", |score| {
        six::part(score, &folder, "listen");
        six::part(score, &folder, "listen_writer");
        listencheck::exact(score);
    });
    seen::group(score, "questions", |score| {
        questioncheck::check(score, &[]);
    });
    seen::group(score, "dictation", |score| {
        six::part(score, &folder, "dictation");
        listencheck::exact_dictation(score);
    });
    // Every part has machine code, for either processor, as the kernel's build makes it:
    // a part that made none would run as instructions, right but slowly, and nothing else
    // would say so. (Every part the kernel has: those src/parts.rs names with `part!`; the
    // docs program's; and the films' and songs'.)
    if let Some(lay) = bravo::native::layout() {
        let mut none = Vec::new();
        let mut sizes = Vec::new();
        let listed = crate::seen::text(folder.join("../parts.rs")).unwrap_or_default();
        let names: Vec<&str> = listed.lines().filter(|l| l.starts_with("part!(")).filter_map(|l| l.split('"').nth(1)).collect();
        if names.len() < 27 {
            none.push(format!("src/parts.rs names only {} parts", names.len()));
        }
        let documents = folder.join("../pdf");
        let played = folder.join("../media");
        for (folder, name) in names.into_iter().map(|n| (&folder, n)).chain([(&documents, "pdf"), (&played, "media")]) {
            let text = crate::seen::text(folder.join(format!("{}.bravo", name))).unwrap_or_default();
            for processor in ["aarch64", "x86_64"] {
                let Ok(mut code) = bravo::compile_for(&text, name, &mut |n| beside(&folder, n).map_err(|e| e.to_string()), false) else {
                    none.push(format!("{} doesn't pass the checker", name));
                    continue;
                };
                let bytes = bravo::native::make_named(processor, lay, &mut code, &mut |_| Some(0x1000_0000));
                if bytes == 0 {
                    none.push(format!("{} for {}", name, processor));
                } else if processor == "aarch64" {
                    sizes.push(format!("{} {}", name, bytes));
                }
            }
        }
        score.check(&format!("parts: every part has machine code for both processors ({} bytes on ARM)", sizes.join(", ")), none.is_empty(), || format!("none for: {}", none.join("; ")));
    }
    // Made ready as the kernel's build makes it (`bravoc`), its machine code kept apart: read
    // back with that machine code, it has it and reads as before; with a byte of it changed,
    // or made for values laid out otherwise, it runs as instructions, and still reads right.
    let processor = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x86_64" };
    if let (Ok(mut fresh), Some(lay)) = (bravo::compile_for(&source, "edid", &mut |_| Err(String::from("none")), false), bravo::native::layout()) {
        let mut machine = Vec::new();
        bravo::native::make_named(processor, lay, &mut fresh, &mut |b| {
            machine = b.to_vec();
            Some(0x1000)
        });
        let image = bravo::image::to_bytes_for(&fresh, Some(&machine), processor, lay, true);
        let e = &made[1].1;
        let want = edid_in_rust(e);
        let back = bravo::image::from_bytes_apart(&image, &machine, &mut runnable);
        score.check(&format!("parts: the EDID reader made ready with its machine code kept apart ({} bytes, {} of machine code apart) reads back with it, and reads as before", image.len(), machine.len()), back.as_ref().is_some_and(|c| c.enter != 0 && edid_in_bravo(c, e, true).as_ref() == Ok(&want)), || format!("read back: {}, machine code: {}, reads: {:?}", back.is_some(), back.as_ref().map_or(0, |c| c.enter), back.as_ref().map(|c| edid_in_bravo(c, e, true))));
        let mut changed = machine.clone();
        if let Some(b) = changed.last_mut() {
            *b ^= 1;
        }
        let back = bravo::image::from_bytes_apart(&image, &changed, &mut runnable);
        score.check("parts: machine code kept apart that isn't the same isn't used (the part runs as instructions, and reads as before)", back.as_ref().is_some_and(|c| c.enter == 0 && edid_in_bravo(c, e, true).as_ref() == Ok(&want)), String::new);
        let mut other = lay;
        other.whole ^= 0x40;
        let image = bravo::image::to_bytes_for(&fresh, Some(&machine), processor, other, true);
        let back = bravo::image::from_bytes_apart(&image, &machine, &mut runnable);
        score.check("parts: machine code made for values laid out otherwise isn't used", back.as_ref().is_some_and(|c| c.enter == 0 && edid_in_bravo(c, e, true).as_ref() == Ok(&want)), String::new);
    }
}

/// The alarms in Bravo against the Rust they replaced: what's due at every hour and minute
/// of the week of times that matter (each alarm's own, and the minute before and after) on
/// the made Clock.txt files, and on each of them damaged at random, with machine code and
/// without; and the file read and written back as Rust wrote it.
fn alarms_exact(score: &mut Score, folder: &Path) {
    let Ok(source) = crate::seen::text(folder.join("alarms.bravo")) else {
        score.check("parts: src/parts/alarms.bravo is there", false, String::new);
        return;
    };
    match bravo::format(&source) {
        Err(p) => score.check("parts/alarms is in the standard form", false, || format!("{}", p)),
        Ok(formatted) => score.check("parts/alarms is in the standard form", formatted == source, || differ(&source, &formatted)),
    }
    let code = compiled(&source, folder);
    score.check("parts: the alarms in Bravo pass the checker", code.is_ok(), || format!("{:?}", code.as_ref().err()));
    let Ok(code) = code else { return };
    timers_right(score, &code);
    let mut files = made_clock_files();
    let mut x = 0x2545_F491u32;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    let pieces = ["alarm", " ", "0", "7", ":", "3", "1", "on", "off", "\n", "\r\n", "Pills", "  ", "9", "12", "59", "x", "-", "+"];
    for k in 0..made_clock_files().len() {
        for _ in 0..300 {
            let mut t: Vec<char> = files[k].chars().collect();
            for _ in 0..1 + next() % 4 {
                let piece: Vec<char> = pieces[next() as usize % pieces.len()].chars().collect();
                let at = if t.is_empty() { 0 } else { next() as usize % (t.len() + 1) };
                match next() % 3 {
                    0 if at < t.len() => {
                        t.remove(at);
                    }
                    _ => {
                        t.splice(at..at, piece);
                    }
                }
            }
            files.push(t.into_iter().collect());
        }
    }
    for native in [true, false] {
        let mut wrong = Vec::new();
        let mut asked = 0;
        for text in &files {
            let mut times: Vec<(u8, u8)> = alarms_in_rust::parse(text).iter().flat_map(|a| {
                let t = a.h as i32 * 60 + a.m as i32;
                [t - 1, t, t + 1].map(|t| (((t + 1440) % 1440 / 60) as u8, ((t + 1440) % 60) as u8))
            }).collect();
            times.push((7, 0));
            for (h, m) in times {
                for wd in 0..7 {
                    asked += 1;
                    let want = alarms_in_rust::due(text, wd, h, m);
                    let got = due_in_bravo(&code, text, wd as i64, h as i64, m as i64, native);
                    if got.as_ref() != Ok(&want) && wrong.len() < 1 {
                        wrong.push(format!("{:?} at {}:{:02} on day {}\nRust: {:?}\nBravo: {:?}", text, h, m, wd, want, got));
                    }
                }
            }
        }
        score.check(&format!("parts: the alarms in Bravo ring what Rust rang ({} Clock.txt files, {} times asked, {})", files.len(), asked, if native { "with machine code" } else { "interpreted" }), wrong.is_empty(), || wrong.join("\n"));
    }
}

/// The Clock's timer and stopwatch as the kernel reads them from Clock.txt (`alarms.bravo`):
/// the moments right, a restart and a sleep told from time that just went by, and no
/// damaged file able to stop the part.
fn timers_right(score: &mut Score, code: &bravo::code::Code) {
    let words = |t: &str| Value::Text(bravo::share::Counted::new(String::from(t)));
    let ask = |name: &str, args: Vec<Value>| {
        let mut out = Out::new(64 << 20);
        bravo::run::call(code, name, args, &mut out, Limits { share: false, ..Limits::default() }).map_err(|s| format!("{} stopped at line {}: {}", name, s.line, s.message))
    };
    // Every day from 1970 to 2099, counted one by one.
    let (mut day, mut wrong) = (0i64, String::new());
    for y in 1970..2100i64 {
        for m in 1..=12i64 {
            let long = match m {
                4 | 6 | 9 | 11 => 30,
                2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
                2 => 28,
                _ => 31,
            };
            for d in 1..=long {
                let got = ask("moment", [y, m, d, 23, 59, 58].map(Value::Whole).to_vec());
                if !matches!(got, Ok(Value::Whole(n)) if n == day * 86_400 + 86_398) && wrong.is_empty() {
                    wrong = format!("{}-{}-{}", y, m, d);
                }
                day += 1;
            }
        }
    }
    score.check(&format!("parts: a moment by the clock on the wall is right on each of {} days", day), wrong.is_empty(), || wrong.clone());
    let ringing = |file: &str, wall: i64, up: f64| match ask("ringing", vec![words(file), Value::Whole(wall), Value::Number(up)]) {
        Ok(Value::Record(_, f)) => match (f.first(), f.get(1)) {
            (Some(Value::Number(left)), Some(Value::Text(t))) => Ok(Some((*left, t.to_string()))),
            _ => Err(String::from("not a Ringing")),
        },
        Ok(Value::Nothing) => Ok(None),
        Ok(_) => Err(String::from("something else")),
        Err(e) => Err(e),
    };
    let file = "alarm 07:00 1 on Up\ntimer going 300 10300 5300.25\nwatch going 1.5 9000 4000\ntab 2\n";
    let said = || Some(String::from("Timer done (5 minutes)"));
    let cases = [
        ("just started", 10_000, 5000.25, Some(300.0)),
        ("a minute on, exactly", 10_060, 5060.5, Some(239.75)),
        ("Theos started again two minutes on", 10_120, 20.0, Some(180.0)),
        ("the computer asleep for four minutes", 10_250, 5010.0, Some(50.0)),
        ("over for ten minutes, Theos off", 10_900, 30.0, Some(-600.0)),
    ];
    for (what, wall, up, left) in cases {
        let got = ringing(file, wall, up);
        score.check(&format!("parts: the timer, {}", what), matches!(&got, Ok(Some((l, t))) if Some(*l) == left && Some(t.clone()) == said()), || format!("{:?}", got));
    }
    for none in ["", "alarm 07:00 1 on Up\n", "timer paused 300 20\n", "timer set 600\n"] {
        score.check(&format!("parts: nothing to ring in {:?}", none), ringing(none, 10_000, 1.0) == Ok(None), String::new);
    }
    let after = ask("rung", vec![words(&file.replace("timer going 300", "timer going 90"))]);
    score.check("parts: Clock.txt after the timer has rung: it's set as it was, and the rest is untouched", matches!(&after, Ok(Value::Text(t)) if t.as_str() == "alarm 07:00 1 on Up\ntimer set 90\nwatch going 1.5 9000 4000\ntab 2\n"), String::new);
    let due = due_in_bravo(code, "alarm 07:00 0 on Up\ntimer going 90 1 2\ntab 2\n", 1, 7, 0, true);
    score.check("parts: an alarm that switches itself off leaves the timer in Clock.txt", due == Ok((vec![String::from("Up")], Some(String::from("alarm 07:00 0 off Up\ntimer going 90 1 2\ntab 2\n")))), || format!("{:?}", due));
    // Damaged at random: whatever comes, an answer, and one that can be gone by.
    let mut x = 0x9E37_79B9u32;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    let whole = "alarm 07:00 1 on Up\ntimer going 300 1797260885 1240.5\nwatch going 12.5 1797260800 1100\nlaps 1.2 101.2\ntab 3\n";
    let pieces = ["timer", "going", " ", "-", ".", "9", "0", "e", "1e999", "nan", "inf", "\n", "\r", "99999999999999999999", "paused", "laps", "…"];
    let mut bad = Vec::new();
    for _ in 0..4000 {
        let mut t: Vec<char> = whole.chars().collect();
        for _ in 0..1 + next() % 5 {
            let at = next() as usize % (t.len() + 1);
            if next() % 3 == 0 && at < t.len() {
                t.remove(at);
            } else {
                t.splice(at..at, pieces[next() as usize % pieces.len()].chars());
            }
        }
        let t: String = t.into_iter().collect();
        let fine = matches!(ringing(&t, 1_797_260_900, 1255.5), Ok(ref r) if r.as_ref().is_none_or(|r| r.0.is_finite() && r.0 <= 86_400.0));
        let rest = ["timer_in", "watch_in"].iter().all(|f| ask(f, vec![words(&t), Value::Whole(1_797_260_900), Value::Number(1255.5)]).is_ok()) && ask("tab_in", vec![words(&t)]).is_ok();
        let over = matches!(ask("rung", vec![words(&t)]), Ok(Value::Text(ref a)) if ringing(a.as_str(), 1_797_260_900, 1255.5) == Ok(None));
        if !(fine && rest && over) && bad.len() < 3 {
            bad.push(t);
        }
    }
    score.check("parts: 4000 damaged Clock.txt files: always an answer that can be gone by, and nothing rings twice", bad.is_empty(), || format!("{:?}", bad));
}

fn engine_exact(score: &mut Score) {
    let here = crate::host_parts::home();
    let Ok(source) = crate::seen::text(here.join("tests/engine/inflate.bravo")) else {
        score.check("engine: tests/engine/inflate.bravo is there", false, String::new);
        return;
    };
    let code = compiled(&source, &here.join("tests/engine"));
    score.check("engine: the deflate unpacker in Bravo passes the checker", code.is_ok(), || format!("{:?}", code.as_ref().err()));
    let Ok(code) = code else { return };
    let text = std::fs::read(here.join("../../docs/language.md")).unwrap_or_default();
    let runs: Vec<u8> = (0..30_000).map(|i| if i % 3000 < 2400 { 0 } else { (i % 7) as u8 }).collect();
    for (name, data) in [("text", text), ("long runs", runs), ("a short phrase", b"hello hello hello".to_vec())] {
        let packed = bravotest::flate::deflate(&data);
        for native in [true, false] {
            let mut out = Out::new(1 << 30);
            out.byte_files.insert(String::from("packed.bin"), packed.clone());
            let stopped = bravo::run::run(&code, &mut out, Limits { native, ..Limits::default() }).err();
            let same = stopped.is_none() && out.byte_files.get("out.bin").is_some_and(|b| *b == data);
            score.check(&format!("engine: the deflate unpacker in Bravo gives back {} as packed by Theos's packer ({})", name, if native { "with machine code" } else { "interpreted" }), same, || format!("stopped: {:?}", stopped.map(|s| (s.line, s.message))));
        }
    }
}
