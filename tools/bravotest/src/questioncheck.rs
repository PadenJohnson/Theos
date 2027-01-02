//! What each of Theos's parts is asked on the computer Theos runs on to see that it still
//! does what it did (`src/questions.rs`): made here from what the parts' own checks ask them,
//! and asked here too.
//!
//!     bravotest questions                 every part's questions asked, held to their answers
//!     bravotest questions bless [PART...] the answers written anew (a part changed on purpose)
//!     QUESTIONS=FOLDER bravotest parts    (a build that counts) what the checks ask noted there
//!     bravotest questions make FOLDER [PART...]   the questions picked from what was noted
//!     bravotest questions all FOLDER [PART...]    every one noted that can be asked, in FOLDER/all
//!     bravotest questions tell FOLDER PART        which of those notice what's wrong with a part
//!
//! Noting: each call a check makes of a part is made once more by the interpreter, which says
//! which ways through the part's functions it took; one that takes a way none did before is
//! written down as Bravo, with its ways. Picking: always the one that takes the most ways not
//! yet taken for its length, until none takes a new one or there's no room for more.
//!
//! A way taken doesn't show every mistake on it: a place on a drive that's one too far, a
//! number that only matters to a longer file. So mistakes are planted in the part too, every
//! question noted is asked of each (`tools/lists/learn`, which plants them in one half of the
//! places there are; the other half is for seeing afterwards how good the questions are), and
//! then those are picked as well that notice the most of what the others don't.

#![cfg_attr(not(feature = "counted"), allow(dead_code))]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::path::{Path, PathBuf};

use bravotest::bravo::code::{Code, Type};
use bravotest::bravo::run::{Kept, Value};
use bravotest::{bravo, questions};

/// The longest one question's Bravo may be, and a part's all together; and of the parts whose
/// work only shows in long data (a font, a film, a drive's folders): more.
const LONGEST: usize = 48_000;
const ALL: usize = 72_000;
const LONG_DATA: [&str; 7] = ["ttf", "fonts", "listen", "exfat", "extwrite", "media", "pdf"];
const ALL_OF_LONG: usize = 160_000;
/// And what's asked besides, of calls that take no new way: how long each may be, how many of
/// a function's, and how long all of them.
const SHORT: usize = 1500;
const EACH: usize = 12;
const MORE: usize = 20_000;
/// And how long those may be together that are picked for the planted mistakes they notice.
const NOTICING: usize = 120_000;
const NOTICING_LONG: usize = 300_000;

/// Where they are. (`QUESTIONS_IN=FOLDER`: others, to see which are better.)
pub fn folder() -> PathBuf {
    std::env::var_os("QUESTIONS_IN").map_or_else(|| crate::host_parts::home().join("../../src/parts/questions"), PathBuf::from)
}

/// Where a part's files are: the kernel's, and those of the parts apps carry (in one folder
/// where Theos runs, so no two have the same name). `BRAVO_PARTS`: a copy of one of these
/// with a mistake in it, looked in first.
fn folders() -> Vec<PathBuf> {
    let theirs = ["src/parts", "src/pdf", "src/media", "apps/docs/src"].map(|f| crate::host_parts::home().join("../..").join(f));
    std::env::var_os("BRAVO_PARTS").map(PathBuf::from).into_iter().chain(theirs).collect()
}

fn file_of(name: &str) -> Option<PathBuf> {
    folders().into_iter().map(|f| f.join(format!("{}.bravo", name))).find(|f| f.exists())
}

fn text_of(name: &str) -> Result<String, String> {
    file_of(name).ok_or_else(|| format!("there's no `{}.bravo`", name)).and_then(|f| crate::seen::text(f).map_err(|e| e.to_string()))
}

// ---- values as Bravo writes them -------------------------------------------------------------

/// A type as it's written in Bravo (none: it can't be written down).
fn word(code: &Code, t: &Type) -> Option<String> {
    Some(match t {
        Type::List(t) => format!("list of {}", word(code, t)?),
        Type::Maybe(t) => format!("maybe {}", word(code, t)?),
        Type::Table(k, v) => format!("table of {} to {}", word(code, k)?, word(code, v)?),
        Type::Record(k) => code.records.get(*k)?.name.clone(),
        Type::Choice(k) => code.choices.get(*k)?.name.clone(),
        Type::Whole | Type::Number | Type::Truth | Type::Text | Type::Byte | Type::Int16 | Type::Int32 => format!("{:?}", t).to_lowercase(),
        _ => return None,
    })
}

fn bytes(b: &[u8], out: &mut String) {
    if b.len() < 16 {
        let _ = write!(out, "{:?}", b);
        return;
    }
    let hex = |b: &[u8]| format!("asked_hex(\"{}\")", b.iter().map(|x| format!("{:02x}", x)).collect::<String>());
    // (Runs of the same byte said as that, which a disk's are mostly.)
    let (mut pieces, mut loose) = (Vec::new(), Vec::new());
    for run in b.chunk_by(|a, b| a == b) {
        if run.len() < 16 {
            loose.extend_from_slice(run);
            continue;
        }
        if !loose.is_empty() {
            pieces.push(hex(&std::mem::take(&mut loose)));
        }
        pieces.push(format!("asked_same({}, {})", run.len(), run[0]));
    }
    if !loose.is_empty() {
        pieces.push(hex(&loose));
    }
    out.push_str(&pieces.join(" & "));
}

/// How many bytes have to be written out, a run of the same one being told as that.
fn loose(b: &[u8]) -> usize {
    let mut n = 0;
    for run in b.chunk_by(|a, b| a == b) {
        n += run.len().min(16);
        if n > LONGEST {
            break;
        }
    }
    n
}

/// What a list's items are.
fn items_type(t: &Type) -> &Type {
    match t {
        Type::List(t) | Type::Maybe(t) => items_type(t),
        t => t,
    }
}

/// A list of whole numbers: one by one, or, where that's shorter, those that go on by the same
/// step told as how many, the first and the step (a table of small letters to capitals is
/// 65,536 numbers, and most of them themselves).
fn numbers(all: &[i64], sort: &str, out: &mut String) -> Option<()> {
    let plain = || format!("[{}]", all.iter().map(i64::to_string).collect::<Vec<_>>().join(", "));
    if all.len() < 48 {
        out.push_str(&plain());
        return Some(());
    }
    let (mut runs, mut k) = (Vec::new(), 0);
    while k < all.len() {
        let step = all.get(k + 1).map_or(0, |n| n.wrapping_sub(all[k]));
        let n = 1 + all[k..].windows(2).take_while(|w| w[1].wrapping_sub(w[0]) == step).count();
        runs.extend([n as i64, all[k], if n == 1 { 0 } else { step }]);
        k += n;
        if runs.len() > LONGEST / 2 {
            return None;
        }
    }
    let runs = format!("asked_runs_{}([{}])", sort, runs.iter().map(i64::to_string).collect::<Vec<_>>().join(", "));
    let plain = if all.len() * 2 < runs.len() { plain() } else { String::new() };
    let shorter = if plain.is_empty() || runs.len() < plain.len() { runs } else { plain };
    if shorter.len() > LONGEST {
        return None;
    }
    out.push_str(&shorter);
    Some(())
}

/// A value as Bravo writes it. None: it can't be, or it's too long (said before it's written:
/// whole fonts and films are asked about too, and the time they take is the noting's).
/// A long list in a record's field is put into `longs`, with its type, and only its name is
/// written here: a line of its own, which many questions may have in common.
fn written(code: &Code, v: &Value, t: &Type, out: &mut String, longs: &mut Vec<(String, String)>) -> Option<()> {
    let long = match v {
        Value::Text(s) => s.len(),
        Value::Bytes(b) => 2 * loose(b),
        Value::List(items) if *items_type(t) != Type::Whole => 3 * items.len(),
        _ => 0,
    };
    if out.len() + long > LONGEST {
        return None;
    }
    let list = |n: usize, out: &mut String, each: &mut dyn FnMut(usize, &mut String) -> Option<()>| {
        for k in 0..n {
            if k > 0 {
                out.push_str(", ");
            }
            each(k, out)?;
        }
        Some(())
    };
    match (v, t) {
        (Value::Nothing, _) => out.push_str("nothing"),
        (v, Type::Maybe(t)) => written(code, v, t, out, longs)?,
        (Value::Whole(w), _) => {
            // (The smallest there is has no way to be written but as a sum.)
            if *w == i64::MIN {
                return None;
            }
            let _ = write!(out, "{}", w);
        }
        (Value::Number(n), _) if n.is_finite() => {
            let _ = write!(out, "{:?}", n);
        }
        (Value::Truth(b), _) => {
            let _ = write!(out, "{}", b);
        }
        (Value::Text(s), _) => {
            out.push('"');
            for c in s.chars() {
                match c {
                    '\n' => out.push_str("\\n"),
                    '\t' => out.push_str("\\t"),
                    '\r' => out.push_str("\\r"),
                    '"' | '\\' | '{' | '}' => out.extend(['\\', c]),
                    c if c.is_control() => return None,
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        (Value::Bytes(b), _) => bytes(b, out),
        (Value::Int16s(b), _) => numbers(&b.0.iter().map(|n| *n as i64).collect::<Vec<_>>(), "int16", out)?,
        (Value::Int32s(b), _) => numbers(&b.0.iter().map(|n| *n as i64).collect::<Vec<_>>(), "int32", out)?,
        (Value::List(items), Type::List(t)) if **t == Type::Whole && items.iter().all(|i| i.whole() != i64::MIN) => numbers(&items.iter().map(Value::whole).collect::<Vec<_>>(), "whole", out)?,
        (Value::List(items), Type::List(t)) => {
            out.push('[');
            list(items.len(), out, &mut |k, out| written(code, &items[k], t, out, longs))?;
            out.push(']');
        }
        (Value::Record(r, fields), _) => {
            let info = code.records.get(*r as usize)?;
            let _ = write!(out, "{}(", info.name);
            list(fields.len(), out, &mut |k, out| {
                let (name, t) = info.fields.get(k)?;
                let mut one = String::new();
                written(code, &fields[k], t, &mut one, longs)?;
                if matches!(t, Type::List(_)) && one.len() > 300 {
                    longs.push((word(code, t)?, one));
                    one = format!("long_{}", longs.len());
                }
                let _ = write!(out, "{}: {}", name, one);
                Some(())
            })?;
            out.push(')');
        }
        (Value::Case(c, case, held), _) => {
            let info = code.choices.get(*c as usize)?.cases.get(*case as usize)?;
            out.push_str(&info.name);
            if let Some(held) = held {
                out.push('(');
                list(held.len(), out, &mut |k, out| written(code, &held[k], &info.fields.get(k)?.1, out, longs))?;
                out.push(')');
            }
        }
        _ => return None,
    }
    Some(())
}

/// What the part is going to read, put on the drive there is for a question.
/// (`end`: where a file ends that's read like one, told by putting nothing there.)
fn there(pieces: &[(u64, Vec<u8>)], end: Option<u64>) -> Option<String> {
    let mut lines = String::new();
    for (at, b) in pieces {
        let _ = write!(lines, "    put_there({}, ", at);
        bytes(b, &mut lines);
        lines.push_str(")\n");
        if lines.len() > LONGEST {
            return None;
        }
    }
    if let Some(end) = end {
        let _ = writeln!(lines, "    put_there({}, [])", end);
    }
    if !lines.is_empty() {
        lines.push_str("    that_is_all()\n");
    }
    Some(lines)
}

/// A call as a question: the lines of Bravo that make it and show what came of it. (`can_fail`:
/// its function says so, and then the question does too.)
fn question(code: &Code, function: usize, args: &[Value], can_fail: bool) -> Option<String> {
    let f = code.functions.get(function)?;
    let (mut lines, mut call, mut longs) = (String::new(), Vec::new(), Vec::new());
    for (k, ((v, t), change)) in args.iter().zip(&f.types).zip(&f.params).enumerate() {
        let name = format!("{}_{}", if *change { "handed" } else { "given" }, k + 1);
        let (mut value, before) = (String::new(), longs.len());
        written(code, v, t, &mut value, &mut longs)?;
        for (n, (sort, long)) in longs.iter().enumerate().skip(before) {
            let _ = writeln!(lines, "    let long_{}: {} = {}", n + 1, sort, long);
        }
        let _ = writeln!(lines, "    {} {}: {} = {}", if *change { "var" } else { "let" }, name, word(code, t)?, value);
        if lines.len() > LONGEST {
            return None;
        }
        call.push(format!("{}{}", if *change { "change " } else { "" }, name));
    }
    let call = format!("{}{}({})", if can_fail { "try " } else { "" }, f.name, call.join(", "));
    let _ = match f.returns {
        Type::Unit => writeln!(lines, "    {}\n    show \"done\"", call),
        _ => writeln!(lines, "    let said_here = {}\n    show \"{{said_here}}\"", call),
    };
    for (k, _) in f.params.iter().enumerate().filter(|(_, c)| **c) {
        let _ = writeln!(lines, "    show \"{{handed_{}}}\"", k + 1);
    }
    Some(lines)
}

// ---- noting what the checks ask -----------------------------------------------------------------

#[cfg(feature = "counted")]
mod noting {
    use super::*;
    use bravotest::bravo::native::asked;
    use bravotest::bravo::run::Host;
    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};
    use std::io::Write as _;

    #[derive(Default)]
    struct Part {
        ways: asked::Ways,
        /// How often each function has been called, and tried.
        calls: HashMap<usize, (u64, std::time::Duration)>,
        /// And how long its calls from inside the part were tried.
        inside: HashMap<usize, std::time::Duration>,
        kept: Kept,
        said: HashSet<String>,
        /// How long what's written down is, all together.
        long: usize,
        /// Its functions that `can fail`.
        fail: HashSet<String>,
        file: Option<std::fs::File>,
    }

    thread_local! {
        static PARTS: RefCell<HashMap<String, Part>> = RefCell::new(HashMap::new());
    }

    /// How long a function's calls are looked at for in all, and the calls looked at one by
    /// one before only some are.
    const PATIENCE: std::time::Duration = std::time::Duration::from_secs(20);
    const ALL_OF: u64 = 3000;
    /// A file as short as this is handed over whole.
    const WHOLE: u64 = 16_000;
    /// How much is written down of a part before only what takes a new way is.
    const ENOUGH: usize = 15_000_000;

    /// Of the calls that take no new way, which are noted all the same, the numbers in them
    /// being what may matter: a few of each function's, short ones; with `QUESTIONS_MANY=N` its
    /// first N, then ever fewer, and longer ones too, for `bravotest questions all` to choose
    /// from by what they notice.
    fn some(calls: u64) -> bool {
        calls.is_power_of_two() || calls % 97 == 0 && calls < 97 * 40 || calls <= many() || many() > 0 && calls % (calls / many()).max(1) == 0
    }

    fn many() -> u64 {
        static MANY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        *MANY.get_or_init(|| std::env::var("QUESTIONS_MANY").ok().and_then(|n| n.parse().ok()).unwrap_or(0))
    }

    /// Who's asked while a call is tried: the one who'll be asked it later on, whose drive has
    /// put on it what the call reads, as the one the check is really run by has it there.
    struct Trial<'a, 'b> {
        inner: questions::StandIn<'a>,
        real: &'b mut dyn Host,
        got: Vec<(u64, Vec<u8>)>,
        /// Where what's read ends, if fewer bytes came than were asked for.
        end: Option<u64>,
        /// More was read than a question may hand over: it needn't be gone on with, but for
        /// the calls it makes inside (`to_the_end`).
        too_long: bool,
        to_the_end: bool,
    }

    impl Host for Trial<'_, '_> {
        fn show(&mut self, line: &str) {
            self.inner.show(line);
        }
        fn carry_on(&mut self) -> bool {
            (self.to_the_end || !self.too_long) && self.inner.carry_on()
        }
        fn kit(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
            let mut wants: Vec<(i64, i64)> = Vec::new();
            match (function, args) {
                ("read_drive", [at, n]) => wants.push((at.whole(), n.whole())),
                ("read_stretches", [row]) => wants.extend(row.items().chunks_exact(2).map(|r| (r[0].whole(), r[1].whole()))),
                _ => {}
            }
            for (at, n) in wants {
                // (One byte more than is taken, and it's seen whether that's all there is: a
                // film's reader asks for four million bytes of whatever file it has.)
                let most = if self.to_the_end { 1 << 20 } else { 1 << 16 };
                let asked = n.min(most + 1);
                if at < 0 || n < 1 || self.inner.drive.read(at as u64, n as u64).is_some() {
                    continue;
                }
                let Ok(v @ Value::Bytes(_)) = self.real.kit("drive", "read_drive", &[Value::Whole(at), Value::Whole(asked)]) else { continue };
                let (at, b) = (at as u64, v.bytes().to_vec());
                if b.len() as i64 > most {
                    self.too_long = true;
                    continue;
                }
                let upto = at + b.len() as u64;
                if (b.len() as i64) < asked {
                    self.inner.drive.ends(upto);
                    self.end = Some(self.end.map_or(upto, |e| e.min(upto)));
                }
                if b.is_empty() {
                    continue;
                }
                self.inner.drive.under(at, b.clone());
                if !self.too_long {
                    // (A short file is handed over whole, the same for every question asked of it.)
                    let whole = self.end.filter(|e| *e <= WHOLE && upto == *e).and_then(|e| match self.real.kit("drive", "read_drive", &[Value::Whole(0), Value::Whole(e as i64)]) {
                        Ok(v @ Value::Bytes(_)) if v.bytes().len() as u64 == e => Some(v.bytes().to_vec()),
                        _ => None,
                    });
                    let (at, b) = whole.map_or((at, b), |w| (0, w));
                    self.got.retain(|g| g.0 < at || g.0 + g.1.len() as u64 > at + b.len() as u64);
                    self.got.push((at, b));
                    self.too_long = self.got.iter().map(|g| 2 * loose(&g.1)).sum::<usize>() > LONGEST;
                }
            }
            if self.too_long && !self.to_the_end {
                return Err(String::from("more than a question may hand over"));
            }
            self.inner.kit(kit, function, args)
        }
    }

    // The calls a part makes of its own functions are questions as well: what goes wrong deep
    // inside is seen best right there. Of each function that's called from inside, how many
    // calls there were in all, and in the call that's being tried.
    thread_local! {
        static INSIDE: RefCell<(HashMap<(String, u32), u64>, HashMap<u32, u64>, String)> = RefCell::default();
    }

    fn wanted(k: u32) -> bool {
        INSIDE.with(|i| {
            let (all, here, name) = &mut *i.borrow_mut();
            let n = here.entry(k).or_default();
            *n += 1;
            if *n > 3 && !n.is_power_of_two() {
                return false;
            }
            let n = all.entry((name.clone(), k)).or_default();
            *n += 1;
            some(*n)
        })
    }

    pub fn heard(code: &Code, function: usize, args: &[Value], real: &mut dyn Host) {
        let Some(name) = code.files.first().filter(|n| !n.is_empty() && !n.starts_with("compiler")) else { return };
        // (Two checks ask the PDF reader's functions through programs of their own.)
        let part = if matches!(name.as_str(), "pieces" | "faxes") { "pdf" } else { name.as_str() };
        // (Not while one is being tried: what's asked then is this asking.)
        PARTS.with(|p| {
            let Ok(mut parts) = p.try_borrow_mut() else { return };
            if !parts.contains_key(name) {
                if file_of(part).is_none() {
                    return;
                }
                let folder = std::env::var_os("QUESTIONS").map(PathBuf::from).unwrap_or_default();
                let file = std::fs::File::create(folder.join(format!("{}.{}{}.{}", part, std::env::var("COMPUTER").unwrap_or_default(), std::process::id(), parts.len()))).ok();
                let mut fail = HashSet::new();
                for f in &code.files {
                    for l in text_of(f).unwrap_or_default().lines().filter(|l| l.trim_end().ends_with("can fail")) {
                        fail.extend(l.strip_prefix("function ").and_then(|l| l.split('(').next()).map(String::from));
                    }
                }
                parts.insert(name.clone(), Part { file, fail, ..Part::default() });
            }
            let Some(part) = parts.get_mut(name) else { return };
            let (calls, spent) = part.calls.entry(function).or_default();
            *calls += 1;
            if *spent > PATIENCE || *calls > ALL_OF && *calls % 64 != 0 {
                return;
            }
            let some = some(*calls);
            INSIDE.with(|i| {
                let mut i = i.borrow_mut();
                i.1.clear();
                i.2 = name.clone();
            });
            asked::WANTED.store(wanted as fn(u32) -> bool as usize, std::sync::atomic::Ordering::Relaxed);
            let began = std::time::Instant::now();
            one(part, code, function, args, some, true, real);
            if let Some((_, spent)) = part.calls.get_mut(&function) {
                *spent += began.elapsed();
            }
            asked::WANTED.store(0, std::sync::atomic::Ordering::Relaxed);
            for (k, args) in asked::inside() {
                if part.inside.get(&(k as usize)).is_none_or(|t| *t < PATIENCE / 3) {
                    let began = std::time::Instant::now();
                    one(part, code, k as usize, &args, true, false, real);
                    *part.inside.entry(k as usize).or_default() += began.elapsed();
                }
            }
        });
    }

    /// One call tried, and written down if it's worth being a question.
    fn one(part: &mut Part, code: &Code, function: usize, args: &[Value], some: bool, outside: bool, real: &mut dyn Host) {
        let began = std::time::Instant::now();
        let short = if many() > 0 { 8 * SHORT } else { SHORT };
        let can_fail = code.functions.get(function).is_some_and(|f| part.fail.contains(&f.name));
        // (One that can't be a question is tried all the same if it came from outside: the calls
        // it makes may be.)
        let text = question(code, function, args, can_fail);
        let say = |why: &str| {
            if std::env::var_os("QUESTIONS_SAY").is_some() {
                println!("left out: {}: {}", code.functions.get(function).map_or("", |f| f.name.as_str()), why);
            }
        };
        if text.as_ref().map_or(!outside, |t| part.said.contains(t)) {
            say(if text.is_none() { "it can't be written down" } else { "it's asked already" });
            return;
        }
        let given: Vec<Value> = args.to_vec();
        let until = began + std::time::Duration::from_secs(5);
        let (mut going, mut room) = (|| std::time::Instant::now() < until, |_: usize| true);
        let mut host = Trial { inner: questions::StandIn::new(true, &mut going, &mut room), real, got: Vec::new(), end: None, too_long: false, to_the_end: outside };
        host.inner.drive.is_ready();
        let kept = &mut part.kept;
        let ((said, _), ways) = asked::ways(|| bravo::run::call_changing(code, &code.functions[function].name, given, &mut host, questions::limits(false), kept));
        let Some(mut text) = text else { return };
        let new = ways.iter().any(|w| !part.ways.contains(w));
        // (What was read first was there first: pieces over each other are the same bytes.)
        let drive = there(&host.got, host.end).filter(|_| !host.too_long);
        if let Some(d) = &drive {
            text.insert_str(0, d);
        }
        let said = said.as_ref().map_or_else(|s| questions::failed(s).is_some(), |_| true);
        if said && drive.is_some() && text.len() <= LONGEST && (new || some && text.len() < short && part.long < ENOUGH) && !part.said.contains(&text) {
            part.long += text.len();
            if let Some(f) = &mut part.file {
                let ways: Vec<String> = ways.iter().map(|(k, a, b)| format!("{},{},{}", k, *a as i32, b)).collect();
                let _ = write!(f, "== {}\n{}-- {}\n", code.functions[function].name, text, ways.join(" "));
            }
            part.ways.extend(ways);
            part.said.insert(text);
        } else {
            say(if !said { "it stopped" } else if drive.is_none() { "it reads too much" } else if text.len() > short { "it's long, and takes no new way" } else { "it's asked already, or takes no new way" });
        }
    }
}

/// The part whose text this is, for a check that hands the compiler a part without saying
/// which it is (only while what's asked is noted).
pub fn named(source: &str) -> Option<String> {
    use std::sync::OnceLock;
    static PARTS: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    if cfg!(not(feature = "counted")) || std::env::var_os("QUESTIONS").is_none() {
        return None;
    }
    PARTS.get_or_init(|| folders().into_iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten().filter_map(|e| Some((std::fs::read_to_string(e.path()).ok()?, e.file_name().into_string().ok()?.strip_suffix(".bravo")?.to_string()))).collect()).get(source).cloned()
}

/// With `QUESTIONS=FOLDER`, whatever a part is asked from now on is noted there.
pub fn listen() {
    if std::env::var_os("QUESTIONS").is_some() {
        #[cfg(feature = "counted")]
        bravotest::bravo::native::asked::EAR.store(noting::heard as bravotest::bravo::native::asked::Ear as usize, std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(feature = "counted"))]
        println!("FAIL  QUESTIONS is for the build that counts (`--features counted`): this one can't note what's asked");
    }
}

// ---- picking ----------------------------------------------------------------------------------------

struct Noted {
    function: String,
    text: String,
    ways: Vec<(u32, i32, u32)>,
}

fn noted(folder: &Path, part: &str) -> Vec<Noted> {
    let (mut out, mut seen) = (Vec::new(), BTreeSet::new());
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_stem().and_then(|s| Path::new(s).file_stem()).is_some_and(|s| s == part)).collect();
    files.sort();
    for f in files {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        for one in text.split("== ").filter(|s| !s.is_empty()) {
            let Some((function, rest)) = one.split_once('\n') else { continue };
            let Some((text, ways)) = rest.rsplit_once("\n-- ") else { continue };
            let ways = ways.split_whitespace().filter_map(|w| {
                let mut n = w.split(',');
                Some((n.next()?.parse().ok()?, n.next()?.parse().ok()?, n.next()?.parse().ok()?))
            });
            if seen.insert(text.to_string()) {
                out.push(Noted { function: function.to_string(), text: format!("{}\n", text), ways: ways.collect() });
            }
        }
    }
    // (In an order that doesn't depend on which process noted what.)
    out.sort_by(|a, b| a.text.len().cmp(&b.text.len()).then_with(|| a.text.cmp(&b.text)));
    out
}

/// Of those noted, as many as can be asked again and again: each that takes a way those before
/// it don't, and then of each function one after another, by chance, until they're long enough
/// together. (With `QUESTIONS_MANY` a hundred megabytes are noted for some parts.)
fn of_each(noted: Vec<Noted>) -> Vec<Noted> {
    const TOGETHER: usize = 3_000_000;
    let (mut taken, mut there, mut long) = (BTreeSet::new(), BTreeSet::new(), 0);
    let mut kept = vec![false; noted.len()];
    for (k, q) in noted.iter().enumerate() {
        if q.ways.iter().fold(false, |new, w| taken.insert(*w) || new) {
            kept[k] = true;
            long += longer(q, &there);
            there.extend(q.text.lines().filter_map(long_line));
        }
    }
    let mut others: BTreeMap<&str, Vec<(String, usize)>> = BTreeMap::new();
    for (k, q) in noted.iter().enumerate().filter(|(k, _)| !kept[*k]) {
        others.entry(&q.function).or_default().push((name_of(q), k));
    }
    others.values_mut().for_each(|o| o.sort());
    while long < TOGETHER && !others.is_empty() {
        for of_it in others.values_mut() {
            if let Some((_, k)) = of_it.pop() {
                kept[k] = true;
                long += longer(&noted[k], &there);
                there.extend(noted[k].text.lines().filter_map(long_line));
            }
        }
        others.retain(|_, o| !o.is_empty());
    }
    drop((there, others));
    noted.into_iter().zip(kept).filter(|(_, k)| *k).map(|(q, _)| q).collect()
}

/// A line of a question that's long and may be another's as well: what it hands over (its
/// type and its value), or puts on the drive.
fn long_line(line: &str) -> Option<&str> {
    // (One that speaks of another by its name there isn't the same anywhere else.)
    if line.len() < 150 || line.split_once(" = ").is_some_and(|(_, value)| value.contains("long_")) {
        return None;
    }
    let handed = line.strip_prefix("    let given_").or_else(|| line.strip_prefix("    var handed_")).or_else(|| line.strip_prefix("    let long_")).and_then(|l| l.split_once(": "));
    handed.map(|h| h.1).or_else(|| line.starts_with("    put_there(").then_some(line))
}

/// How much longer a program gets by one more question: what others in it hand over as well
/// is there once.
fn longer(q: &Noted, there: &BTreeSet<&str>) -> usize {
    q.text.len() - q.text.lines().filter_map(long_line).filter(|l| there.contains(l)).map(|l| l.len()).sum::<usize>()
}

/// Bytes written two letters each, as Bravo reads them.
const HEX: &str = "function asked_hex(written: text) returns list of byte
    let letters = bytes_of_text(written)
    var out: list of byte = []
    for k from 1 to count(letters) div 2
        add(change out, worth_in_hex(letters[2 * k - 1]) * 16 + worth_in_hex(letters[2 * k]))
    end
    return out
end

function worth_in_hex(c: whole) returns whole
    if c > 96 then
        return c - 87
    end
    return c - 48
end

";

/// A program of questions: those picked, in the order of the part's functions.
fn program(part: &str, picked: &[&Noted]) -> String {
    let mut out = format!("-- What `{}` is asked to see that it still does what it did (src/questions.rs), and\n-- {}.out what it says. Made by `bravotest questions make` from what its checks ask it.\n\nuse \"{}\"\n\n", part, part, part);
    let has = |w: &str| picked.iter().any(|q| q.text.contains(w));
    if has("put_there(") {
        out = out.replacen("use \"", "use drive\nuse \"", 1);
        out.push_str("function put_there(place: whole, b: list of byte)\n    if not write_drive(place, b) then\n        show \"it can't be put there\"\n    end\nend\n\nfunction that_is_all()\n    if not flush_drive() then\n        show \"the drive isn't ready\"\n    end\nend\n\n");
    }
    if has("asked_hex(\"") {
        out = out.replacen("use \"", "use machine\nuse \"", 1);
        out.push_str(HEX);
    }
    if has("asked_same(") {
        out.push_str("function asked_same(n: whole, b: whole) returns list of byte\n    var out: list of byte = []\n    repeat n times\n        add(change out, b)\n    end\n    return out\nend\n\n");
    }
    for sort in ["whole", "int16", "int32"] {
        if has(&format!("asked_runs_{}(", sort)) {
            let _ = write!(out, "function asked_runs_{}(runs: list of whole) returns list of {}\n    var out: list of {} = []\n    for k from 1 to count(runs) step 3\n        var n = runs[k + 1]\n        repeat runs[k] times\n            add(change out, n)\n            n = n + runs[k + 2]\n        end\n    end\n    return out\nend\n\n", sort, sort, sort);
        }
    }
    // (What more than one of them hands over, or puts on the drive, once.)
    let mut uses: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (k, l) in picked.iter().flat_map(|q| q.text.lines()).filter_map(long_line).enumerate() {
        uses.entry(l).or_insert((k, 0)).1 += 1;
    }
    let mut shared: Vec<(&str, usize)> = uses.into_iter().filter(|(_, u)| u.1 > 1).map(|(l, u)| (l, u.0)).collect();
    shared.sort_by_key(|s| s.1);
    let shared: BTreeMap<&str, usize> = shared.into_iter().enumerate().map(|(k, s)| (s.0, k + 1)).collect();
    for (k, q) in picked.iter().enumerate() {
        let mut text = String::new();
        for l in q.text.lines() {
            match long_line(l).and_then(|long| Some((long, shared.get(long)?))) {
                Some((long, k)) if long.len() == l.len() => {
                    let _ = writeln!(text, "    put_{}()", k);
                }
                Some((long, k)) => {
                    let _ = writeln!(text, "{}{} = told_{}()", &l[..l.len() - long.len()], long.split(" = ").next().unwrap_or_default(), k);
                }
                None => {
                    let _ = writeln!(text, "{}", l);
                }
            }
        }
        let fails = if q.text.lines().any(|l| l.starts_with("    let said_here = try ") || l.starts_with("    try ")) { " can fail" } else { "" };
        let _ = write!(out, "function question_{}(){}\n{}end\n\n", k + 1, fails, text);
    }
    for (long, k) in &shared {
        let _ = match long.split_once(" = ").filter(|_| !long.starts_with("    ")) {
            Some((sort, value)) => write!(out, "function told_{}() returns {}\n    return {}\nend\n\n", k, sort, value),
            None => write!(out, "function put_{}()\n{}\nend\n\n", k, long),
        };
    }
    bravo::format(&out).unwrap_or(out)
}

fn compiled(part: &str, source: &str) -> Result<Code, Vec<bravo::Problem>> {
    let mut code = bravo::compile_for(source, &format!("{} (questions)", part), &mut text_of, false)?;
    bravo::native::make(&mut code, &mut |b| crate::runnable(b));
    Ok(code)
}

/// Every question asked, with machine code or without: a line for each thing shown, after
/// its question's number, and for one that stopped why.
fn said(code: &Code, native: bool) -> Vec<String> {
    let (mut out, mut kept) = (Vec::new(), Kept::default());
    for name in questions::of(code) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let (lines, stopped) = questions::ask(code, name, native, &mut kept, &mut || std::time::Instant::now() < until, &mut |_| true);
        let number = &name["question_".len()..];
        out.extend(lines.iter().map(|l| format!("{}: {}", number, l)));
        out.extend(stopped.map(|s| format!("{}: (stopped at line {} of {}: {})", number, s.line, s.file.as_deref().unwrap_or("the questions"), s.message)));
    }
    out
}

fn with_questions(only: &[String]) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(folder()).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()?.strip_suffix(".bravo").map(String::from)).collect();
    all.retain(|n| only.is_empty() || only.contains(n));
    all.sort();
    all
}

/// The questions picked as a program, with what it says; or those of them that aren't
/// questions, each with why: it isn't Bravo as it's written, stops, or says otherwise without
/// machine code. (A name of none of them: the program can't be made at all.)
fn as_program(part: &str, picked: &[&Noted]) -> Result<(String, Vec<String>), BTreeMap<usize, String>> {
    let mut wrong: BTreeMap<usize, String> = BTreeMap::new();
    let source = program(part, picked);
    match compiled(part, &source) {
        Err(problems) => {
            for p in problems {
                // (Which question a line is in: the last begun before it.)
                let n = source.lines().take(p.line as usize).filter(|l| l.starts_with("function question_")).count();
                let why = format!("line {}: {}", p.line, p.message);
                wrong.insert(if p.file.is_some() || n == 0 { usize::MAX } else { n - 1 }, why);
            }
        }
        Ok(code) => {
            let (with, without) = (said(&code, true), said(&code, false));
            let number = |l: &String| l.split(':').next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(1) - 1;
            wrong.extend(with.iter().chain(&without).filter(|l| l.contains(": (stopped at")).map(|l| (number(l), l.clone())));
            if with != without && wrong.is_empty() {
                let by = |lines: &[String]| lines.iter().fold(BTreeMap::new(), |mut m: BTreeMap<usize, String>, l| { *m.entry(number(l)).or_default() += l; m });
                let (with, without) = (by(&with), by(&without));
                wrong.extend(with.iter().filter(|(k, l)| without.get(k) != Some(l)).map(|(k, l)| (*k, format!("otherwise without machine code: {}", l))));
            }
            if wrong.is_empty() {
                return Ok((source, with));
            }
        }
    }
    Err(wrong)
}

/// The parts something was noted for.
fn parts_of(from: &Path, only: &[String]) -> BTreeSet<String> {
    let mut parts: BTreeSet<String> = std::fs::read_dir(from).into_iter().flatten().flatten().filter(|e| e.path().is_file()).filter_map(|e| e.file_name().into_string().ok()?.split('.').next().map(String::from)).collect();
    parts.retain(|p| only.is_empty() || only.contains(p));
    parts
}

/// A question's name among all of them, whatever its number is in a program.
fn name_of(q: &Noted) -> String {
    format!("{:016x}", bravotest::appabi::own::sum(q.text.as_bytes()))
}

/// `bravotest questions all FOLDER [PART...]`.
fn all(from: &Path, only: &[String]) {
    let to = from.join("all");
    let _ = std::fs::create_dir_all(&to);
    for part in parts_of(from, only) {
        let every_one = noted(from, &part);
        let (many, noted) = (every_one.len(), of_each(every_one));
        let mut left: Vec<&Noted> = noted.iter().collect();
        // (What was noticed before was of the part as it was then.)
        for f in noticed_in(from, &part) {
            let _ = std::fs::remove_file(f);
        }
        loop {
            match as_program(&part, &left) {
                Ok((source, lines)) => {
                    let _ = std::fs::write(to.join(format!("{}.bravo", part)), &source);
                    let _ = std::fs::write(to.join(format!("{}.out", part)), lines.join("\n") + "\n");
                    let _ = std::fs::write(to.join(format!("{}.names", part)), left.iter().map(|q| name_of(q) + "\n").collect::<String>());
                    println!("{}: {} questions of {} noted, {} bytes", part, left.len(), many, source.len());
                    break;
                }
                Err(wrong) => match wrong.get(&usize::MAX) {
                    Some(why) => {
                        println!("{}: its questions don't pass the checker: {}", part, why);
                        break;
                    }
                    None => {
                        let (k, why) = wrong.iter().next().expect("one is wrong");
                        println!("{}: {} of {} left out, the first a call of `{}`: {}", part, wrong.len(), left.len(), left[*k].function, why.chars().take(200).collect::<String>());
                        left = left.iter().enumerate().filter(|(k, _)| !wrong.contains_key(k)).map(|(_, q)| *q).collect();
                    }
                },
            }
        }
    }
}

/// `bravotest questions tell FOLDER PART`: every question there is asked of the part as it is
/// now (`BRAVO_PARTS`: a copy with a mistake in it), and the names of those said that are
/// answered otherwise. One that goes on for long is one that notices.
fn tell(from: &Path, part: &str) -> bool {
    let at = from.join("all").join(format!("{}.bravo", part));
    let read = |ending: &str| std::fs::read_to_string(at.with_extension(ending)).unwrap_or_default();
    let (names, out) = (read("names"), read("out"));
    let names: Vec<&str> = names.lines().collect();
    let code = match compiled(part, &read("bravo")) {
        Ok(code) => code,
        Err(p) => {
            println!("FAIL it can't be asked: line {}: {}", p[0].line, p[0].message);
            return false;
        }
    };
    let mut was: Vec<Vec<&str>> = vec![Vec::new(); names.len()];
    for l in out.lines() {
        if let Some((n, l)) = l.split_once(": ") {
            was[n.parse::<usize>().unwrap_or(1) - 1].push(l);
        }
    }
    let (mut noticed, mut kept, mut long) = (Vec::new(), Kept::default(), 0);
    for name in questions::of(&code) {
        let k = name["question_".len()..].parse::<usize>().unwrap_or(1) - 1;
        let began = std::time::Instant::now();
        let (lines, stopped) = questions::ask(&code, name, true, &mut kept, &mut || began.elapsed().as_secs() < 2, &mut |_| true);
        if stopped.is_some() || lines != was[k] {
            noticed.push(names[k]);
            kept = Kept::default();
        }
        long += (began.elapsed().as_secs() >= 2) as u32;
        if long > 5 {
            break;
        }
    }
    println!("noticed {}", noticed.join(" "));
    if !noticed.is_empty() {
        println!("FAIL {} of {} notice", noticed.len(), names.len());
    }
    noticed.is_empty()
}

/// Where it's written down what was noticed of mistakes planted in a part
/// (`FOLDER/all/PART.noticed*`, from `plant.py`'s `PLANT_SAID`).
fn noticed_in(from: &Path, part: &str) -> Vec<PathBuf> {
    let begins = format!("{}.noticed", part);
    std::fs::read_dir(from.join("all")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&begins))).collect()
}

/// The planted mistakes some question noticed, each as the names of those that did.
fn noticed(from: &Path, part: &str) -> Vec<BTreeSet<String>> {
    let text: String = noticed_in(from, part).into_iter().filter_map(|f| std::fs::read_to_string(f).ok()).collect();
    text.lines().filter_map(|l| l.strip_prefix("noticed ")).map(|l| l.split_whitespace().map(String::from).collect::<BTreeSet<_>>()).filter(|n| !n.is_empty()).collect()
}

/// `bravotest questions make FOLDER [PART...]`.
fn make(from: &Path, only: &[String]) {
    let _ = std::fs::create_dir_all(folder());
    for part in parts_of(from, only) {
        let every_one = noted(from, &part);
        let (many, noted) = (every_one.len(), of_each(every_one));
        let mistakes = noticed(from, &part);
        let names: HashMap<*const Noted, String> = if mistakes.is_empty() { HashMap::new() } else { noted.iter().map(|q| (q as *const Noted, name_of(q))).collect() };
        let every: BTreeSet<_> = noted.iter().flat_map(|q| q.ways.iter().copied()).collect();
        let mut left: Vec<&Noted> = noted.iter().collect();
        loop {
            // (Chosen anew each time one turns out not to be a question.)
            let (mut taken, mut picked, mut room, mut there) = (BTreeSet::new(), Vec::new(), if LONG_DATA.contains(&part.as_str()) { ALL_OF_LONG } else { ALL }, BTreeSet::new());
            loop {
                let best = left.iter().enumerate().map(|(k, q)| (k, q.ways.iter().filter(|w| !taken.contains(*w)).count(), longer(q, &there) + 150)).filter(|b| b.1 > 0 && b.2 <= room + 150).max_by(|a, b| (a.1 * b.2).cmp(&(b.1 * a.2)).then(b.0.cmp(&a.0)));
                let Some((k, _, cost)) = best else { break };
                let q = left.remove(k);
                taken.extend(q.ways.iter().copied());
                there.extend(q.text.lines().filter_map(long_line));
                room -= cost - 150;
                picked.push(q);
            }
            // Those that notice what none of these does.
            let by = |q: &&Noted, m: &BTreeSet<String>| names.get(&(*q as *const Noted)).is_some_and(|n| m.contains(n));
            let mut unseen: Vec<&BTreeSet<String>> = mistakes.iter().filter(|m| !picked.iter().any(|q| by(q, m))).collect();
            let (first, mut room) = (unseen.len(), if LONG_DATA.contains(&part.as_str()) { NOTICING_LONG } else { NOTICING });
            while !unseen.is_empty() {
                let best = left.iter().enumerate().map(|(k, q)| (k, unseen.iter().filter(|m| by(q, m)).count(), longer(q, &there) + 150)).filter(|b| b.1 > 0 && b.2 <= room + 150).max_by(|a, b| (a.1 * b.2).cmp(&(b.1 * a.2)).then(b.0.cmp(&a.0)));
                let Some((k, _, cost)) = best else { break };
                let q = left.remove(k);
                unseen.retain(|m| !by(&q, m));
                there.extend(q.text.lines().filter_map(long_line));
                room -= cost - 150;
                picked.push(q);
            }
            let seen = first - unseen.len();
            // (And a few short ones more for each function, whose numbers the ways say nothing of.)
            let mut more: BTreeMap<&str, usize> = BTreeMap::new();
            let extra: Vec<&Noted> = left.iter().copied().filter(|q| q.text.len() < SHORT).filter(|q| { let n = more.entry(&q.function).or_default(); *n += 1; *n <= EACH }).collect();
            let mut more = MORE;
            for q in extra {
                if q.text.len() <= more {
                    more -= q.text.len();
                    left.retain(|o| !std::ptr::eq(*o, q));
                    picked.push(q);
                }
            }
            if picked.is_empty() {
                println!("{}: nothing it's asked can be a question ({} noted)", part, many);
                break;
            }
            picked.sort_by(|a, b| a.function.cmp(&b.function).then(a.text.len().cmp(&b.text.len())).then(a.text.cmp(&b.text)));
            let wrong = match as_program(&part, &picked) {
                Ok((source, lines)) => {
                    let _ = std::fs::write(folder().join(format!("{}.bravo", part)), &source);
                    let _ = std::fs::write(folder().join(format!("{}.out", part)), lines.join("\n") + "\n");
                    let of_mistakes = if mistakes.is_empty() { String::new() } else { format!("; of {} mistakes planted, {} noticed by these for their ways and {} more", mistakes.len(), mistakes.len() - first, seen) };
                    println!("{}: {} questions of {} noted, {} bytes: {} of {} ways taken{}", part, picked.len(), many, source.len(), taken.len(), every.len(), of_mistakes);
                    break;
                }
                Err(wrong) => wrong,
            };
            if let Some(why) = wrong.get(&usize::MAX) {
                println!("{}: its questions don't pass the checker: {}", part, why);
                return;
            }
            let bad: Vec<*const Noted> = wrong.keys().filter_map(|k| picked.get(*k).map(|q| *q as *const Noted)).collect();
            if std::env::var_os("QUESTIONS_SAY").is_some() {
                for (k, why) in &wrong {
                    println!("{}: {}\n{}: left out: {} {}", part, why, part, picked[*k].function, picked[*k].text.chars().take(300).collect::<String>());
                }
            }
            left.extend(picked.iter().copied().filter(|q| !bad.contains(&(*q as *const Noted))));
            left.sort_by(|a, b| a.text.len().cmp(&b.text.len()).then_with(|| a.text.cmp(&b.text)));
        }
    }
}

// ---- asking -------------------------------------------------------------------------------------------

pub fn check(score: &mut crate::Score, only: &[String]) {
    for part in with_questions(only) {
        let at = folder().join(format!("{}.bravo", part));
        let source = crate::seen::text(&at).unwrap_or_default();
        let wanted = crate::seen::text(at.with_extension("out")).unwrap_or_default();
        match compiled(&part, &source) {
            Err(p) => score.check(&format!("questions: {} can be asked", part), false, || p.iter().map(|p| format!("line {}: {}", p.line, p.message)).collect::<Vec<_>>().join("\n")),
            Ok(code) => {
                // (As the kernel asks them of a part built where it runs: `own.rs`.)
                for (native, how) in [(true, ""), (false, ", without its machine code")] {
                    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
                    let came = questions::hold(&code, &source, &wanted, native, &mut || std::time::Instant::now() < until, &mut |_| true);
                    score.check(&format!("questions: {} answers all {} as it did{}", part, came.asked, how), came.stopped.is_empty() && came.otherwise.is_empty(), || {
                        let stopped = came.stopped.iter().map(|(call, why)| format!("asked `{}`, {}", call, why));
                        stopped.chain(came.otherwise.iter().map(|o| format!("asked `{}`, it said `{}` and says `{}` now", o.call, o.was, o.is))).take(4).collect::<Vec<_>>().join("\n")
                    });
                }
            }
        }
    }
    if only.is_empty() {
        tests(score);
    }
}

/// The language's tests as Theos makes them where it runs: with nobody to draw or answer, each
/// shows what it should, or asks for what nobody there can do.
fn tests(score: &mut crate::Score) {
    let (mut told, mut not_here, mut wrong) = (0, 0, Vec::new());
    for (name, path, source) in crate::programs("run") {
        if path.with_extension("in").exists() {
            continue;
        }
        let wanted = crate::seen::text(path.with_extension("out")).unwrap_or_default();
        let Ok(mut code) = crate::compiled(&source, &crate::used()) else {
            wrong.push(format!("{}: turned down", name));
            continue;
        };
        bravo::native::make(&mut code, &mut |b| crate::runnable(b));
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        for native in [true, false] {
            match questions::told(&code, native, &mut || std::time::Instant::now() < until, &mut |_| true) {
                None => {
                    not_here += native as u32;
                    break;
                }
                Some(said) if said == wanted => told += native as u32,
                Some(said) => wrong.push(format!("{}: {}", name, crate::differ(&wanted, &said))),
            }
        }
    }
    score.check(&format!("questions: {} of the language's tests show what they should as Theos runs them ({} want what nobody there can do)", told, not_here), wrong.is_empty() && told > 60, || wrong.join("\n"));
    let (mut programs, mut sentences) = (0, 0);
    for (_, path, source) in crate::programs("reject") {
        for (_, wanted) in questions::wrong(&source, &crate::seen::text(path.with_extension("problems")).unwrap_or_default()) {
            programs += 1;
            sentences += wanted.len();
        }
    }
    score.check(&format!("questions: {} programs to turn down, for {} reasons", programs, sentences), programs > 60 && sentences > programs, || String::from("the files aren't read as they're laid out"));
}

pub fn main(args: &[String]) {
    match args {
        [what, from, only @ ..] if what == "make" => make(Path::new(from), only),
        [what, from, only @ ..] if what == "all" => all(Path::new(from), only),
        [what, from, part] if what == "tell" => std::process::exit(!tell(Path::new(from), part) as i32),
        [what, only @ ..] if what == "bless" => {
            for part in with_questions(only) {
                let at = folder().join(format!("{}.bravo", part));
                match compiled(&part, &std::fs::read_to_string(&at).unwrap_or_default()) {
                    Ok(code) => {
                        let _ = std::fs::write(at.with_extension("out"), said(&code, true).join("\n") + "\n");
                        println!("{}: its answers written anew", part);
                    }
                    Err(p) => println!("{}: its questions can't be asked: line {}: {}", part, p[0].line, p[0].message),
                }
            }
        }
        only => {
            let mut score = crate::Score { checks: 0, bad: 0, bless: false };
            check(&mut score, only);
            println!("\n{} checks, {} failed", score.checks, score.bad);
            std::process::exit((score.bad > 0) as i32);
        }
    }
}
