//! What a part of Theos in Bravo is asked to see that it still does what it did.
//!
//! Beside each part lies a program of questions (`src/parts/questions/NAME.bravo`): functions
//! called `question_1` and on, each of which asks the part one thing it was really asked while
//! it was held to the Rust it took the place of, and shows what it says. They're picked so
//! that between them they come to as much of the part as so many questions can
//! (`bravotest questions`), and what each should show lies beside them (`NAME.out`), as
//! the part that was held to the Rust showed it.
//!
//! So a part changed on the computer Theos runs on can be asked before it's used
//! (`own.rs`), and the parts Theos came with can be tried on whatever computer this is. Shared
//! with `tools/bravotest`, which makes the questions and asks them there.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::bravo::code::Code;
use crate::bravo::run::{self, Host, Kept, Limits, Stopped, Value};

/// The longest an answer's line is kept as it is; of a longer one its beginning, how long it
/// is and a sum of it.
const LONGEST: usize = 200;

/// A line as it's kept and compared: on one line, and short.
pub fn short(line: &str) -> String {
    let mut out = String::with_capacity(line.len().min(LONGEST + 64));
    let mut letters = 0;
    for c in line.chars() {
        letters += 1;
        if letters <= LONGEST {
            match c {
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                c => out.push(c),
            }
        }
    }
    if letters > LONGEST {
        out.push_str(&format!(" ... ({} letters, {:016x})", letters, crate::appabi::own::sum(line.as_bytes())));
    }
    out
}

/// Whoever runs them: keeps what they show, and answers the few words a window's part asks
/// of whoever runs it with something simple that's the same everywhere (how wide words are:
/// as if every letter were as wide); and has a small drive for the parts that read one, and
/// a made-up computer for the one that runs the firmware's code. Nothing else is answered.
pub struct StandIn<'a> {
    pub lines: Vec<String>,
    pub drive: Drive,
    computer: Computer,
    high: f64,
    thick: bool,
    /// Whether to go on, asked now and then; and whether there's so much memory.
    going: &'a mut dyn FnMut() -> bool,
    room: &'a mut dyn FnMut(usize) -> bool,
    /// The lines kept whole, as a program's test compares them, and not `short`.
    whole: bool,
}

/// A drive there's no more of than what was put on it, for a file system's part: a question
/// writes there first what the part is going to read, and `flush_drive` is where that ends.
/// What's written after is shown, by its place and a sum. A place nothing was put at can't be
/// read, as where a real drive fails.
#[derive(Default)]
pub struct Drive {
    /// What was written, the newest last, each with its place.
    pieces: Vec<(u64, Vec<u8>)>,
    ready: bool,
    /// Where it ends, if it's a file that's read like a drive (a film, a song): from there on
    /// there are fewer bytes than asked for, or none. A question says where by putting
    /// nothing there.
    end: Option<u64>,
}

/// The most that's read there at once.
const AT_ONCE: u64 = 1 << 20;

impl Drive {
    /// The bytes at a place. None: some of them were never put there.
    pub fn read(&self, at: u64, n: u64) -> Option<Vec<u8>> {
        let n = self.end.map_or(n, |end| n.min(end.saturating_sub(at)));
        let end = at.checked_add(n).filter(|_| n <= AT_ONCE)?;
        let (mut out, mut there, mut left) = (alloc::vec![0u8; n as usize], alloc::vec![false; n as usize], n);
        for (place, b) in self.pieces.iter().rev() {
            for k in (*place).max(at)..(place + b.len() as u64).min(end) {
                let o = (k - at) as usize;
                if !core::mem::replace(&mut there[o], true) {
                    out[o] = b[(k - place) as usize];
                    left -= 1;
                }
            }
            if left == 0 {
                break;
            }
        }
        (left == 0).then_some(out)
    }

    /// Bytes that were there all along: under whatever has been written since.
    pub fn under(&mut self, at: u64, b: Vec<u8>) {
        self.pieces.insert(0, (at, b));
    }

    /// It has no more bytes than up to here.
    pub fn ends(&mut self, at: u64) {
        self.end = Some(self.end.map_or(at, |e| e.min(at)));
    }

    /// What a question puts there is there: whatever's written from now on is the part's.
    pub fn is_ready(&mut self) {
        self.ready = true;
    }

    fn write(&mut self, at: u64, b: Vec<u8>, lines: &mut Vec<String>) -> bool {
        if b.len() as u64 > AT_ONCE || at.checked_add(b.len() as u64).is_none() {
            return false;
        }
        if !self.ready && b.is_empty() {
            self.ends(at);
            return true;
        }
        if self.ready {
            lines.push(format!("(written at {}: {} bytes, {:016x})", at, b.len(), crate::appabi::own::sum(&b)));
        }
        self.pieces.push((at, b));
        true
    }

    fn asked(&mut self, function: &str, args: &[Value], lines: &mut Vec<String>) -> Option<Value> {
        let number = |k: usize| args.get(k).map_or(0, Value::whole) as u64;
        Some(match function {
            "read_drive" => self.read(number(0), number(1)).map_or(Value::Nothing, Value::of_bytes),
            "read_stretches" => {
                let (mut out, mut all) = (Vec::new(), true);
                for r in args.first().map_or(&[][..], Value::items).chunks_exact(2) {
                    let n = (r[1].whole().max(0) as u64).min(AT_ONCE);
                    match if r[0].whole() == -1 { Some(alloc::vec![0; n as usize]) } else { self.read(r[0].whole() as u64, n) } {
                        Some(b) if out.len() as u64 + n <= AT_ONCE => out.extend(b),
                        _ => all = false,
                    }
                }
                if all { Value::of_bytes(out) } else { Value::Nothing }
            }
            "write_drive" => Value::Truth(self.write(number(0), args.get(1).map_or(&[][..], Value::bytes).to_vec(), lines)),
            // (The file that's being added, which no part is handed: bytes that say where
            // in it they are.)
            "write_data" => Value::Truth(number(2) <= AT_ONCE && self.write(number(0), (0..number(2)).map(|k| (number(1) + k) as u8).collect(), lines)),
            "flush_drive" => {
                if self.ready {
                    lines.push(String::from("(the drive is told to be done)"));
                }
                self.ready = true;
                Value::Truth(true)
            }
            _ => return None,
        })
    }
}

/// The computer the firmware's code finds (`parts/acpi.bravo`): memory that keeps what's
/// written to it, ports that say nothing, PCI devices that aren't there, an embedded
/// controller of 256 made-up numbers, a clock that moves a tenth of a second each time it's
/// read, and no more tables. Everything asked of it is shown. (The one `tools/acpitest` holds
/// the part to the Rust with, `ab.rs`.)
#[derive(Default)]
struct Computer {
    memory: alloc::collections::BTreeMap<u64, u8>,
    controller: alloc::collections::BTreeMap<u8, u8>,
    clock: i64,
}

impl Computer {
    fn asked(&mut self, function: &str, args: &[Value], lines: &mut Vec<String>) -> Option<Value> {
        let number = |k: usize| args.get(k).map_or(0, Value::whole);
        let long = |k: usize| number(k).clamp(0, 8) as u64;
        let whole = |b: &mut dyn DoubleEndedIterator<Item = u8>| Value::Whole(b.rev().fold(0u64, |v, b| v << 8 | b as u64) as i64);
        let answer = match function {
            "read_memory" => whole(&mut (0..long(1)).map(|k| self.memory.get(&(number(0) as u64).wrapping_add(k)).copied().unwrap_or(0))),
            "write_memory" => {
                for k in 0..long(1) {
                    self.memory.insert((number(0) as u64).wrapping_add(k), (number(2) >> (8 * k)) as u8);
                }
                Value::Nothing
            }
            "read_port" => Value::Whole(0),
            "read_pci" => whole(&mut (0..long(5)).map(|_| 0xFF)),
            "read_region" | "write_region" if number(0) != 3 => if function == "read_region" { Value::Nothing } else { Value::Truth(false) },
            "read_region" => whole(&mut (0..long(2)).map(|k| (number(1) as u8).wrapping_add(k as u8)).map(|at| self.controller.get(&at).copied().unwrap_or(at.wrapping_mul(7).wrapping_add(0x20)))),
            "write_region" => {
                for k in 0..long(2) {
                    self.controller.insert((number(1) as u8).wrapping_add(k as u8), (number(3) >> (8 * k)) as u8);
                }
                Value::Truth(true)
            }
            "region_problem" => Value::Text(crate::bravo::share::Counted::new(String::from("nothing there answers"))),
            "nanoseconds" => {
                self.clock += 100_000_000;
                Value::Whole(self.clock)
            }
            "write_port" | "write_pci" | "stall" | "sleep" | "notify" | "tell" | "table_at" | "find_table" => Value::Nothing,
            _ => return None,
        };
        let said: Vec<String> = args.iter().map(|a| match a {
            Value::Whole(w) => format!("{}", w),
            Value::Text(t) => String::from(t.as_str()),
            Value::Bytes(b) => String::from_utf8_lossy(&b.0).into_owned(),
            _ => String::new(),
        }).collect();
        lines.push(short(&format!("({} {})", function, said.join(", "))));
        Some(answer)
    }
}

/// What a program is told that asks for something nobody here can do (a window, a picture).
pub const NOT_HERE: &str = "there's nobody here to do that";

impl StandIn<'_> {
    pub fn new<'a>(whole: bool, going: &'a mut dyn FnMut() -> bool, room: &'a mut dyn FnMut(usize) -> bool) -> StandIn<'a> {
        StandIn { lines: Vec::new(), drive: Drive::default(), computer: Computer::default(), high: 15.0, thick: false, going, room, whole }
    }
}

impl Host for StandIn<'_> {
    fn show(&mut self, line: &str) {
        self.lines.push(if self.whole { String::from(line) } else { short(line) });
    }
    fn carry_on(&mut self) -> bool {
        (self.going)()
    }
    fn room(&mut self, bytes: usize) -> bool {
        (self.room)(bytes)
    }
    fn kit(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        if kit == "drive" || kit == "firmware" {
            let answer = if kit == "drive" { self.drive.asked(function, args, &mut self.lines) } else { self.computer.asked(function, args, &mut self.lines) };
            return answer.ok_or_else(|| String::from(NOT_HERE));
        }
        match (function, args.first()) {
            ("letters", Some(v)) => {
                self.high = v.whole().clamp(1, 200) as f64;
                Ok(Value::Nothing)
            }
            ("bold", Some(v)) => {
                self.thick = v.truth();
                Ok(Value::Nothing)
            }
            ("written_wide", Some(Value::Text(t))) => Ok(Value::Number(t.chars().count() as f64 * (self.high * 0.5 + self.thick as u8 as f64))),
            _ => Err(String::from(NOT_HERE)),
        }
    }
    fn canvas(&mut self, _wide: u32, _tall: u32) -> Result<u32, String> {
        Err(String::from(NOT_HERE))
    }
    fn window(&mut self, _title: &str, _size: (u32, u32), _inside: &[crate::bravo::ui::Widget]) -> Result<crate::bravo::ui::Event, String> {
        Err(String::from(NOT_HERE))
    }
    fn ask(&mut self, _question: &str) -> Result<String, String> {
        Err(String::from(NOT_HERE))
    }
}

/// How they're run: as the kernel runs its parts, with machine code or by the interpreter
/// alone.
pub fn limits(native: bool) -> Limits {
    Limits { share: false, depth: 100_000, native, ..Limits::default() }
}

/// The questions a program has, by their functions' names, in order.
pub fn of(code: &Code) -> impl Iterator<Item = &str> {
    code.functions.iter().map(|f| f.name.as_str()).filter(|n| n.strip_prefix("question_").is_some_and(|k| k.parse::<u32>().is_ok()))
}

/// What a function that `can fail` says when it does, among the words of a program that stopped
/// (`run.rs`). None: it didn't fail, it stopped.
pub fn failed(s: &Stopped) -> Option<&str> {
    s.message.strip_prefix("the program failed: ")
}

/// One asked: the lines it showed, and why it stopped if it did. (One that fails, as its part
/// may, says so and hasn't stopped.)
pub fn ask(code: &Code, name: &str, native: bool, kept: &mut Kept, going: &mut dyn FnMut() -> bool, room: &mut dyn FnMut(usize) -> bool) -> (Vec<String>, Option<Stopped>) {
    asked(code, name, false, native, kept, going, room)
}

/// The same with the lines kept whole, if that's wanted.
fn asked(code: &Code, name: &str, whole: bool, native: bool, kept: &mut Kept, going: &mut dyn FnMut() -> bool, room: &mut dyn FnMut(usize) -> bool) -> (Vec<String>, Option<Stopped>) {
    let mut host = StandIn::new(whole, going, room);
    let said = run::call_keeping(code, name, Vec::new(), &mut host, limits(native), kept);
    let mut stopped = said.err();
    if let Some(why) = stopped.as_ref().and_then(failed) {
        let line = short(&format!("(it fails: {})", why));
        host.lines.push(line);
        stopped = None;
    }
    (host.lines, stopped)
}

/// The answers written beside the questions (`NAME.out`): each one's lines after its number.
pub fn answers(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|l| l.split_once(": "))
}

/// What came of asking a program of questions: how many there were; those that stopped, each
/// as it's asked and why; and those answered otherwise than they were.
#[derive(Default)]
pub struct Came {
    pub asked: usize,
    pub stopped: Vec<(String, String)>,
    pub otherwise: Vec<Otherwise>,
}

/// A question answered otherwise: its function, as it's asked, what was said and what is.
pub struct Otherwise {
    pub name: String,
    pub call: String,
    pub was: String,
    pub is: String,
}

/// Where the answers of two programs to the same question come apart, looked for in all they
/// say, not in what's kept of it.
pub fn closer(was: &Code, is: &Code, name: &str, going: &mut dyn FnMut() -> bool, room: &mut dyn FnMut(usize) -> bool) -> Option<(String, String)> {
    let mut lines = |code: &Code| asked(code, name, true, true, &mut Kept::default(), going, room).0;
    let (a, b) = (lines(was), lines(is));
    let k = (0..a.len().max(b.len())).find(|k| a.get(*k) != b.get(*k))?;
    let (a, b) = (a.get(k).map_or("nothing", String::as_str), b.get(k).map_or("nothing", String::as_str));
    Some((apart(a, a, b), apart(b, a, b)))
}

/// Every question asked, and held to the answers written beside them.
pub fn hold(code: &Code, source: &str, wanted: &str, native: bool, going: &mut dyn FnMut() -> bool, room: &mut dyn FnMut(usize) -> bool) -> Came {
    let (mut came, mut kept) = (Came::default(), Kept::default());
    for name in of(code) {
        came.asked += 1;
        let (lines, stopped) = ask(code, name, native, &mut kept, going, room);
        if let Some(s) = stopped {
            let why = if s.message == "stopped" { String::from("it takes too long") } else { format!("it stops at line {} of {}: {}", s.line, s.file.as_deref().unwrap_or("the questions"), s.message) };
            came.stopped.push((words(source, name), why));
            continue;
        }
        let number = &name["question_".len()..];
        let was: Vec<&str> = answers(wanted).filter(|(n, _)| *n == number).map(|(_, l)| l).collect();
        if was != lines {
            let k = (0..was.len().max(lines.len())).find(|k| was.get(*k).copied() != lines.get(*k).map(String::as_str)).unwrap_or(0);
            let at = |l: Option<&str>| apart(l.unwrap_or("nothing"), was.get(k).copied().unwrap_or(""), lines.get(k).map_or("", String::as_str));
            came.otherwise.push(Otherwise { name: String::from(name), call: words(source, name), was: at(was.get(k).copied()), is: at(lines.get(k).map(String::as_str)) });
        }
    }
    came
}

/// Of a long line, the piece round where two differ.
fn apart(line: &str, a: &str, b: &str) -> String {
    let same = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let (from, letters) = (same.saturating_sub(20), line.chars().count());
    if letters <= 70 {
        return String::from(line);
    }
    let piece: String = line.chars().skip(from).take(70).collect();
    format!("{}{}{}", if from > 0 { "..." } else { "" }, piece, if from + 70 < letters { "..." } else { "" })
}

/// What one of the functions of a program of questions does: each thing on a line of its own.
fn body(source: &str, name: &str) -> Vec<String> {
    let head = format!("function {}()", name);
    // (Each thing it does on a line of its own, as it's written when it isn't too long.)
    let mut body: Vec<String> = Vec::new();
    for l in source.lines().skip_while(|l| !l.starts_with(&head)).skip(1).take_while(|l| *l != "end") {
        match body.last_mut() {
            Some(b) if l.strip_prefix("    ").is_some_and(|l| l.starts_with([' ', ')', ']', '&'])) => {
                let l = l.trim();
                if !b.ends_with(['(', '[']) && !l.starts_with([')', ']']) {
                    b.push(' ');
                }
                b.push_str(l);
            }
            _ => body.push(String::from(l.trim())),
        }
    }
    body
}

/// A question as somebody would ask it: the call it makes, with what it's given put in.
fn words(source: &str, name: &str) -> String {
    let body = body(source, name);
    let body: Vec<&str> = body.iter().map(String::as_str).collect();
    let mut call = body.iter().find_map(|l| l.strip_prefix("let said_here = ")).or_else(|| body.iter().copied().find(|l| l.ends_with(')') && !l.starts_with("let ") && !l.starts_with("var "))).map_or_else(|| String::from(name), String::from);
    for l in &body {
        let Some((given, value)) = l.strip_prefix("let ").or_else(|| l.strip_prefix("var ")).filter(|l| l.starts_with("given_") || l.starts_with("handed_")).and_then(|l| l.split_once(" = ")) else { continue };
        // (Something more than one question hands over is a function of its own.)
        let told = value.strip_suffix("()").filter(|v| v.starts_with("told_")).map(|v| self::body(source, v).concat());
        let value = told.as_deref().and_then(|t| t.strip_prefix("return ")).unwrap_or(value);
        let value: String = if value.chars().count() > 40 { value.chars().take(37).chain("...".chars()).collect() } else { String::from(value) };
        call = call.replace(given.split(':').next().unwrap_or(given), &value);
    }
    if let Some(c) = call.strip_prefix("try ") {
        call = String::from(c);
    }
    if call.chars().count() > 160 { call.chars().take(157).chain("...".chars()).collect() } else { call }
}

/// A program run from its `main` to its end: everything it shows, a line each, and why it
/// stopped if it did, as `tools/bravotest` writes what a test of the language should show.
/// None: it wants something nobody here can do.
pub fn told(code: &Code, native: bool, going: &mut dyn FnMut() -> bool, room: &mut dyn FnMut(usize) -> bool) -> Option<String> {
    let mut host = StandIn::new(true, going, room);
    let ended = run::run(code, &mut host, Limits { share: false, native, ..Limits::default() });
    let mut out = String::new();
    for l in &host.lines {
        out.push_str(l);
        out.push('\n');
    }
    match ended {
        Err(s) if s.message.contains(NOT_HERE) => return None,
        Err(s) => out.push_str(&match s.file {
            Some(f) => format!("(stopped at {}, line {}: {})\n", f, s.line, s.message),
            None => format!("(stopped at line {}: {})\n", s.line, s.message),
        }),
        Ok(()) => {}
    }
    Some(out)
}

/// A file of programs that are turned down (`tests/reject`): each with what's wrong with it,
/// a line each.
pub fn wrong<'a>(source: &'a str, problems: &'a str) -> Vec<(String, Vec<&'a str>)> {
    let mut programs = alloc::vec![String::new()];
    for l in source.lines() {
        if l.trim() == "---" {
            programs.push(String::new());
        } else if let Some(p) = programs.last_mut() {
            p.push_str(l);
            p.push('\n');
        }
    }
    let mut each: Vec<Vec<&str>> = Vec::new();
    for l in problems.lines() {
        match l.strip_prefix("# ") {
            Some(_) => each.push(Vec::new()),
            // (Under each is the line it's about, as it stands in the program.)
            None if l.starts_with("    |") => {}
            None => {
                if each.is_empty() {
                    each.push(Vec::new());
                }
                each.last_mut().into_iter().for_each(|e| e.push(l));
            }
        }
    }
    programs.into_iter().zip(each.into_iter().chain(core::iter::repeat(Vec::new()))).collect()
}
