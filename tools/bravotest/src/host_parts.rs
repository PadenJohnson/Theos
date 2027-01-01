//! The kernel's parts in Bravo (`src/parts/*.bravo`), on the host, for a tool that builds
//! the kernel's own files which ask them (`crate::parts::ask`): each part read and checked
//! from its source the first time it's asked, run as instructions, and asked as the kernel
//! asks it (`src/parts.rs`), what it's handed held to the function's parameters' types.
//! Included by `#[path]` (edittest, acpitest).

use std::cell::RefCell;
use std::rc::Rc;
use std::path::Path;

pub use bravotest::appabi::bravo_values::Val;
use bravotest::bravo::code::{Code, Type};
use bravotest::bravo::run::{self, Host, Kept, Limits, Packed};
pub use bravotest::bravo::run::{Items, Value};
pub use bravotest::bravo::share::{Counted, Row};

/// The folder of the tool this is part of: the one it was built in, unless `BRAVOTEST_HOME`
/// names another (a copy of the tree, maybe on another computer: `tools/share.py`).
pub fn home() -> std::path::PathBuf {
    std::env::var_os("BRAVOTEST_HOME").map_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")), std::path::PathBuf::from)
}

struct Quiet;

impl Host for Quiet {
    fn show(&mut self, _line: &str) {}
}

thread_local! {
    static READY: RefCell<Vec<(String, Rc<RefCell<(Code, Kept)>>)>> = const { RefCell::new(Vec::new()) };
    /// What makes machine code for a part as it's made ready (none: run as instructions).
    static MACHINE: std::cell::Cell<Option<fn(&mut Code)>> = const { std::cell::Cell::new(None) };
    /// What stopped a program asked by `change_here`, since they were last taken.
    static STOPS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// What stopped a program asked by `change_here`, since this was last asked. (Whoever asked it
/// was told only that there's no answer, which may be what was expected.)
#[allow(dead_code)]
pub fn stops_taken() -> Vec<String> {
    STOPS.with(|s| core::mem::take(&mut *s.borrow_mut()))
}

/// Parts made ready from now on get machine code, as the kernel's have (for a tool that can
/// run it: `bravotest`); those made ready before are let go of, to be made again.
pub fn with_machine_code(make: fn(&mut Code)) {
    MACHINE.with(|m| m.set(Some(make)));
    READY.with(|r| r.borrow_mut().clear());
    sure();
}

/// The checksum CRC-32C by this computer's own instruction where it has one, for Bravo's
/// `crc32c_over`, as the kernel says at its start (`math::check::set_hardware`, which holds
/// the instruction to the tables first); `BRAVO_PLAIN_SUMS=1` leaves it to the tables. True
/// if the instruction is in use.
pub fn processor() -> bool {
    if std::env::var_os("BRAVO_PLAIN_SUMS").is_some() {
        return false;
    }
    #[cfg(target_arch = "aarch64")]
    let has = std::arch::is_aarch64_feature_detected!("crc");
    #[cfg(target_arch = "x86_64")]
    let has = std::arch::is_x86_feature_detected!("sse4.2");
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    let has = false;
    bravotest::math::check::set_hardware(has)
}

/// `BRAVO_SURE=1`: every Bravo program the tool runs from now on is made sure of, each time
/// its machine code comes back: nothing left in the room past its frames (`run::SURE`).
pub fn sure() {
    if std::env::var_os("BRAVO_SURE").is_some_and(|v| v == "1") {
        run::SURE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// A part made ready (read and checked from its source the first time): where it is among
/// those made (none if there's no such part).
fn ready(r: &mut Vec<(String, Rc<RefCell<(Code, Kept)>>)>, part: &str) -> Option<usize> {
    if let Some(k) = r.iter().position(|(n, _)| n == part) {
        return Some(k);
    }
    // (`BRAVO_PARTS=FOLDER`: the parts read from there, for trying mistakes in a copy.)
    let mut folder = std::env::var_os("BRAVO_PARTS").map_or_else(|| home().join("../../src/parts"), std::path::PathBuf::from);
    if !folder.join(format!("{}.bravo", part)).exists() {
        // (A program that isn't the kernel's: the PDF reader's.)
        folder = home().join("../../src").join(part);
    }
    if !folder.join(format!("{}.bravo", part)).exists() {
        // (Or one the docs program carries for a window of its own.)
        folder = home().join("../../apps/docs/src");
    }
    let source = source_of(&folder.join(format!("{}.bravo", part))).ok()?;
    Some(made(r, part, &source, &folder))
}

/// What reads a part's source, where a tool wants to know of it (`bravotest` notes what a
/// group of checks read); just the file, for the other tools that take this file in.
pub static READER: std::sync::OnceLock<fn(&Path) -> std::io::Result<String>> = std::sync::OnceLock::new();

fn source_of(path: &Path) -> std::io::Result<String> {
    READER.get().map_or_else(|| std::fs::read_to_string(path), |read| read(path))
}

/// A program made ready from its source, the files it uses read from a folder.
fn made(r: &mut Vec<(String, Rc<RefCell<(Code, Kept)>>)>, part: &str, source: &str, folder: &Path) -> usize {
    // (Beside it, or among the kernel's parts, which the docs program's may use too: `unpacking`.
    // In a copy with a mistake planted in it there may be only one of the two folders.)
    let copy = std::env::var_os("BRAVO_PARTS").map(std::path::PathBuf::from);
    let folders: Vec<std::path::PathBuf> = [Some(folder.to_path_buf()), copy, Some(home().join("../../src/parts")), Some(home().join("../../src/pdf"))].into_iter().flatten().collect();
    let read = |name: &str| {
        let file = format!("{}.bravo", name);
        source_of(&folders.iter().map(|f| f.join(&file)).find(|f| f.exists()).unwrap_or_else(|| folder.join(&file))).map_err(|e| e.to_string())
    };
    let mut code = bravotest::bravo::compile_for(source, part, &mut |name| read(name), false).unwrap_or_else(|p| panic!("{}.bravo doesn't pass the checker: {:?}", part, p));
    if let Some(make) = MACHINE.with(|m| m.get()) {
        make(&mut code);
        map(&code, part);
    }
    r.push((String::from(part), Rc::new(RefCell::new((code, Kept::default())))));
    r.len() - 1
}

/// A part made ready, to be held by itself while it runs, as each of the kernel's parts has a
/// lock of its own: what one part asks of Rust may be answered by asking another (a file
/// system's part reading a BitLocker volume, whose bytes the BitLocker part opens).
fn held(part: &str) -> Option<Rc<RefCell<(Code, Kept)>>> {
    READY.with(|r| {
        let mut r = r.borrow_mut();
        let k = ready(&mut r, part)?;
        Some(r[k].1.clone())
    })
}

/// A program of a test's own, asked like a part by this name: its source, and the folder of the
/// files it uses.
#[allow(dead_code)]
pub fn given(part: &str, source: &str, folder: &Path) {
    READY.with(|r| {
        let mut r = r.borrow_mut();
        r.retain(|(n, _)| n != part);
        made(&mut r, part, source, folder);
    });
}

/// `BRAVO_MAP=FILE`: where a program's machine code is, added to the file as lines of text:
/// for each function with machine code its name, and for each of its instructions with
/// code of its own the address that begins at, which instruction it is and the instruction
/// itself; then where the function's code ends. `tools/bravotest/perfmap.py` counts a
/// profiler's samples by them (which functions, and which kinds of instruction, machine
/// code's time goes in). Called after the code is made (its address is known then).
#[allow(dead_code)]
pub fn map(code: &Code, program: &str) {
    use std::io::Write;
    let Ok(file) = std::env::var("BRAVO_MAP") else { return };
    let Ok(mut out) = std::fs::OpenOptions::new().create(true).append(true).open(file) else { return };
    let laid = bravotest::bravo::native::laid(code);
    let mut text = format!("program {} enter {:x}\n", program, code.enter);
    for (k, chunk) in code.chunks.iter().enumerate() {
        let Some(at) = laid.get(k).filter(|l| !l.is_empty() && chunk.native != 0) else { continue };
        let name = code.functions.get(k).map_or(format!("chunk{}", k), |f| f.name.clone());
        text += &format!("function {:x} {} {} places {} named {}\n", chunk.native, program, name, chunk.slots, chunk.locals);
        for (pc, ins) in chunk.ops.iter().enumerate() {
            if at[pc] != u32::MAX {
                text += &format!("ins {:x} {} {:?}\n", chunk.native + at[pc] as usize, pc, ins);
                // (And what a tree left to the interpreter is, with the line it's on: a line
                // the profile's tool passes over, for a person looking for what to teach
                // the code makers next.)
                if let bravotest::bravo::code::Ins::Eval(tree, _) | bravotest::bravo::code::Ins::Do(tree) = ins {
                    if let Some(e) = chunk.exprs.get(*tree as usize) {
                        text += &format!("tree {} line {} {:?}\n", pc, bravotest::bravo::line_of(chunk.lines.get(pc).copied().unwrap_or(0)), e);
                    }
                }
            }
        }
        text += &format!("end {:x}\n", chunk.native + at[chunk.ops.len()] as usize);
    }
    let _ = out.write_all(text.as_bytes());
}

/// One of a part's functions called with Bravo's own values and a host that answers its
/// sub-languages' words (the ACPI part's `firmware`): as the kernel's `parts::run_with`
/// (acpitest's).
#[allow(dead_code)]
pub fn run_with(part: &str, function: &str, args: Vec<Value>, host: &mut dyn Host) -> Result<Value, String> {
    (|| {
        let p = held(part).ok_or_else(|| format!("there's no part called {}", part))?;
        let mut p = p.borrow_mut();
        let (code, kept) = &mut *p;
        run::call_keeping(code, function, args, host, Limits { share: false, depth: 100_000, ..Limits::default() }, kept).map_err(|s| format!("{} stopped at line {}: {}", function, s.line, s.message))
    })()
}

/// The same where what's given back is its holder's alone: as the kernel's
/// `parts::ask_with` (for `src/fs/told.rs`).
#[allow(dead_code)]
pub fn ask_with(part: &str, function: &str, args: Vec<Value>, host: &mut dyn Host) -> Result<Value, String> {
    let mut v = run_with(part, function, args, host)?;
    v.own(0).then_some(v).ok_or_else(|| format!("{} gave back something too deep", function))
}

/// The same for a function handed things to change: as the kernel's `parts::run_changing`
/// (acpitest's).
#[allow(dead_code)]
pub fn run_changing(part: &str, function: &str, args: Vec<Value>, host: &mut dyn Host) -> (Result<Value, String>, Vec<Value>) {
    (|| {
        let Some(p) = held(part) else { return (Err(format!("there's no part called {}", part)), Vec::new()) };
        let mut p = p.borrow_mut();
        let (code, kept) = &mut *p;
        let (said, changed) = run::call_changing(code, function, args, host, Limits { share: false, depth: 100_000, ..Limits::default() }, kept);
        (said.map_err(|s| format!("{} stopped at line {}: {}", function, s.line, s.message)), changed)
    })()
}

/// The same for one whose first value is handed to it to change: as the kernel's
/// `parts::change_with`.
#[allow(dead_code)]
pub fn change_with(part: &str, function: &str, args: Vec<Value>, host: &mut dyn Host) -> (Result<Value, String>, Option<Value>) {
    (|| {
        let Some(p) = held(part) else { return (Err(format!("there's no part called {}", part)), None) };
        let mut p = p.borrow_mut();
        let (code, kept) = &mut *p;
        let (mut said, changed) = run::call_changing(code, function, args, host, Limits { share: false, ..Limits::default() }, kept);
        let owned = said.as_mut().map_or(true, |v| v.own(0));
        let first = changed.into_iter().next().and_then(|mut v| v.own(0).then_some(v));
        let said = said.map_err(|s| format!("{} stopped at line {}: {}", function, s.line, s.message));
        (if owned { said } else { Err(format!("{} gave back something too deep", function)) }, first)
    })()
}

/// The same with nobody answering, for what's told a part over and over (`src/parts.rs`).
#[allow(dead_code)]
pub fn change(part: &str, function: &str, args: Vec<Value>) -> (Option<Value>, Option<Value>) {
    let (said, now) = change_with(part, function, args, &mut Quiet);
    (said.ok(), now)
}

/// The same for a program whose answers stay with whoever asked, on the same core: nothing's
/// made its holder's alone (an open PDF file is all its things). As the docs program's
/// `pdfpart.rs` asks it, with the same limits.
#[allow(dead_code)]
pub fn change_here(part: &str, function: &str, args: Vec<Value>) -> (Option<Value>, Option<Value>) {
    let (said, now) = (|| {
        let Some(p) = held(part) else { return (Err(format!("there's no part called {}", part)), Vec::new()) };
        let mut p = p.borrow_mut();
        let (code, kept) = &mut *p;
        let (said, changed) = run::call_changing(code, function, args, &mut Quiet, Limits { share: false, ..Limits::default() }, kept);
        (said.map_err(|s| format!("{} stopped at line {}: {}", function, s.line, s.message)), changed)
    })();
    if let Err(why) = &said {
        STOPS.with(|s| s.borrow_mut().push(why.clone()));
        if std::env::var_os("BRAVO_SAY").is_some() {
            println!("{}: {}", part, why);
        }
    }
    (said.ok(), now.into_iter().next())
}

/// Where a choice is among a part's choices (the PDF reader's `Thing`).
#[allow(dead_code)]
pub fn choice_of(part: &str, choice: &str) -> Option<u16> {
    let p = held(part)?;
    let at = p.borrow().0.choices.iter().position(|x| x.name == choice).map(|x| x as u16);
    at
}

/// Where a record is among a part's records (acpitest's).
#[allow(dead_code)]
pub fn record_of(part: &str, record: &str) -> Option<u32> {
    let p = held(part)?;
    let at = p.borrow().0.records.iter().position(|x| x.name == record).map(|x| x as u32);
    at
}

pub fn ask(part: &str, function: &str, args: Vec<Val>) -> Option<Val> {
    (|| {
        let p = held(part)?;
        let mut p = p.borrow_mut();
        let (code, kept) = &mut *p;
        let f = code.functions.iter().find(|f| f.name == function)?;
        if args.len() != f.types.len() {
            return None;
        }
        let values: Option<Vec<Value>> = args.into_iter().zip(&f.types).map(|(a, t)| from_val(code, a, t)).collect();
        let v = run::call_keeping(code, function, values?, &mut Quiet, Limits { share: false, ..Limits::default() }, kept).ok()?;
        Some(to_val(code, &v))
    })()
}

/// The same with someone answering the part's own words (the Settings window's part asks how
/// wide words are): as the kernel's `parts::ask_hosted`.
#[allow(dead_code)]
pub fn ask_hosted(part: &str, function: &str, args: Vec<Val>, host: &mut dyn Host) -> Option<Val> {
    (|| {
        let p = held(part)?;
        let mut p = p.borrow_mut();
        let (code, kept) = &mut *p;
        let f = code.functions.iter().find(|f| f.name == function)?;
        if args.len() != f.types.len() {
            return None;
        }
        let values: Option<Vec<Value>> = args.into_iter().zip(&f.types).map(|(a, t)| from_val(code, a, t)).collect();
        let v = run::call_keeping(code, function, values?, host, Limits { share: false, ..Limits::default() }, kept).ok()?;
        Some(to_val(code, &v))
    })()
}

/// The same with Bravo's own values, and what the function gives back as it is: as the
/// kernel's `parts::ask_values`.
#[allow(dead_code)]
pub fn ask_values(part: &str, function: &str, args: Vec<Value>) -> Option<Value> {
    (|| {
        let p = held(part)?;
        let mut p = p.borrow_mut();
        let (code, kept) = &mut *p;
        let f = code.functions.iter().find(|f| f.name == function)?;
        if args.len() != f.types.len() || f.params.iter().any(|c| *c) || !args.iter().zip(&f.types).all(|(a, t)| fits(code, a, t, 0)) {
            return None;
        }
        let mut answer = run::call_keeping(code, function, args, &mut Quiet, Limits { share: false, ..Limits::default() }, kept).ok()?;
        answer.own(0).then_some(answer)
    })()
}

/// Whether a Bravo value is of a type, inside lists and records too (the kernel's `fits`).
fn fits(code: &Code, v: &Value, t: &Type, deep: u32) -> bool {
    if deep > 16 {
        return false;
    }
    match (t, v) {
        (Type::Maybe(_), Value::Nothing) => true,
        (Type::Maybe(inner), v) => fits(code, v, inner, deep + 1),
        (Type::Whole, Value::Whole(_)) | (Type::Number, Value::Number(_)) | (Type::Truth, Value::Truth(_)) | (Type::Text, Value::Text(_)) => true,
        (Type::List(item), Value::Bytes(_)) => matches!(**item, Type::Byte),
        (Type::List(item), Value::Int16s(_)) => matches!(**item, Type::Int16),
        (Type::List(item), Value::Int32s(_)) => matches!(**item, Type::Int32),
        (Type::List(item), Value::List(items)) => matches!(**item, Type::Whole | Type::Number | Type::Truth | Type::Text | Type::List(_) | Type::Record(_) | Type::Maybe(_)) && items.iter().all(|i| fits(code, i, item, deep + 1)),
        (Type::Record(r), Value::Record(k, fields)) => *k as usize == *r && code.records.get(*r).is_some_and(|info| info.fields.len() == fields.len() && fields.iter().zip(&info.fields).all(|(f, (_, ft))| fits(code, f, ft, deep + 1))),
        _ => false,
    }
}

fn from_val(code: &Code, v: Val, t: &Type) -> Option<Value> {
    Some(match (t, v) {
        (Type::Maybe(_), Val::Nothing) => Value::Nothing,
        (Type::Maybe(inner), v) => from_val(code, v, inner)?,
        (Type::Whole, Val::Whole(w)) => Value::Whole(w),
        (Type::Number, Val::Number(n)) => Value::Number(n),
        (Type::Truth, Val::Truth(b)) => Value::Truth(b),
        (Type::Text, Val::Text(s)) => Value::Text(Counted::new(s)),
        // (A list of bytes: whole numbers from 0 to 255.)
        (Type::List(item), Val::Bytes(b)) if matches!(**item, Type::Byte) => Value::Bytes(Counted::new(Packed(b))),
        (Type::List(item), Val::List(items)) if matches!(**item, Type::Byte) => {
            Value::Bytes(Counted::new(Packed(items.iter().map(|i| if let Val::Whole(w) = i { u8::try_from(*w).ok() } else { None }).collect::<Option<Vec<u8>>>()?)))
        }
        (Type::List(item), Val::List(items)) => Value::List(Counted::new(Items(items.into_iter().map(|i| from_val(code, i, item)).collect::<Option<Vec<_>>>()?))),
        (Type::Record(r), Val::Record(name, fields)) => {
            let info = code.records.get(*r)?;
            if info.name != name || info.fields.len() != fields.len() {
                return None;
            }
            let out: Option<Vec<Value>> = fields.into_iter().zip(&info.fields).map(|(f, (_, ft))| from_val(code, f, ft)).collect();
            Value::Record(*r as u32, Row::from(out?))
        }
        _ => return None,
    })
}

fn to_val(code: &Code, v: &Value) -> Val {
    match v {
        Value::Whole(w) => Val::Whole(*w),
        Value::Number(n) => Val::Number(*n),
        Value::Truth(b) => Val::Truth(*b),
        Value::Text(t) => Val::Text(t.to_string()),
        Value::List(items) => Val::List(items.iter().map(|i| to_val(code, i)).collect()),
        Value::Bytes(b) => Val::Bytes(b.0.clone()),
        Value::Record(r, fields) => Val::Record(code.records.get(*r as usize).map_or(String::new(), |i| i.name.clone()), fields.iter().map(|f| to_val(code, f)).collect()),
        _ => Val::Nothing,
    }
}
