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
//! What makes them is Bravo's compiler in Bravo (`src/parts/compiler.bravo` and the files it
//! uses), carried packed (`COMPILER`), read back when there's something to build and let go of
//! after. It can be changed here as well: the one carried makes the new one, which makes
//! itself, twice, the second time the same as the first; then every part is made by it, and
//! those that come out otherwise than the ones carried are used. `build check` has the one
//! carried make itself and every part again, and holds them to the ones carried, byte for byte.
//!
//! Before anything made here is used it's tried (`questions.rs`). A part is asked what it was
//! asked while it was held to the Rust it took the place of: where it stops and didn't,
//! nothing is used; where it answers otherwise, that's said, since that may be what the
//! change is for. A changed compiler has to get every test of the language right, and the
//! parts it makes otherwise from the same source have to answer all the same. `build anyway` uses them
//! whatever comes of it, and says what did; `build test` tries everything that's in use, on
//! this computer.
//!
//! Four parts are carried by apps (`APPS`): the PDF reader, its window, the history of these
//! sources (`history.bravo`, which the Terminal asks), and the films' and songs', which the
//! kernel asks as well. One of those built here is held to the one carried
//! as the kernel's own are, and an app is given it when it first asks that part
//! (`call::BUILT`, `partrun.rs`): an app that's open goes on with the one it has.
//!
//! The programs Theos ships that are written in Bravo (`PROGRAMS`: the Calculator, the Clock,
//! Notes and on) are made here too, by the same `build`, from their files in `apps/bravo`. The
//! kernel carries each made ready and hands it to the program that runs them when one is opened
//! (`apps/docs/src/player.rs`): the one built here, if there is one. Nobody asks such a program
//! anything by name, so it isn't held to the one carried; it's tried with what people do in it
//! (`tools/bravotest/tests/apps`, in the made-up world of `pretend.rs`), and what it shows
//! otherwise is said. One that stops while it's used goes back to the one carried.
//!
//! What a part has to keep the same: whatever the kernel asks by name, taking and giving the
//! same sorts of things; and, where the kernel holds on to a part's values between two
//! questions (`HOLDS`: an open drive, a keyboard), its records and choices, whose fields the
//! machine code of both would read at the same places.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};

use crate::bravo::code::{Code, Type};
use crate::bravo::run::{self, Items, Limits, Value};
use crate::bravo::share::Counted;
use crate::partrun::{out_of_reach, shape_of, takes, Part, CHANGED as OUT};
use crate::pretend::{Around, Pretend, Steps};
use crate::sync::Mutex;

/// The sources, one after another: a line `name length`, then that many bytes and a new
/// line (`build.rs` writes it).
static SOURCES: &[u8] = include_bytes!(concat!(env!("THEOS_PARTS"), "/sources.txt"));

/// The state of Theos's repository they're from, for the history of what's changed here to go on
/// from (`src/parts/history.bravo`; made by tools/bravotest/src/historybase.rs).
static BASE: &str = include_str!(concat!(env!("THEOS_PARTS"), "/base.txt"));

/// The compiler in Bravo made ready, with its machine code, packed (`flate.rs`; `bravoc` makes
/// it as the kernel is built): two megabytes of the kernel's file where it would be seven.
static COMPILER: &[u8] = include_bytes!(concat!(env!("THEOS_PARTS"), "/compiler.packed"));
/// The file it begins in.
const ITS_FILE: &str = "compiler";

/// What the parts are asked and what they said, and the language's own tests, packed: files
/// one after another as the sources are, `questions/NAME.bravo` and `.out`, `run/NAME.bravo`
/// and `.out`, `reject/NAME.bravo` and `.problems`, and what the tests use, `used/NAME.bravo`.
static CHECKS: &[u8] = include_bytes!(concat!(env!("THEOS_PARTS"), "/checks.packed"));

/// The parts whose values the kernel, or an app, keeps between two questions.
const HOLDS: [&str; 12] = ["fatdrive", "exfat", "ntfs", "linux", "iso", "udf", "mac", "bitlocker", "hid", "acpi", "media", "pdf"];

/// The parts only an app carries: each one's program as the app has it (without its machine
/// code, of which it says the length and the sum), packed, to hold one built here to.
static APPS: [(&str, &[u8]); 3] = [
    ("pdf", include_bytes!(concat!(env!("THEOS_PARTS"), "/pdf.packed"))),
    ("pdfui", include_bytes!(concat!(env!("THEOS_PARTS"), "/pdfui.packed"))),
    ("history", include_bytes!(concat!(env!("THEOS_PARTS"), "/history.packed"))),
];

/// The programs Theos ships, each by its file's name (`apps/bravo`), made ready with its machine
/// code, packed: opened from here.
static PROGRAMS: [(&str, &[u8]); 7] = [
    ("calculator", include_bytes!(concat!(env!("THEOS_PARTS"), "/calculator.packed"))),
    ("calendar_app", include_bytes!(concat!(env!("THEOS_PARTS"), "/calendar_app.packed"))),
    ("clock", include_bytes!(concat!(env!("THEOS_PARTS"), "/clock.packed"))),
    ("contacts_app", include_bytes!(concat!(env!("THEOS_PARTS"), "/contacts_app.packed"))),
    ("notes_app", include_bytes!(concat!(env!("THEOS_PARTS"), "/notes_app.packed"))),
    ("pinch", include_bytes!(concat!(env!("THEOS_PARTS"), "/pinch.packed"))),
    ("studio", include_bytes!(concat!(env!("THEOS_PARTS"), "/studio.packed"))),
];
/// The one that was unpacked last, while whoever asked how long it is hasn't got it yet.
static UNPACKED: Mutex<Option<(&'static str, Arc<Vec<u8>>)>> = Mutex::new(None);

/// The programs built here that apps are given in place of those they carry.
static FOR_APPS: Mutex<BTreeMap<&'static str, Arc<Vec<u8>>>> = Mutex::new(BTreeMap::new());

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
    /// What's kept says it's from this computer, and isn't sealed with its key.
    unsealed: bool,
    /// These are on trial: `good` is to be written at the desktop.
    on_trial: bool,
}

static STATE: Mutex<State> = Mutex::new(State { files: BTreeMap::new(), parts: Vec::new(), left_out: None, unsealed: false, to_keep: None, kept: None, on_trial: false });
/// The computer this was allowed on (0: none), and that Theos should ask.
static ALLOWED: AtomicU64 = AtomicU64::new(0);
static ASKING: AtomicBool = AtomicBool::new(false);
/// A key only this computer has, which the loader keeps in its firmware and hands over when
/// Secure Boot is on (`loader/src/ownkey.rs`): what's kept for the next start is sealed with
/// it, and what's kept is used only if it is. None: without Secure Boot, and then nothing
/// tells who wrote the file; or with a loader that's older than this or a firmware that can't
/// keep a key, and then nothing is used at a start (`keyless`).
static KEY: Mutex<Option<[u8; 32]>> = Mutex::new(None);
/// Kids mode is on (the desktop says so): nothing is built, allowed or put back then.
static KIDS: AtomicBool = AtomicBool::new(false);

pub use crate::appabi::own::sum;

/// The key from the loader, as the kernel starts.
pub fn keyed(key: [u8; 32]) {
    *KEY.lock() = Some(key);
    kprintln!("own: what's built on this computer is sealed with a key of its own");
}

/// Secure Boot is on, and there's no key to tell by who wrote what's kept. It isn't used then:
/// an older loader of Theos's is signed too, so putting one in its place would otherwise be
/// all it takes to have anything used.
fn keyless() -> bool {
    KEY.lock().is_none() && crate::secure_boot() == Some("1")
}

/// Why nothing kept is used at a start with Secure Boot on.
fn unproven() -> &'static str {
    match keyless() {
        true => "Secure Boot is on, and Theos's loader has no key of this computer's to seal it with (it's older than this Theos, or the firmware can't keep one), so what's built here is used only until the computer is turned off",
        false => "Secure Boot is on, and nothing shows that it was built on this computer (`build allow`, then `build`, makes it again)",
    }
}

/// The line at the end of what's kept: a seal over all before it.
const SEAL: &str = "sealed ";

fn seal(mut b: Vec<u8>, key: Option<[u8; 32]>) -> Vec<u8> {
    if let Some(key) = key {
        let s: String = crate::math::check::hmac_sha256(&key, &b).iter().map(|x| format!("{:02x}", x)).collect();
        b.extend_from_slice(format!("{}{}\n", SEAL, s).as_bytes());
    }
    b
}

/// What's kept without its seal; and whether it's one of this key's (without a key: nobody
/// can say, and nobody asks).
fn unsealed(b: &[u8], key: Option<[u8; 32]>) -> (&[u8], bool) {
    let long = SEAL.len() + 64 + 1;
    let (body, line) = match b.len().checked_sub(long).map(|k| b.split_at(k)) {
        Some((body, line)) if line.starts_with(SEAL.as_bytes()) && line.ends_with(b"\n") && body.ends_with(b"\n") => (body, line),
        _ => return (b, key.is_none()),
    };
    let Some(key) = key else { return (body, true) };
    let should = seal(body.to_vec(), Some(key));
    // (Looked at to the end whatever it is, so how long it takes says nothing.)
    (body, should[body.len()..].iter().zip(line).fold(0, |d, (a, b)| d | (a ^ b)) == 0)
}

/// The sources the kernel carries: (the file's name without `.bravo`, its text).
pub fn sources() -> impl Iterator<Item = (&'static str, &'static str)> {
    listed(SOURCES)
}

/// Files one after another: (a name, its text) each.
fn listed(mut rest: &[u8]) -> impl Iterator<Item = (&str, &str)> {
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
    files_by(part, &|name: &str| changed.get(name).map(|f| f.text.as_str()).or_else(|| carried(name)))
}

/// The same with every file's text asked for by its name.
fn files_by<'a>(part: &str, text: &dyn Fn(&str) -> Option<&'a str>) -> Vec<(String, &'a str)> {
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

/// A part made here held to the one carried: what's different that the kernel, or the app
/// that asks it, couldn't go on with. A function that takes or gives something else now, and
/// isn't one that's known to be asked, is put out of reach: asking it is then asking for one
/// that isn't there.
fn hold(name: &str, old: &Code, new: &mut Code) -> Vec<String> {
    let mut wrong = Vec::new();
    let none = BTreeMap::new();
    let texts = files_of(name, &none);
    for (k, now) in out_of_reach(old, new) {
        let f = &old.functions[k];
        // (Nothing in the part itself calls it: it's there to be asked from outside.)
        if called(&f.name, &texts) > 0 {
            continue;
        }
        wrong.push(match now {
            Some(k) => {
                let (was, is) = (said(old, f), said(new, &new.functions[k]).replace(OUT, ""));
                // (What they're called can be the same and what's in them not.)
                let how = if was == is { String::from("what's in its records, its choices or its lists isn't as it was") } else { format!("it was {} and is {} now", was, is) };
                format!("{}: Theos asks `{}`, which has to take and give what it did: {}", name, f.name, how)
            }
            None => format!("{}: Theos asks `{}`, which isn't there any more", name, f.name),
        });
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

// ---- the kernel's parts and the apps' ------------------------------------------------------

/// One of Theos's parts: one the kernel asks (`here`), one an app carries (`app`), or both.
/// One that stands alone (`alone`: the kernel's memory, which everything else is kept in) is
/// made like the others, and can't be put in another's place while the kernel is running on
/// it: that takes a kernel built with it. And the programs Theos ships (`program`), which
/// nobody asks anything: they're opened.
#[derive(Clone, Copy)]
struct Theirs {
    name: &'static str,
    here: Option<&'static Part>,
    app: bool,
    alone: bool,
    program: bool,
}

/// One of them made here: for the kernel, read back with its machine code where it can be
/// run; for an app, its bytes.
struct Made {
    of: Theirs,
    code: Option<Code>,
    image: Option<Vec<u8>>,
}

fn every() -> Vec<Theirs> {
    let mut all: Vec<Theirs> = crate::parts::all().into_iter().map(|p| Theirs { name: p.name, here: Some(p), app: false, alone: false, program: false }).collect();
    let films = crate::mediapart::part();
    all.push(Theirs { name: films.name, here: Some(films), app: true, alone: false, program: false });
    all.extend(APPS.iter().map(|a| Theirs { name: a.0, here: None, app: true, alone: false, program: false }));
    all.extend(PROGRAMS.iter().map(|p| Theirs { name: p.0, here: None, app: true, alone: false, program: true }));
    let heap = crate::memory::part();
    all.push(Theirs { name: heap.name, here: Some(heap), app: false, alone: true, program: false });
    all
}

impl Theirs {
    /// The bytes of one that only an app carries, or of a program that's opened.
    fn packed(&self) -> Option<Vec<u8>> {
        crate::flate::inflate(APPS.iter().chain(&PROGRAMS).find(|a| a.0 == self.name)?.1, 64 << 20).ok()
    }

    /// The program that's carried.
    fn carried(&self) -> Option<Code> {
        match self.here {
            Some(part) => crate::partrun::carried(part),
            None => crate::bravo::image::from_bytes_apart(&self.packed()?, &[], &mut |_| None),
        }
    }

    /// Whether what was made here is the one carried, byte for byte.
    fn is(&self, image: &[u8]) -> bool {
        match self.here {
            Some(part) => crate::bravo::image::same_apart(image, part.made, (part.code)()),
            None if self.program => self.packed().is_some_and(|made| made == image),
            None => self.packed().is_some_and(|made| crate::bravo::image::same_summed(image, &made)),
        }
    }

    /// Whether one built here is in its place.
    fn built(&self) -> bool {
        self.here.is_some_and(|p| crate::partrun::own_enter(p).is_some()) || self.app && FOR_APPS.lock().contains_key(self.name)
    }

    fn go_back(&self) {
        if self.app {
            FOR_APPS.lock().remove(self.name);
        }
        if let Some(part) = self.here {
            crate::partrun::go_back(part);
        }
    }

    /// One made here read back, its machine code put where it can be run if it's for the
    /// kernel, and held to the one carried.
    fn ready(self, image: Vec<u8>) -> Result<Made, Vec<String>> {
        // (A program is tried instead: `Job::tried`.)
        if self.program {
            return Ok(Made { of: self, code: None, image: Some(image) });
        }
        let here = self.here.is_some();
        let mut code = crate::bravo::image::from_bytes(&image, &mut |bytes| if here { place(self.name, bytes) } else { None }).ok_or_else(|| alloc::vec![format!("{}: what the compiler made of it can't be read back", self.name)])?;
        let old = self.carried().ok_or_else(|| alloc::vec![format!("{}: the part Theos carries couldn't be read, so there's nothing to hold this one to", self.name)])?;
        let wrong = hold(self.name, &old, &mut code);
        if !wrong.is_empty() {
            return Err(wrong);
        }
        Ok(Made { of: self, code: here.then_some(code), image: self.app.then_some(image) })
    }
}

impl Made {
    /// In the place of the one carried, from now on; in an app, from when it's next opened.
    fn put(self) {
        if let Some(image) = self.image {
            FOR_APPS.lock().insert(self.of.name, Arc::new(image));
        }
        if let (Some(part), Some(code)) = (self.of.here, self.code) {
            crate::partrun::put_own(part, code);
        }
    }
}

/// A part an app carries, if one was built here; or a program Theos ships, built here or not
/// (`call::BUILT`).
pub fn for_app(name: &str) -> Option<Arc<Vec<u8>>> {
    if let Some(built) = FOR_APPS.lock().get(name) {
        return Some(built.clone());
    }
    let mut unpacked = UNPACKED.lock();
    if unpacked.as_ref().is_none_or(|u| u.0 != name) {
        let program = every().into_iter().find(|p| p.program && p.name == name)?;
        *unpacked = Some((program.name, Arc::new(program.packed()?)));
    }
    unpacked.as_ref().map(|u| u.1.clone())
}

/// It has been handed over.
pub fn given() {
    *UNPACKED.lock() = None;
}

/// An app says that one built here, which it was given, stopped: nobody is given it any more.
pub fn app_stopped(name: &str, why: &str) {
    if let Some(one) = every().into_iter().find(|p| p.app && p.name == name && p.built()) {
        one.go_back();
        crate::partrun::gone(one.name, why);
    }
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

// ---- the compiler --------------------------------------------------------------------------

/// The compiler, read back and ready to be asked (or a program it made, to be tried). Where
/// its machine code is is anybody's again once it's let go of.
struct Compiler {
    code: Code,
    kept: run::Kept,
}

impl Drop for Compiler {
    fn drop(&mut self) {
        let at = self.code.enter as u64;
        for r in ROOMS.lock().iter_mut().filter(|r| (r.run..r.run + r.len as u64).contains(&at)) {
            r.of = "";
        }
    }
}

/// Whoever it runs for: it's stopped after so long (one changed here may never end), once
/// nobody's waiting for it any more, and if there isn't the memory.
struct Patient {
    until: u64,
}

/// The longest anything may take to be made, in millionths of a second: some ten times what
/// the largest takes on a Raspberry Pi 4, the compiler itself.
const LONGEST: u64 = 90_000_000;

impl run::Host for Patient {
    fn show(&mut self, line: &str) {
        kprintln!("own: the compiler: {}", line);
    }
    fn carry_on(&mut self) -> bool {
        // (With one core it's the desktop's own turn that waits for this.)
        crate::guard::alive();
        crate::cpu::now_us() < self.until && wanted()
    }
    fn room(&mut self, bytes: usize) -> bool {
        enough(bytes)
    }
}

/// Whoever a program is tried for, in the made-up world of the language's tests (`pretend.rs`): it
/// has a minute each time it's run.
#[derive(Default)]
struct Trying {
    until: u64,
    /// It's stepped through, and this says how.
    steps: Option<Steps>,
}

impl Around for Trying {
    fn begins(&mut self) {
        self.until = crate::cpu::now_us() + 60_000_000;
    }
    fn carry_on(&mut self) -> bool {
        crate::guard::alive();
        crate::cpu::now_us() < self.until && wanted()
    }
    fn room(&mut self, bytes: usize) -> bool {
        enough(bytes)
    }
    fn line(&mut self, at: &run::Line, lines: &mut Vec<String>) -> Result<(), String> {
        self.steps.as_mut().map_or(Ok(()), |s| s.line(at, lines, &mut |_| None))
    }
}

/// Is there so much memory to be had, and some left over for everything else?
fn enough(bytes: usize) -> bool {
    let (size, used) = crate::memory::heap_use();
    size.saturating_sub(used) > bytes + (32 << 20)
}

/// Whether to go on with something that's being tried: asked now and then, until so long
/// from now.
fn for_a_while(seconds: u64) -> impl FnMut() -> bool {
    let until = crate::cpu::now_us() + seconds * 1_000_000;
    move || {
        crate::guard::alive();
        crate::cpu::now_us() < until && wanted()
    }
}

impl Compiler {
    fn of(image: &[u8]) -> Option<Compiler> {
        let code = crate::bravo::image::from_bytes(image, &mut |bytes| place(ITS_FILE, bytes))?;
        Some(Compiler { code, kept: run::Kept::default() })
    }

    /// A program of Theos's made from its files (itself first): its bytes made ready with its
    /// machine code among them, or what's wrong, a line each.
    fn make(&mut self, name: &str, of: &[(String, &str)]) -> Result<Vec<u8>, Vec<String>> {
        self.make_as(name, of, false, false)
    }

    /// (`alone`: one that stands alone; `stepping`: one to be stepped through a line at a time.)
    fn make_as(&mut self, name: &str, of: &[(String, &str)], alone: bool, stepping: bool) -> Result<Vec<u8>, Vec<String>> {
        let text = of.first().map(|f| f.1).ok_or_else(|| alloc::vec![format!("there's no {}.bravo", name)])?;
        let words = |s: &str| Value::Text(Counted::new(String::from(s)));
        let list = |items: Vec<Value>| Value::List(Counted::new(Items(items)));
        let layout = crate::bravo::native::layout().map_or(Vec::new(), |l| l.to_numbers());
        let given = alloc::vec![
            words(text),
            words(name),
            list(of.iter().map(|f| words(&f.0)).collect()),
            list(of.iter().map(|f| words(f.1)).collect()),
            Value::Whole(if cfg!(target_arch = "aarch64") { 1 } else { 2 }),
            Value::Truth(stepping),
            Value::Truth(alone),
            list(layout.into_iter().map(Value::Whole).collect()),
        ];
        let mut host = Patient { until: crate::cpu::now_us() + LONGEST };
        // (Its calls go as deep as what's written is inside itself.)
        let limits = Limits { share: false, depth: 100_000, ..Limits::default() };
        let broken = |why: &str| alloc::vec![format!("{}: the compiler couldn't make it: {}", name, why)];
        match run::call_keeping(&self.code, "built", given, &mut host, limits, &mut self.kept) {
            Ok(Value::Record(_, made)) => match (made.first(), made.get(1)) {
                (Some(Value::Bytes(image)), Some(Value::List(wrong))) if wrong.is_empty() && !image.0.is_empty() => Ok(image.0.clone()),
                (_, Some(Value::List(wrong))) if !wrong.is_empty() => Err(wrong.iter().map(|w| if let Value::Text(t) = w { String::from(t.as_str()) } else { String::new() }).collect()),
                _ => Err(broken("it made nothing of it, and didn't say why")),
            },
            Ok(_) => Err(broken("what it gave isn't what it should give")),
            Err(s) if s.message == "stopped" => Err(broken("it took too long")),
            Err(s) => Err(broken(&format!("it stopped at line {} of {}: {}", s.line, s.file.as_deref().unwrap_or("compiler.bravo"), s.message))),
        }
    }
}

// ---- building ------------------------------------------------------------------------------

/// What's being built or checked, done a part at a time (`work`, `at_start`).
struct Job {
    /// Every part made again as Theos carries it, and only held to it (`build check`).
    check: bool,
    /// What's in use tried, and nothing made to be used (`build test`).
    test: bool,
    /// Used whatever comes of trying it (`build anyway`).
    anyway: bool,
    /// What there is to try them with, read back when it's first asked for.
    checks: Option<Vec<u8>>,
    /// The language's tests still to be made, and the parts still to be asked (each with
    /// whether its own files are changed); and how many of either have been.
    tests: Vec<String>,
    ask: Vec<(&'static str, bool)>,
    told: usize,
    asked: usize,
    /// How many programs the compiler turns down in other words than it did.
    reworded: usize,
    /// The changed files there are to be.
    files: BTreeMap<String, File>,
    compiler: Option<Compiler>,
    /// The bytes of the one carried (a check's alone).
    its_bytes: Vec<u8>,
    /// How often the compiler is still to be made, and what came of the last time.
    itself: u32,
    last: Vec<u8>,
    /// Whether it's one changed here.
    changed: bool,
    /// The parts still to be made, the next one last: each with whether one of its own files
    /// is changed (if not, it's used only if it comes out otherwise than the one carried).
    todo: Vec<(Theirs, bool)>,
    /// What it all comes to, and what of it is done.
    all: usize,
    done: usize,
    made: Vec<Made>,
    /// How many of them there should be: those that came out otherwise than the ones carried.
    parts: usize,
    wrong: Vec<String>,
    said: Vec<String>,
    began: u64,
    /// What was made last.
    what: String,
}

/// What's wanted of a job: what's changed made, tried and used; the same whatever comes of
/// trying it; what's kept made ready as Theos starts; or nothing made to be used, and
/// everything held to what Theos carries (`build check`) or tried (`build test`).
#[derive(Clone, Copy, PartialEq)]
enum What {
    Build,
    Anyway,
    Start,
    Check,
    Test,
}

/// Where what's being built is.
enum Going {
    Nothing,
    /// Waiting for a core to go on with it.
    Here(Box<Job>),
    /// A core is at it: how far it is, in hundredths, and what was made last.
    Away(usize, String),
    /// It's over: done or not, and the words for whoever asks.
    Over(bool, String),
}

/// One at a time; and while there is one, no room for machine code is taken for unused.
static JOB: Mutex<Going> = Mutex::new(Going::Nothing);
/// When somebody last asked how it's going (0: it's to stop; `ALWAYS`: nobody has to ask).
static ASKED: AtomicU64 = AtomicU64::new(0);
const ALWAYS: u64 = u64::MAX;
/// No core is free for it: a step at a time, in the turns of whoever asks.
static ALONE: AtomicBool = AtomicBool::new(false);

/// Somebody's still waiting for what's being built (the Terminal asks many times a second,
/// until it's closed or Esc is pressed).
fn wanted() -> bool {
    let asked = ASKED.load(SeqCst);
    asked == ALWAYS || asked != 0 && crate::cpu::now_us().saturating_sub(asked) < 15_000_000
}

/// The compiler changed here, once it makes itself the same: a sum of what it was made from,
/// its bytes, and whether it has got every test of the language right as well.
static CHANGED: Mutex<Option<(u64, Vec<u8>, bool)>> = Mutex::new(None);

enum Step {
    /// What was just made.
    More(String),
    Done(Vec<String>),
    Wrong(Vec<String>),
}

/// The compiler takes about as long to make as thirty parts.
const ITS_WEIGHT: usize = 30;

/// A function's sorts of things, by its name.
fn takes_of(code: &Code, name: &str) -> Option<String> {
    code.functions.iter().find(|f| f.name == name).map(|f| takes(code, f))
}

fn sum_of_files(of: &[(String, &str)]) -> u64 {
    of.iter().fold(0, |h: u64, (n, t)| h.rotate_left(7) ^ sum(n.as_bytes()).wrapping_add(sum(t.as_bytes())))
}

impl Job {
    /// (`proving`: a changed compiler has to make itself the same, and get the language's tests
    /// right; not as Theos starts, since it did when it was built. `only`: the parts, besides
    /// those with a changed file, that a changed compiler is known to make otherwise.)
    fn new(what: What, files: BTreeMap<String, File>, only: Option<&[String]>) -> Job {
        let (check, test, proving) = (what == What::Check, what == What::Test, !matches!(what, What::Start));
        let uses = |part: &str| files_of(part, &files).iter().any(|(n, _)| files.contains_key(n));
        let changed = uses(ITS_FILE);
        let mut todo: Vec<(Theirs, bool)> = every().into_iter().map(|p| (p, uses(p.name))).filter(|(p, _)| !p.alone || what != What::Start).filter(|(p, own)| check || *own || changed && only.is_none_or(|o| o.iter().any(|n| n == p.name))).collect();
        todo.reverse();
        // (`build test`: every part as it's in use is asked, and none is made to be used.)
        let ask: Vec<(&'static str, bool)> = if test { every().into_iter().rev().filter(|p| !p.alone).map(|p| (p.name, uses(p.name))).collect() } else { Vec::new() };
        if test {
            todo.clear();
        }
        let (known, tried) = CHANGED.lock().as_ref().filter(|c| changed && c.0 == sum_of_files(&files_of(ITS_FILE, &files))).map_or((false, false), |c| (true, c.2));
        let itself = if check || changed && !proving { 1 } else if changed && !known { 3 } else { 0 };
        // (A changed compiler is tried with the language's tests, until it gets them right.)
        let (mut checks, mut tests) = (None, Vec::new());
        if test || changed && proving && !tried {
            checks = crate::flate::inflate(CHECKS, 64 << 20).ok();
            tests = listed(checks.as_deref().unwrap_or(&[])).map(|(n, _)| n).filter(|n| ["run/", "step/", "reject/"].iter().any(|f| n.starts_with(f)) && n.ends_with(".bravo")).map(String::from).collect();
            tests.reverse();
        }
        let all = todo.len() + ask.len() + tests.len() / 4 + itself as usize * ITS_WEIGHT;
        let now = crate::cpu::now_us();
        Job { check, test, anyway: what == What::Anyway, checks, tests, ask, told: 0, asked: 0, reworded: 0, files, compiler: None, its_bytes: Vec::new(), itself, last: Vec::new(), changed, todo, all, done: 0, made: Vec::new(), parts: 0, wrong: Vec::new(), said: Vec::new(), began: now, what: String::from("the compiler") }
    }

    fn percent(&self) -> usize {
        self.done * 100 / self.all.max(1)
    }

    /// The next thing made, or everything put in its place.
    fn step(&mut self) -> Step {
        if self.itself == 0 && self.tests.is_empty() && self.todo.is_empty() && self.ask.is_empty() {
            return self.finish();
        }
        if self.compiler.is_none() {
            let t = crate::cpu::now_us();
            let known = CHANGED.lock().as_ref().filter(|_| self.changed && self.itself == 0).and_then(|c| Compiler::of(&c.1));
            self.compiler = known.or_else(|| {
                let bytes = crate::flate::inflate(COMPILER, 64 << 20).ok()?;
                let compiler = Compiler::of(&bytes);
                if self.check {
                    self.its_bytes = bytes;
                }
                compiler
            });
            kprintln!("own: the compiler ready in {} ms", (crate::cpu::now_us() - t) / 1000);
            if self.compiler.is_none() {
                return Step::Wrong(alloc::vec![String::from("the compiler Theos carries couldn't be read back")]);
            }
        }
        if self.itself > 0 {
            return match self.compiler_made() {
                Ok(said) => Step::More(said),
                Err(wrong) => Step::Wrong(wrong),
            };
        }
        // (The language's tests before any part is made, and the parts asked once they all are.)
        if let Some(name) = self.tests.pop() {
            self.told += 1;
            self.done += (self.told % 4 == 0) as usize;
            let what = format!("the language's tests, {} to go", self.tests.len());
            if let Err(why) = self.language(&name) {
                self.wrong.push(why);
            }
            if self.tests.is_empty() && self.reworded > 2 {
                self.said.push(format!("compiler: {} programs in all are turned down in other words", self.reworded));
            }
            if self.tests.is_empty() && self.wrong.is_empty() && self.changed {
                CHANGED.lock().iter_mut().for_each(|c| c.2 = true);
            }
            // (A few say enough, and a compiler that gets one wrong needn't make any parts.)
            return if (self.wrong.len() >= 5 || self.tests.is_empty() && !self.wrong.is_empty()) && !self.anyway && !self.test { Step::Wrong(core::mem::take(&mut self.wrong)) } else { Step::More(what) };
        }
        // (With one that can't be made there's nothing to use, so nothing to ask.)
        if self.todo.is_empty() && self.made.len() < self.parts {
            self.ask.clear();
        }
        let Some((part, own)) = self.todo.pop() else {
            let Some((name, own)) = self.ask.pop() else { return self.finish() };
            self.done += 1;
            if PROGRAMS.iter().any(|p| p.0 == name) {
                self.tried(name, own);
                return Step::More(format!("{} tried", name));
            }
            self.question(name, own);
            // (A file of its that isn't a part by itself may have questions of its own: ext's
            // readers and writers, which the `linux` part is made of.)
            let parts = every();
            let files: Vec<String> = files_of(name, &self.files).into_iter().map(|(n, _)| n).filter(|n| !parts.iter().any(|p| p.name == n)).collect();
            for file in files {
                let own = files_of(&file, &self.files).iter().any(|(n, _)| self.files.contains_key(n));
                self.question(&file, own);
            }
            return Step::More(format!("{} asked", name));
        };
        self.done += 1;
        let t = crate::cpu::now_us();
        let Some(compiler) = self.compiler.as_mut() else { return Step::Wrong(Vec::new()) };
        let image = match compiler.make_as(part.name, &files_of(part.name, &self.files), part.alone, false) {
            Ok(image) => image,
            Err(wrong) => {
                self.parts += 1;
                self.wrong.extend(wrong);
                return Step::More(String::from(part.name));
            }
        };
        let ms = (crate::cpu::now_us() - t) / 1000;
        let same = part.is(&image);
        if self.check {
            if !same {
                self.wrong.push(format!("{}: made here, it isn't the one Theos carries", part.name));
            }
            return Step::More(format!("{} in {} ms", part.name, ms));
        }
        if same && !own {
            return Step::More(format!("{}: as it was", part.name));
        }
        if part.alone {
            self.said.push(format!("{}: made ready in {} ms, and not used here: the kernel is running on the one it was built with", part.name, ms));
            return Step::More(String::from(part.name));
        }
        self.parts += 1;
        match part.ready(image) {
            Ok(made) => {
                self.said.push(format!("{}: made ready in {} ms{}", part.name, ms, if part.app { " (an app that's open goes on with the one it has)" } else { "" }));
                self.made.push(made);
                // (At a start they aren't asked again: they were when they were built.)
                if ASKED.load(SeqCst) != ALWAYS {
                    self.ask.insert(0, (part.name, own));
                    self.all += 1;
                }
            }
            Err(wrong) => self.wrong.extend(wrong),
        }
        Step::More(String::from(part.name))
    }

    /// The compiler made by the one there is: for a check, to be held to it; or the changed
    /// one, which takes its place.
    fn compiler_made(&mut self) -> Result<String, Vec<String>> {
        let t = crate::cpu::now_us();
        let Some(compiler) = self.compiler.as_mut() else { return Err(Vec::new()) };
        let of = files_of(ITS_FILE, &self.files);
        let image = compiler.make(ITS_FILE, &of)?;
        let ms = (crate::cpu::now_us() - t) / 1000;
        self.itself -= 1;
        self.done += ITS_WEIGHT;
        if self.check {
            if image != self.its_bytes {
                self.wrong.push(String::from("compiler: made by itself, it isn't the one Theos carries"));
            }
            self.its_bytes = Vec::new();
            return Ok(format!("the compiler itself in {} ms", ms));
        }
        // (The first is made by the one carried, as that one writes machine code; the second by
        // the first, as the new one does; the third by the second, and has to be the same.)
        if self.itself == 0 && !self.last.is_empty() && image != self.last {
            return Err(alloc::vec![String::from("compiler: the changed compiler, made by itself, doesn't make itself the same again")]);
        }
        let asked = takes_of(&compiler.code, "built");
        // (The one there was is let go of first, for its room.)
        self.compiler = None;
        let Some(new) = Compiler::of(&image) else { return Err(alloc::vec![String::from("compiler: what the changed compiler makes can't be read back by this Theos")]) };
        if takes_of(&new.code, "built") != asked {
            return Err(alloc::vec![String::from("compiler: Theos asks its `built`, which has to take and give what it did")]);
        }
        self.compiler = Some(new);
        if self.itself == 0 {
            self.said.push(format!("compiler: made ready in {} ms{}", ms, if self.last.is_empty() { "" } else { ", and it makes itself the same" }));
            *CHANGED.lock() = Some((sum_of_files(&of), image, false));
            self.last = Vec::new();
        } else {
            self.last = image;
        }
        Ok(String::from("the compiler itself"))
    }

    /// What there is to try things with: a file of it by its name.
    fn check_file(&mut self, name: &str) -> Option<String> {
        if self.checks.is_none() {
            self.checks = crate::flate::inflate(CHECKS, 64 << 20).ok();
        }
        listed(self.checks.as_deref()?).find(|(n, _)| *n == name).map(|(_, t)| String::from(t))
    }

    /// One of the language's tests: a program made by the compiler there is, which has to show
    /// what it should with its machine code and without; or programs it has to turn down, for
    /// the right reasons. What's wrong, if something is.
    fn language(&mut self, name: &str) -> Result<(), String> {
        let (source, wanted) = (self.check_file(name).unwrap_or_default(), self.check_file(&name.replace(".bravo", match name.split('/').next() { Some("run") => ".out", Some("step") => ".stepped", _ => ".problems" })).unwrap_or_default());
        let used: Vec<(String, String)> = listed(self.checks.as_deref().unwrap_or(&[])).filter_map(|(n, t)| Some((String::from(n.strip_prefix("used/")?.strip_suffix(".bravo")?), String::from(t)))).collect();
        // (They have no name, as where they're run as Theos is made: one of them `use`s "".)
        let files = |source: &'_ str| files_by("", &|n: &str| if n.is_empty() { Some(source) } else { used.iter().find(|u| u.0 == n).map(|u| u.1.as_str()) }).into_iter().map(|(n, t)| (n, String::from(t))).collect::<Vec<_>>();
        let Some(compiler) = self.compiler.as_mut() else { return Ok(()) };
        let stepping = name.starts_with("step/");
        let mut made = |source: &str| {
            let of = files(source);
            let of: Vec<(String, &str)> = of.iter().map(|(n, t)| (n.clone(), t.as_str())).collect();
            // (What's wrong in one is said with its name and a colon before it.)
            // What's wrong in a file it uses is "NAME: line 2: ..." here, and
            // "NAME.bravo, line 2: ..." where the tests are run as Theos is made.
            let said = |l: String| match l.strip_prefix(": ") {
                Some(rest) => String::from(rest),
                None => l.split_once(": line ").filter(|(n, _)| used.iter().any(|u| u.0 == *n)).map(|(n, rest)| format!("{}.bravo, line {}", n, rest)).unwrap_or(l),
            };
            compiler.make_as("", &of, false, stepping).map_err(|e| e.into_iter().map(said).collect::<Vec<_>>())
        };
        let broken = |is: &str, wanted: &str| {
            let (a, b) = is.lines().zip(wanted.lines().chain(core::iter::repeat(""))).find(|(a, b)| a != b).unwrap_or(("nothing more", wanted.lines().nth(is.lines().count()).unwrap_or("nothing more")));
            format!("compiler: it gets a test of the language wrong ({}): what should be `{}` is `{}`", name, crate::questions::short(b), crate::questions::short(a))
        };
        if name.starts_with("reject/") {
            for (program, wanted) in crate::questions::wrong(&source, &wanted) {
                let said = made(&program).err().unwrap_or_else(|| alloc::vec![String::from("(the checker found nothing wrong)")]);
                // (No more than so many are said of one program.)
                let wanted = &wanted[..wanted.len().min(25)];
                // (The same lines turned down in other words: that may be what the change is for.)
                let line = |s: &str| String::from(s.split(": ").next().unwrap_or(s));
                if said != wanted && said.len() == wanted.len() && said.iter().zip(wanted).all(|(a, b)| line(a) == line(b)) {
                    let (is, was) = said.iter().zip(wanted).find(|(a, b)| a != *b).map_or(("", ""), |(a, b)| (a.as_str(), *b));
                    if self.reworded < 2 {
                        self.said.push(format!("compiler: what's wrong in a program is said in other words now: it was `{}` and is `{}`", crate::questions::short(was), crate::questions::short(is)));
                    }
                    self.reworded += 1;
                    continue;
                }
                if said != wanted {
                    return Err(broken(&said.join("\n"), &wanted.join("\n")));
                }
            }
            return Ok(());
        }
        let image = match made(&source) {
            Ok(image) => image,
            Err(why) => return Err(broken(&why.join("\n"), &wanted)),
        };
        // (What it's told as it runs, if it asks or has a window.)
        let script = self.check_file(&name.replace(".bravo", ".in")).unwrap_or_default();
        // (And what's done each time it stops, if it's one that's stepped through.)
        let steps = if stepping { self.check_file(&name.replace(".bravo", ".steps")) } else { None };
        for native in [true, false] {
            let Some(program) = Compiler::of(&image) else { return Err(format!("compiler: what it makes of a test of the language can't be read back ({})", name)) };
            let mut trying = Trying { steps: steps.as_deref().map(Steps::of), ..Trying::default() };
            if let Some(steps) = &mut trying.steps {
                steps.files = program.code.files.clone();
            }
            let said = crate::pretend::told(&program.code, &script, true, Limits { share: false, native, ..Limits::default() }, &mut Pretend::new(trying));
            if said != wanted {
                return Err(broken(&said, &wanted));
            }
        }
        Ok(())
    }

    /// A program Theos ships tried with what people do in it, as it would be used: it does what it
    /// did, and doesn't stop. (`own`: one of its own files is changed, so it may do otherwise.)
    fn tried(&mut self, name: &'static str, own: bool) {
        let image = self.made.iter().find(|m| m.of.name == name).and_then(|m| m.image.clone()).or_else(|| for_app(name).map(|i| i.to_vec()));
        given();
        let Some(program) = image.and_then(|i| Compiler::of(&i)) else { return self.wrong.push(format!("{}: it can't be read back to be tried", name)) };
        let mut did = 0;
        for which in ["", ".again"] {
            let (Some(script), Some(wanted)) = (self.check_file(&format!("apps/{}{}.in", name, which)), self.check_file(&format!("apps/{}{}.out", name, which))) else { continue };
            let said = crate::pretend::told_short(&program.code, &script, Limits { share: false, ..Limits::default() }, &mut Pretend::new(Trying::default()));
            self.asked += script.lines().count();
            did += script.lines().count();
            if said == wanted {
                continue;
            }
            let last = said.lines().last().unwrap_or("");
            let otherwise = format!("{}: tried with what people do in it, {}", name, crate::pretend::otherwise(&said, &wanted));
            // (Something the script wants to press that isn't there any more: that's the change's
            // doing, and as far as it can be tried.)
            if last.starts_with("(stopped at ") && !last.contains(crate::pretend::NOT_THERE) {
                self.wrong.push(format!("{}: tried with what people do in it, it {}", name, last.trim_matches(['(', ')'])));
            } else if own {
                self.said.push(otherwise);
            } else {
                self.wrong.push(format!("{} (and nothing of it is changed)", otherwise));
            }
            return;
        }
        if !self.test {
            self.said.push(format!("{}: tried with {} things people do in it, it does what it did", name, did));
        }
    }

    /// A part as it would be used asked what it was asked while it was held to the Rust it took
    /// the place of. (`own`: one of its own files is changed, so some of it may be otherwise.)
    fn question(&mut self, part: &str, own: bool) {
        let (Some(source), Some(wanted)) = (self.check_file(&format!("questions/{}.bravo", part)), self.check_file(&format!("questions/{}.out", part))) else { return };
        let none = BTreeMap::new();
        let mut made = |files: &BTreeMap<String, File>| {
            let of = files_by("questions", &|n: &str| if n == "questions" { Some(source.as_str()) } else { files.get(n).map(|f| f.text.as_str()).or_else(|| carried(n)) });
            self.compiler.as_mut().map(|c| c.make("questions", &of))
        };
        let Some(image) = made(&self.files) else { return };
        let program = match image.map(|i| Compiler::of(&i)) {
            Ok(Some(program)) => program,
            Ok(None) => return self.wrong.push(format!("{}: what it's asked before it's used can't be read back", part)),
            Err(why) => return self.wrong.push(format!("{}: what it's asked before it's used can't be asked of it any more: {}", part, why.first().map_or("", String::as_str))),
        };
        let came = crate::questions::hold(&program.code, &source, &wanted, true, &mut for_a_while(60), &mut enough);
        self.asked += came.asked;
        for (call, why) in came.stopped.iter().take(3) {
            self.wrong.push(format!("{}: asked `{}`, {}", part, call, why));
        }
        // (Nothing of it changed, and it answers otherwise: that's the compiler's doing.)
        // (Where a part's own files are changed the one carried is asked as well, to say where
        // the two come apart: of a long answer no more than its beginning is kept.)
        let before = if own && !came.otherwise.is_empty() { made(&none).and_then(Result::ok).and_then(|i| Compiler::of(&i)) } else { None };
        let mut told = Vec::new();
        for o in came.otherwise.iter().take(3) {
            let near = before.as_ref().and_then(|b| crate::questions::closer(&b.code, &program.code, &o.name, &mut for_a_while(20), &mut enough));
            let (was, is) = near.unwrap_or_else(|| (o.was.clone(), o.is.clone()));
            told.push(format!("{}: asked `{}`, it said `{}` and says `{}` now", part, o.call, was, is));
        }
        match came.otherwise.len() {
            0 if came.stopped.is_empty() && !self.test => self.said.push(format!("{}: asked {} things, it answers as it did", part, came.asked)),
            0 => {}
            n if own => {
                self.said.extend(told);
                self.said.push(format!("{}: of {} things it's asked, {} {} answered otherwise now", part, came.asked, n, if n == 1 { "is" } else { "are" }));
            }
            n => {
                self.wrong.extend(told);
                self.wrong.push(format!("{}: nothing of it is changed, and of {} things it's asked it answers {} otherwise", part, came.asked, n));
            }
        }
    }

    /// Everything that was made put in place of the ones carried, and the parts that were built
    /// here before and aren't among them gone back to those: all of it or none.
    fn finish(&mut self) -> Step {
        self.compiler = None;
        self.checks = None;
        // (What can't be made can't be used, whatever's asked for.)
        if self.anyway && self.made.len() == self.parts {
            self.said.extend(core::mem::take(&mut self.wrong).into_iter().map(|w| format!("used all the same: {}", w)));
        }
        if !self.wrong.is_empty() {
            return Step::Wrong(core::mem::take(&mut self.wrong));
        }
        if self.test {
            let mut said = core::mem::take(&mut self.said);
            said.push(format!("{} parts and programs asked {} things, and {} programs of the language's tests made and run, on this computer, in {} seconds: {}", every().iter().filter(|p| !p.alone).count(), self.asked, self.told, (crate::cpu::now_us() - self.began).div_ceil(1_000_000), if said.is_empty() { "everything as it should be" } else { "nothing wrong but what's said above" }));
            return Step::Done(said);
        }
        if self.check {
            let all = every().len();
            let mut used: Vec<(String, &str)> = Vec::new();
            for part in every().into_iter().map(|p| p.name).chain([ITS_FILE]) {
                for f in files_of(part, &self.files) {
                    if !used.iter().any(|u| u.0 == f.0) {
                        used.push(f);
                    }
                }
            }
            let lines: usize = used.iter().map(|f| f.1.lines().count()).sum();
            return Step::Done(alloc::vec![format!("{} parts and programs of Theos and the compiler itself made again on this computer, in {} seconds, from the {} lines of source it carries: every byte the same as the ones in use", all, (crate::cpu::now_us() - self.began).div_ceil(1_000_000), lines)]);
        }
        // (It may have been said meanwhile that they aren't to be used here.)
        if !allowed() {
            return Step::Wrong(alloc::vec![String::from("parts built here aren't allowed on this computer any more")]);
        }
        let mut names: Vec<&'static str> = self.made.iter().map(|m| m.of.name).collect();
        for part in every() {
            if !names.contains(&part.name) && part.built() {
                part.go_back();
                self.said.push(format!("{}: back to the one Theos carries", part.name));
            }
        }
        for made in core::mem::take(&mut self.made) {
            made.put();
        }
        if self.changed {
            names.insert(0, ITS_FILE);
        }
        STATE.lock().parts = names.into_iter().map(|n| (n, None)).collect();
        Step::Done(core::mem::take(&mut self.said))
    }
}

/// Rooms whose machine code nobody is using any more are anybody's. (With nothing being built.)
fn tidy_rooms() {
    let used: Vec<u64> = every().into_iter().filter_map(|p| p.here).filter_map(crate::partrun::own_enter).map(|a| a as u64).collect();
    for r in ROOMS.lock().iter_mut() {
        if !used.iter().any(|a| (r.run..r.run + r.len as u64).contains(a)) {
            r.of = "";
        }
    }
}

/// The same if nothing's being built just now.
fn tidy_if_idle() {
    if JOB.try_lock().is_some_and(|job| matches!(*job, Going::Nothing | Going::Over(..))) {
        tidy_rooms();
    }
}

/// What was being built let go of if it's waiting for a core and nobody has asked for more of
/// it for a while (the Terminal was closed in the middle).
fn leave_forgotten() {
    let Some(mut job) = JOB.try_lock() else { return };
    if matches!(*job, Going::Here(_)) && !wanted() {
        kprintln!("own: what was being built isn't asked for any more: left");
        *job = Going::Nothing;
        tidy_rooms();
    }
}

/// `build`: these files in place of Theos's own (all there are to be: none puts every part
/// back). What's to be made, or why it can't be.
fn build(changed: Vec<(String, String)>, anyway: bool) -> Result<Job, String> {
    if !allowed() {
        return Err(String::from("Theos doesn't use parts built on this computer until that's allowed: `build allow`"));
    }
    let mut files = BTreeMap::new();
    for (name, text) in changed {
        if crate::bravo::kit::file_name(&name).is_none() {
            return Err(format!("`{}` can't be a file's name", name));
        }
        if text.len() > LARGEST || files.len() >= 200 {
            return Err(format!("{}: too big to be part of Theos", name));
        }
        let was = carried(&name);
        if was != Some(text.as_str()) {
            files.insert(name, File { was: was.map_or(0, |t| sum(t.as_bytes())), text });
        }
    }
    Ok(Job::new(if anyway { What::Anyway } else { What::Build }, files, None))
}

/// Something to build or check begun, unless somebody's in the middle of another.
fn begin(new: Job) -> (u8, String) {
    let patience = crate::cpu::now_us() + 500_000;
    loop {
        let mut job = JOB.lock();
        match *job {
            Going::Here(_) | Going::Away(..) if wanted() => return (0, String::from("something is being built already")),
            // (One that was stopped is let go of at the compiler's next look at the clock.)
            Going::Away(..) if crate::cpu::now_us() < patience => {}
            Going::Away(..) => return (0, String::from("what was being built is still being stopped: again in a moment")),
            _ => {
                *job = Going::Here(Box::new(new));
                break;
            }
        }
        drop(job);
        core::hint::spin_loop();
    }
    go()
}

/// How what's being built or checked is going, or how it went. It's done on a core of its
/// own, so that whoever asks isn't kept waiting; with none free, a little each time.
fn go() -> (u8, String) {
    ASKED.store(crate::cpu::now_us(), SeqCst);
    let here = {
        let mut job = JOB.lock();
        match core::mem::replace(&mut *job, Going::Nothing) {
            Going::Here(j) => {
                *job = Going::Away(j.percent(), j.what.clone());
                Some(j)
            }
            other => {
                *job = other;
                None
            }
        }
    };
    if let Some(j) = here {
        if let Err(task) = crate::smp::spawn(Box::new(move || work(j))) {
            ALONE.store(true, SeqCst);
            task();
            ALONE.store(false, SeqCst);
        }
    }
    let mut job = JOB.lock();
    match core::mem::replace(&mut *job, Going::Nothing) {
        Going::Nothing => (0, String::from("nothing is being built")),
        Going::Over(done, said) => (done as u8, said),
        Going::Here(j) => {
            let said = format!("{} {}", j.percent(), j.what);
            *job = Going::Here(j);
            (2, said)
        }
        Going::Away(percent, what) => {
            let said = format!("{} {}", percent, what);
            *job = Going::Away(percent, what);
            (2, said)
        }
    }
}

/// A core's work on it: to the end, or a step of it (`ALONE`).
fn work(mut j: Box<Job>) {
    let over = crate::guard::run("building Theos's parts", move || {
        let (done, text) = loop {
            match j.step() {
                Step::Done(said) if j.check || j.test => {
                    kprintln!("own: {}: {}", if j.test { "tested" } else { "checked" }, said.join("; "));
                    break (true, said.join("\n"));
                }
                // (What's in use by now is in use, asked for or not.)
                Step::Done(said) => break (true, in_use(core::mem::take(&mut j.files), said)),
                _ if !wanted() => {
                    kprintln!("own: what was being built isn't asked for any more: left");
                    return Going::Nothing;
                }
                Step::More(what) => {
                    j.what = what;
                    if ALONE.load(SeqCst) {
                        return Going::Here(j);
                    }
                    *JOB.lock() = Going::Away(j.percent(), j.what.clone());
                }
                Step::Wrong(wrong) => {
                    kprintln!("own: {}: {}", if j.test || j.check { "not as it should be" } else { "not used" }, wrong.join("; "));
                    break (false, wrong.join("\n"));
                }
            }
        };
        Going::Over(done, text)
    });
    let over = over.unwrap_or_else(|| Going::Over(false, format!("building stopped in the middle of something: {}", crate::guard::last())));
    let mut job = JOB.lock();
    if !matches!(over, Going::Here(_)) {
        tidy_rooms();
    }
    *job = over;
}

/// What was built is in use: remembered, and to be kept for the next start.
fn in_use(files: BTreeMap<String, File>, mut said: Vec<String>) -> String {
    let none = files.is_empty();
    let used = |n: &String| core::iter::once(ITS_FILE).chain(every().into_iter().map(|p| p.name)).any(|p| files_of(p, &files).iter().any(|(f, _)| f == n));
    let unused: Vec<&String> = files.keys().filter(|n| !used(n)).collect();
    for n in unused {
        said.push(format!("{}: no part of Theos uses it, so it changes nothing yet", n));
    }
    let mut s = STATE.lock();
    s.files = files;
    s.left_out = None;
    s.unsealed = false;
    s.on_trial = false;
    s.to_keep = Some(written(&s));
    s.kept = None;
    drop(s);
    kprintln!("own: built here: {}", if none { String::from("nothing; every part is the one Theos carries") } else { said.join("; ") });
    said.join("\n")
}

/// Every part back to the one carried.
fn all_back() {
    for part in every() {
        part.go_back();
    }
    tidy_if_idle();
}

// ---- kept for the next start ---------------------------------------------------------------

fn written(s: &State) -> Vec<u8> {
    let mut out = format!("theos-own 1\nallowed {:016x}\n", ALLOWED.load(SeqCst)).into_bytes();
    // (With the compiler changed, the parts it makes otherwise, so that the next start makes
    // those and no others.)
    if s.parts.first().is_some_and(|p| p.0 == ITS_FILE) {
        out.extend_from_slice(format!("parts {}\n", s.parts[1..].iter().map(|p| p.0).collect::<Vec<_>>().join(" ")).as_bytes());
    }
    for (name, f) in &s.files {
        out.extend_from_slice(format!("file {} {:016x} {}\n", name, f.was, f.text.len()).as_bytes());
        out.extend_from_slice(f.text.as_bytes());
        out.push(b'\n');
    }
    seal(out, *KEY.lock())
}

/// What was written, read back: where it's allowed, the files, and the parts named. (None: it
/// isn't such a file, or it's damaged.)
fn read_back(b: &[u8]) -> Option<(u64, BTreeMap<String, File>, Vec<String>)> {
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
    let (mut files, mut parts) = (BTreeMap::new(), Vec::new());
    if rest.starts_with(b"parts ") {
        parts = line(&mut rest)?.split(' ').skip(1).filter(|n| !n.is_empty()).map(String::from).collect();
    }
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
    Some((on, files, parts))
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
    if !yes && !allowed() && !STATE.lock().unsealed {
        return;
    }
    ALLOWED.store(if yes { crate::smbios::id() } else { 0 }, SeqCst);
    kprintln!("own: parts built on this computer are {}", if yes { "allowed on it" } else { "not allowed (any more): every part is the one Theos carries" });
    if !yes {
        all_back();
    }
    let mut s = STATE.lock();
    if !yes {
        s.files.clear();
        s.parts.clear();
    }
    s.left_out = None;
    s.unsealed = false;
    s.to_keep = Some(written(&s));
    s.kept = None;
}

/// Settings' switch: on, Theos asks the person first, as when the Terminal wants it.
pub fn turned() {
    if KIDS.load(SeqCst) {
        return;
    }
    if allowed() {
        allow(false);
    } else {
        ask();
    }
}

/// How things stand, in the few words there's room for under a label in Settings.
pub fn in_short() -> String {
    let s = STATE.lock();
    if s.unsealed || s.left_out.is_some() {
        return String::from("Left out at this start (`build state` in the Terminal says why)");
    }
    if !allowed() {
        return String::from("Not allowed: every part is the one Theos came with");
    }
    let used: Vec<&str> = s.parts.iter().filter(|p| p.1.is_none()).map(|p| p.0).collect();
    match used.len() {
        0 => String::from("Allowed; every part is still the one Theos came with"),
        1..=3 => format!("In use: {}", used.join(", ")),
        n => format!("In use: {} and {} more", used[..2].join(", "), n - 2),
    }
}

/// How things stand, a line each: for `build state`.
pub fn state() -> Vec<String> {
    let s = STATE.lock();
    let mut out = alloc::vec![String::from(if allowed() { "allowed on this computer: yes" } else { "allowed on this computer: no" })];
    let used: Vec<&str> = s.parts.iter().filter(|p| p.1.is_none()).map(|p| p.0).collect();
    if !used.is_empty() {
        out.push(format!("built here, in use: {}", used.join(", ")));
    }
    for (name, why) in &s.parts {
        if let Some(why) = why {
            out.push(format!("{}: built here, but gone back to the one Theos carries: {}", name, why));
        }
    }
    if let Some(why) = &s.left_out {
        out.push(format!("left out at this start: {}", why));
    }
    if s.unsealed {
        out.push(format!("left out at this start: {}", unproven()));
    }
    if s.files.is_empty() && s.left_out.is_none() && !s.unsealed {
        out.push(String::from("nothing built here: every part is the one Theos came with"));
    }
    match (&s.kept, &s.to_keep) {
        (_, Some(_)) => out.push(String::from("kept for the next start: not yet")),
        (Some(Err(why)), _) => out.push(format!("kept for the next start: no ({})", why)),
        _ if !s.files.is_empty() && keyless() => out.push(format!("used at the next start: no: {}", unproven())),
        _ if !s.files.is_empty() => out.push(String::from(match KEY.lock().is_some() {
            true => "kept for the next start: yes, sealed with a key only this computer has",
            false => "kept for the next start: yes",
        })),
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
        op::BUILD | op::ANYWAY | op::CHECK | op::TEST | op::ASK | op::OFF if KIDS.load(SeqCst) => (0, String::from("not in kids mode")),
        op::LIST => (1, sources().map(|(n, t)| format!("{} {:016x}\n", n, sum(t.as_bytes()))).collect::<String>()),
        op::SOURCE => (1, String::from(carried(&r.str()?)?)),
        op::BASE => (1, format!("now {}\n{}", crate::rtc::now_said(), BASE)),
        what @ (op::BUILD | op::ANYWAY) => {
            let n = r.u32()?;
            let mut files = Vec::new();
            for _ in 0..n {
                files.push((r.str()?, String::from_utf8(r.bytes()?.to_vec()).ok()?));
            }
            match build(files, what == op::ANYWAY) {
                Ok(job) => begin(job),
                Err(why) => (0, why),
            }
        }
        op::CHECK => begin(Job::new(What::Check, BTreeMap::new(), None)),
        op::TEST => {
            let files = STATE.lock().files.clone();
            begin(Job::new(What::Test, files, None))
        }
        op::GO => go(),
        op::STOP => {
            ASKED.store(0, SeqCst);
            (1, String::new())
        }
        op::STATE => (1, state().join("\n")),
        op::ASK => {
            ask();
            (1, String::new())
        }
        op::OFF => {
            allow(false);
            (1, String::new())
        }
        _ => return None,
    };
    let mut out = alloc::vec![done];
    out.extend_from_slice(text.as_bytes());
    Some(out)
}

/// Once in each of the desktop's turns: what's to be kept is written to the partition Theos
/// started from, and parts that stopped are noticed. What to tell the person, if anything.
pub fn tick(storage: &mut crate::library::Storage, usb: &mut crate::usb::Usb, kids: bool) -> Option<String> {
    KIDS.store(kids, SeqCst);
    leave_forgotten();
    let mut words = None;
    for (name, why) in crate::partrun::gone_back() {
        kprintln!("own: {} stopped, so the one Theos carries is asked from now on: {}", name, why);
        let what = if every().iter().any(|p| p.program && p.name == name) { "app" } else { "part" };
        words = Some(format!("Theos's {} `{}`, built here, stopped. Its own one is back.", what, name));
        // (One the kernel and apps both ask: for neither.)
        FOR_APPS.lock().remove(name);
        if let Some(p) = STATE.lock().parts.iter_mut().find(|p| p.0 == name) {
            p.1 = Some(why);
        }
        tidy_if_idle();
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
    let (data, sealed) = unsealed(&data, *KEY.lock());
    let Some((on, files, parts)) = read_back(data) else {
        kprintln!("own: boot/{} can't be read, so nothing built here is used", KEPT);
        return;
    };
    // (Not by its seal: another computer's, whose stick this is, or one that was written to
    // without Theos or with Secure Boot off. Nothing it says is believed, that it's allowed
    // here either.)
    if !sealed || keyless() {
        kprintln!("own: boot/{} isn't used: {}", KEPT, unproven());
        if on == crate::smbios::id() && !files.is_empty() {
            STATE.lock().unsealed = true;
        }
        return;
    }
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
    ASKED.store(ALWAYS, SeqCst);
    let mut job = Job::new(What::Start, good.clone(), Some(&parts));
    let done = loop {
        match job.step() {
            Step::More(_) => {}
            done => break done,
        }
    };
    drop(job);
    ASKED.store(0, SeqCst);
    tidy_rooms();
    match done {
        Step::Wrong(wrong) => left(wrong.join("; ")),
        Step::Done(said) => {
            kprintln!("own: in use, built on this computer: {}", said.join("; "));
            let mut s = STATE.lock();
            s.files = good;
            s.on_trial = true;
        }
        Step::More(_) => {}
    }
}

/// What the person is told at the desktop, if there's something to tell.
pub fn notice() -> Option<String> {
    let s = STATE.lock();
    if s.unsealed {
        return Some(format!("What was built here isn't in use: {}", unproven()));
    }
    if let Some(why) = s.left_out.as_ref().filter(|_| allowed()) {
        return Some(format!("What was built here isn't in use: {}", why));
    }
    (!s.parts.is_empty()).then(|| {
        let names: Vec<&str> = s.parts.iter().map(|p| p.0).collect();
        // (A changed compiler may have made them all.)
        let named = if names.len() > 6 { format!("{} and {} more (`build state`)", names[..4].join(", "), names.len() - 4) } else { names.join(", ") };
        format!("In use, built on this computer: {}", named)
    })
}
