//! Parts of Theos built on the computer it runs on: `build` in the Terminal.
//!
//! The kernel carries the sources of its parts in Bravo (`sources`) beside the parts
//! themselves. A person changes some of those files; this compiles every part that uses one
//! of them, holds it to what the kernel asks of it, and has it asked from then on in place of
//! the one carried (`partrun.rs`). What's kept for the next start is the changed files'
//! text, in `boot/parts.own` on the partition Theos started from: never machine code, so what
//! a part can do is what Bravo lets it, and the same stick does for a PC and a Raspberry Pi.
//!
//! - **Off until it's allowed**, for each computer: Theos asks in a window of its own
//!   (`asking`), which no app can answer for the person.
//! - **No change made here can stop Theos starting.** As a start begins to use such parts it
//!   writes `trying` into `boot/parts.try`, and `good` once it has reached the desktop. A
//!   start that finds `trying` leaves them out and says so, until they're built again. So does
//!   one where Esc is pressed as Theos says it's making them ready, and one of the version
//!   before (`starts.rs`).
//! - **A part that stops** while it's asked something goes back to the one carried, there and
//!   then.
//! - **A newer Theos's own file wins** over a change made to an older one.
//!
//! What a part has to keep the same: whatever the kernel asks by name, taking and giving the
//! same sorts of things; and, where the kernel holds on to a part's values between two
//! questions (`HOLDS`: an open drive, a keyboard), its records and choices, whose fields the
//! machine code of both would read at the same places.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};

use crate::bravo::code::{Code, Type};
use crate::sync::Mutex;

/// The sources, one after another: a line `name length`, then that many bytes and a new
/// line (`build.rs` writes it).
static SOURCES: &[u8] = include_bytes!(concat!(env!("THEOS_PARTS"), "/sources.txt"));

/// The parts whose values the kernel keeps between two questions.
const HOLDS: [&str; 10] = ["fatdrive", "exfat", "ntfs", "linux", "iso", "udf", "mac", "bitlocker", "hid", "acpi"];

/// Where what's built here is kept, in the `boot` folder: the changed files, and how the last
/// start with them went.
const KEPT: &str = "parts.own";
const TRIED: &str = "parts.try";

/// The largest a file may be, and all of them together.
const LARGEST: usize = 1 << 20;

/// A file changed here: what the kernel's own was then (a sum of its bytes; 0: it has none
/// of that name), and its text.
#[derive(Clone)]
struct File {
    was: u64,
    text: String,
}

struct State {
    /// The changed files in use, by name.
    files: BTreeMap<String, File>,
    /// The parts made from them, and for each that isn't in use after all, why.
    parts: Vec<(&'static str, Option<String>)>,
    /// Why what's kept was left out at this start, if it was.
    left_out: Option<String>,
    /// What the boot partition should say from now on, until it's been written; and how the
    /// last writing went.
    to_keep: Option<Vec<u8>>,
    kept: Option<Result<(), String>>,
    /// These are on trial: `good` is to be written at the desktop.
    on_trial: bool,
}

static STATE: Mutex<State> = Mutex::new(State { files: BTreeMap::new(), parts: Vec::new(), left_out: None, to_keep: None, kept: None, on_trial: false });
/// The computer this was allowed on (0: none), and that Theos should ask.
static ALLOWED: AtomicU64 = AtomicU64::new(0);
static ASKING: AtomicBool = AtomicBool::new(false);
/// Kids mode is on (the desktop says so): nothing is built, allowed or put back then.
static KIDS: AtomicBool = AtomicBool::new(false);

pub use crate::appabi::own::sum;

/// The sources the kernel carries: (the file's name without `.bravo`, its text).
pub fn sources() -> impl Iterator<Item = (&'static str, &'static str)> {
    let mut rest = SOURCES;
    core::iter::from_fn(move || {
        let end = rest.iter().position(|b| *b == b'\n')?;
        let (name, len) = core::str::from_utf8(&rest[..end]).ok()?.split_once(' ')?;
        let len: usize = len.parse().ok()?;
        let text = core::str::from_utf8(rest.get(end + 1..end + 1 + len)?).ok()?;
        rest = rest.get(end + 2 + len..).unwrap_or(&[]);
        Some((name, text))
    })
}

fn carried(name: &str) -> Option<&'static str> {
    sources().find(|(n, _)| *n == name).map(|(_, t)| t)
}

/// The files a program's text uses (`use "name"`, a line each, at its top).
fn uses(text: &str) -> Vec<&str> {
    text.lines().filter_map(|l| l.trim().strip_prefix("use \"")?.split('"').next()).collect()
}

/// Every file a part is made of, itself first, with the changed ones as they are now.
fn files_of<'a>(part: &str, changed: &'a BTreeMap<String, File>) -> Vec<(String, &'a str)> {
    let text = |name: &str| changed.get(name).map(|f| f.text.as_str()).or_else(|| carried(name));
    let mut out: Vec<(String, &str)> = Vec::new();
    let mut todo = alloc::vec![String::from(part)];
    while let Some(name) = todo.pop() {
        if out.iter().any(|(n, _)| *n == name) {
            continue;
        }
        let Some(t) = text(&name) else { continue };
        todo.extend(uses(t).into_iter().map(String::from));
        out.push((name, t));
    }
    out
}

// ---- held to the part it takes the place of ------------------------------------------------

/// What a sort of thing is, in words that are the same only if machine code would find the
/// same things at the same places: a record with its fields' names and sorts, and theirs.
fn shape(code: &Code, t: &Type, inside: &mut Vec<String>, out: &mut String) {
    let mut named = |name: &str, out: &mut String, fields: &mut dyn FnMut(&mut Vec<String>, &mut String)| {
        out.push_str(name);
        if inside.iter().any(|n| n == name) {
            return;
        }
        inside.push(String::from(name));
        fields(inside, out);
        inside.pop();
    };
    match t {
        Type::Record(r) => match code.records.get(*r) {
            Some(info) => named(&info.name, out, &mut |inside, out| {
                out.push('(');
                for (name, t) in &info.fields {
                    out.push_str(name);
                    out.push(':');
                    shape(code, t, inside, out);
                    out.push(',');
                }
                out.push(')');
            }),
            None => out.push('?'),
        },
        Type::Choice(c) => match code.choices.get(*c) {
            Some(info) => named(&info.name, out, &mut |inside, out| {
                out.push('<');
                for case in &info.cases {
                    out.push_str(&case.name);
                    out.push('(');
                    for (_, t) in &case.fields {
                        shape(code, t, inside, out);
                        out.push(',');
                    }
                    out.push_str(")|");
                }
                out.push('>');
            }),
            None => out.push('?'),
        },
        Type::List(t) => {
            out.push_str("list ");
            shape(code, t, inside, out);
        }
        Type::Maybe(t) => {
            out.push_str("maybe ");
            shape(code, t, inside, out);
        }
        Type::Table(k, v) => {
            out.push_str("table ");
            shape(code, k, inside, out);
            out.push_str(" to ");
            shape(code, v, inside, out);
        }
        t => out.push_str(&format!("{:?}", t)),
    }
}

fn shape_of(code: &Code, t: &Type) -> String {
    let mut out = String::new();
    shape(code, t, &mut Vec::new(), &mut out);
    out
}

/// What a function takes and gives back.
fn takes(code: &Code, f: &crate::bravo::code::Function) -> String {
    let mut out = String::new();
    for (change, t) in f.params.iter().zip(&f.types) {
        out.push_str(if *change { "change " } else { "" });
        out.push_str(&shape_of(code, t));
        out.push_str("; ");
    }
    out.push_str("gives ");
    out.push_str(&shape_of(code, &f.returns));
    out
}

/// What a type is called, in Bravo.
fn word(code: &Code, t: &Type) -> String {
    match t {
        Type::List(t) => format!("list of {}", word(code, t)),
        Type::Maybe(t) => format!("maybe {}", word(code, t)),
        Type::Table(k, v) => format!("table of {} to {}", word(code, k), word(code, v)),
        Type::Record(k) => code.records.get(*k).map_or(String::from("?"), |r| r.name.clone()),
        Type::Choice(k) => code.choices.get(*k).map_or(String::from("?"), |c| c.name.clone()),
        t => format!("{:?}", t).to_lowercase(),
    }
}

/// The same for somebody to read: as it's written in Bravo, but for the names of what it takes.
fn said(code: &Code, f: &crate::bravo::code::Function) -> String {
    let takes: Vec<String> = f.params.iter().zip(&f.types).map(|(change, t)| format!("{}{}", if *change { "change " } else { "" }, word(code, t))).collect();
    let gives = if f.returns == Type::Unit { String::new() } else { format!(" returns {}", word(code, &f.returns)) };
    format!("`{}({}){}`", f.name, takes.join(", "), gives)
}

/// How often a function's name is called in some texts.
fn called(name: &str, texts: &[(String, &str)]) -> usize {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    texts
        .iter()
        .map(|(_, t)| t.match_indices(name).filter(|(k, _)| t[k + name.len()..].starts_with('(') && !t[..*k].ends_with(word) && !t[..*k].ends_with("function ")).count())
        .sum()
}

/// A part made here held to the one carried: what's different that the kernel couldn't go
/// on with. A function that takes or gives something else now, and isn't one the kernel is
/// known to ask, is put out of its reach: asking it is then asking for one that isn't there.
fn hold(name: &str, old: &Code, new: &mut Code) -> Vec<String> {
    let mut wrong = Vec::new();
    let none = BTreeMap::new();
    let texts = files_of(name, &none);
    for f in &old.functions {
        let now = new.functions.iter().position(|g| g.name == f.name);
        let same = now.is_some_and(|k| takes(old, f) == takes(new, &new.functions[k]));
        if same {
            continue;
        }
        // (Nothing in the part itself calls it: it's there for the kernel to ask.)
        if called(&f.name, &texts) == 0 {
            wrong.push(match now {
                Some(k) => {
                    let (was, is) = (said(old, f), said(new, &new.functions[k]));
                    // (What they're called can be the same and what's in them not.)
                    let how = if was == is { String::from("what's in its records, its choices or its lists isn't as it was") } else { format!("it was {} and is {} now", was, is) };
                    format!("{}: Theos asks `{}`, which has to take and give what it did: {}", name, f.name, how)
                }
                None => format!("{}: Theos asks `{}`, which isn't there any more", name, f.name),
            });
        }
        if let Some(k) = now {
            new.functions[k].name.push_str(" (changed)");
        }
    }
    if HOLDS.contains(&name) {
        for (k, r) in old.records.iter().enumerate() {
            if new.records.get(k).is_none_or(|n| n.name != r.name) || shape_of(old, &Type::Record(k)) != shape_of(new, &Type::Record(k)) {
                wrong.push(format!("{}: Theos holds on to what this part gives it, so its records have to stay as they are, in their order (`{}` isn't)", name, r.name));
                break;
            }
        }
        for (k, c) in old.choices.iter().enumerate() {
            if new.choices.get(k).is_none_or(|n| n.name != c.name) || shape_of(old, &Type::Choice(k)) != shape_of(new, &Type::Choice(k)) {
                wrong.push(format!("{}: Theos holds on to what this part gives it, so its choices have to stay as they are, in their order (`{}` isn't)", name, c.name));
                break;
            }
        }
    }
    wrong
}

// ---- memory for their machine code ---------------------------------------------------------

/// Pages that may be run and not written, as the kernel sees them, with the same memory as
/// it can be written, how much there is, and whose it is now (""; nobody's).
struct Room {
    run: u64,
    write: *mut u8,
    len: usize,
    of: &'static str,
}

unsafe impl Send for Room {}

static ROOMS: Mutex<Vec<Room>> = Mutex::new(Vec::new());

/// A part's machine code put where it can be run: in room another part has let go of, if
/// there's enough there, or in pages of its own (which are never given back: what's mapped
/// to be run stays so).
fn place(part: &'static str, bytes: &[u8]) -> Option<usize> {
    let mut rooms = ROOMS.lock();
    let k = match rooms.iter().position(|r| r.of.is_empty() && r.len >= bytes.len()) {
        Some(k) => k,
        None => {
            let len = bytes.len().next_multiple_of(64 * 1024);
            let p = unsafe { alloc::alloc::alloc_zeroed(core::alloc::Layout::from_size_align(len, 4096).ok()?) };
            if p.is_null() {
                return None;
            }
            let run = crate::memory::map_code(crate::memory::phys_of(p), len as u64);
            rooms.push(Room { run, write: p, len, of: "" });
            rooms.len() - 1
        }
    };
    let r = &mut rooms[k];
    r.of = part;
    // SAFETY: `len` bytes of the kernel's own memory, no one else's since `of` was empty.
    unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), r.write, bytes.len()) };
    crate::user::code_written(r.write, bytes.len());
    Some(r.run as usize)
}

// ---- building ------------------------------------------------------------------------------

/// One building at a time; and while there is, no room for machine code is taken for unused.
static BUILDING: Mutex<()> = Mutex::new(());

/// A part made from its files as they are now, ready to be asked: or what's wrong, a line
/// each.
fn make(part: &'static crate::partrun::Part, files: &BTreeMap<String, File>) -> Result<Code, Vec<String>> {
    let of = files_of(part.name, files);
    let text = of.first().map(|f| f.1).ok_or_else(|| alloc::vec![format!("there's no {}.bravo", part.name)])?;
    let made = crate::bravo::compile_for(text, part.name, &mut |used| of.iter().find(|(n, _)| n == used).map(|(_, t)| String::from(*t)).ok_or_else(|| format!("there's no `{}.bravo` among Theos's sources", used)), false);
    let mut code = made.map_err(|problems| {
        problems
            .iter()
            .map(|p| {
                // (A line says which file it's in by its number among those used, in the order
                // they were met; the texts are looked through for the one that fits.)
                format!("{}: line {}: {}", file_of(p.line, &of, text, part.name), crate::bravo::line_of(p.line), p.message)
            })
            .collect::<Vec<_>>()
    })?;
    match crate::partrun::carried(part).map(|old| hold(part.name, &old, &mut code)) {
        Some(w) if w.is_empty() => {}
        Some(w) => return Err(w),
        None => return Err(alloc::vec![format!("{}: the part Theos carries couldn't be read, so there's nothing to hold this one to", part.name)]),
    }
    crate::bravo::native::make(&mut code, &mut |bytes| place(part.name, bytes));
    Ok(code)
}

/// The name of the file a line is in: files are numbered as the compiler meets them, the
/// program's own first, then each `use` in the order of the lines there are by then.
fn file_of(line: u32, of: &[(String, &str)], text: &str, name: &str) -> String {
    let (mut met, mut k) = (alloc::vec![String::from(name)], 0);
    let mut lines: Vec<&str> = uses(text);
    while k < lines.len() {
        let wanted = lines[k];
        k += 1;
        if !met.iter().any(|m| m == wanted) {
            met.push(String::from(wanted));
            if let Some((_, t)) = of.iter().find(|(n, _)| n == wanted) {
                lines.extend(uses(t));
            }
        }
    }
    met.get(crate::bravo::file_of(line)).cloned().unwrap_or_else(|| String::from(name))
}

/// Every part that uses one of these files made anew, and all of them put in place of the
/// ones carried; the parts that were built here before and aren't among them go back. All of
/// it or none: what's wrong, otherwise.
fn put_in(files: &BTreeMap<String, File>) -> Result<Vec<String>, Vec<String>> {
    let _one = BUILDING.lock();
    let (mut made, mut wrong, mut said) = (Vec::new(), Vec::new(), Vec::new());
    for part in crate::parts::all() {
        if !files_of(part.name, files).iter().any(|(n, _)| files.contains_key(n)) {
            continue;
        }
        let t = crate::cpu::now_us();
        match make(part, files) {
            Ok(code) => {
                said.push(format!("{}: made ready in {} ms", part.name, (crate::cpu::now_us() - t) / 1000));
                made.push((part, code));
            }
            Err(w) => wrong.extend(w),
        }
    }
    if !wrong.is_empty() {
        drop(made);
        tidy_rooms();
        return Err(wrong);
    }
    let names: Vec<&'static str> = made.iter().map(|(p, _)| p.name).collect();
    for part in crate::parts::all() {
        if !names.contains(&part.name) && crate::partrun::own_enter(part).is_some() {
            crate::partrun::go_back(part);
            said.push(format!("{}: back to the one Theos carries", part.name));
        }
    }
    for (part, code) in made {
        crate::partrun::put_own(part, code);
    }
    tidy_rooms();
    STATE.lock().parts = names.into_iter().map(|n| (n, None)).collect();
    Ok(said)
}

/// Rooms whose machine code nobody is using any more are anybody's. (With `BUILDING` held.)
fn tidy_rooms() {
    let used: Vec<u64> = crate::parts::all().into_iter().filter_map(crate::partrun::own_enter).map(|a| a as u64).collect();
    for r in ROOMS.lock().iter_mut() {
        if !used.iter().any(|a| (r.run..r.run + r.len as u64).contains(a)) {
            r.of = "";
        }
    }
}

/// `build`: these files in place of Theos's own (all there are to be: none puts every part
/// back). What was done, a line each, or what's wrong.
pub fn build(changed: Vec<(String, String)>) -> Result<Vec<String>, Vec<String>> {
    if !allowed() {
        return Err(alloc::vec![String::from("Theos doesn't use parts built on this computer until that's allowed: `build allow`")]);
    }
    let mut files = BTreeMap::new();
    for (name, text) in changed {
        if crate::bravo::kit::file_name(&name).is_none() {
            return Err(alloc::vec![format!("`{}` can't be a file's name", name)]);
        }
        if text.len() > LARGEST || files.len() >= 200 {
            return Err(alloc::vec![format!("{}: too big to be part of Theos", name)]);
        }
        let was = carried(&name);
        if was != Some(text.as_str()) {
            files.insert(name, File { was: was.map_or(0, |t| sum(t.as_bytes())), text });
        }
    }
    let mut said = put_in(&files)?;
    let none = files.is_empty();
    let unused: Vec<&String> = files.keys().filter(|n| !crate::parts::all().iter().any(|p| files_of(p.name, &files).iter().any(|(f, _)| f == *n))).collect();
    for n in unused {
        said.push(format!("{}: no part of Theos uses it, so it changes nothing yet", n));
    }
    let mut s = STATE.lock();
    s.files = files;
    s.left_out = None;
    s.on_trial = false;
    s.to_keep = Some(written(&s.files));
    s.kept = None;
    drop(s);
    kprintln!("own: built here: {}", if none { String::from("nothing; every part is the one Theos carries") } else { said.join("; ") });
    Ok(said)
}

// ---- kept for the next start ---------------------------------------------------------------

fn written(files: &BTreeMap<String, File>) -> Vec<u8> {
    let mut out = format!("theos-own 1\nallowed {:016x}\n", ALLOWED.load(SeqCst)).into_bytes();
    for (name, f) in files {
        out.extend_from_slice(format!("file {} {:016x} {}\n", name, f.was, f.text.len()).as_bytes());
        out.extend_from_slice(f.text.as_bytes());
        out.push(b'\n');
    }
    out
}

/// What was written, read back: where it's allowed, and the files. (None: it isn't such a
/// file, or it's damaged.)
fn read_back(b: &[u8]) -> Option<(u64, BTreeMap<String, File>)> {
    fn line<'a>(rest: &mut &'a [u8]) -> Option<&'a str> {
        let end = rest.iter().position(|b| *b == b'\n')?;
        let l = core::str::from_utf8(&rest[..end]).ok()?;
        *rest = &rest[end + 1..];
        Some(l)
    }
    let mut rest = b;
    if line(&mut rest)? != "theos-own 1" {
        return None;
    }
    let on = u64::from_str_radix(line(&mut rest)?.strip_prefix("allowed ")?, 16).ok()?;
    let mut files = BTreeMap::new();
    while !rest.is_empty() {
        let mut words = line(&mut rest)?.strip_prefix("file ")?.split(' ');
        let (name, was, len) = (words.next()?, u64::from_str_radix(words.next()?, 16).ok()?, words.next()?.parse::<usize>().ok()?);
        if len > LARGEST {
            return None;
        }
        let text = core::str::from_utf8(rest.get(..len)?).ok()?;
        files.insert(String::from(name), File { was, text: String::from(text) });
        rest = rest.get(len + 1..)?;
    }
    Some((on, files))
}

/// Whether parts built here may be used on this computer.
pub fn allowed() -> bool {
    ALLOWED.load(SeqCst) == crate::smbios::id()
}

/// The Terminal wants them allowed: Theos asks the person itself.
fn ask() {
    ASKING.store(!allowed(), SeqCst);
}

pub fn asking() -> bool {
    ASKING.load(SeqCst)
}

/// What the person answered; or `build off`.
pub fn allow(yes: bool) {
    ASKING.store(false, SeqCst);
    if !yes && !allowed() {
        return;
    }
    ALLOWED.store(if yes { crate::smbios::id() } else { 0 }, SeqCst);
    kprintln!("own: parts built on this computer are {}", if yes { "allowed on it" } else { "not allowed (any more): every part is the one Theos carries" });
    if !yes {
        let _ = put_in(&BTreeMap::new());
    }
    let mut s = STATE.lock();
    if !yes {
        s.files.clear();
        s.parts.clear();
    }
    s.left_out = None;
    s.to_keep = Some(written(&s.files));
    s.kept = None;
}

/// How things stand, a line each: for `build state`, and Settings.
pub fn state() -> Vec<String> {
    let s = STATE.lock();
    let mut out = alloc::vec![String::from(if allowed() { "allowed on this computer: yes" } else { "allowed on this computer: no" })];
    for (name, why) in &s.parts {
        out.push(match why {
            None => format!("{}: built here, in use", name),
            Some(why) => format!("{}: built here, but gone back to the one Theos carries: {}", name, why),
        });
    }
    if let Some(why) = &s.left_out {
        out.push(format!("left out at this start: {}", why));
    }
    if s.files.is_empty() && s.left_out.is_none() {
        out.push(String::from("nothing built here: every part is the one Theos came with"));
    }
    match (&s.kept, &s.to_keep) {
        (_, Some(_)) => out.push(String::from("kept for the next start: not yet")),
        (Some(Err(why)), _) => out.push(format!("kept for the next start: no ({})", why)),
        _ if !s.files.is_empty() => out.push(String::from("kept for the next start: yes")),
        _ => {}
    }
    out
}

/// What an app asks (`call::OWN`): what's answered, its first byte 1 if it was done. None: it
/// isn't something that can be asked.
pub fn asked(request: &[u8]) -> Option<Vec<u8>> {
    use crate::appabi::own as op;
    let mut r = crate::appabi::wire::R::new(request);
    let (done, text) = match r.u8()? {
        op::BUILD | op::ASK | op::OFF if KIDS.load(SeqCst) => (false, String::from("not in kids mode")),
        op::LIST => (true, sources().map(|(n, t)| format!("{} {:016x}\n", n, sum(t.as_bytes()))).collect::<String>()),
        op::SOURCE => (true, String::from(carried(&r.str()?)?)),
        op::BUILD => {
            let n = r.u32()?;
            let mut files = Vec::new();
            for _ in 0..n {
                files.push((r.str()?, String::from_utf8(r.bytes()?.to_vec()).ok()?));
            }
            match build(files) {
                Ok(said) => (true, said.join("\n")),
                Err(wrong) => (false, wrong.join("\n")),
            }
        }
        op::STATE => (true, state().join("\n")),
        op::ASK => {
            ask();
            (true, String::new())
        }
        op::OFF => {
            allow(false);
            (true, String::new())
        }
        _ => return None,
    };
    let mut out = alloc::vec![done as u8];
    out.extend_from_slice(text.as_bytes());
    Some(out)
}

/// Once in each of the desktop's turns: what's to be kept is written to the partition Theos
/// started from, and parts that stopped are noticed. What to tell the person, if anything.
pub fn tick(storage: &mut crate::library::Storage, usb: &mut crate::usb::Usb, kids: bool) -> Option<String> {
    KIDS.store(kids, SeqCst);
    let mut words = None;
    for (name, why) in crate::partrun::gone_back() {
        kprintln!("own: {} stopped, so the one Theos carries is asked from now on: {}", name, why);
        words = Some(format!("Theos's part `{}`, built here, stopped. Its own one is back.", name));
        if let Some(p) = STATE.lock().parts.iter_mut().find(|p| p.0 == name) {
            p.1 = Some(why);
        }
        if let Some(_one) = BUILDING.try_lock() {
            tidy_rooms();
        }
    }
    let data = STATE.lock().to_keep.take();
    if let Some(data) = data {
        let done = crate::display::write_boot(storage, usb, &[(KEPT, &data), (TRIED, b"good")]);
        match &done {
            Ok(()) => kprintln!("own: kept for the next start ({} bytes in boot/{})", data.len(), KEPT),
            Err(why) => {
                kprintln!("own: couldn't be kept for the next start: {}", why);
                words = Some(format!("What was built couldn't be kept for the next start: {}", why));
            }
        }
        STATE.lock().kept = Some(done);
    }
    words
}

/// This start has reached the desktop with the parts built here.
pub fn prove(storage: &mut crate::library::Storage, usb: &mut crate::usb::Usb) {
    if !core::mem::take(&mut STATE.lock().on_trial) {
        return;
    }
    match crate::display::write_boot(storage, usb, &[(TRIED, b"good")]) {
        Ok(()) => kprintln!("own: this start reached the desktop with the parts built here: boot/{} says good", TRIED),
        Err(why) => kprintln!("own: couldn't say that this start reached the desktop: {}", why),
    }
}

/// As Theos starts, before anything asks the parts more than it must: the ones built here
/// made ready and put in place, unless something says not to. (`skip`: asked, with the words
/// to show, whether the person would rather have them left out; `before`: this is the version
/// before, started because the newest didn't get to the desktop or the person asked for it.)
pub fn at_start(storage: &mut crate::library::Storage, usb: &mut crate::usb::Usb, before: bool, skip: &mut dyn FnMut(&str, &mut crate::usb::Usb) -> bool) {
    let Some(data) = crate::display::read_boot(storage, usb, KEPT) else { return };
    let Some((on, files)) = read_back(&data) else {
        kprintln!("own: boot/{} can't be read, so nothing built here is used", KEPT);
        return;
    };
    ALLOWED.store(on, SeqCst);
    if files.is_empty() {
        return;
    }
    let names = files.keys().cloned().collect::<Vec<_>>().join(", ");
    let left = |why: String| {
        kprintln!("own: {} changed on a computer running Theos, left out: {}", names, why);
        STATE.lock().left_out = Some(why);
    };
    if !allowed() {
        return left(String::from("they're not allowed on this computer"));
    }
    if before {
        return left(String::from("this is the version of Theos before the newest"));
    }
    if crate::display::read_boot(storage, usb, TRIED).is_some_and(|t| t.starts_with(b"trying")) {
        return left(String::from("the last start with them didn't reach the desktop (`build` tries them again)"));
    }
    // A newer Theos may have changed a file itself since.
    let (good, old): (BTreeMap<_, _>, BTreeMap<_, _>) = files.into_iter().partition(|(n, f)| carried(n).map_or(0, |t| sum(t.as_bytes())) == f.was);
    if !old.is_empty() {
        left(format!("this Theos has a newer {} than the one that was changed", old.keys().cloned().collect::<Vec<_>>().join(", ")));
    }
    if good.is_empty() {
        return;
    }
    kprintln!("own: waiting two seconds for Esc before what was built here is made ready");
    if skip(&format!("Making ready what was built here: {} (Esc: without it)", good.keys().cloned().collect::<Vec<_>>().join(", ")), usb) {
        return left(String::from("Esc was pressed as Theos started"));
    }
    if let Err(why) = crate::display::write_boot(storage, usb, &[(TRIED, b"trying")]) {
        return left(format!("it couldn't be written down that they're being tried ({})", why));
    }
    match put_in(&good) {
        Ok(said) => {
            kprintln!("own: in use, built on this computer: {}", said.join("; "));
            let mut s = STATE.lock();
            s.files = good;
            s.on_trial = true;
        }
        Err(wrong) => left(wrong.join("; ")),
    }
}

/// What the person is told at the desktop, if there's something to tell.
pub fn notice() -> Option<String> {
    let s = STATE.lock();
    if let Some(why) = s.left_out.as_ref().filter(|_| allowed()) {
        return Some(format!("What was built here isn't in use: {}", why));
    }
    (!s.parts.is_empty()).then(|| format!("In use, built on this computer: {}", s.parts.iter().map(|p| p.0).collect::<Vec<_>>().join(", ")))
}
