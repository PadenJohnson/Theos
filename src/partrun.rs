//! A program in Bravo carried ready made in another program's own code: the kernel's parts
//! (`parts.rs`), and the PDF reader's in the docs program (`apps/docs/src/pdfpart.rs`). It's made
//! ready when Theos is built (`build.rs` runs `bravoc`, from `tools/bravotest`: read, checked,
//! made instructions and machine code for this processor): its bytes (`bravo/image.rs`) are among
//! the data of what carries it, and its machine code (once: the bytes only say how long it is and
//! a sum of it) among its code, where code may run. It's read back the first time it's asked.
//!
//! One built on this computer may take its place (`own.rs`): the kernel puts its own parts' in
//! theirs as they're built, and an app, the first time it asks a part it carries, asks Theos for
//! one (`parts::built`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU8, Ordering::SeqCst};

use crate::bravo::code::{Code, Function, Type};
use crate::bravo::run::{self, Host, Limits, Value};
use crate::bravo::share::{Counted, Row};
use crate::parts::Val;
use crate::sync::Mutex;

/// A program carried: its name, its bytes made ready, its machine code where it is in the code
/// of what carries it, and the program once it's been read back (None: not yet; then None if it
/// couldn't be), with its constants once they're worked out.
pub struct Part {
    pub name: &'static str,
    pub made: &'static [u8],
    pub code: fn() -> &'static [u8],
    pub ready: Mutex<Option<Option<(Code, run::Kept)>>>,
    /// Whose program `ready` is: the one carried, or one built on this computer in its place
    /// (`own.rs`), which may have stopped since.
    pub own: AtomicU8,
}

const CARRIED: u8 = 0;
const OWN: u8 = 1;
const STOPPED: u8 = 2;

/// The parts built on this computer that stopped and were gone back from, and why, until
/// they're asked for.
static GONE_BACK: Mutex<Vec<(&'static str, String)>> = Mutex::new(Vec::new());

/// One carried: its program's bytes among the data here, and its machine code among the code
/// (`.text`), on a sixteen-byte boundary, between two marks.
macro_rules! part {
    ($part:ident, $name:literal, $start:ident, $end:ident) => {
        core::arch::global_asm!(concat!(
            ".pushsection .text.theos_parts, \"ax\"\n",
            ".balign 16\n",
            ".globl ", stringify!($start), "\n",
            stringify!($start), ":\n",
            ".incbin \"", env!("THEOS_PARTS"), "/", $name, ".code\"\n",
            ".globl ", stringify!($end), "\n",
            stringify!($end), ":\n",
            ".popsection\n",
        ));
        extern "C" {
            static $start: u8;
            static $end: u8;
        }
        static $part: $crate::partrun::Part = $crate::partrun::Part {
            name: $name,
            made: include_bytes!(concat!(env!("THEOS_PARTS"), "/", $name, ".bravo-made")),
            code: || {
                // SAFETY: the two marks are the ends of the bytes `global_asm!` put in the code
                // above, which are never written.
                unsafe {
                    let (a, b) = (&raw const $start, &raw const $end);
                    core::slice::from_raw_parts(a, b as usize - a as usize)
                }
            },
            ready: $crate::sync::Mutex::new(None),
            own: core::sync::atomic::AtomicU8::new(0),
        };
    };
}
pub(crate) use part;

/// With a program (read back the first time) and what's kept between its calls.
pub fn with<R>(part: &Part, f: impl FnOnce(&Code, &mut run::Kept) -> R) -> Option<R> {
    let mut ready = part.ready.lock();
    if ready.is_none() {
        if let Some(code) = built_here(part) {
            kprintln!("parts: {} is the one built on this computer", part.name);
            *ready = Some(Some((code, run::Kept::default())));
            part.own.store(OWN, SeqCst);
        }
    }
    if ready.is_none() {
        // (A part asked before the processor's clock is measured, as the firmware's tables
        // are, isn't timed: measuring it then would wait for the timer.)
        let clock = crate::cpu::us_known();
        let t = if clock { crate::cpu::now_us() } else { 0 };
        let machine = (part.code)();
        let code = crate::bravo::image::from_bytes_apart(part.made, machine, &mut |m| Some(m.as_ptr() as usize));
        let took = if clock { format!("in {} us", crate::cpu::now_us() - t) } else { String::from("before the clock") };
        match &code {
            Some(c) if c.enter != 0 => kprintln!("parts: {} ready {}, with {} bytes of machine code", part.name, took, machine.len()),
            Some(_) => kprintln!("parts: {} ready {}, as instructions (its machine code was made for values laid out otherwise)", part.name, took),
            None => kprintln!("parts: {} couldn't be read back (its bytes aren't this Theos's Bravo's)", part.name),
        }
        *ready = Some(code.map(|c| (c, run::Kept::default())));
    }
    let (code, kept) = ready.as_mut()?.as_mut()?;
    let said = f(code, kept);
    if part.own.load(SeqCst) == STOPPED {
        // (One built here stopped: the next to ask gets the one carried, read back then.)
        *ready = None;
        part.own.store(CARRIED, SeqCst);
    }
    Some(said)
}

/// A part stopped while it was asked something (or hasn't what it was asked): if it's one
/// built on this computer, the one carried takes its place again. (Said from inside `with`.)
/// A function that can fail and did, and says why, has answered: that isn't stopping.
pub fn stopped(part: &Part, why: &str) {
    if why.starts_with("the program failed: ") {
        return;
    }
    if part.own.compare_exchange(OWN, STOPPED, SeqCst, SeqCst).is_ok() {
        crate::parts::built_stopped(part.name, why);
        gone(part.name, why);
    }
}

/// One of this name stopped (here, or in an app that carries it).
pub fn gone(name: &'static str, why: &str) {
    GONE_BACK.lock().push((name, String::from(why)));
}

/// The one of this name built on this computer, for an app that carries it, held to the one
/// it carries: whatever takes or gives something else now is out of its reach.
fn built_here(part: &Part) -> Option<Code> {
    let image = crate::parts::built(part.name)?;
    let old = carried(part)?;
    let mut code = crate::bravo::image::from_bytes(&image, &mut |m| crate::parts::place(m))?;
    out_of_reach(&old, &mut code);
    Some(code)
}

/// Those that stopped since this was last asked.
#[allow(dead_code)]
pub fn gone_back() -> Vec<(&'static str, String)> {
    core::mem::take(&mut *GONE_BACK.lock())
}

/// The program that's carried, read back afresh, whatever is in its place.
#[allow(dead_code)]
pub fn carried(part: &Part) -> Option<Code> {
    crate::bravo::image::from_bytes_apart(part.made, (part.code)(), &mut |m| Some(m.as_ptr() as usize))
}

/// One built on this computer in place of the one carried, or of the one built before it;
/// and the one carried back in its place.
#[allow(dead_code)]
pub fn put_own(part: &Part, code: Code) {
    let mut ready = part.ready.lock();
    *ready = Some(Some((code, run::Kept::default())));
    part.own.store(OWN, SeqCst);
}

#[allow(dead_code)]
pub fn go_back(part: &Part) {
    let mut ready = part.ready.lock();
    if part.own.swap(CARRIED, SeqCst) != CARRIED {
        *ready = None;
    }
}

/// Where the machine code is gone into of one built on this computer, if that's what is asked.
#[allow(dead_code)]
pub fn own_enter(part: &Part) -> Option<usize> {
    if part.own.load(SeqCst) == CARRIED {
        return None;
    }
    let ready = part.ready.lock();
    if part.own.load(SeqCst) == CARRIED {
        return None;
    }
    ready.as_ref()?.as_ref().map(|(code, _)| code.enter)
}

/// One of a carried program's functions asked for by name, with values as an app hands them
/// to one of the kernel's parts (`Val`) and what it gives back likewise, and with someone
/// answering the program's own words: how the kernel asks its windows' parts
/// (`parts::ask_hosted`) and the docs program its PDF window's. Everything it's handed is
/// held to the function's parameters' types first: None if it isn't, or there's no such
/// function, or it stopped (which is logged).
pub fn ask_hosted(part: &Part, function: &str, args: Vec<Val>, host: &mut dyn Host) -> Option<Val> {
    twice(part, args, &mut |args| ask_once(part, function, args, host))
}

/// A part asked something; and if it's one built on this computer and stopped, the one that's
/// back in its place asked the same.
pub fn twice<G: Clone, S>(part: &Part, given: G, ask: &mut dyn FnMut(G) -> S) -> S {
    // (Which of the two it is is known once it's been read back.)
    if part.ready.lock().is_none() {
        with(part, |_, _| ());
    }
    let again = (part.own.load(SeqCst) == OWN).then(|| given.clone());
    let said = ask(given);
    match again {
        Some(given) if part.own.load(SeqCst) == CARRIED => ask(given),
        _ => said,
    }
}

fn ask_once(part: &Part, function: &str, args: Vec<Val>, host: &mut dyn Host) -> Option<Val> {
    with(part, |code, kept| {
        let Some(f) = code.functions.iter().find(|f| f.name == function) else {
            stopped(part, "it hasn't a function it was asked for");
            return None;
        };
        if args.len() != f.params.len() || f.params.iter().any(|c| *c) || f.types.len() != args.len() {
            return None;
        }
        let mut values = Vec::with_capacity(args.len());
        for (a, t) in args.into_iter().zip(&f.types) {
            values.push(from_val(code, a, t, 0)?);
        }
        match run::call_keeping(code, function, values, host, Limits { share: false, ..Limits::default() }, kept) {
            Ok(v) => Some(to_val(code, &v)),
            Err(s) => {
                kprintln!("parts: {}'s `{}` stopped at line {}: {}", part.name, function, s.line, s.message);
                stopped(part, &s.message);
                None
            }
        }
    })
    .flatten()
}

/// A value handed over made a Bravo value, if it's of the type (None: it isn't).
pub fn from_val(code: &Code, v: Val, t: &crate::bravo::code::Type, deep: u32) -> Option<Value> {
    use crate::bravo::code::Type;
    use crate::bravo::run::Items;
    if deep > 16 {
        return None;
    }
    Some(match (t, v) {
        (Type::Maybe(_), Val::Nothing) => Value::Nothing,
        (Type::Maybe(inner), v) => from_val(code, v, inner, deep + 1)?,
        (Type::Whole, Val::Whole(w)) => Value::Whole(w),
        (Type::Number, Val::Number(n)) => Value::Number(n),
        (Type::Truth, Val::Truth(b)) => Value::Truth(b),
        (Type::Text, Val::Text(s)) => Value::Text(Counted::new(s)),
        // (A list of bytes: as bytes, or as whole numbers from 0 to 255.)
        (Type::List(item), Val::Bytes(b)) if matches!(**item, Type::Byte) => Value::Bytes(Counted::new(crate::bravo::run::Packed(b))),
        (Type::List(item), Val::List(items)) if matches!(**item, Type::Byte) => {
            let mut out = Vec::with_capacity(items.len());
            for i in items {
                match i {
                    Val::Whole(w) => out.push(u8::try_from(w).ok()?),
                    _ => return None,
                }
            }
            Value::Bytes(Counted::new(crate::bravo::run::Packed(out)))
        }
        (Type::List(item), Val::List(items)) if matches!(**item, Type::Whole | Type::Number | Type::Truth | Type::Text | Type::List(_) | Type::Record(_) | Type::Maybe(_)) => {
            let mut out = Vec::with_capacity(items.len());
            for i in items {
                out.push(from_val(code, i, item, deep + 1)?);
            }
            Value::List(Counted::new(Items(out)))
        }
        (Type::Record(r), Val::Record(name, fields)) => {
            let info = code.records.get(*r)?;
            if info.name != name || info.fields.len() != fields.len() {
                return None;
            }
            let mut out = Vec::with_capacity(fields.len());
            for (f, (_, ft)) in fields.into_iter().zip(&info.fields) {
                out.push(from_val(code, f, ft, deep + 1)?);
            }
            Value::Record(*r as u32, Row::from(out))
        }
        _ => return None,
    })
}

/// A Bravo value as it's handed back.
pub fn to_val(code: &Code, v: &Value) -> Val {
    match v {
        Value::Whole(w) => Val::Whole(*w),
        Value::Number(n) => Val::Number(*n),
        Value::Truth(b) => Val::Truth(*b),
        Value::Text(t) => Val::Text(String::from(t.as_str())),
        Value::List(items) => Val::List(items.iter().map(|i| to_val(code, i)).collect()),
        Value::Bytes(b) => Val::Bytes(b.0.clone()),
        Value::Record(r, fields) => Val::Record(code.records.get(*r as usize).map_or(String::new(), |i| i.name.clone()), fields.iter().map(|f| to_val(code, f)).collect()),
        _ => Val::Nothing,
    }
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

pub fn shape_of(code: &Code, t: &Type) -> String {
    let mut out = String::new();
    shape(code, t, &mut Vec::new(), &mut out);
    out
}

/// What a function takes and gives back.
pub fn takes(code: &Code, f: &Function) -> String {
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

/// Functions of the old one that take or give something else in the new one, or aren't there:
/// each by its place in the old, with its place in the new. They're put out of reach there
/// (asking one is then asking for one that isn't there).
pub fn out_of_reach(old: &Code, new: &mut Code) -> Vec<(usize, Option<usize>)> {
    let mut out = Vec::new();
    for (k, f) in old.functions.iter().enumerate() {
        let now = new.functions.iter().position(|g| g.name == f.name);
        if !now.is_some_and(|n| takes(old, f) == takes(new, &new.functions[n])) {
            out.push((k, now));
        }
    }
    for n in out.iter().filter_map(|o| o.1) {
        new.functions[n].name.push_str(CHANGED);
    }
    out
}

/// What's put after such a function's name.
pub const CHANGED: &str = " (changed)";
