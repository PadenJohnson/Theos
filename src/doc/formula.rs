//! Formulas: the common Excel subset, worked out by the engine written in Bravo
//! (`formulas.bravo`, with `formulas_more.bravo`, `formulas_extra.bravo` and
//! `formulas_maths.bravo`; with it Goal Seek's search, Fill's patterns in `sheet_fill.bravo`
//! and the functions' help in `sheet_help.bravo`): operators, references (A1, $A$1, Sheet2!A1, 'My sheet'!A1:B3,
//! whole columns A:A) and some 280 functions, from SUM to XIRR, NORM.INV, MINVERSE and
//! SUBTOTAL. Anything else shows the value the file last saved, or #NAME?.
//!
//! Here is only the handing over: the workbook as it is, and every formula's value taken
//! back. The engine is read, checked and made ready once, the first time it's needed, with
//! machine code where whoever runs it can make some (`set_machine`). Until 21 December 2026
//! it was Rust; `tools/doctest` holds it against that, value for value, to the bit.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::sheet::{Content, Value, Workbook};
use crate::bravo::code::Code;
use crate::bravo::run::{self, Host, Items, Kept, Limits, Value as Bv};
use crate::bravo::share::Counted;

const SOURCE: &str = include_str!("formulas.bravo");
const MORE: &str = include_str!("formulas_more.bravo");
const EXTRA: &str = include_str!("formulas_extra.bravo");
const MATHS: &str = include_str!("formulas_maths.bravo");
const FILL: &str = include_str!("sheet_fill.bravo");
const HELP: &str = include_str!("sheet_help.bravo");

/// The engine's files, by name.
fn read(name: &str) -> Result<String, String> {
    match name {
        "formulas" => Ok(String::from(SOURCE)),
        "formulas_more" => Ok(String::from(MORE)),
        "formulas_extra" => Ok(String::from(EXTRA)),
        "formulas_maths" => Ok(String::from(MATHS)),
        "sheet_fill" => Ok(String::from(FILL)),
        "sheet_help" => Ok(String::from(HELP)),
        _ => Err(String::from("no such file")),
    }
}

/// The error codes a value can hold (Rust's are `&'static str`).
const CODES: [&str; 8] = ["#VALUE!", "#DIV/0!", "#REF!", "#NAME?", "#CYCLE!", "#NUM!", "#N/A", "#NULL!"];

struct Quiet;

impl Host for Quiet {
    fn show(&mut self, _line: &str) {}
}

/// The engine made ready, and what its calls keep between them; behind a lock of its own
/// (a sheet is worked out by one at a time).
struct Ready {
    code: Code,
    kept: Kept,
    /// Where things are in it: the records Cell, Sheet and FillCell, and the choice Value
    /// with its cases blank, num, str, flag and bad.
    cell: u32,
    sheet: u32,
    fill_cell: u32,
    value: (u16, [u16; 5]),
    /// The functions' help, asked for once and kept: the kinds, and the table's lines.
    help: Option<(&'static [&'static str], &'static str)>,
    /// The formulas as the engine read them the last time it worked a workbook out, kept
    /// for the next (most haven't changed); none before the first time.
    read: Option<Bv>,
}

struct Lock {
    held: AtomicBool,
    ready: UnsafeCell<Option<Ready>>,
}

// SAFETY: the engine is reached only while `held` is taken (`with`).
unsafe impl Sync for Lock {}

static LOCK: Lock = Lock { held: AtomicBool::new(false), ready: UnsafeCell::new(None) };

/// What makes machine code for the engine, where whoever runs it can (0: none, the
/// interpreter only): `fn(&mut Code)`.
static MACHINE: AtomicUsize = AtomicUsize::new(0);

/// Machine code for the engine, made by this (the docs program's: in memory Theos lets it
/// run).
pub fn set_machine(make: fn(&mut Code)) {
    MACHINE.store(make as usize, Ordering::Relaxed);
}

/// The engine, made ready the first time, and lent to `f` (None: it couldn't be made).
fn with<R>(f: impl FnOnce(&mut Ready) -> R) -> Option<R> {
    while LOCK.held.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
        core::hint::spin_loop();
    }
    // SAFETY: the lock is held.
    let ready = unsafe { &mut *LOCK.ready.get() };
    if ready.is_none() {
        *ready = made();
    }
    let out = ready.as_mut().map(f);
    LOCK.held.store(false, Ordering::Release);
    out
}

fn made() -> Option<Ready> {
    let mut code = crate::bravo::compile_for(SOURCE, "formulas", &mut |name| read(name), false).ok()?;
    let machine = MACHINE.load(Ordering::Relaxed);
    if machine != 0 {
        // SAFETY: only ever a `fn(&mut Code)` is stored there (`set_machine`).
        let make: fn(&mut Code) = unsafe { core::mem::transmute(machine) };
        make(&mut code);
    }
    let record = |name: &str| code.records.iter().position(|r| r.name == name).map(|k| k as u32);
    let (cell, sheet, fill_cell) = (record("Cell")?, record("Sheet")?, record("FillCell")?);
    let c = code.choices.iter().position(|ch| ch.name == "Value")?;
    let case = |name: &str| code.choices[c].cases.iter().position(|k| k.name == name).map(|k| k as u16);
    let value = (c as u16, [case("blank")?, case("num")?, case("str")?, case("flag")?, case("bad")?]);
    Some(Ready { code, kept: Kept::default(), cell, sheet, fill_cell, value, help: None, read: None })
}

fn text(s: &str) -> Bv {
    Bv::Text(Counted::new(String::from(s)))
}

fn list(items: Vec<Bv>) -> Bv {
    Bv::List(Counted::new(Items(items)))
}

/// A value as the engine has it.
fn value_in(r: &Ready, v: &Value) -> Bv {
    let (c, k) = r.value;
    let case = |which: usize, held: Option<Bv>| Bv::Case(c, k[which], held.map(|h| Counted::new(Items(alloc::vec![h]))));
    match v {
        Value::Empty => case(0, None),
        Value::Num(n) => case(1, Some(Bv::Number(*n))),
        Value::Text(t) => case(2, Some(text(t))),
        Value::Bool(b) => case(3, Some(Bv::Truth(*b))),
        Value::Err(e) => case(4, Some(text(e))),
    }
}

/// A value the engine gave.
fn value_out(r: &Ready, v: &Bv) -> Value {
    let Bv::Case(_, k, held) = v else { return Value::Err("#VALUE!") };
    let held = held.as_ref().and_then(|h| h.0.first());
    let cases = r.value.1;
    match (held, *k) {
        (_, k) if k == cases[0] => Value::Empty,
        (Some(Bv::Number(n)), _) => Value::Num(*n),
        (Some(Bv::Text(t)), k) if k == cases[2] => Value::Text(t.to_string()),
        (Some(Bv::Truth(b)), _) => Value::Bool(*b),
        (Some(Bv::Text(t)), _) => Value::Err(CODES.iter().copied().find(|c| *c == t.as_str()).unwrap_or("#VALUE!")),
        _ => Value::Err("#VALUE!"),
    }
}

/// The workbook as the engine has it: a list of sheets, each its name and its cells in
/// order.
fn sheets_in(r: &Ready, wb: &Workbook) -> Bv {
    let sheets = wb
        .sheets
        .iter()
        .map(|sh| {
            let cells = sh
                .cells
                .iter()
                .map(|(&(row, col), c)| {
                    let (kind, number, words, truth, saved) = match &c.content {
                        Content::Num(n) => (1, *n, "", false, None),
                        Content::Text(t) => (2, 0.0, t.as_str(), false, None),
                        Content::Bool(b) => (3, 0.0, "", *b, None),
                        Content::Formula(f, cached) => (4, 0.0, f.as_str(), false, cached.as_ref()),
                    };
                    let fields = alloc::vec![
                        Bv::Whole(row as i64),
                        Bv::Whole(col as i64),
                        Bv::Whole(kind),
                        Bv::Number(number),
                        text(words),
                        Bv::Truth(truth),
                        value_in(r, saved.unwrap_or(&Value::Empty)),
                        Bv::Truth(saved.is_some()),
                    ];
                    Bv::Record(r.cell, Counted::new(Items(fields)))
                })
                .collect();
            Bv::Record(r.sheet, Counted::new(Items(alloc::vec![text(&sh.name), list(cells)])))
        })
        .collect();
    list(sheets)
}

/// Where random numbers start (RAND, RANDBETWEEN).
fn seed() -> i64 {
    (crate::math::rand::next_u64() >> 2) as i64
}

fn call(r: &mut Ready, function: &str, args: Vec<Bv>) -> Option<Bv> {
    run::call_keeping(&r.code, function, args, &mut Quiet, Limits { share: false, ..Limits::default() }, &mut r.kept).ok()
}

/// Values of every formula cell in the workbook.
pub fn evaluate_all(wb: &Workbook) -> BTreeMap<(usize, u32, u32), Value> {
    let today = super::sheet::today_serial();
    with(|r| {
        let mut args = alloc::vec![sheets_in(r, wb), Bv::Number(today), Bv::Whole(seed())];
        let worked = match r.read.take() {
            Some(read) => {
                args.push(read);
                call(r, "evaluate_keeping", args)
            }
            None => call(r, "evaluate_all_first", args),
        };
        let mut out = BTreeMap::new();
        let Some(Bv::Record(_, worked)) = worked else { return out };
        r.read = worked.0.get(1).cloned();
        if let Some(Bv::List(found)) = worked.0.first() {
            for f in found.iter() {
                let Bv::Record(_, fields) = f else { continue };
                let w = |k: usize| if let Some(Bv::Whole(w)) = fields.0.get(k) { *w } else { 0 };
                out.insert((w(0) as usize, w(1) as u32, w(2) as u32), value_out(r, &fields.0[3]));
            }
        }
        out
    })
    .unwrap_or_default()
}

/// Forget the formulas kept as read (the next working out reads every one again): for a
/// workbook closed, and for timing the first working out.
pub fn forget_read() {
    with(|r| r.read = None);
}

/// A formula on its own, on a sheet of the workbook, as words (for Writer's fields, the
/// checks and the log).
pub fn eval_text(wb: &Workbook, sheet: usize, f: &str) -> String {
    let today = super::sheet::today_serial();
    with(|r| {
        let args = alloc::vec![sheets_in(r, wb), Bv::Whole(sheet as i64), text(f), Bv::Number(today), Bv::Whole(seed())];
        match call(r, "formula_text", args) {
            Some(Bv::Text(t)) => t.to_string(),
            _ => String::from("#VALUE!"),
        }
    })
    .unwrap_or_else(|| String::from("#VALUE!"))
}

/// Goal Seek's search: the number cell `changing` must hold on sheet `s` for the formula in
/// `target` to come to `want`, out from `start` (None: none was found).
pub fn goal_seek(wb: &Workbook, s: usize, target: (u32, u32), changing: (u32, u32), want: f64, start: f64) -> Option<f64> {
    let today = super::sheet::today_serial();
    with(|r| {
        let w = |n: u32| Bv::Whole(n as i64);
        let args = alloc::vec![sheets_in(r, wb), Bv::Whole(s as i64), w(target.0), w(target.1), w(changing.0), w(changing.1), Bv::Number(want), Bv::Number(start), Bv::Number(today), Bv::Whole(seed())];
        match call(r, "goal_seek", args) {
            Some(Bv::Number(x)) => Some(x),
            _ => None,
        }
    })
    .flatten()
}

/// Tidy a typed formula the way Excel does: function names and cell references in capitals
/// (text in quotes and sheet names are left alone).
pub fn normalize(f: &str) -> String {
    with(|r| match call(r, "normalized", alloc::vec![text(f)]) {
        Some(Bv::Text(t)) => t.to_string(),
        _ => String::from(f),
    })
    .unwrap_or_else(|| String::from(f))
}

/// Every function the engine can work out.
pub fn known() -> Vec<String> {
    with(|r| texts(call(r, "known", Vec::new()))).unwrap_or_default()
}

/// What a cell of a line Fill carries on holds.
pub enum Holds<'a> {
    Nothing,
    Num(f64),
    Text(&'a str),
    /// A formula or a truth: repeated as it is.
    Other,
}

/// A cell Fill made: the line's cell the step falls on again (a formula moved along), a
/// number, or a text.
#[derive(Clone, Debug, PartialEq)]
pub enum Made {
    Again,
    Num(f64),
    Text(String),
}

/// How a line of cells goes on, at each of the steps `ts` (from 0, its first cell; below
/// 0, before it). `date`: the first cell is shown as a date. None: the engine stopped.
pub fn fill_line(src: &[Holds], date: bool, ts: &[i64]) -> Option<Vec<Made>> {
    with(|r| {
        let cells = src
            .iter()
            .map(|h| {
                let (kind, number, words) = match h {
                    Holds::Nothing => (0, 0.0, ""),
                    Holds::Num(n) => (1, *n, ""),
                    Holds::Text(t) => (2, 0.0, *t),
                    Holds::Other => (3, 0.0, ""),
                };
                Bv::Record(r.fill_cell, Counted::new(Items(alloc::vec![Bv::Whole(kind), Bv::Number(number), text(words)])))
            })
            .collect();
        let steps = ts.iter().map(|&t| Bv::Whole(t)).collect();
        let Some(Bv::List(made)) = call(r, "fill_line", alloc::vec![list(cells), Bv::Truth(date), list(steps)]) else { return None };
        made.iter()
            .map(|m| {
                let Bv::Record(_, f) = m else { return None };
                match (f.0.first()?, f.0.get(1)?, f.0.get(2)?) {
                    (Bv::Whole(1), Bv::Number(n), _) => Some(Made::Num(*n)),
                    (Bv::Whole(2), _, Bv::Text(t)) => Some(Made::Text(t.to_string())),
                    _ => Some(Made::Again),
                }
            })
            .collect()
    })
    .flatten()
}

fn texts(v: Option<Bv>) -> Vec<String> {
    match v {
        Some(Bv::List(items)) => items.iter().filter_map(|n| if let Bv::Text(t) = n { Some(t.to_string()) } else { None }).collect(),
        _ => Vec::new(),
    }
}

/// The functions' help: the kinds of function, and the table, a function to a line
/// (NAME|arguments|what it does|kind), in order of name. Read from the engine once and kept.
pub fn help_table() -> (&'static [&'static str], &'static str) {
    with(|r| {
        if r.help.is_none() {
            let kinds: Vec<&'static str> = texts(call(r, "help_kinds", Vec::new())).into_iter().map(|k| &*k.leak()).collect();
            let lines = texts(call(r, "help_lines", Vec::new())).join("\n");
            r.help = Some((kinds.leak(), lines.leak()));
        }
        r.help.unwrap_or((&[], ""))
    })
    .unwrap_or((&[], ""))
}

/// Which line of the help table a function's is (from 0), capitals not mattering.
pub fn help_at(name: &str) -> Option<usize> {
    with(|r| match call(r, "help_at", alloc::vec![text(name)]) {
        Some(Bv::Whole(k)) if k > 0 => Some(k as usize - 1),
        _ => None,
    })
    .flatten()
}

/// The lines (from 0) of the functions whose names start with `prefix`, shortest first.
pub fn help_starting(prefix: &str) -> Vec<usize> {
    with(|r| match call(r, "help_starting", alloc::vec![text(prefix)]) {
        Some(Bv::List(at)) => at.iter().filter_map(|k| if let Bv::Whole(k) = k { (*k as usize).checked_sub(1) } else { None }).collect(),
        _ => Vec::new(),
    })
    .unwrap_or_default()
}

/// What's being typed in a formula with the caret after `caret` letters: the function name
/// being typed, and the function whose brackets the caret is in with which argument.
pub fn help_context(formula: &str, caret: usize) -> (Option<String>, Option<(String, usize)>) {
    with(|r| {
        let Some(Bv::Record(_, f)) = call(r, "help_context", alloc::vec![text(formula), Bv::Whole(caret.min(i64::MAX as usize) as i64)]) else { return (None, None) };
        let word = |k: usize| match f.0.get(k) {
            Some(Bv::Text(t)) if !t.is_empty() => Some(t.to_string()),
            _ => None,
        };
        let arg = match f.0.get(2) {
            Some(Bv::Whole(a)) => *a as usize,
            _ => 0,
        };
        (word(0), word(1).map(|n| (n, arg)))
    })
    .unwrap_or((None, None))
}

/// Why the engine couldn't be made ready (for the checks), if it couldn't.
pub fn problems() -> Vec<String> {
    match crate::bravo::compile_for(SOURCE, "formulas", &mut |n| read(n), false) {
        Ok(_) => Vec::new(),
        Err(p) => p.iter().map(|p| alloc::format!("{}", p)).collect(),
    }
}
