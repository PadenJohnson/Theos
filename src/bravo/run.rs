//! Bravo's interpreter: a checked program (`code`) carried out.
//!
//! Every value is its owner's alone. Lists, tables, records and texts are shared behind the
//! scenes until one of the sharers changes its own (then that one gets a copy first), so
//! handing a list to a function costs nothing and nobody ever sees another's change. A
//! `change` argument is taken out of the caller's variable, worked on, and put back.
//!
//! A program is carried out as instructions (`lower.rs` makes them from the checked
//! program): a loop takes them one at a time, and a function that's running is a frame, a
//! row of places in a stack, with the number of the instruction it's at. Nothing of where
//! a program has got to is on the interpreter's own stack, so a program can be put down at
//! any instruction and picked up again; that's what the tasks of `together` are, each with
//! a stack of its own, taking turns. A value that's only worked out stays a tree, which
//! `eval` follows; there are no calls of the program's functions inside those.
//!
//! Whatever goes wrong while running stops the program at a known line with a sentence
//! saying what (`Stopped`): there is no other way for it to go wrong. That takes three
//! limits besides the checks on each operation:
//!
//! - how many calls can be inside each other is counted (`Limits::depth`), so a function
//!   that calls itself for ever is stopped with a sentence and not by running out of
//!   memory;
//! - what's thrown away, compared or shown can be as deep as a program made it, so those
//!   three never follow a value down with calls of their own;
//! - before the program makes much (and every so often while it makes little things), the
//!   host is asked whether there's the memory for it (`Host::room`), and every so often
//!   whether to carry on at all (`Host::carry_on`), so a program that never ends can be
//!   stopped.

use alloc::collections::{BTreeMap, VecDeque};
use alloc::format;
use super::share::{Counted, Row};
use alloc::string::String;
use alloc::vec::Vec;

use super::code::{Arg, Builtin, Chunk, Code, Expr, Ins, Op, Place, TextPiece, NOWHERE};
use super::ui::{Event, Widget};

/// What a running program reaches the world through.
pub trait Host {
    /// A line the program shows.
    fn show(&mut self, line: &str);
    /// Asked now and then: false stops the program.
    fn carry_on(&mut self) -> bool {
        true
    }
    /// Asked before the program makes something of this many bytes (little things are
    /// added up, and asked about together): false if there isn't the memory, which stops
    /// the program.
    fn room(&mut self, _bytes: usize) -> bool {
        true
    }
    /// One of a sub-language's functions that only whoever runs the program can do (`kit`:
    /// `graphics`' are, since the host has the picture): the sub-language's name, the
    /// function's, and what it's given, already checked to be what it takes. `Err`: why it
    /// couldn't be done, which stops the program with those words ("stopped" for a program
    /// that was stopped while it waited).
    fn kit(&mut self, kit: &str, function: &str, _args: &[Value]) -> Result<Value, String> {
        Err(alloc::format!("`{}` is one of the `{}` sub-language's words, and what's running this program has no {} to do it with", function, kit, kit))
    }
    /// A canvas of an app's window is about to be drawn: so wide and tall, in dots. Until
    /// `canvas_done`, what the `graphics` words draw goes on it and nowhere else. The
    /// answer is its number among the pictures of this description of the window (which
    /// `ui::Widget::Canvas` then names). `Err`: why not, which stops the program.
    fn canvas(&mut self, _wide: u32, _tall: u32) -> Result<u32, String> {
        Err(String::from("this program draws on a canvas in a window, and what's running it has no window to show it in"))
    }
    fn canvas_done(&mut self) {}
    /// An app's window, as it is now: its title, the size it asks for, what's in it. The
    /// answer is the next thing the person does to it (the program waits for it here).
    /// `Err`: why there's no window, which stops the program with those words ("stopped",
    /// if it was stopped while it waited).
    /// Whether an app's state is kept as the person uses it, and is there again when the
    /// app is opened (`Machine::app_loop`): so where apps are really used. A host that says
    /// yes answers `window` with `Event::Settled` a moment after it's told the state
    /// `state_waits`, and has the `store` sub-language's files.
    fn keeps_state(&mut self) -> bool {
        false
    }

    /// The person has done something, and what the app remembers isn't kept yet: once two
    /// seconds have passed with nothing more done, `window` is to answer `Event::Settled`.
    /// (Told again at each thing done: the two seconds start again.)
    fn state_waits(&mut self) {}

    fn window(&mut self, _title: &str, _size: (u32, u32), _inside: &[super::ui::Widget]) -> Result<super::ui::Event, String> {
        Err(String::from("this program is an app, and what's running it has no window to show it in"))
    }
    /// `ask(question)`: what the person typed in answer. `Err`: why there's no answer,
    /// which stops the program with those words ("stopped", if it was stopped while it
    /// waited).
    fn ask(&mut self, _question: &str) -> Result<String, String> {
        Err(String::from("the program asked something, and there's nobody here to answer"))
    }
    /// A number at random for `random(...)`. None: the interpreter's own, which are the
    /// same every time a program is run (so tests come out the same).
    fn random(&mut self) -> Option<u64> {
        None
    }
    /// One of the words that may have to wait (`wait`, `next_frame`, a note when the line
    /// of notes is full), while the program has several tasks going: asked for by one of
    /// them (`task`: a number of its own), which mustn't hold the others up. `Ok(None)`:
    /// not yet; the task is asked again (`again`: true) after the others have had their
    /// turn, and this is told when none of them can go on (`idle`). A host that knows
    /// nothing of tasks does the waiting here, as `kit` does, and the tasks still take
    /// turns: they only can't wait at the same time.
    fn kit_soon(&mut self, _task: u32, _again: bool, kit: &str, function: &str, args: &[Value]) -> Result<Option<Value>, String> {
        self.kit(kit, function, args).map(Some)
    }
    /// `ask`, likewise, for one task of several.
    fn ask_soon(&mut self, _task: u32, _again: bool, question: &str) -> Result<Option<String>, String> {
        self.ask(question).map(Some)
    }
    /// Every task is waiting for something: wait here until one of them might go on (the
    /// next frame, say). False stops the program.
    fn idle(&mut self) -> bool {
        true
    }
    /// Told when a piece of work was shared out over the processor's cores: how many
    /// things there were to work on, and how many cores. (Nothing depends on it; it's for
    /// whoever wants to know.)
    fn shared(&mut self, _things: usize, _cores: usize) {}
    /// An app's window has a canvas that fills it: how much room there is for it now, in
    /// dots across and down. (When that changes, whoever runs the program answers
    /// `Host::window` with `Event::Sized`, and the window is described again.)
    fn canvas_room(&mut self) -> (u32, u32) {
        (480, 320)
    }
    /// A text put where Copy puts things on this computer (`copy`), and the text that's
    /// there now (`copied`: nothing, where there's no such place or it holds no text).
    fn copy(&mut self, _words: &str) {}
    fn copied(&mut self) -> String {
        String::new()
    }
    /// A program made to be stepped through (`compile_for`) has come to a line, which it
    /// hasn't done yet. Whoever runs it may keep it here as long as it likes, and look at
    /// what's in sight (`Line::values`) and how it got here (`Line::calls`). `Err`: why it
    /// goes no further, which stops the program with those words ("stopped").
    fn line(&mut self, _at: &Line) -> Result<(), String> {
        Ok(())
    }
}

/// Where a program that's stepped through is: the line it's come to (with its file, as
/// `Stopped`'s is told apart by `file_of`), which of the program's tasks is there, and how
/// many calls deep (1: in `main`, or in an app's own lines).
pub struct Line<'a> {
    pub line: u32,
    pub task: u32,
    pub depth: u32,
    seen: &'a dyn Fn(u32) -> Vec<(String, String)>,
    going: &'a dyn Fn(u32) -> bool,
}

impl Line<'_> {
    /// The names in sight here with what each holds now, written as `show` would (a long
    /// list or text cut short): those of the function it's in.
    pub fn values(&self) -> Vec<(String, String)> {
        (self.seen)(0)
    }

    /// How it got here: each function it's in and the line it's at there, the innermost
    /// first (ending with `main`, or the app's part).
    pub fn calls(&self) -> Vec<(String, u32)> {
        (self.seen)(1).into_iter().map(|(name, line)| (name, line.parse().unwrap_or(0))).collect()
    }

    /// The names in sight in the function `up` calls out from here (1: whoever called
    /// this one), with what each holds.
    pub fn values_of(&self, up: u32) -> Vec<(String, String)> {
        (self.seen)(2 + up)
    }

    /// Whether that one of the program's tasks is still going (not done yet).
    pub fn going(&self, task: u32) -> bool {
        (self.going)(task)
    }
}

/// The most letters a value is written in for someone looking at a stopped program.
const SEEN_LONG: usize = 200;

/// The names in sight at `line` in a chunk whose frame begins at `base`, with what each
/// holds.
fn in_sight(code: &Code, chunk: &Chunk, stack: &[Value], base: usize, line: u32) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for n in &chunk.names {
        // (One made on this very line isn't made yet.)
        let here = n.to == u32::MAX || (n.from < line && line <= n.to);
        let Some(v) = stack.get(base + n.slot as usize).filter(|_| here) else { continue };
        let mut words = String::new();
        text_in(code, v, true, 0, SEEN_LONG, &mut words);
        out.push((n.name.clone(), words));
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// How many calls may be inside each other (a function that calls itself for ever is
    /// stopped here). Each takes memory for its frame and none of the interpreter's own
    /// stack.
    pub depth: u32,
    /// How many steps (loop rounds and calls) between asking the host whether to carry on.
    pub ask_every: u32,
    /// Work that only works values out may be shared over the processor's cores.
    pub share: bool,
    /// Machine code made for the program (`native.rs`) is used where there is some.
    pub native: bool,
    /// Each time machine code comes back, the room past its frames is looked at: every
    /// place there has to hold nothing (`Stack`), and the program stops if one doesn't. For
    /// tests (the Terminal's `selftest`; `SURE` for a tool's every program).
    pub sure: bool,
    /// How many steps (loop rounds and calls) an app that was opened as it was last used
    /// may take in one go before the person has done anything in it. Past this it's
    /// stopped, and what it remembered is set aside (`Machine::app_loop`): an app must
    /// never be left unable to open by what was kept of it. (0: no such limit.)
    pub trial: u64,
}

/// The usual `Limits::trial`: far more than any app takes to describe its window (the
/// largest of Theos's own takes a few thousand), and a second or two of machine code.
pub const TRIAL: u64 = 200_000_000;

impl Default for Limits {
    fn default() -> Limits {
        Limits { depth: 10_000, ask_every: 20_000, share: true, native: true, sure: false, trial: TRIAL }
    }
}

/// The same as `Limits::sure` for every program run from now on, whatever its limits: a
/// test tool sets it (`BRAVO_SURE=1`) to have all it runs made sure of.
pub static SURE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Why and where a program stopped before its end.
#[derive(Clone, Debug, PartialEq)]
pub struct Stopped {
    pub line: u32,
    pub message: String,
    /// The file the line is in, if that's one the program uses and not the program itself.
    pub file: Option<String>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    Whole(i64),
    Text(Counted<String>),
}

/// A value: sixteen bytes, whatever it is. (Laid out in a way that's written down, a byte
/// that says which it is and then what it holds, because machine code made from a program
/// reads and writes these directly: `native.rs`.)
#[derive(Clone)]
#[repr(u8)]
pub enum Value {
    Whole(i64),
    Number(f64),
    Truth(bool),
    Text(Counted<String>),
    List(Counted<Items>),
    Table(Counted<Entries>),
    /// Which record, and its fields in order.
    Record(u32, Row<Value>),
    /// Which choice, which of its cases, and what the case holds (if it holds anything).
    Case(u16, u16, Option<Row<Value>>),
    /// A `maybe` without a value (and what a function that gives nothing back gives).
    Nothing,
    /// A colour (the `graphics` sub-language's), as red, green and blue in 24 bits.
    Colour(u32),
    /// A list of bytes (`list of byte`), a byte each: its items are read as whole numbers,
    /// and only those from 0 to 255 can be put in. And lists of 16- and 32-bit numbers
    /// likewise (`list of int16`, `list of int32`), two and four bytes each.
    Bytes(Counted<Bytes>),
    Int16s(Counted<Int16s>),
    Int32s(Counted<Int32s>),
}

const _: () = assert!(core::mem::size_of::<Value>() <= 16);

/// A list of numbers of a size' items (`Bytes`, `Int16s`, `Int32s`), each as many bytes as
/// its kind takes.
#[derive(Clone, Default)]
#[repr(transparent)]
pub struct Packed<T>(pub Vec<T>);
pub type Bytes = Packed<u8>;
pub type Int16s = Packed<i16>;
pub type Int32s = Packed<i32>;

impl<T> core::ops::Deref for Packed<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.0
    }
}
impl<T> core::ops::DerefMut for Packed<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        &mut self.0
    }
}

/// A number of a size, as such a list holds it: what one is, in words, and the least and
/// most it can be; it as a whole number, and back (one that fits).
pub(super) trait Size: Copy + Ord + Default + 'static {
    const SAID: &'static str;
    const LIST: &'static str;
    const LEAST: i64;
    const MOST: i64;
    fn whole(self) -> i64;
    fn of(w: i64) -> Self;
    fn value(list: Counted<Packed<Self>>) -> Value;
}

impl Size for u8 {
    const SAID: &'static str = "a byte is a whole number from 0 to 255";
    const LIST: &'static str = "a list of bytes";
    const LEAST: i64 = 0;
    const MOST: i64 = 255;
    fn whole(self) -> i64 {
        self as i64
    }
    fn of(w: i64) -> u8 {
        w as u8
    }
    fn value(list: Counted<Bytes>) -> Value {
        Value::Bytes(list)
    }
}

impl Size for i16 {
    const SAID: &'static str = "an int16 is a whole number from -32768 to 32767";
    const LIST: &'static str = "a list of int16";
    const LEAST: i64 = i16::MIN as i64;
    const MOST: i64 = i16::MAX as i64;
    fn whole(self) -> i64 {
        self as i64
    }
    fn of(w: i64) -> i16 {
        w as i16
    }
    fn value(list: Counted<Int16s>) -> Value {
        Value::Int16s(list)
    }
}

impl Size for i32 {
    const SAID: &'static str = "an int32 is a whole number from -2147483648 to 2147483647";
    const LIST: &'static str = "a list of int32";
    const LEAST: i64 = i32::MIN as i64;
    const MOST: i64 = i32::MAX as i64;
    fn whole(self) -> i64 {
        self as i64
    }
    fn of(w: i64) -> i32 {
        w as i32
    }
    fn value(list: Counted<Int32s>) -> Value {
        Value::Int32s(list)
    }
}

/// A whole number to go in a list of numbers of a size: one that fits, or the program is
/// stopped ("a byte is a whole number from 0 to 255, and 300 was to be put in a list of
/// bytes").
pub(super) fn fit<T: Size>(v: &Value, line: u32) -> Res<T> {
    match v {
        Value::Whole(b) if (T::LEAST..=T::MOST).contains(b) => Ok(T::of(*b)),
        Value::Whole(b) => stop(line, format!("{}, and {} was to be put in {}", T::SAID, b, T::LIST)),
        _ => broken(),
    }
}

/// A list of whole numbers made a list of numbers of a size (each checked), and back.
pub(super) fn to_packed<T: Size>(v: Value, line: u32) -> Res<Value> {
    match v {
        Value::List(items) => {
            let mut out: Vec<T> = Vec::with_capacity(items.len());
            for (k, item) in items.iter().enumerate() {
                match item {
                    Value::Whole(b) if (T::LEAST..=T::MOST).contains(b) => out.push(T::of(*b)),
                    Value::Whole(b) => return stop(line, format!("{}, and item {} is {}", T::SAID, k + 1, b)),
                    _ => return broken(),
                }
            }
            Ok(T::value(Counted::new(Packed(out))))
        }
        // (Already one: as it is.)
        v => Ok(v),
    }
}

fn wholes<T: Size>(b: &[T]) -> Counted<Items> {
    Counted::new(Items(b.iter().map(|x| Value::Whole(x.whole())).collect()))
}

/// A list of numbers of a size made a list of whole numbers.
pub(super) fn from_bytes(v: Value) -> Value {
    match v {
        Value::Bytes(b) => Value::List(wholes(&b)),
        Value::Int16s(b) => Value::List(wholes(&b)),
        Value::Int32s(b) => Value::List(wholes(&b)),
        v => v,
    }
}

/// A list's items as values, to go through (a list of numbers of a size' made so for the
/// purpose).
fn listed(v: Value) -> Option<Counted<Items>> {
    match v {
        Value::List(items) => Some(items),
        Value::Bytes(b) => Some(wholes(&b)),
        Value::Int16s(b) => Some(wholes(&b)),
        Value::Int32s(b) => Some(wholes(&b)),
        _ => None,
    }
}

/// How many items a list of numbers of a size has, whichever kind (None: it isn't one).
fn packed_len(v: &Value) -> Option<usize> {
    match v {
        Value::Bytes(b) => Some(b.len()),
        Value::Int16s(b) => Some(b.len()),
        Value::Int32s(b) => Some(b.len()),
        _ => None,
    }
}

/// A list's items. (A record's fields and what a case holds are never more or fewer, and are
/// held in one piece: `share::Row`.)
#[derive(Clone, Default)]
#[repr(transparent)]
pub struct Items(pub Vec<Value>);

/// A table's keys and their values, in the keys' order.
#[derive(Clone, Default)]
pub struct Entries(pub BTreeMap<Key, Value>);

impl core::ops::Deref for Items {
    type Target = Vec<Value>;
    fn deref(&self) -> &Vec<Value> {
        &self.0
    }
}
impl core::ops::DerefMut for Items {
    fn deref_mut(&mut self) -> &mut Vec<Value> {
        &mut self.0
    }
}
impl core::ops::Deref for Entries {
    type Target = BTreeMap<Key, Value>;
    fn deref(&self) -> &BTreeMap<Key, Value> {
        &self.0
    }
}
impl core::ops::DerefMut for Entries {
    fn deref_mut(&mut self) -> &mut BTreeMap<Key, Value> {
        &mut self.0
    }
}

impl super::share::Holds for Value {
    #[inline]
    fn row(self) -> Result<Row<Value>, Value> {
        match self {
            Value::Record(_, row) | Value::Case(_, _, Some(row)) => Ok(row),
            other => Err(other),
        }
    }
}

impl Value {
    /// Does it hold other values?
    fn holds(&self) -> bool {
        matches!(self, Value::List(_) | Value::Table(_) | Value::Record(..) | Value::Case(_, _, Some(_)))
    }
}

/// For Rust that asks one of the kernel's parts and takes its answer as it is
/// (`parts::ask_values`): what a value holds, read where it lies or taken out of it, with
/// nothing made again on the way. (The kernel's file systems use these; the apps and the
/// tools that also build this file needn't.)
#[allow(dead_code)]
impl Value {
    /// A list of bytes made of these (handed over, not copied).
    pub fn of_bytes(b: Vec<u8>) -> Value {
        Value::Bytes(Counted::new(Packed(b)))
    }

    /// A list made of these values.
    pub fn of_items(items: Vec<Value>) -> Value {
        Value::List(Counted::new(Items(items)))
    }

    /// Everything this value holds made its alone: whatever something else holds too is
    /// copied (a text or a list the program keeps for itself, as one written out in full
    /// is, or something it was handed). For a value about to leave the lock its program
    /// runs under: what Rust holds afterwards shares no count with the program, so nothing
    /// done with it later can meet the program at work on another core. A value made new
    /// by the call, as nearly all of an answer is, is only looked at. False: it holds
    /// values deeper inside each other than any answer should (nothing more is said of it).
    pub fn own(&mut self, deep: u32) -> bool {
        if deep > 200 {
            return false;
        }
        match self {
            Value::Text(t) => {
                if !Counted::alone(t) {
                    *t = Counted::new((**t).clone());
                }
            }
            Value::Bytes(b) => {
                if !Counted::alone(b) {
                    *b = Counted::new((**b).clone());
                }
            }
            Value::Int16s(b) => {
                if !Counted::alone(b) {
                    *b = Counted::new((**b).clone());
                }
            }
            Value::Int32s(b) => {
                if !Counted::alone(b) {
                    *b = Counted::new((**b).clone());
                }
            }
            Value::List(_) | Value::Record(..) | Value::Case(_, _, Some(_)) => {
                // (A copy of its own first, if it's held elsewhere too; then what it holds:
                // whole numbers and the like hold nothing, and aren't gone into.)
                let inside = match self {
                    Value::List(items) => Counted::make_mut(items).as_mut_slice(),
                    Value::Record(_, row) | Value::Case(_, _, Some(row)) => Row::make_mut(row),
                    _ => &mut [],
                };
                for v in inside {
                    if !matches!(v, Value::Whole(_) | Value::Number(_) | Value::Truth(_) | Value::Nothing | Value::Colour(_)) && !v.own(deep + 1) {
                        return false;
                    }
                }
            }
            Value::Table(entries) => {
                return Counted::make_mut(entries).values_mut().all(|v| v.own(deep + 1));
            }
            Value::Whole(_) | Value::Number(_) | Value::Truth(_) | Value::Nothing | Value::Colour(_) | Value::Case(_, _, None) => {}
        }
        true
    }

    /// A whole number's value (0 for anything else).
    pub fn whole(&self) -> i64 {
        if let Value::Whole(w) = self { *w } else { 0 }
    }

    /// Whether it's true (false for anything else).
    pub fn truth(&self) -> bool {
        matches!(self, Value::Truth(true))
    }

    /// A list's items, a record's fields or what a case holds (none for anything else).
    pub fn items(&self) -> &[Value] {
        match self {
            Value::List(items) => items.as_slice(),
            Value::Record(_, row) | Value::Case(_, _, Some(row)) => row,
            _ => &[],
        }
    }

    /// The `n`th of them, counted from 0.
    pub fn field(&self, n: usize) -> Option<&Value> {
        self.items().get(n)
    }

    /// A text's words ("" for anything else).
    pub fn text(&self) -> &str {
        if let Value::Text(t) = self { t.as_str() } else { "" }
    }

    /// A list of bytes' bytes (none for anything else).
    pub fn bytes(&self) -> &[u8] {
        if let Value::Bytes(b) = self { b.as_slice() } else { &[] }
    }

    /// A list's items or a record's fields, taken out of it: not copied if nothing else
    /// holds them (none for anything else).
    pub fn into_items(self) -> Vec<Value> {
        match self {
            Value::Record(_, row) | Value::Case(_, _, Some(row)) => Row::into_vec(row),
            Value::List(items) => {
                if Counted::alone(&items) {
                    Counted::into_inner(items).map_or(Vec::new(), |mut i| core::mem::take(&mut i.0))
                } else {
                    items.0.clone()
                }
            }
            _ => Vec::new(),
        }
    }

    /// A text's words, taken out of it: not copied if nothing else holds the text.
    pub fn into_text(self) -> String {
        match self {
            Value::Text(t) => {
                if Counted::alone(&t) {
                    Counted::into_inner(t).unwrap_or_default()
                } else {
                    String::from(t.as_str())
                }
            }
            _ => String::new(),
        }
    }

    /// A list of bytes' bytes, taken out of it likewise.
    pub fn into_bytes(self) -> Vec<u8> {
        match self {
            Value::Bytes(b) => {
                if Counted::alone(&b) {
                    Counted::into_inner(b).map_or(Vec::new(), |p| p.0)
                } else {
                    b.0.clone()
                }
            }
            _ => Vec::new(),
        }
    }
}

/// Values can be inside each other as deeply as a program likes (a tree's branches hold
/// branches): throwing one away mustn't go as deep as it does, or a deep enough one would
/// run the interpreter out of stack. What's inside goes on a pile and is thrown away from
/// there.
fn take_apart(mut pile: Vec<Value>) {
    while let Some(v) = pile.pop() {
        match v {
            Value::List(rc) => {
                if let Some(mut items) = Counted::into_inner(rc) {
                    pile.append(&mut items.0);
                }
            }
            Value::Record(_, row) | Value::Case(_, _, Some(row)) => Row::onto(row, &mut pile),
            Value::Table(rc) => {
                if let Some(mut entries) = Counted::into_inner(rc) {
                    pile.extend(core::mem::take(&mut entries.0).into_values());
                }
            }
            _ => {}
        }
    }
}

impl Drop for Items {
    fn drop(&mut self) {
        // (Nothing counted in it, as in a list of numbers: nothing to let go of item by
        // item, so the items go with the list's memory, not looked at one at a time.)
        if self.0.iter().all(|v| matches!(v, Value::Whole(_) | Value::Number(_) | Value::Truth(_) | Value::Nothing | Value::Colour(_) | Value::Case(_, _, None))) {
            // SAFETY: none of these holds anything: letting each go would do nothing.
            unsafe { self.0.set_len(0) };
        } else if self.0.iter().any(Value::holds) {
            take_apart(core::mem::take(&mut self.0));
        }
    }
}

impl Drop for Entries {
    fn drop(&mut self) {
        if self.0.values().any(Value::holds) {
            take_apart(core::mem::take(&mut self.0).into_values().collect());
        }
    }
}

pub(super) enum Halt {
    /// (Boxed: a stop is rare, and every step of the interpreter carries room for one.)
    Stop(alloc::boxed::Box<Stopped>),
    /// A function's `fail` (what it said, and the line), on its way up to a `try ... else`.
    Fail(Counted<String>, u32),
    /// A core's machine has done its share for now (only ever said at a loop's round or
    /// a call, where the task can be put down).
    Pause,
}

/// A step from a variable to something inside it.
enum Step {
    Field(u32),
    Item(i64, u32),
    Entry(Key),
}

pub(super) type Res<T> = Result<T, Halt>;

/// Stop the program. (A line of 0 becomes the line of the statement being carried out.)
pub(super) fn stop<T>(line: u32, message: impl Into<String>) -> Res<T> {
    Err(Halt::Stop(alloc::boxed::Box::new(Stopped { line, message: message.into(), file: None })))
}

/// Why an app is stopped that was opened as it was last used and has taken more steps in one
/// go than `Limits::trial` allows, with nothing done in it yet.
const TRIAL_OVER: &str = "this went on far longer than an app takes, with nothing done in it yet";
/// Said after why an app stopped, when what it remembered was set aside for it.
const SET_ASIDE: &str = " (It had just been opened as it was last used, with nothing done in it yet: what it remembered has been set aside, and it starts as it's written the next time.)";

/// (The checker lets nothing through that gets here.)
pub(super) fn broken<T>() -> Res<T> {
    stop(0, "Bravo itself went wrong here (the checker let through something it shouldn't have)")
}

/// The program has made this much since the host was last asked: time to ask again.
const ASK_ROOM: usize = 64 * 1024;
/// What a value takes in a list; what a list or a text takes besides what's in it; what a
/// table's entry takes (near enough).
pub(super) const VALUE: usize = core::mem::size_of::<Value>();
pub(super) const HEAD: usize = 48;
const ENTRY: usize = 64;
/// How deep into a value showing it goes, and how long what's shown of a list, table or
/// record gets, before the rest is `...`.
const SHOWN_DEEP: u32 = 12;
const SHOWN_LONG: usize = 64 * 1024;

const TOO_BIG: &str = "a whole number went past what it can hold (about nine million million million)";

/// Keeps count of what the program makes, and asks the host whether there's room for it.
pub(super) struct Room<'a> {
    pub(super) host: &'a mut dyn Host,
    made: usize,
}

impl Room<'_> {
    /// The program is about to make this much.
    #[inline]
    pub(super) fn takes(&mut self, bytes: usize) -> Res<()> {
        self.made = self.made.saturating_add(bytes);
        if self.made >= ASK_ROOM {
            self.ask()
        } else {
            Ok(())
        }
    }
    #[cold]
    fn ask(&mut self) -> Res<()> {
        let bytes = core::mem::take(&mut self.made);
        if self.host.room(bytes) {
            Ok(())
        } else {
            stop(0, "there's no memory left for what the program is making")
        }
    }
}

/// A function being carried out: which chunk of instructions, the one it's at (brought up
/// to date when it calls, waits or gives way), where its frame begins in the stack, and the
/// place in its caller's frame its answer goes.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub(super) chunk: u32,
    pub(super) pc: u32,
    pub(super) base: u32,
    pub(super) dst: u32,
}

/// A `try` that's waiting to see whether what it tries fails: how things stood when it
/// began (how many frames, how many things out of their places, how many places found for
/// a call not yet made), the instruction a failure goes to, and the place for what it said.
struct Handler {
    frames: u32,
    to: u32,
    slot: u32,
    outs: u32,
    found: u32,
}

/// Something out of its place for a while, which goes back whatever happens: what was
/// handed to a function to be changed, or the item a `for each change` is on.
struct Out {
    /// How many frames there were when it was taken out (it's the newest one's).
    frames: u32,
    /// Where it is meanwhile, and the variable it's from (both places in the stack), with
    /// the steps from the variable to its own place.
    at: usize,
    root: usize,
    steps: Vec<Step>,
    /// It's out now. (A loop's isn't, between one item and the next.)
    out: bool,
    /// A loop's (`for each change`). How it stands is in the frame, from this place on:
    /// how many items it has taken out, whether one is out now, how many the list had.
    looped: bool,
    state: usize,
}

/// One of the things a program is doing at once: its own stack and frames, so it can be
/// put down where it is and picked up again. (A program that never says `together` is one
/// task.)
#[derive(Default)]
pub(super) struct Task {
    pub(super) id: u32,
    /// Every running function's places, one frame after another. (The running task's are
    /// in `Machine::stack` meanwhile.)
    pub(super) stack: Stack,
    pub(super) frames: Vec<Frame>,
    handlers: Vec<Handler>,
    outs: Vec<Out>,
    /// Places found for a call whose other arguments are still being worked out.
    found: Vec<(usize, Vec<Step>)>,
    /// Who started it (0: nobody), and where in that one's stack its answer goes.
    pub(super) parent: u32,
    pub(super) into: usize,
    /// How many it has started that aren't done, and whether it's waiting for them.
    pub(super) children: u32,
    joining: bool,
    /// It's waiting for something it has already asked whoever runs the program for.
    again: bool,
}

/// How a task's turn ended.
enum Turn {
    /// Its first function gave this back: it's done.
    Done(Value),
    /// It came to a word that waits, and the wait is over (or wasn't needed): the others
    /// have their turn before it goes on.
    Waited,
    /// It's waiting for something that hasn't come.
    Parked,
    /// It's waiting for the tasks it started.
    Joining,
    /// It has done its share for now (a core's machine, given so much to do: `pause_at`).
    Paused,
}

/// The most tasks a program can have going at once, and the most places one task's stack
/// can have (calls inside calls with many names each: sixteen bytes a place).
const TASKS_MOST: usize = 1000;
const STACK_MOST: usize = 4_000_000;

/// The most calls machine code makes before the interpreter is told of them (it's told
/// whenever machine code goes back to it; past this many, machine code goes back for
/// that), and the places kept spare at the end of the stack for the frames of such calls
/// when machine code is gone into.
const CALLS_MOST: usize = 256;
/// The most places of a stack kept from one call to the next (`Kept`): a megabyte's.
const KEEP_MOST: usize = 65_536;
const SPARE: usize = 512;

pub(super) struct Machine<'a> {
    pub(super) code: &'a Code,
    pub(super) room: Room<'a>,
    /// The running task's stack: every running function's places, a frame after another.
    pub(super) stack: Stack,
    /// The running task (its stack apart, above), and the others in the order they'll have
    /// their turns.
    pub(super) now: Task,
    pub(super) queue: VecDeque<Task>,
    /// How many tasks aren't waiting for tasks of their own, and the number the next one
    /// started gets.
    pub(super) awake: u32,
    next_id: u32,
    pub(super) constants: Vec<Value>,
    pub(super) limits: Limits,
    steps: u32,
    /// Where machine code notes the calls it makes (`native::Called`), and: the next
    /// instruction is one machine code handed back, to be carried out here whatever (not
    /// a way back into machine code).
    calls: Vec<super::native::Called>,
    plain: bool,
    /// The memory machine code has let go of and may have again (`native::Stock`).
    stock: super::native::Stock,
    /// What stopped a tree that machine code had this machine work out (`helped`): machine
    /// code hands the instruction back, and the interpreter stops with this there, the
    /// tree not worked out a second time.
    handed: Option<Halt>,
    /// (A build that watches: what the maker of machine code goes by, for each chunk.)
    #[cfg(feature = "watched")]
    believed: BTreeMap<usize, super::native::Believed>,
    /// How many steps it has done in all (how a core's share of work is measured), and
    /// the count at which it puts its task down for now (0: never).
    pub(super) worked: u64,
    pub(super) pause_at: u64,
    /// An app that was opened as it was last used, with nothing done in it yet by the
    /// person: the count of steps at which what it's doing now began (`app_loop`). What
    /// takes more than `Limits::trial` from there is stopped.
    trial_from: Option<u64>,
    /// It may share work out over the cores (a core that's doing a share of it may not),
    /// and has marked the program's own values for the other cores to read.
    pub(super) shares: bool,
    pub(super) shown: bool,
    /// For `random(...)` when the host has no numbers at random of its own.
    chance: u64,
    /// The steps to the place last put into, kept so the next needn't ask for memory.
    scratch: Vec<Step>,
    /// An app's window being described: what's on the screen so far, in the column or row
    /// being filled (and those round it, waiting), what each numbered thing calls for, and
    /// how many things there are.
    building: Vec<Vec<Widget>>,
    actions: Vec<Action>,
    things: u32,
    /// The canvases being drawn (one in another can't be, but a list is no harder): how
    /// wide and tall each is, and its number among the description's pictures.
    canvases: Vec<(u32, u32, u32)>,
    /// What the canvas being drawn wants to know of the pointer held down and let go
    /// (said just before its end).
    held: super::ui::Held,
}

/// What something on the screen calls for when the person uses it.
enum Action {
    /// What a button does (which of `App::does`), and the description's own places as they
    /// were when it came to the button.
    Press(u32, Vec<Value>),
    /// The state's place a field's text or a tick's truth goes into (or the number of what
    /// was picked from a list).
    Set(u32),
    /// What a press on a canvas does: as a button, and the first of the two places where
    /// it was pressed goes.
    PressAt(u32, Vec<Value>, u32),
    /// The state's place a slider's number goes into: whether it's a whole number's, and
    /// the least and the most it can be.
    Slide(u32, bool, f64, f64),
    /// What a key does: as a button, and the place the key's name goes (or, for opening
    /// the app at one of its things, the thing's place).
    Key(u32, Vec<Value>, u32),
}

/// The most things a window can have in it.
const THINGS_MOST: u32 = 5000;

/// Run a program from its `main`.
pub fn run(code: &Code, host: &mut dyn Host, limits: Limits) -> Result<(), Stopped> {
    if code.main.is_none() && code.app.is_none() {
        return Err(Stopped { line: 0, message: String::from("the program has no `function main()` to start at"), file: None });
    }
    // (One made to be stepped through goes a line at a time, here and nowhere else.)
    let limits = if code.stepping { Limits { native: false, share: false, ..limits } } else { limits };
    let mut m = Machine::new(code, host, limits);
    m.shares = limits.share;
    let mut done = Ok(Value::Nothing);
    for (line, c) in &code.constants {
        match m.eval(c, 0) {
            Ok(v) => m.constants.push(v),
            Err(e) => {
                done = Err(at_line(e, *line));
                break;
            }
        }
    }
    if done.is_ok() {
        done = match (&code.app, code.main) {
            (Some(app), _) => m.app(app).map(|_| Value::Nothing),
            (None, Some((main, _))) => m.go(main as u32),
            (None, None) => Ok(Value::Nothing),
        };
    }
    // (Where it stopped, as a file and a line in it.)
    let placed = |mut s: Stopped| {
        let file = super::file_of(s.line);
        if file > 0 {
            s.file = code.files.get(file).map(|f| format!("{}.bravo", f));
        }
        s.line = super::line_of(s.line);
        s
    };
    match done {
        Ok(_) => Ok(()),
        Err(Halt::Stop(s)) => Err(placed(*s)),
        Err(Halt::Fail(why, line)) => Err(placed(Stopped { line, message: format!("the program failed: {}", why), file: None })),
        // (Only a core's machine is told to pause, and it isn't run from here.)
        Err(Halt::Pause) => Err(Stopped { line: 0, message: String::from("Bravo itself went wrong here (a task was put down where none is)"), file: None }),
    }
}

/// One of a program's functions, called by its name with what it's given (as many values
/// as it takes, of its types): what it gives back. For a part of Theos written in Bravo,
/// which isn't run from a `main` but called as Rust calls a function (the kernel's EDID
/// reader: `src/parts`). The `let`s outside the functions are worked out first. A function
/// handed something to change can't be called so (there's nowhere to hand it back to).
pub fn call(code: &Code, name: &str, args: Vec<Value>, host: &mut dyn Host, limits: Limits) -> Result<Value, Stopped> {
    call_keeping(code, name, args, host, limits, &mut Kept::default())
}

/// What's kept from one call of a program's functions to the next (`call_keeping`): the
/// `let`s outside the functions (and the lists the program has written out in full),
/// worked out once; and the room its functions' places and machine code's calls took,
/// to be used again rather than asked for each time.
#[derive(Default)]
pub struct Kept {
    constants: Vec<Value>,
    ready: bool,
    stack: Stack,
    calls: Vec<super::native::Called>,
    frames: Vec<Frame>,
    /// The program's functions in the order of their names, once it has been called
    /// before (`find`).
    names: Vec<u32>,
}

impl Kept {
    /// Which of the program's functions has this name. A part of Theos is asked for by name
    /// thousands of times a second and has hundreds of functions, so from its second call
    /// on they're kept in the order of their names and the name is looked for among them
    /// by halves (eight looks for the PDF reader's 231, where it was 231). What's found is
    /// looked at before it's believed: an order that isn't this program's finds nothing,
    /// and is made again.
    fn find(&mut self, code: &Code, name: &str) -> Option<usize> {
        let named = |k: u32| code.functions.get(k as usize).map_or("", |f| f.name.as_str());
        if self.names.len() == code.functions.len() {
            let at = self.names.partition_point(|&k| named(k) < name);
            if let Some(&k) = self.names.get(at) {
                if (k as usize) < code.functions.len() && named(k) == name {
                    return Some(k as usize);
                }
            }
        }
        let k = code.functions.iter().position(|f| f.name == name)?;
        if self.ready {
            let mut order: Vec<u32> = (0..code.functions.len() as u32).collect();
            order.sort_by(|&a, &b| named(a).cmp(named(b)).then(a.cmp(&b)));
            self.names = order;
        }
        Some(k)
    }
}

/// The same, with what `kept` keeps kept for the calls after: for a part of Theos that's
/// called again and again.
pub fn call_keeping(code: &Code, name: &str, args: Vec<Value>, host: &mut dyn Host, limits: Limits, kept: &mut Kept) -> Result<Value, Stopped> {
    called(code, name, args, host, limits, kept, false).0
}

/// The same for a function handed things to change (`change` parameters, by Rust's values
/// in their places among `args`): what it gives back, and what each of those holds when it's
/// done, in order. They're handed over as a call in Bravo hands them: held below the frame
/// meanwhile, and put back there when it gives back; where it stops or fails instead, put back
/// from where they'd got to (as a failure caught there would have them), and handed back
/// with the reason it stopped. (Nothing called: none, with the reason.)
pub fn call_changing(code: &Code, name: &str, args: Vec<Value>, host: &mut dyn Host, limits: Limits, kept: &mut Kept) -> (Result<Value, Stopped>, Vec<Value>) {
    called(code, name, args, host, limits, kept, true)
}

/// Both of those (`changing`: what's handed to change may be), the function found once.
fn called(code: &Code, name: &str, args: Vec<Value>, host: &mut dyn Host, limits: Limits, kept: &mut Kept, changing: bool) -> (Result<Value, Stopped>, Vec<Value>) {
    let stopped = |message: String| (Err(Stopped { line: 0, message, file: None }), Vec::new());
    let Some(k) = kept.find(code, name) else { return stopped(format!("the program has no function called `{}`", name)) };
    let chunk = &code.chunks[k];
    if !changing && (chunk.params as usize != args.len() || chunk.changes.iter().any(|c| *c)) {
        return stopped(format!("`{}` takes {} values, and nothing to change, to be called this way", name, chunk.params));
    }
    if chunk.params as usize != args.len() {
        return stopped(format!("`{}` takes {} values, to be called this way", name, chunk.params));
    }
    #[cfg(feature = "counted")]
    super::native::asked::heard(code, k, &args, &mut *host);
    let handed: Vec<usize> = if changing { chunk.changes.iter().enumerate().filter(|(_, c)| **c).map(|(k, _)| k).collect() } else { Vec::new() };
    let limits = if code.stepping { Limits { native: false, share: false, ..limits } } else { limits };
    let mut m = Machine::new(code, host, limits);
    m.shares = limits.share;
    let mut done = Ok(Value::Nothing);
    // (The stack and the calls' room as the last call left them, empty.)
    m.stack = core::mem::take(&mut kept.stack);
    m.calls = core::mem::take(&mut kept.calls);
    m.now.frames = core::mem::take(&mut kept.frames);
    if kept.ready {
        m.constants = core::mem::take(&mut kept.constants);
    } else {
        for (line, c) in &code.constants {
            match m.eval(c, 0) {
                Ok(v) => m.constants.push(v),
                Err(e) => {
                    done = Err(at_line(e, *line));
                    break;
                }
            }
        }
    }
    let constants = done.is_ok();
    let hold = m.stack.len();
    let mut changed = Vec::new();
    if done.is_ok() {
        if !handed.is_empty() {
            m.stack.places(hold + handed.len());
        }
        let base = m.stack.len();
        m.stack.places(base + chunk.slots as usize);
        for (place, v) in m.stack[base..].iter_mut().zip(args) {
            *place = v;
        }
        let depth = m.now.frames.len() as u32 + 1;
        for (j, &p) in handed.iter().enumerate() {
            m.now.outs.push(Out { frames: depth, at: base + p, root: hold + j, steps: Vec::new(), out: true, looped: false, state: 0 });
        }
        m.now.frames.push(Frame { chunk: k as u32, pc: 0, base: base as u32, dst: NOWHERE });
        done = m.drive();
        if !handed.is_empty() {
            // (Stopped or failed: whatever is still out goes back, innermost first.)
            while let Some(o) = m.now.outs.pop() {
                if o.at < m.stack.len() && o.root < m.stack.len() {
                    m.put_back(o);
                }
            }
            for j in 0..handed.len() {
                changed.push(m.stack.get_mut(hold + j).map_or(Value::Nothing, |v| core::mem::replace(v, Value::Nothing)));
            }
        }
    }
    // Kept for the next call: the constants, once they're all worked out, and the room
    // (not a stack a deep call made big: that's let go of).
    if constants {
        kept.constants = core::mem::take(&mut m.constants);
        kept.ready = true;
    }
    m.stack.let_go_down_to(0);
    if m.stack.capacity() <= KEEP_MOST {
        kept.stack = core::mem::take(&mut m.stack);
    }
    kept.calls = core::mem::take(&mut m.calls);
    m.now.frames.clear();
    kept.frames = core::mem::take(&mut m.now.frames);
    let placed = |mut s: Stopped| {
        let file = super::file_of(s.line);
        if file > 0 {
            s.file = code.files.get(file).map(|f| format!("{}.bravo", f));
        }
        s.line = super::line_of(s.line);
        s
    };
    let said = match done {
        Ok(v) => Ok(v),
        Err(Halt::Stop(s)) => Err(placed(*s)),
        Err(Halt::Fail(why, line)) => Err(placed(Stopped { line, message: format!("the program failed: {}", why), file: None })),
        Err(Halt::Pause) => Err(Stopped { line: 0, message: String::from("Bravo itself went wrong here (a task was put down where none is)"), file: None }),
    };
    (said, changed)
}

/// Whatever stopped a program without knowing where: it was on this line.
#[cold]
/// What machine code has the interpreter's own code do without being left for it
/// (`native::help`): `what` of instruction `pc` of chunk `k`, in the frame at `frame`. 0:
/// done, and machine code goes on. 1: the interpreter is to carry the instruction out, as
/// it always has (nothing was done; or a tree stopped the program part way, and what
/// stopped it is kept for the interpreter to stop with at that instruction: `handed`).
///
/// # Safety
/// `machine` is the `Machine` whose `run_task` went into this machine code, which touches
/// nothing of it until machine code is back; `frame` is a frame of chunk `k` in its stack's
/// memory (the frame gone in with, or one machine code made after it, every place written),
/// and `ctx` the `Ctx` it went in with.
pub(super) unsafe fn helped(machine: usize, frame: *mut Value, what: u64, k: usize, pc: usize, ctx: &mut super::native::Ctx) -> u64 {
    // SAFETY: as the caller promises.
    let m = unsafe { &mut *(machine as *mut Machine<'_>) };
    // (The program is to stop here already: there was no memory for what this needed, and
    // it's the interpreter that stops it.)
    if m.handed.is_some() {
        return 1;
    }
    let code = m.code;
    let Some(chunk) = code.chunks.get(k) else { return 1 };
    match (what, chunk.ops.get(pc).copied()) {
        // A `try` begun: how things stand is noted, as the interpreter notes it. The calls
        // machine code has made and not come back from are frames the interpreter hasn't
        // been told of yet, and what each was handed to change is out of its place: both
        // are counted as they will be once it has (`Ins::Native`, where they're told).
        (super::native::HELP_TRY, Some(Ins::Try(to, slot))) => {
            let made = ctx.made as usize;
            if made > m.calls.len() {
                return 1;
            }
            // (And the changing loops: those going on now in each of the frames, which
            // machine code may have begun or ended since it was gone into: `opened`.)
            let frames = m.now.frames.len() as u32;
            let known = m.now.outs.iter().rev().take_while(|o| o.looped && o.frames == frames).count();
            let mut outs = m.now.outs.len() - known;
            let mut caller = m.now.frames.last().map_or(k, |f| f.chunk as usize);
            for call in &m.calls[..made] {
                let (f, back) = (call.chunk_pc as u32 as usize, (call.chunk_pc >> 32) as usize);
                let (Some(from), Some(callee)) = (code.chunks.get(caller), code.chunks.get(f)) else { return 1 };
                outs += from.open_at(back.saturating_sub(1)).count() + callee.changes.iter().filter(|c| **c).count();
                caller = f;
            }
            outs += chunk.open_at(pc).count();
            m.now.handlers.push(Handler { frames: (m.now.frames.len() + made) as u32, to, slot, outs: outs as u32, found: m.now.found.len() as u32 });
            0
        }
        (super::native::HELP_TRIED, Some(Ins::Tried)) => {
            m.now.handlers.pop();
            0
        }
        // A tree worked out by `eval`, with this frame as its frame. The frame is in the
        // stack's memory: past its end if machine code made it, so the stack is as long as
        // to hold it while the tree is worked out (nothing in a tree makes the stack longer).
        (super::native::HELP_TREE, Some(ins @ (Ins::Eval(..) | Ins::Do(_)))) | (super::native::HELP_INS, Some(ins)) => {
            // (A question that might be shared out over the cores: the interpreter's if it
            // is; nothing to do if it isn't, as the interpreter finds.)
            if let (super::native::HELP_INS, Ins::Shared(_, list, _)) = (what, ins) {
                let start = m.stack.as_ptr() as usize;
                let Some(offset) = (frame as usize).checked_sub(start) else { return 1 };
                let base = offset / core::mem::size_of::<Value>();
                if list >= chunk.slots || base + chunk.slots as usize > m.stack.capacity() {
                    return 1;
                }
                // SAFETY: a place of the frame, in the stack's memory (written, as below).
                let shared = match unsafe { &*frame.add(list as usize) } {
                    Value::List(items) => m.shares && items.len() >= super::cores::LEAST,
                    _ => false,
                };
                return shared as u64;
            }
            // (A table's next entry: there, or no more.)
            if let (super::native::HELP_INS, Ins::EntryNext(table, _)) = (what, ins) {
                if table + 3 >= chunk.slots {
                    return 1;
                }
                // SAFETY: four places of the frame, each holding a value.
                let places = unsafe { core::slice::from_raw_parts_mut(frame.add(table as usize), 4) };
                return match next_entry(places) {
                    Ok(true) => 0,
                    Ok(false) => super::native::NO_MORE,
                    Err(_) => 1,
                };
            }
            let (tree, dst) = match ins {
                Ins::Eval(tree, dst) if what == super::native::HELP_TREE => (Some(tree), dst),
                Ins::Do(tree) if what == super::native::HELP_TREE => (Some(tree), NOWHERE),
                ref plain if what == super::native::HELP_INS && super::native::plain_one(plain) => (None, NOWHERE),
                _ => return 1,
            };
            let e = match tree {
                Some(tree) => match chunk.exprs.get(tree as usize) {
                    Some(e) => Some(e),
                    None => return 1,
                },
                None => None,
            };
            let start = m.stack.as_ptr() as usize;
            let Some(offset) = (frame as usize).checked_sub(start) else { return 1 };
            if offset % core::mem::size_of::<Value>() != 0 {
                return 1;
            }
            let base = offset / core::mem::size_of::<Value>();
            let (len, end) = (m.stack.len(), base + chunk.slots as usize);
            if end > m.stack.capacity() || (dst != NOWHERE && dst >= chunk.slots) {
                return 1;
            }
            // (What Rust has made for machine code since it was gone into is counted
            // first, as the interpreter would have counted it by now.)
            m.room.made = m.room.made.saturating_add(ctx.bytes as usize);
            ctx.bytes = 0;
            if end > len {
                // SAFETY: within the stack's memory, and every place up to there holds a
                // value (the frames machine code made, one after another from the stack's
                // end: what was put in them, and nothing in the rest).
                unsafe { m.stack.reach(end) };
            }
            let worked = match e {
                Some(e) => m.eval(e, base).map(|v| {
                    if dst != NOWHERE {
                        m.stack[base + dst as usize] = v;
                    }
                }),
                None => m.plain(chunk, base, ins, chunk.lines.get(pc).copied().unwrap_or(0)),
            };
            let done = match worked {
                Ok(()) => 0,
                Err(why) => {
                    m.handed = Some(why);
                    1
                }
            };
            if end > len {
                // SAFETY: as it was; the places past it stay as they are (they're machine
                // code's frames still).
                unsafe { m.stack.reach(len) };
            }
            ctx.budget = ASK_ROOM.saturating_sub(m.room.made) as u64;
            done
        }
        _ => 1,
    }
}

/// More rounds for machine code, which has done those it was given: what it did is counted, and
/// whoever runs the program is asked whether to carry on, as `Machine::round` asks it. Nothing's
/// given where the interpreter would do more than ask (a core's machine that has done its share
/// puts its task down; a trial is over), or if the answer is no: then the program stops at the
/// instruction machine code hands back.
pub(super) fn more_rounds(ctx: &mut super::native::Ctx) {
    if ctx.machine == 0 {
        return;
    }
    // SAFETY: `machine` is the `Machine` that went into this machine code, which touches nothing
    // of it until machine code is back.
    let m = unsafe { &mut *(ctx.machine as *mut Machine<'_>) };
    let done = ctx.given - ctx.left.min(ctx.given);
    let next = m.worked + m.steps as u64 + done + 1;
    if m.pause_at != 0 && next >= m.pause_at || m.trial_from.is_some_and(|from| m.limits.trial != 0 && next - from >= m.limits.trial) {
        return;
    }
    m.steps += done as u32;
    (ctx.left, ctx.given) = (0, 0);
    match m.asked(0, false) {
        Ok(()) => {
            ctx.given = m.limits.ask_every.saturating_sub(m.steps) as u64;
            ctx.left = ctx.given;
        }
        Err(why) => m.handed = Some(why),
    }
}

/// The program is about to make this much more, in machine code, and it's time to ask whether
/// it may (`native::may`): counted and asked as the interpreter does it. If not, the program
/// stops at the instruction machine code hands back.
pub(super) fn more_room(ctx: &mut super::native::Ctx, bytes: u64) -> bool {
    if ctx.machine == 0 {
        return false;
    }
    // SAFETY: as in `more_rounds`.
    let m = unsafe { &mut *(ctx.machine as *mut Machine<'_>) };
    m.room.made = m.room.made.saturating_add(ctx.bytes as usize);
    ctx.bytes = 0;
    m.stock.lend();
    let may = m.room.takes(bytes as usize);
    ctx.budget = ASK_ROOM.saturating_sub(m.room.made) as u64;
    match may {
        Ok(()) => true,
        Err(why) => {
            m.handed = Some(why);
            false
        }
    }
}

/// A table's next entry (`Ins::EntryNext`): the table's place, the last key's, and the two the
/// entry's key and value go to. Whether there is one.
fn next_entry(places: &mut [Value]) -> Res<bool> {
    let [Value::Table(t), last, ..] = &places[..] else { return broken() };
    let next = match last {
        Value::Nothing => t.iter().next(),
        last => {
            let last = key_of(last.clone())?;
            t.range((core::ops::Bound::Excluded(last), core::ops::Bound::Unbounded)).next()
        }
    };
    let Some((k, v)) = next.map(|(k, v)| (of_key(k), v.clone())) else { return Ok(false) };
    places[1] = k.clone();
    places[2] = k;
    places[3] = v;
    Ok(true)
}

/// Is a value of the kind one of a sub-language's words gives, as far as machine code goes
/// by it (a whole number, a number, a truth; a text, a list or a table, each held the way
/// lists are)? Anything else the word may give isn't gone by.
fn answers(gives: super::kit::T, v: &Value) -> bool {
    use super::kit::T;
    match gives {
        T::Whole => matches!(v, Value::Whole(_)),
        T::Number => matches!(v, Value::Number(_)),
        T::Truth => matches!(v, Value::Truth(_)),
        T::Text => matches!(v, Value::Text(_)),
        T::Texts | T::Numbers | T::Wholes | T::Bytes => matches!(v, Value::List(_) | Value::Bytes(_) | Value::Int16s(_) | Value::Int32s(_)),
        T::Tally => matches!(v, Value::Table(_)),
        _ => true,
    }
}

fn at_line(e: Halt, line: u32) -> Halt {
    match e {
        Halt::Stop(mut s) => {
            if s.line == 0 {
                s.line = line;
            }
            Halt::Stop(s)
        }
        Halt::Fail(why, 0) => Halt::Fail(why, line),
        other => other,
    }
}

/// Are two values the same, through and through? (Pairs still to be looked at wait on a
/// pile: values can be deeper than the stack could follow.)
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Whole(x), Value::Whole(y)) => return x == y,
        (Value::Number(x), Value::Number(y)) => return x == y,
        (Value::Truth(x), Value::Truth(y)) => return x == y,
        (Value::Text(x), Value::Text(y)) => return x == y,
        (Value::Nothing, Value::Nothing) => return true,
        (Value::Colour(x), Value::Colour(y)) => return x == y,
        (Value::Case(c, k, None), Value::Case(d, l, None)) => return c == d && k == l,
        _ => {}
    }
    let mut pile: Vec<(&Value, &Value)> = alloc::vec![(a, b)];
    while let Some((a, b)) = pile.pop() {
        match (a, b) {
            (Value::Whole(x), Value::Whole(y)) if x == y => {}
            (Value::Number(x), Value::Number(y)) if x == y => {}
            (Value::Truth(x), Value::Truth(y)) if x == y => {}
            (Value::Text(x), Value::Text(y)) if x == y => {}
            (Value::Nothing, Value::Nothing) => {}
            (Value::Colour(x), Value::Colour(y)) if x == y => {}
            (Value::List(x), Value::List(y)) if x.len() == y.len() => {
                if !Counted::ptr_eq(x, y) {
                    pile.extend(x.iter().zip(y.iter()));
                }
            }
            (Value::Bytes(x), Value::Bytes(y)) if x.0 == y.0 => {}
            (Value::Int16s(x), Value::Int16s(y)) if x.0 == y.0 => {}
            (Value::Int32s(x), Value::Int32s(y)) if x.0 == y.0 => {}
            (Value::Table(x), Value::Table(y)) if x.len() == y.len() => {
                if !Counted::ptr_eq(x, y) {
                    for ((k, p), (l, q)) in x.iter().zip(y.iter()) {
                        if k != l {
                            return false;
                        }
                        pile.push((p, q));
                    }
                }
            }
            (Value::Record(r, x), Value::Record(t, y)) if r == t => {
                if !Row::ptr_eq(x, y) {
                    pile.extend(x.iter().zip(y.iter()));
                }
            }
            (Value::Case(c, k, x), Value::Case(d, l, y)) if c == d && k == l => {
                if let (Some(x), Some(y)) = (x, y) {
                    pile.extend(x.iter().zip(y.iter()));
                }
            }
            _ => return false,
        }
    }
    true
}

fn key_of(v: Value) -> Res<Key> {
    match v {
        Value::Whole(w) => Ok(Key::Whole(w)),
        Value::Text(t) => Ok(Key::Text(t)),
        _ => broken(),
    }
}

fn of_key(k: &Key) -> Value {
    match k {
        Key::Whole(w) => Value::Whole(*w),
        Key::Text(t) => Value::Text(t.clone()),
    }
}

/// A number as people write it (and as Bravo reads it back), to fifteen figures.
fn number_text(v: f64, out: &mut String) {
    use core::fmt::Write;
    let size = real::fabs(v);
    if v == 0.0 {
        out.push('0');
    } else if v.is_nan() {
        out.push_str("not a number");
    } else if v.is_infinite() {
        out.push_str(if v > 0.0 { "infinity" } else { "-infinity" });
    } else {
        // Fifteen figures: what a number holds for sure (so 0.1 + 0.2 shows as 0.3).
        let mut figures = String::new();
        let _ = write!(figures, "{:.14e}", v);
        let v = figures.parse::<f64>().unwrap_or(v);
        if size != 0.0 && (size >= 1e15 || size < 1e-5) {
            let _ = write!(out, "{:e}", v);
        } else {
            let _ = write!(out, "{}", v);
        }
    }
}

/// A value as shown: `[1, 2]`, `Item(name: "Milk", price: 2.5)`, `circle(2)`. A text inside
/// something else gets its quotes. What's inside what's inside... is shown `SHOWN_DEEP`
/// deep, and a list, table or record until `out` is `limit` long: the rest is `...`.
/// A text between quotes, for saying which one was meant.
fn in_quotes(v: &Value) -> String {
    let mut out = String::from("\"");
    if let Value::Text(t) = v {
        out.extend(t.chars().take(80).map(|c| if c.is_control() { ' ' } else { c }));
    }
    out.push('"');
    out
}

/// Things in a row, with commas between: false once there's no room for more.
fn between(k: usize, limit: usize, out: &mut String) -> bool {
    if k > 0 {
        out.push_str(", ");
    }
    if out.len() >= limit {
        out.push_str("...");
    }
    out.len() < limit
}

fn text_in(code: &Code, v: &Value, quoted: bool, depth: u32, limit: usize, out: &mut String) {
    use core::fmt::Write;
    if v.holds() && (depth >= SHOWN_DEEP || out.len() >= limit) {
        out.push_str("...");
        return;
    }
    match v {
        Value::Whole(w) => {
            let _ = write!(out, "{}", w);
        }
        Value::Number(n) => number_text(*n, out),
        Value::Truth(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Text(t) if quoted => {
            out.push('"');
            for c in t.chars() {
                if out.len() >= limit {
                    out.push_str("...");
                    break;
                }
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\t' => out.push_str("\\t"),
                    '\r' => out.push_str("\\r"),
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        Value::Text(t) => out.push_str(t),
        Value::Nothing => out.push_str("nothing"),
        Value::Colour(c) => {
            let _ = write!(out, "colour({}, {}, {})", (c >> 16) & 255, (c >> 8) & 255, c & 255);
        }
        Value::List(items) => {
            out.push('[');
            for (k, i) in items.iter().enumerate() {
                if !between(k, limit, out) {
                    break;
                }
                text_in(code, i, true, depth + 1, limit, out);
            }
            out.push(']');
        }
        Value::Bytes(b) => packed_text(b, limit, out),
        Value::Int16s(b) => packed_text(b, limit, out),
        Value::Int32s(b) => packed_text(b, limit, out),
        Value::Table(t) => {
            out.push('[');
            if t.is_empty() {
                out.push(':');
            }
            for (k, (key, v)) in t.iter().enumerate() {
                if !between(k, limit, out) {
                    break;
                }
                text_in(code, &of_key(key), true, depth + 1, limit, out);
                out.push_str(": ");
                text_in(code, v, true, depth + 1, limit, out);
            }
            out.push(']');
        }
        Value::Record(r, fields) => {
            let info = &code.records[*r as usize];
            out.push_str(&info.name);
            out.push('(');
            for (k, f) in fields.iter().enumerate() {
                if !between(k, limit, out) {
                    break;
                }
                out.push_str(&info.fields[k].0);
                out.push_str(": ");
                text_in(code, f, true, depth + 1, limit, out);
            }
            out.push(')');
        }
        Value::Case(c, k, held) => {
            out.push_str(&code.choices[*c as usize].cases[*k as usize].name);
            if let Some(held) = held {
                out.push('(');
                for (i, h) in held.iter().enumerate() {
                    if !between(i, limit, out) {
                        break;
                    }
                    text_in(code, h, true, depth + 1, limit, out);
                }
                out.push(')');
            }
        }
    }
}

/// Whole division that rounds down, and the remainder that goes with it (it has the
/// divisor's sign): -7 div 2 is -4, -7 mod 2 is 1.
fn div_floor(a: i64, b: i64) -> Option<(i64, i64)> {
    let (q, r) = (a.checked_div(b)?, a.checked_rem(b)?);
    if r != 0 && ((r < 0) != (b < 0)) {
        Some((q - 1, r + b))
    } else {
        Some((q, r))
    }
}

/// A list's items (or a record's fields) to change: its own copy first, if it's shared.
fn own<'a>(items: &'a mut Counted<Items>, room: &mut Room) -> Res<&'a mut Items> {
    if !Counted::alone(items) {
        room.takes(items.len() * VALUE + HEAD)?;
    }
    Ok(Counted::make_mut(items))
}

/// A record's fields to change, likewise.
fn own_row<'a>(row: &'a mut Row<Value>, room: &mut Room) -> Res<&'a mut [Value]> {
    if !Row::alone(row) {
        room.takes(row.len() * VALUE + HEAD)?;
    }
    Ok(Row::make_mut(row))
}

/// The most room a list emptied where it is keeps (in bytes: 256 values, or four thousand
/// bytes of a list of bytes). One with more is let go of for a new one, so a program that
/// empties a big list has its memory back.
pub(super) const ROOM_KEPT: usize = 4096;

/// A list in a place emptied where it is, if it's held nowhere else and hasn't much room:
/// its room is kept for what's added next, and nothing is taken or given back. (What a
/// pile that's filled and emptied over and over costs otherwise: a list made, room for its
/// first items, and both let go of, every time.) False, with nothing done: it isn't such a
/// list.
fn cleared(v: &mut Value) -> bool {
    match v {
        Value::List(items) if Counted::alone(items) && items.capacity() * VALUE <= ROOM_KEPT => Counted::make_mut(items).clear(),
        Value::Bytes(b) if Counted::alone(b) && b.capacity() <= ROOM_KEPT => Counted::make_mut(b).clear(),
        Value::Int16s(b) if Counted::alone(b) && b.capacity() * 2 <= ROOM_KEPT => Counted::make_mut(b).clear(),
        Value::Int32s(b) if Counted::alone(b) && b.capacity() * 4 <= ROOM_KEPT => Counted::make_mut(b).clear(),
        _ => return false,
    }
    true
}

/// The place `Builtin::Empty` is to empty: one of the frame's, or a field of the record in
/// one (the record this frame's own first, as it is when a field is set).
fn empty_place<'s>(stack: &'s mut [Value], room: &mut Room, base: usize, p: &Place) -> Res<&'s mut Value> {
    let found = match p {
        Place::Local(slot) => stack.get_mut(base + *slot as usize),
        Place::Field(record, k) => match (&**record, k) {
            (Place::Local(slot), k) => match stack.get_mut(base + *slot as usize) {
                Some(Value::Record(_, fields)) => own_row(fields, room)?.get_mut(*k as usize),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };
    match found {
        Some(v) => Ok(v),
        None => broken(),
    }
}

/// Is what's in a place the kind of list this empty list written out is (`[]`, or
/// `bytes([])`, `int16s([])`, `int32s([])` as the checker writes them where such a list is
/// wanted)?
fn empty_like(v: &Value, like: &Expr) -> bool {
    let none = |e: &Expr| matches!(e, Expr::List(items) if items.is_empty());
    match (v, like) {
        (Value::List(_), e) => none(e),
        (Value::Bytes(_), Expr::Builtin(Builtin::ToBytes, args, _)) | (Value::Int16s(_), Expr::Builtin(Builtin::ToInt16, args, _)) | (Value::Int32s(_), Expr::Builtin(Builtin::ToInt32, args, _)) => {
            matches!(args.as_slice(), [Arg::Value(e)] if none(e))
        }
        _ => false,
    }
}

/// A list about to get one more item: when it's full it moves to a place twice the size,
/// and that's what there has to be room for.
#[inline]
fn grows(items: &Counted<Items>, room: &mut Room) -> Res<()> {
    if items.len() == items.capacity() {
        room.takes(items.len().max(4) * 2 * VALUE)?;
    }
    Ok(())
}

/// An item put at the end of a list that's its holder's own. An empty list starts with
/// room for eight (what `grows` counts for it): most lists made from nothing get more than
/// four items, and each move to a bigger place is memory taken, copied and given back.
#[inline]
fn push_own(items: &mut Items, v: Value) {
    if items.0.capacity() == 0 {
        items.0.reserve_exact(FIRST_ROOM);
    }
    items.0.push(v);
}

/// The room an empty list gets with its first item.
pub const FIRST_ROOM: usize = 8;

/// A task's places: every running function's, a frame after another. And the room past
/// the last frame, which is kept holding nothing in every place as far as `clean`: a frame
/// machine code makes there (`maker.rs`) is made by saying so, with nothing written but
/// what the function is handed, and a function that gives back leaves its places holding
/// nothing again. So a frame costs what's put in it, not what it has room for. Everything
/// that makes the stack shorter goes through here, and leaves what it gives up empty.
#[derive(Default)]
pub(super) struct Stack {
    places: Vec<Value>,
    /// Every place from the stack's end up to this one (counted from its beginning) holds
    /// nothing. Never past the room there is.
    clean: usize,
}

impl core::ops::Deref for Stack {
    type Target = [Value];
    #[inline]
    fn deref(&self) -> &[Value] {
        &self.places
    }
}

impl core::ops::DerefMut for Stack {
    #[inline]
    fn deref_mut(&mut self) -> &mut [Value] {
        &mut self.places
    }
}

impl From<Vec<Value>> for Stack {
    fn from(places: Vec<Value>) -> Stack {
        let clean = places.len();
        Stack { places, clean }
    }
}

impl Stack {
    /// How many places there's room for without asking for memory.
    #[inline]
    pub(super) fn capacity(&self) -> usize {
        self.places.capacity()
    }

    /// A frame's places made, up to `to`, each holding nothing.
    #[inline]
    pub(super) fn places(&mut self, to: usize) {
        if to <= self.places.len() {
            return;
        }
        if to <= self.clean {
            // SAFETY: within the room there is (`clean` is never past it), and every place
            // from the end to `clean` was written as `Value::Nothing` (`let_go_down_to`,
            // `spare`, and machine code's giving back).
            unsafe { self.places.set_len(to) }
        } else {
            self.places.resize_with(to, || Value::Nothing);
            // (Past the new end nothing is known: the room may be somewhere else now.)
            self.clean = to;
        }
    }

    /// Places let go of, down to `to`, each left holding nothing.
    #[inline]
    pub(super) fn let_go_down_to(&mut self, to: usize) {
        let len = self.places.len();
        if to >= len {
            return;
        }
        // (Most places hold a number, a truth or nothing, which own no memory: only the
        // others are let go of; every one is written over.)
        for v in &mut self.places[to..] {
            if !matches!(v, Value::Whole(_) | Value::Number(_) | Value::Truth(_) | Value::Nothing | Value::Colour(_)) {
                // SAFETY: let go of once, here, and written over just below.
                unsafe { core::ptr::drop_in_place(v) };
            }
            // SAFETY: what was there owned nothing, or has just been let go of.
            unsafe { core::ptr::write(v, Value::Nothing) };
        }
        // SAFETY: every place from `to` on now holds nothing, which owns nothing, so
        // leaving them without letting go of them leaves nothing behind.
        unsafe { self.places.set_len(to) }
        self.clean = self.clean.max(len);
    }

    /// Room past the end for the frames of calls machine code makes by itself: at least
    /// `want` places (more memory asked for if there isn't), every place of the room
    /// holding nothing. Where the room ends: no further than `most` places from the
    /// stack's beginning (nor before its end).
    pub(super) fn spare(&mut self, want: usize, most: usize) -> *mut Value {
        let len = self.places.len();
        if self.places.capacity() - len < want {
            self.places.reserve(want);
            self.clean = len;
        }
        let end = self.places.capacity().min(most).max(len);
        let from = self.clean.max(len);
        if from < end {
            // SAFETY: places of the stack's own memory past its end: nothing is in them
            // to let go of, and they're written whole.
            unsafe {
                let base = self.places.as_mut_ptr();
                for k in from..end {
                    base.add(k).write(Value::Nothing);
                }
            }
            self.clean = end;
        }
        // SAFETY: at most one past the last place there's room for.
        unsafe { self.places.as_mut_ptr().add(end) }
    }

    /// The stack ends at `to` from now on, with nothing written or let go of: for the
    /// frames machine code made past the end, which become the stack's (and for the while
    /// that Rust works in one of them and back).
    ///
    /// # Safety
    /// `to` is within the room there is, and every place up to it holds a value.
    #[inline]
    pub(super) unsafe fn reach(&mut self, to: usize) {
        unsafe { self.places.set_len(to) }
    }

    /// Nothing is known of the room past the end any more (machine code came back in a
    /// way that leaves its frames there unaccounted for).
    #[inline]
    pub(super) fn unsure(&mut self) -> usize {
        core::mem::replace(&mut self.clean, self.places.len())
    }

    /// The room past the end is known empty as far as `clean` again (what `unsure` gave).
    #[inline]
    pub(super) fn sure(&mut self, clean: usize) {
        self.clean = clean.max(self.places.len()).min(self.places.capacity());
    }

    /// The first place of the room past `from` (how far past) that's said to hold nothing
    /// and doesn't. (For runs that make sure: `Limits::sure`.)
    pub(super) fn empty_past(&self, from: usize) -> Option<usize> {
        let from = from.max(self.places.len());
        // SAFETY: places of the stack's own memory, each written at least once (`spare`).
        (from..self.clean).find(|&k| unsafe { !matches!(&*self.places.as_ptr().add(k), Value::Nothing) }).map(|k| k - from)
    }
}

/// A list of numbers of a size to change, likewise (its room: so many bytes an item).
fn own_bytes<'a, T: Size>(b: &'a mut Counted<Packed<T>>, room: &mut Room) -> Res<&'a mut Packed<T>> {
    if !Counted::alone(b) {
        room.takes(b.len() * core::mem::size_of::<T>() + HEAD)?;
    }
    Ok(Counted::make_mut(b))
}

fn grows_bytes<T: Size>(b: &Counted<Packed<T>>, room: &mut Room) -> Res<()> {
    if b.len() == b.capacity() {
        room.takes(b.len().max(16) * 2 * core::mem::size_of::<T>())?;
    }
    Ok(())
}

/// An item of a list of numbers of a size, as a whole number (it has to be there).
fn byte_item<T: Size>(b: &Packed<T>, i: i64, line: u32) -> Res<Value> {
    if i < 1 || i as u64 > b.len() as u64 {
        return stop(line, no_item(i, b.len()));
    }
    Ok(Value::Whole(b[(i - 1) as usize].whole()))
}

/// An item put in a list of numbers of a size (it has to be there, and fit).
fn put_packed<T: Size>(b: &mut Counted<Packed<T>>, i: i64, v: &Value, line: u32, room: &mut Room) -> Res<()> {
    let n = b.len();
    if i < 1 || i as u64 > n as u64 {
        return stop(line, no_item(i, n));
    }
    let x = fit::<T>(v, line)?;
    own_bytes(b, room)?[(i - 1) as usize] = x;
    Ok(())
}

/// One added at the end.
fn push_packed<T: Size>(b: &mut Counted<Packed<T>>, v: &Value, line: u32, room: &mut Room) -> Res<()> {
    let x = fit::<T>(v, line)?;
    grows_bytes(b, room)?;
    own_bytes(b, room)?.push(x);
    Ok(())
}

/// `add`, `insert`, `remove`, `clear`, `reverse` and `sort` on a list of numbers of a size
/// (what's put in has to fit).
fn packed_change<T: Size>(b: Builtin, list: &mut Counted<Packed<T>>, b2: &Value, c: &Value, line: u32, room: &mut Room) -> Res<Value> {
    Ok(match b {
        Builtin::Add => {
            push_packed(list, b2, line, room)?;
            Value::Nothing
        }
        Builtin::Insert => {
            let Value::Whole(at) = *b2 else { return broken() };
            let n = list.len();
            if at < 1 || at as u64 > n as u64 + 1 {
                return stop(line, format!("there's no place {} to put it: the list has {} item{}, so the places go from 1 to {}", at, n, if n == 1 { "" } else { "s" }, n + 1));
            }
            let x = fit::<T>(c, line)?;
            grows_bytes(list, room)?;
            own_bytes(list, room)?.insert((at - 1) as usize, x);
            Value::Nothing
        }
        Builtin::RemoveItem => {
            let Value::Whole(at) = *b2 else { return broken() };
            if at < 1 || at as u64 > list.len() as u64 {
                return stop(line, no_item(at, list.len()));
            }
            Value::Whole(own_bytes(list, room)?.remove((at - 1) as usize).whole())
        }
        Builtin::Clear => {
            // (Where it is, if it's held only here and hasn't much room: `cleared`.)
            if Counted::alone(list) && list.capacity() * core::mem::size_of::<T>() <= ROOM_KEPT {
                Counted::make_mut(list).clear();
            } else {
                *list = Counted::new(Packed::default());
            }
            Value::Nothing
        }
        Builtin::Reverse => {
            own_bytes(list, room)?.reverse();
            Value::Nothing
        }
        Builtin::Sort => {
            own_bytes(list, room)?.sort_unstable();
            Value::Nothing
        }
        _ => return broken(),
    })
}

/// `x = x & y` with `x` where it lies: two texts, two lists, or two lists of numbers of a
/// size. Where nothing else holds the first, the second is added on at its end, so that
/// something gathered a piece at a time (`out = out & more`) costs what's added each time
/// and not all that's there; else one is made of both, as `binary`'s `Join` makes it. The
/// room it takes is asked for first, as `binary` asks (what `room` refuses comes back, with
/// nothing touched). False, with nothing touched: they aren't two things that join.
pub(super) fn join_onto<E>(x: &mut Value, y: &Value, room: impl FnOnce(usize) -> Result<(), E>) -> Result<bool, E> {
    macro_rules! packed {
        ($a:expr, $b:expr, $size:expr, $make:path) => {{
            room(($a.len() + $b.len()) * $size + HEAD)?;
            if Counted::alone($a) {
                Counted::make_mut($a).0.extend_from_slice(&$b.0);
                None
            } else {
                let mut out = Vec::with_capacity($a.len() + $b.len());
                out.extend_from_slice(&$a.0);
                out.extend_from_slice(&$b.0);
                Some($make(Counted::new(Packed(out))))
            }
        }};
    }
    let made = match (&mut *x, y) {
        (Value::Text(a), Value::Text(b)) => {
            room(a.len() + b.len() + HEAD)?;
            if Counted::alone(a) {
                Counted::make_mut(a).push_str(b);
                None
            } else {
                let mut out = String::with_capacity(a.len() + b.len());
                out.push_str(a);
                out.push_str(b);
                Some(Value::Text(Counted::new(out)))
            }
        }
        (Value::List(a), Value::List(b)) => {
            room((a.len() + b.len()) * VALUE + HEAD)?;
            if Counted::alone(a) {
                Counted::make_mut(a).0.extend(b.iter().cloned());
                None
            } else {
                let mut out = Vec::with_capacity(a.len() + b.len());
                out.extend(a.iter().cloned());
                out.extend(b.iter().cloned());
                Some(Value::List(Counted::new(Items(out))))
            }
        }
        (Value::Bytes(a), Value::Bytes(b)) => packed!(a, b, 1, Value::Bytes),
        (Value::Int16s(a), Value::Int16s(b)) => packed!(a, b, 2, Value::Int16s),
        (Value::Int32s(a), Value::Int32s(b)) => packed!(a, b, 4, Value::Int32s),
        _ => return Ok(false),
    };
    if let Some(made) = made {
        *x = made;
    }
    Ok(true)
}

/// Two lists of numbers of a size, one after the other.
fn joined<T: Size>(x: &[T], y: &[T], room: &mut Room) -> Res<Value> {
    room.takes((x.len() + y.len()) * core::mem::size_of::<T>() + HEAD)?;
    let mut out = Vec::with_capacity(x.len() + y.len());
    out.extend_from_slice(x);
    out.extend_from_slice(y);
    Ok(T::value(Counted::new(Packed(out))))
}

/// A list of numbers of a size, shown as a list is.
fn packed_text<T: Size + core::fmt::Display>(b: &Packed<T>, limit: usize, out: &mut String) {
    use core::fmt::Write;
    out.push('[');
    for (k, x) in b.iter().enumerate() {
        if !between(k, limit, out) {
            break;
        }
        let _ = write!(out, "{}", x);
    }
    out.push(']');
}

/// What's in a place, taken out (as `place`, with `Nothing` left), or a value put there.
/// An item of a list of bytes isn't a value of its own: it's read as a whole number (and
/// left where it is), and what's put there has to be a byte.
fn take_from(stack: &mut [Value], room: &mut Room, root: usize, steps: &[Step]) -> Res<Value> {
    if let Some((Step::Item(i, line), up)) = steps.split_last() {
        match place(stack, room, root, up)? {
            Value::Bytes(b) => return byte_item(b, *i, *line),
            Value::Int16s(b) => return byte_item(b, *i, *line),
            Value::Int32s(b) => return byte_item(b, *i, *line),
            _ => {}
        }
    }
    place(stack, room, root, steps).map(|p| core::mem::replace(p, Value::Nothing))
}

fn put_in(stack: &mut [Value], room: &mut Room, root: usize, steps: &[Step], v: Value) -> Res<()> {
    if let Some((Step::Item(i, line), up)) = steps.split_last() {
        match place(stack, room, root, up)? {
            Value::Bytes(b) => return put_packed(b, *i, &v, *line, room),
            Value::Int16s(b) => return put_packed(b, *i, &v, *line, room),
            Value::Int32s(b) => return put_packed(b, *i, &v, *line, room),
            _ => {}
        }
    }
    place(stack, room, root, steps).map(|p| *p = v)
}

/// A table's entries to change, likewise.
fn own_entries<'a>(entries: &'a mut Counted<Entries>, room: &mut Room) -> Res<&'a mut Entries> {
    if !Counted::alone(entries) {
        room.takes(entries.len() * ENTRY + HEAD)?;
    }
    Ok(Counted::make_mut(entries))
}

/// The place itself, to put something in or take something out (whatever shares the way
/// there gets its own copy first).
fn place<'s>(stack: &'s mut [Value], room: &mut Room, root: usize, steps: &[Step]) -> Res<&'s mut Value> {
    let mut cur = &mut stack[root];
    for s in steps {
        cur = match (cur, s) {
            (Value::Record(_, fields), Step::Field(k)) => &mut own_row(fields, room)?[*k as usize],
            (Value::List(items), Step::Item(i, line)) => {
                let n = items.len();
                if *i < 1 || *i as u64 > n as u64 {
                    return stop(*line, no_item(*i, n));
                }
                &mut own(items, room)?[(*i - 1) as usize]
            }
            (Value::Table(t), Step::Entry(key)) => {
                if !t.contains_key(key) {
                    room.takes(ENTRY)?;
                }
                own_entries(t, room)?.entry(key.clone()).or_insert(Value::Nothing)
            }
            _ => return broken(),
        };
    }
    Ok(cur)
}

fn no_item(i: i64, n: usize) -> String {
    match n {
        0 => format!("item {} was asked for, but the list is empty", i),
        1 => format!("item {} was asked for, but the list has only item 1", i),
        _ => format!("item {} was asked for, but the list has items 1 to {}", i, n),
    }
}

impl<'a> Machine<'a> {
    /// A machine for a program, with nothing running yet.
    pub(super) fn new(code: &'a Code, host: &'a mut dyn Host, limits: Limits) -> Machine<'a> {
        Machine {
            code,
            room: Room { host, made: 0 },
            stack: Stack::default(),
            now: Task { id: 1, ..Task::default() },
            queue: VecDeque::new(),
            awake: 1,
            next_id: 2,
            constants: Vec::new(),
            limits,
            steps: 0,
            calls: Vec::new(),
            plain: false,
            stock: super::native::Stock::new(),
            handed: None,
            #[cfg(feature = "watched")]
            believed: BTreeMap::new(),
            worked: 0,
            pause_at: 0,
            trial_from: None,
            shares: false,
            shown: false,
            chance: 0x9E37_79B9_7F4A_7C15,
            scratch: Vec::new(),
            building: Vec::new(),
            actions: Vec::new(),
            things: 0,
            canvases: Vec::new(),
            held: super::ui::Held::default(),
        }
    }

    /// One more step: every so often the host says whether to carry on.
    #[inline]
    fn step(&mut self, line: u32) -> Res<()> {
        self.steps += 1;
        if self.steps >= self.limits.ask_every {
            return self.asked(line, false);
        }
        Ok(())
    }

    /// The same at a loop's round or a call, where a core's machine that has done its
    /// share can put its task down (`Halt::Pause`).
    #[inline]
    fn round(&mut self, line: u32) -> Res<()> {
        self.steps += 1;
        if self.steps >= self.limits.ask_every {
            return self.asked(line, true);
        }
        Ok(())
    }

    /// Every so many steps: the host says whether to carry on, and a core's machine sees
    /// whether it has done its share.
    #[cold]
    fn asked(&mut self, line: u32, may_pause: bool) -> Res<()> {
        self.worked += self.steps as u64;
        self.steps = 0;
        if !self.room.host.carry_on() {
            return stop(line, "stopped");
        }
        if self.trial_from.is_some_and(|from| self.limits.trial != 0 && self.worked - from >= self.limits.trial) {
            return stop(line, TRIAL_OVER);
        }
        if may_pause && self.pause_at != 0 && self.worked >= self.pause_at {
            return Err(Halt::Pause);
        }
        Ok(())
    }

    /// How many steps it has done in all.
    pub(super) fn worked(&self) -> u64 {
        self.worked + self.steps as u64
    }

    /// A value as a text (`text(...)`, and what `show` shows).
    #[inline(never)]
    fn shown(&mut self, v: &Value) -> Res<Counted<String>> {
        if let Value::Text(t) = v {
            return Ok(t.clone());
        }
        let mut out = String::new();
        text_in(self.code, v, false, 0, SHOWN_LONG, &mut out);
        self.room.takes(out.len() + HEAD)?;
        Ok(Counted::new(out))
    }

    // ---- places -----------------------------------------------------------------------------

    /// The steps from a place's variable to the place (its item numbers and keys worked
    /// out now), and the variable's slot.
    fn steps(&mut self, p: &Place, base: usize, out: &mut Vec<Step>) -> Res<u32> {
        match p {
            Place::Local(s) => Ok(*s),
            Place::Field(inner, k) => {
                let root = self.steps(inner, base, out)?;
                out.push(Step::Field(*k));
                Ok(root)
            }
            Place::Item(inner, index, line) => {
                let root = self.steps(inner, base, out)?;
                let Value::Whole(i) = self.eval(index, base)? else { return broken() };
                out.push(Step::Item(i, *line));
                Ok(root)
            }
            Place::Entry(inner, key) => {
                let root = self.steps(inner, base, out)?;
                let key = key_of(self.eval(key, base)?)?;
                out.push(Step::Entry(key));
                Ok(root)
            }
        }
    }

    /// A value put in a place inside a variable.
    #[inline(never)]
    fn put(&mut self, p: &Place, base: usize, v: Value) -> Res<()> {
        let mut steps = core::mem::take(&mut self.scratch);
        let done = match self.steps(p, base, &mut steps) {
            Ok(root) => put_in(&mut self.stack, &mut self.room, base + root as usize, &steps, v),
            Err(e) => Err(e),
        };
        steps.clear();
        self.scratch = steps;
        done
    }

    // ---- an app ------------------------------------------------------------------------------

    /// An app from its opening to its window's closing: the state made, then, over and
    /// over, the window described, shown, and what the person did to it carried out.
    #[inline(never)]
    fn app(&mut self, app: &super::code::App) -> Res<()> {
        // The app's frame: the first task's whole stack, which stays while its parts run.
        self.stack.let_go_down_to(0);
        self.stack.places(app.frame as usize);
        let done = self.app_loop(app);
        self.building.clear();
        self.actions.clear();
        self.stack.let_go_down_to(0);
        done
    }

    /// What the app remembers, as it was when it was last used: each thing of the state
    /// that was kept, and is still of the type the program gives it, in place of what it
    /// started as. Things marked `fresh` stay as they started. The words that were read
    /// (so the same aren't written back), and whether anything was put back.
    fn state_back(&mut self, app: &super::code::App) -> Res<(Option<Counted<String>>, bool)> {
        let n = app.remembers as usize;
        let file = Value::Text(Counted::new(String::from(super::keep::STATE_FILE)));
        // (No storage, no such file, a host that can't say: the app starts as it's written.)
        let Ok(Value::Text(words)) = self.room.host.kit("store", "read_file", core::slice::from_ref(&file)) else { return Ok((None, false)) };
        self.room.takes(words.len() * 2 + HEAD).map_err(|e| at_line(e, app.line))?;
        let things: Vec<(&str, &super::code::Type)> = (0..n)
            .filter(|&k| !app.fresh.get(k).copied().unwrap_or(false))
            .filter_map(|k| Some((app.names.iter().find(|name| name.slot as usize == k)?.name.as_str(), app.types.get(k)?)))
            .collect();
        let code = self.code;
        let found = super::keep::read_state(code, &words, &things, &mut |e| self.eval(e, 0).ok());
        let mut any = false;
        for ((name, _), value) in things.iter().zip(found) {
            let (Some(value), Some(k)) = (value, app.names.iter().find(|n| n.name == *name).map(|n| n.slot as usize)) else { continue };
            if k < n {
                self.stack[k] = value;
                any = true;
            }
        }
        Ok((Some(words), any))
    }

    /// What the app remembered, set aside: it was opened with it and stopped before the
    /// person had done anything, so as far as anyone can tell it's what was kept that it
    /// can't live with, and it would stop the same way every time it was opened. The words
    /// are written back as notes, where nothing reads them as the state and the first lines
    /// say why (`keep::state_aside`; if they can't be written back whole, lines that say so
    /// are). Then the file is forgotten: where that puts it in a Recycle bin (a program's
    /// own folder), it can be taken out again, and says for itself why it's there; where
    /// nothing is forgotten (Theos's own apps), the notes stay until the state is next
    /// kept. Whether either was done.
    fn state_aside(&mut self, app: &super::code::App, there: &Option<Counted<String>>) -> bool {
        let Some(words) = there else { return false };
        let file = Value::Text(Counted::new(String::from(super::keep::STATE_FILE)));
        let noted = [Some(words.as_str()), None].into_iter().any(|kept| {
            let aside = Value::Text(Counted::new(super::keep::state_aside(&app.name, kept)));
            self.room.host.kit("store", "write_file", &[file.clone(), aside]).is_ok()
        });
        let gone = self.room.host.kit("store", "forget", core::slice::from_ref(&file)).is_ok();
        noted || gone
    }

    /// What the app remembers, kept: its words written to the program's folder, unless
    /// they're the ones there already. A state that can't be kept (too big, no storage)
    /// isn't, and the app goes on.
    fn state_kept(&mut self, app: &super::code::App, there: &mut Option<Counted<String>>) {
        let n = app.remembers as usize;
        let things: Vec<(&str, &Value)> = (0..n)
            .filter(|&k| !app.fresh.get(k).copied().unwrap_or(false))
            .filter_map(|k| Some((app.names.iter().find(|name| name.slot as usize == k)?.name.as_str(), self.stack.get(k)?)))
            .collect();
        let Ok(words) = super::keep::write_state(self.code, &app.name, &things) else { return };
        drop(things);
        if there.as_ref().is_some_and(|t| t.as_str() == words) {
            return;
        }
        let words = Counted::new(words);
        let given = [Value::Text(Counted::new(String::from(super::keep::STATE_FILE))), Value::Text(words.clone())];
        if self.room.host.kit("store", "write_file", &given).is_ok() {
            *there = Some(words);
        }
    }

    fn app_loop(&mut self, app: &super::code::App) -> Res<()> {
        let n = app.remembers as usize;
        self.go(app.start)?;
        // As it was: where apps' states are kept, what this one remembered when it was last
        // used is put back, and from here on it's kept a moment after each thing the person
        // does (the host says when the moment has passed, `Event::Settled`) and at closing.
        // (An app all of whose things are `fresh` has nothing to keep.)
        let keeps = (0..n).any(|k| !app.fresh.get(k).copied().unwrap_or(false)) && self.room.host.keeps_state();
        let (mut there, back) = if keeps { self.state_back(app)? } else { (None, false) };
        // What was kept must never leave an app unable to open. Until the person has done
        // something in an app that was opened as it was (`untried`), a stop is put down to
        // what it remembered: the program's own stop, one go that takes more steps than any
        // app's does (`Limits::trial`: it's stopped here), or the window closed on a go a
        // tenth as long as that. What it remembered is then set aside, and the app starts
        // as it's written the next time. After the person's first doing, a stop is the
        // program's and that doing's, and what was kept before it is still good.
        let mut untried = back;
        let mut done = self.app_turns(app, keeps, &mut there, &mut untried);
        let took = self.trial_from.take().map_or(0, |from| self.worked() - from);
        if let (true, Err(Halt::Stop(stopped))) = (untried, &mut done) {
            let closed = stopped.message == "stopped";
            if (!closed || (self.limits.trial != 0 && took > self.limits.trial / 10)) && self.state_aside(app, &there) && !closed {
                stopped.message.push_str(SET_ASIDE);
            }
        }
        done
    }

    /// The app's turns, each the window described, shown, and what was done to it carried
    /// out, until the window is closed or the program stops.
    fn app_turns(&mut self, app: &super::code::App, keeps: bool, there: &mut Option<Counted<String>>, untried: &mut bool) -> Res<()> {
        let n = app.remembers as usize;
        loop {
            // (Each go of an app that nothing has been done in yet has its own count.)
            self.trial_from = untried.then(|| self.worked());
            self.step(app.line)?;
            // What's on the screen now. (The description's own places start empty.)
            for place in &mut self.stack[n..] {
                *place = Value::Nothing;
            }
            self.building.clear();
            self.building.push(Vec::new());
            self.actions.clear();
            self.things = 0;
            self.canvases.clear();
            self.held = super::ui::Held::default();
            let Value::Text(title) = self.go(app.draw)? else { return broken() };
            let inside = self.building.pop().unwrap_or_default();
            let event = match self.room.host.window(&title, app.size, &inside) {
                Ok(event) => event,
                Err(why) => return stop(app.line, why),
            };
            drop(inside);
            // (What the clock does by itself isn't the person's doing: an app that counts
            // seconds would otherwise be written to the drive for as long as it's open.)
            let persons = !matches!(event, Event::Tick(_) | Event::Sized | Event::Settled | Event::Closed);
            if persons {
                *untried = false;
                self.trial_from = None;
            }
            let action = match &event {
                Event::Closed => {
                    if keeps {
                        self.state_kept(app, there);
                    }
                    return Ok(());
                }
                // (Nothing to do: the window is described again, for the room it has now.)
                Event::Sized => continue,
                Event::Settled => {
                    if keeps {
                        self.state_kept(app, there);
                    }
                    continue;
                }
                Event::Pressed(id) | Event::Typed(id, _) | Event::Ticked(id, _) | Event::Picked(id, _) | Event::PressedAt(id, ..) | Event::Scrolled(id, ..) | Event::Opened(id, _) | Event::Closing(id) | Event::Tick(id) | Event::Slid(id, _) | Event::Shut(id) | Event::Key(id, _) => {
                    if *id as usize >= self.actions.len() {
                        continue;
                    }
                    self.actions.swap_remove(*id as usize)
                }
            };
            match (event, action) {
                (Event::PressedAt(_, x, y), Action::PressAt(does, kept, at)) => {
                    // As a button, with where it was pressed in the two places for it.
                    for place in &mut self.stack[n..] {
                        *place = Value::Nothing;
                    }
                    for (k, v) in kept.into_iter().enumerate() {
                        self.stack[n + k] = v;
                    }
                    let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
                    if (at as usize) + 1 < self.stack.len() {
                        self.stack[at as usize] = Value::Number(finite(x));
                        self.stack[at as usize + 1] = Value::Number(finite(y));
                    }
                    self.go(app.does_at + does)?;
                }
                (Event::Scrolled(_, x, y, steps), Action::PressAt(does, kept, at)) => {
                    // As a press, with how far the wheel turned after where.
                    for place in &mut self.stack[n..] {
                        *place = Value::Nothing;
                    }
                    for (k, v) in kept.into_iter().enumerate() {
                        self.stack[n + k] = v;
                    }
                    let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
                    if (at as usize) + 2 < self.stack.len() {
                        self.stack[at as usize] = Value::Number(finite(x));
                        self.stack[at as usize + 1] = Value::Number(finite(y));
                        self.stack[at as usize + 2] = Value::Whole(steps.clamp(-1000, 1000));
                    }
                    self.go(app.does_at + does)?;
                }
                (Event::Opened(_, place), Action::Key(does, kept, at)) => {
                    // As a key, with the thing's place where its name would go.
                    for place in &mut self.stack[n..] {
                        *place = Value::Nothing;
                    }
                    for (k, v) in kept.into_iter().enumerate() {
                        self.stack[n + k] = v;
                    }
                    if (at as usize) < self.stack.len() {
                        self.stack[at as usize] = Value::Whole(place);
                    }
                    self.go(app.does_at + does)?;
                }
                (Event::Key(_, key), Action::Key(does, kept, at)) => {
                    // As a button, with the key's name in the place for it.
                    for place in &mut self.stack[n..] {
                        *place = Value::Nothing;
                    }
                    for (k, v) in kept.into_iter().enumerate() {
                        self.stack[n + k] = v;
                    }
                    let mut key = key;
                    key.truncate(key.char_indices().nth(40).map_or(key.len(), |c| c.0));
                    self.room.takes(key.len() + HEAD).map_err(|e| at_line(e, app.line))?;
                    if (at as usize) < self.stack.len() {
                        self.stack[at as usize] = Value::Text(Counted::new(key));
                    }
                    self.go(app.does_at + does)?;
                }
                (Event::Picked(_, which), Action::Set(slot)) => self.stack[slot as usize] = Value::Whole(which.max(0)),
                (Event::Pressed(_) | Event::Tick(_) | Event::Closing(_), Action::Press(does, kept)) => {
                    // What the description had named when it came to this button is put
                    // back as it was; then what the button does is done.
                    for place in &mut self.stack[n..] {
                        *place = Value::Nothing;
                    }
                    for (k, v) in kept.into_iter().enumerate() {
                        self.stack[n + k] = v;
                    }
                    self.go(app.does_at + does)?;
                }
                (Event::Typed(_, words), Action::Set(slot)) => {
                    self.room.takes(words.len() + HEAD)?;
                    self.stack[slot as usize] = Value::Text(Counted::new(words));
                }
                (Event::Ticked(_, on), Action::Set(slot)) => self.stack[slot as usize] = Value::Truth(on),
                // (One of the app's other windows closed: the truth it's shown by is false.)
                (Event::Shut(_), Action::Set(slot)) => self.stack[slot as usize] = Value::Truth(false),
                (Event::Slid(_, to), Action::Slide(slot, whole, least, most)) => {
                    // Between its least and its most, whatever is answered.
                    let (lo, hi) = if least <= most { (least, most) } else { (most, least) };
                    let to = if to.is_finite() { to.clamp(lo, hi) } else { lo };
                    self.stack[slot as usize] = if whole { Value::Whole(real::round(to) as i64) } else { Value::Number(to) };
                }
                // (An answer about something that isn't what it says: nothing happens.)
                _ => {}
            }
            if keeps && persons {
                self.room.host.state_waits();
            }
        }
    }

    /// One more thing on the screen, in the column or row being filled.
    fn thing(&mut self, w: Widget) -> Res<()> {
        self.things += 1;
        if self.things > THINGS_MOST {
            return stop(0, "the window has more than 5,000 things in it");
        }
        match self.building.last_mut() {
            Some(inside) => {
                inside.push(w);
                Ok(())
            }
            None => broken(),
        }
    }

    // ---- tasks ------------------------------------------------------------------------------

    /// One of the program's chunks carried out by the first task, from its beginning to its
    /// end (with every task it starts on the way): what it gives back.
    pub(super) fn go(&mut self, chunk: u32) -> Res<Value> {
        let code = self.code;
        let c = &code.chunks[chunk as usize];
        let base = if c.part { 0 } else { self.stack.len() };
        if !c.part {
            self.stack.places(base + c.slots as usize);
        }
        self.now.frames.push(Frame { chunk, pc: 0, base: base as u32, dst: NOWHERE });
        self.drive()
    }

    /// The running task put at the back of the row, and the one at the front taken up.
    fn next_task(&mut self) {
        let Some(next) = self.queue.pop_front() else { return };
        let mut was = core::mem::replace(&mut self.now, next);
        // (The running task's stack is the machine's own: each gets its own back.)
        was.stack = core::mem::replace(&mut self.stack, core::mem::take(&mut self.now.stack));
        self.queue.push_back(was);
    }

    /// The tasks given their turns until the first one is done: what it gave back.
    fn drive(&mut self) -> Res<Value> {
        // How many turns in a row have got nowhere.
        let mut stuck = 0usize;
        loop {
            let turn = if self.now.joining { Turn::Joining } else { self.run_task()? };
            match turn {
                Turn::Done(v) => {
                    if self.now.parent == 0 {
                        return Ok(v);
                    }
                    // A task that was started: its answer to whoever started it, who goes
                    // on once all it started are done.
                    let (parent, into) = (self.now.parent, self.now.into);
                    let Some(mut next) = self.queue.pop_front() else { return broken() };
                    self.stack = core::mem::take(&mut next.stack);
                    self.now = next;
                    self.awake = self.awake.saturating_sub(1);
                    if into != usize::MAX {
                        // (The running task's stack is the machine's own.)
                        let stack = if self.now.id == parent {
                            &mut self.stack
                        } else {
                            match self.queue.iter_mut().find(|t| t.id == parent) {
                                Some(t) => &mut t.stack,
                                None => return broken(),
                            }
                        };
                        match stack.get_mut(into) {
                            Some(place) => *place = v,
                            None => return broken(),
                        }
                    }
                    let p = if self.now.id == parent {
                        &mut self.now
                    } else {
                        match self.queue.iter_mut().find(|t| t.id == parent) {
                            Some(t) => t,
                            None => return broken(),
                        }
                    };
                    p.children = p.children.saturating_sub(1);
                    if p.children == 0 && p.joining {
                        p.joining = false;
                        self.awake += 1;
                    }
                    stuck = 0;
                }
                Turn::Waited => {
                    self.next_task();
                    stuck = 0;
                }
                // (Only a core's machine is ever told to pause, and it doesn't come here.)
                Turn::Paused => return broken(),
                Turn::Parked | Turn::Joining => {
                    if self.queue.is_empty() {
                        // (Alone, and waiting.)
                        if matches!(turn, Turn::Joining) {
                            return broken();
                        }
                        stuck = usize::MAX - 1;
                    }
                    self.next_task();
                    stuck = stuck.saturating_add(1);
                    if stuck > self.queue.len() {
                        // Nobody can go on: wait for something to happen.
                        stuck = 0;
                        if !self.room.host.idle() {
                            return stop(self.line_now(), "stopped");
                        }
                    }
                }
            }
        }
    }

    /// The one task this machine has, carried on until it's done (what it gave back) or
    /// has done its share for now (`None`). For a core's machine: no other task is going.
    pub(super) fn run_some(&mut self) -> Res<Option<Value>> {
        match self.run_task()? {
            Turn::Done(v) => Ok(Some(v)),
            Turn::Paused => Ok(None),
            _ => broken(),
        }
    }

    /// The number the next task gets.
    pub(super) fn next_task_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(2);
        id
    }

    /// A task given its number.
    pub(super) fn numbered(mut task: Task, id: u32) -> Task {
        task.id = id;
        task
    }

    /// The task this machine is on, put down (to be picked up by another machine).
    pub(super) fn put_down(&mut self) -> Task {
        let mut task = core::mem::take(&mut self.now);
        task.stack = core::mem::take(&mut self.stack);
        task
    }

    /// A task picked up, to be carried on from where it was.
    pub(super) fn pick_up(&mut self, mut task: Task) {
        self.stack = core::mem::take(&mut task.stack);
        self.now = task;
    }

    /// The line the running task is on.
    fn line_now(&self) -> u32 {
        match self.now.frames.last() {
            Some(f) => {
                let c = &self.code.chunks[f.chunk as usize];
                c.lines.get((f.pc as usize).min(c.lines.len().saturating_sub(1))).copied().unwrap_or(0)
            }
            None => 0,
        }
    }

    /// The `for each change` loops of the newest frame (which begins at `base`) as `outs` has
    /// them made those going on as an instruction is come to. Machine code begins and ends
    /// such loops, where the list is one of the function's own names, without saying so: how
    /// each stands is in the frame.
    fn opened(&mut self, chunk: &Chunk, base: usize, pc: usize) {
        if chunk.changing.is_empty() {
            return;
        }
        let frames = self.now.frames.len() as u32;
        let (outs, all) = (&mut self.now.outs, chunk.open_at(pc).count());
        let first = outs.len() - outs.iter().rev().take_while(|o| o.looped && o.frames == frames).count();
        // (From the outermost: as far as they're the same, they're left.)
        for k in 0..all {
            let Some(l) = chunk.open_at(pc).nth(all - 1 - k) else { break };
            let (at, state) = (base + l.slot as usize, base + l.state as usize);
            let same = outs.get(first + k).is_some_and(|o| o.at == at && o.state == state && l.list.is_none_or(|list| o.root == base + list as usize && o.steps.is_empty()));
            if same {
                continue;
            }
            outs.truncate(first + k);
            if let Some(list) = l.list {
                outs.push(Out { frames, at, root: base + list as usize, steps: Vec::new(), out: false, looped: true, state });
            }
        }
        outs.truncate(first + all);
    }

    /// Something that was out of its place put back.
    fn put_back(&mut self, mut o: Out) {
        // (A loop's: whether an item is out, and which, are in the frame, where machine
        // code keeps them too.)
        if o.looped {
            let item = match self.stack.get(o.state) {
                Some(Value::Whole(n)) => *n,
                _ => 0,
            };
            o.out = matches!(self.stack.get(o.state + 1), Some(Value::Truth(true)));
            o.steps.push(Step::Item(item, 0));
        }
        if o.out {
            let v = core::mem::replace(&mut self.stack[o.at], Value::Nothing);
            if let Ok(p) = place(&mut self.stack, &mut self.room, o.root, &o.steps) {
                *p = v;
            }
        }
    }

    /// What's wrong, if anything, between what a frame's working places hold as an
    /// instruction is come to and what the maker of machine code goes by there
    /// (`native::Believed`, worked out for each chunk the first time it's asked).
    #[cfg(feature = "watched")]
    fn watched(&mut self, k: usize, pc: usize, base: usize) -> Option<String> {
        let code = self.code;
        let believed = self.believed.entry(k).or_insert_with(|| super::native::Believed::of(code, k));
        if let Some(wrong) = believed.wrong(code, k, pc, self.stack.get(base..)?) {
            return Some(wrong);
        }
        // (And the places said not to be read again are spoilt: `Believed::spoil`.)
        believed.spoil(code, k, pc, self.stack.get_mut(base..)?);
        None
    }

    /// One of the plain instructions (`native::plain_one`) carried out for machine code, as
    /// `run_task` carries it out (the same lines, for a frame at `base`): what machine code
    /// has no code for as things stand, without its being left.
    fn plain(&mut self, chunk: &Chunk, base: usize, ins: Ins, line: u32) -> Res<()> {
        let locals = chunk.locals;
        macro_rules! at {
            ($r:expr) => {
                self.stack[base + $r as usize]
            };
        }
        macro_rules! grab {
            ($r:expr) => {
                if $r >= locals {
                    core::mem::replace(&mut at!($r), Value::Nothing)
                } else {
                    at!($r).clone()
                }
            };
        }
        match ins {
            Ins::Clear(r) => at!(r) = Value::Nothing,
            Ins::Sorted(dst, keys, found) => {
                let keys = core::mem::replace(&mut at!(keys), Value::Nothing);
                let found = core::mem::replace(&mut at!(found), Value::Nothing);
                let (Value::List(keys), Value::List(found)) = (keys, found) else { return broken() };
                self.room.takes(found.len() * 3 * VALUE + HEAD)?;
                let mut pairs: Vec<(Value, Value)> = keys.iter().cloned().zip(found.iter().cloned()).collect();
                pairs.sort_by(|x, y| by_key(&x.0, &y.0));
                at!(dst) = Value::List(Counted::new(Items(pairs.into_iter().map(|p| p.1).collect())));
            }
            Ins::Move(dst, src) => {
                let v = at!(src).clone();
                at!(dst) = v;
            }
            Ins::Take(dst, src) => {
                let v = core::mem::replace(&mut at!(src), Value::Nothing);
                at!(dst) = v;
            }
            Ins::Field(dst, record, k) => {
                let Value::Record(_, fields) = &at!(record) else { return broken() };
                let v = fields[k as usize].clone();
                at!(dst) = v;
            }
            Ins::Item(dst, list, index) => {
                let Value::Whole(i) = at!(index) else { return broken() };
                let v = match &at!(list) {
                    Value::List(items) => item(items, i, line)?,
                    Value::Bytes(b) => byte_item(b, i, line)?,
                    Value::Int16s(b) => byte_item(b, i, line)?,
                    Value::Int32s(b) => byte_item(b, i, line)?,
                    _ => return broken(),
                };
                at!(dst) = v;
            }
            Ins::Put(p, src) => {
                let v = grab!(src);
                self.put(&chunk.places[p as usize], base, v)?;
            }
            Ins::SetField(record, k, src) => {
                let v = grab!(src);
                let Value::Record(_, fields) = &mut self.stack[base + record as usize] else { return broken() };
                own_row(fields, &mut self.room)?[k as usize] = v;
            }
            Ins::SetItem(list, index, src) => {
                let v = grab!(src);
                let Value::Whole(i) = at!(index) else { return broken() };
                match &mut self.stack[base + list as usize] {
                    Value::List(items) => {
                        if i < 1 || i as u64 > items.len() as u64 {
                            return stop(line, no_item(i, items.len()));
                        }
                        own(items, &mut self.room)?[(i - 1) as usize] = v;
                    }
                    Value::Bytes(b) => put_packed(b, i, &v, line, &mut self.room)?,
                    Value::Int16s(b) => put_packed(b, i, &v, line, &mut self.room)?,
                    Value::Int32s(b) => put_packed(b, i, &v, line, &mut self.room)?,
                    _ => return broken(),
                }
            }
            Ins::Count(dst, of) => {
                let n = match &at!(of) {
                    Value::List(items) => items.len() as i64,
                    Value::Table(t) => t.len() as i64,
                    Value::Text(t) => t.chars().count() as i64,
                    v => match packed_len(v) {
                        Some(n) => n as i64,
                        None => return broken(),
                    },
                };
                at!(dst) = Value::Whole(n);
            }
            Ins::Push(list, src) => {
                let v = grab!(src);
                match &mut self.stack[base + list as usize] {
                    Value::List(items) => {
                        grows(items, &mut self.room)?;
                        push_own(own(items, &mut self.room)?, v);
                    }
                    Value::Bytes(b) => push_packed(b, &v, line, &mut self.room)?,
                    Value::Int16s(b) => push_packed(b, &v, line, &mut self.room)?,
                    Value::Int32s(b) => push_packed(b, &v, line, &mut self.room)?,
                    _ => return broken(),
                }
            }
            _ => return broken(),
        }
        Ok(())
    }

    /// A `fail` caught: everything back as it stood when the `try` began, what the failure
    /// said in its place, and on from where the `try` says.
    #[cold]
    fn caught(&mut self, h: Handler, why: Counted<String>) -> Res<()> {
        while self.now.outs.len() > h.outs as usize {
            if let Some(o) = self.now.outs.pop() {
                self.put_back(o);
            }
        }
        self.now.found.truncate(h.found as usize);
        self.now.frames.truncate(h.frames as usize);
        let Some(f) = self.now.frames.last_mut() else { return broken() };
        f.pc = h.to;
        let (base, slots) = (f.base as usize, self.code.chunks[f.chunk as usize].slots as usize);
        #[cfg(feature = "watched")]
        let k = f.chunk as usize;
        self.stack.let_go_down_to(base + slots);
        self.stack[base + h.slot as usize] = Value::Text(why);
        // (A build that watches: and where the failure is caught.)
        #[cfg(feature = "watched")]
        if let Some(wrong) = self.watched(k, h.to as usize, base) {
            return stop(0, wrong);
        }
        Ok(())
    }

    /// What's handed over to a function to be changed, taken out of where it is and put in
    /// the new frame (which begins at `top`); it goes back when the function is done.
    #[cold]
    #[inline(never)]
    fn hand_over(&mut self, callee: &Chunk, name: &str, top: usize, line: u32) -> Res<()> {
        let n = callee.changes.iter().filter(|c| **c).count();
        if self.now.found.len() < n {
            return broken();
        }
        let found = self.now.found.split_off(self.now.found.len() - n);
        // Two things handed over to be changed mustn't be the same thing, or one inside the
        // other (the checker has told fields apart; item numbers are only known now).
        for (k, (root, steps)) in found.iter().enumerate() {
            for (other_root, other) in found.iter().skip(k + 1) {
                let apart = root != other_root
                    || steps.iter().zip(other.iter()).any(|(a, b)| match (a, b) {
                        (Step::Field(x), Step::Field(y)) => x != y,
                        (Step::Item(x, _), Step::Item(y, _)) => x != y,
                        (Step::Entry(x), Step::Entry(y)) => x != y,
                        _ => true,
                    });
                if !apart {
                    return stop(line, format!("the same thing was handed over twice to `{}` to be changed (or one of the two is inside the other)", name));
                }
            }
        }
        let depth = self.now.frames.len() as u32 + 1;
        let before = self.now.outs.len();
        let params = callee.changes.iter().enumerate().filter(|(_, c)| **c).map(|(k, _)| k);
        for ((root, steps), k) in found.into_iter().zip(params) {
            match place(&mut self.stack, &mut self.room, root, &steps) {
                Ok(p) => {
                    let taken = core::mem::replace(p, Value::Nothing);
                    self.stack[top + k] = taken;
                    self.now.outs.push(Out { frames: depth, at: top + k, root, steps, out: true, looped: false, state: 0 });
                }
                Err(e) => {
                    // (What was already taken goes back.)
                    while self.now.outs.len() > before {
                        if let Some(o) = self.now.outs.pop() {
                            self.put_back(o);
                        }
                    }
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    /// The running task carried on from where it is, until it's done or has to give way.
    fn run_task(&mut self) -> Res<Turn> {
        let code = self.code;
        'frame: loop {
            let Some(frame) = self.now.frames.last().copied() else { return broken() };
            let chunk = &code.chunks[frame.chunk as usize];
            let ops = &chunk.ops[..];
            // (The same instructions with the ways into machine code in them, where the
            // program has some.)
            // (A build that watches never goes into machine code: it's the interpreter's
            // own frames that are looked at.)
            let quick = if cfg!(not(feature = "watched")) && self.limits.native && !chunk.fast.is_empty() && code.enter != 0 { &chunk.fast[..] } else { ops };
            let base = frame.base as usize;
            let locals = chunk.locals;
            let mut pc = frame.pc as usize;
            // A place of the frame.
            macro_rules! at {
                ($r:expr) => {
                    self.stack[base + $r as usize]
                };
            }
            // What's in a place, for using: a working place is emptied by it.
            macro_rules! grab {
                ($r:expr) => {
                    if $r >= locals {
                        core::mem::replace(&mut at!($r), Value::Nothing)
                    } else {
                        at!($r).clone()
                    }
                };
            }
            // Something that can stop the program: if it does, it was on this line.
            macro_rules! tri {
                ($e:expr) => {
                    match $e {
                        Ok(v) => v,
                        Err(e) => return Err(at_line(e, chunk.lines[pc - 1])),
                    }
                };
            }
            // The frame's place brought up to date (before anything that leaves this loop).
            macro_rules! keep_place {
                ($pc:expr) => {
                    if let Some(f) = self.now.frames.last_mut() {
                        f.pc = $pc as u32;
                    }
                };
            }
            // A loop's round or a call counted: a core's machine that has done its share
            // puts its task down here, to go on from the instruction named.
            macro_rules! round {
                ($pc:expr) => {
                    match self.round(0) {
                        Ok(()) => {}
                        Err(Halt::Pause) => {
                            keep_place!($pc);
                            return Ok(Turn::Paused);
                        }
                        Err(e) => return Err(at_line(e, chunk.lines[pc - 1])),
                    }
                };
            }
            // The function is done: what was handed to it to be changed goes back, its
            // frame goes, and its answer goes to whoever called it.
            macro_rules! give_back {
                ($v:expr) => {{
                    let v: Value = $v;
                    let depth = self.now.frames.len() as u32;
                    while matches!(self.now.outs.last(), Some(o) if o.frames == depth) {
                        if let Some(o) = self.now.outs.pop() {
                            self.put_back(o);
                        }
                    }
                    if !chunk.part {
                        self.stack.let_go_down_to(base);
                    }
                    self.now.frames.pop();
                    match self.now.frames.last() {
                        None => return Ok(Turn::Done(v)),
                        Some(caller) => {
                            if frame.dst != NOWHERE {
                                self.stack[caller.base as usize + frame.dst as usize] = v;
                            }
                            continue 'frame;
                        }
                    }
                }};
            }
            // (An instruction machine code handed back is taken from the instructions
            // themselves, where no way into machine code stands in its place.)
            let mut ins = if core::mem::take(&mut self.plain) {
                // (Handed back because a tree machine code had worked out stopped the
                // program: it stops here, as it would have.)
                if let Some(why) = self.handed.take() {
                    return Err(at_line(why, chunk.lines.get(pc).copied().unwrap_or(0)));
                }
                match ops.get(pc) {
                    Some(ins) => *ins,
                    None => return broken(),
                }
            } else {
                quick[pc]
            };
            loop {
                pc += 1;
                // (A build that watches, `tools/bravotest`'s: what the frame's working places
                // hold is what the maker of machine code would go by here, or the program stops.)
                #[cfg(feature = "watched")]
                if !matches!(ins, Ins::Native(_)) {
                    if let Some(wrong) = self.watched(frame.chunk as usize, pc - 1, base) {
                        return stop(chunk.lines[pc - 1], wrong);
                    }
                }
                // (A build that counts, the tools' own: what the interpreter carries out of a
                // function that has machine code, which is what its machine code had no code
                // for, and what comes after it until the next way back in.)
                #[cfg(feature = "counted")]
                if !chunk.fast.is_empty() && !matches!(ins, Ins::Native(_)) {
                    super::native::asked::walked(code, frame.chunk as usize, pc - 1);
                }
                #[cfg(feature = "counted")]
                super::native::asked::came(frame.chunk, pc - 1);
                match ins {
                    // ---- machine code ----
                    Ins::Native(entry) => {
                        #[cfg(feature = "counted")]
                        super::native::asked::gone_in();
                        // As many rounds of loops as there are before whoever runs the
                        // program is next asked; what it did is counted when it's back.
                        // (None left: it comes straight back at its first round, which is
                        // then counted here, where the asking is done. Giving it one all the
                        // same would let a loop that's only partly machine code go round
                        // for ever unasked.)
                        let rounds = self.limits.ask_every.saturating_sub(self.steps) as u64;
                        // The calls it may make by itself: none from one of an app's
                        // parts (whose frame isn't the stack's last), and no more than
                        // may be inside each other. Their frames go in the stack's spare
                        // room, which there's some of first, every place of it holding
                        // nothing (machine code makes a frame there by saying so, and
                        // gives back leaving it so: `Stack`).
                        let own = !chunk.part && base + chunk.slots as usize == self.stack.len();
                        let room = if own { (self.limits.depth as usize).saturating_sub(self.now.frames.len()).min(CALLS_MOST) } else { 0 };
                        let limit = if room > 0 {
                            if self.calls.len() < CALLS_MOST {
                                self.calls.resize(CALLS_MOST, Default::default());
                            }
                            // (Where the room ends: no further than a stack may ever reach.)
                            self.stack.spare(SPARE, STACK_MOST)
                        } else {
                            // (No call is made, so no frame: where it would end is never asked.)
                            self.stack.as_mut_ptr()
                        };
                        let mut ctx = super::native::Ctx {
                            left: rounds,
                            made: 0,
                            room: room as u64,
                            calls: self.calls.as_mut_ptr(),
                            limit,
                            help: super::native::help as *const () as usize,
                            code: code as *const Code,
                            constants: self.constants.as_ptr(),
                            constants_len: self.constants.len() as u64,
                            bytes: 0,
                            budget: ASK_ROOM.saturating_sub(self.room.made) as u64,
                            machine: self as *mut Self as usize,
                            can: super::native::can(),
                            nought: super::native::NOUGHT.as_ptr(),
                            maths: super::kit::maths_number as *const () as usize,
                            straight: super::native::straight as *const () as usize,
                            given: rounds,
                            stock: &mut self.stock,
                            aside: [0; 4],
                            texts: code.texts.0.as_ptr(),
                        };
                        let frame = self.stack[base..].as_mut_ptr();
                        // SAFETY: `code.enter` is where `native::make` was told the program's
                        // machine code is, in memory that may be run, and `entry` is where
                        // in this chunk's it noted a way in. That code reads and writes only
                        // the frame's places (this chunk has `slots` of them, and the frame
                        // was made that long) and the items of lists and records those
                        // places hold, after checking there are that many.
                        let next = unsafe {
                            let enter: super::native::Enter = core::mem::transmute::<usize, super::native::Enter>(code.enter);
                            enter(frame, chunk.native + entry as usize, &mut ctx)
                        };
                        self.steps += (ctx.given - ctx.left.min(ctx.given)) as u32;
                        // (What Rust made for it is counted as the interpreter counts it.)
                        if ctx.bytes > 0 {
                            self.room.made += ctx.bytes as usize;
                        }
                        pc = next as usize;
                        let made = ctx.made as usize;
                        // (A run that makes sure: past the frames machine code has left,
                        // every place of the room holds nothing, as it was handed over.)
                        if self.limits.sure || SURE.load(core::sync::atomic::Ordering::Relaxed) {
                            let mut top = self.stack.len();
                            for k in 0..made.min(room) {
                                top += code.chunks.get(self.calls[k].chunk_pc as u32 as usize).map_or(0, |c| c.slots as usize);
                            }
                            if let Some(place) = self.stack.empty_past(top) {
                                return stop(chunk.lines.get(pc.min(ops.len().saturating_sub(1))).copied().unwrap_or(0), alloc::format!("Bravo itself went wrong here (machine code left something in the room past its frames, {} places past them: chunk {}, back at instruction {}, {} calls made)", place, self.now.frames.last().map_or(0, |f| f.chunk), pc, made));
                            }
                        }
                        if made > 0 {
                            // It made calls and came back inside them: each is a frame
                            // now, after the last, and the instruction it handed back is
                            // the innermost one's. (Until they're the stack's, nothing is
                            // known of the room past its end: they're in it.)
                            let clean = self.stack.unsure();
                            if made > room {
                                return broken();
                            }
                            let (mut from, mut slots) = (base, chunk.slots as usize);
                            let mut caller = chunk;
                            for k in 0..made {
                                let call = self.calls[k];
                                let (f, back) = (call.chunk_pc as u32, (call.chunk_pc >> 32) as u32);
                                let Some(callee) = code.chunks.get(f as usize) else { return broken() };
                                self.opened(caller, from, (back as usize).saturating_sub(1));
                                keep_place!(back);
                                let caller_base = from;
                                from += slots;
                                slots = callee.slots as usize;
                                self.now.frames.push(Frame { chunk: f, pc: 0, base: from as u32, dst: call.dst as u32 });
                                // (Its caller's names, or fields, it was handed to change, moved into it by
                                // machine code, `native::Maker::handing`: put back when it's done,
                                // as `hand_over` has them put back. Each is opened just before the
                                // call, in order.)
                                let handed = callee.changes.iter().filter(|c| **c).count();
                                if handed > 0 {
                                    let depth = self.now.frames.len() as u32;
                                    let Some(first) = (back as usize).checked_sub(1 + handed) else { return broken() };
                                    let params = callee.changes.iter().enumerate().filter(|(_, c)| **c).map(|(k, _)| k);
                                    for (j, param) in params.enumerate() {
                                        let Some(Ins::Open(p)) = caller.ops.get(first + j) else { return broken() };
                                        let (mut place, mut steps) = (caller.places.get(*p as usize), Vec::new());
                                        while let Some(Place::Field(inner, k)) = place {
                                            steps.insert(0, Step::Field(*k));
                                            place = Some(inner);
                                        }
                                        let Some(Place::Local(slot)) = place else { return broken() };
                                        self.now.outs.push(Out { frames: depth, at: from + param, root: caller_base + *slot as usize, steps, out: true, looped: false, state: 0 });
                                    }
                                }
                                caller = callee;
                            }
                            if from + slots > self.stack.capacity() {
                                return broken();
                            }
                            // SAFETY: machine code checked there was room for each of
                            // those frames before making it (`Ctx::limit`), in room whose
                            // every place held nothing; it wrote what was handed over and
                            // what the functions put in their places since.
                            unsafe { self.stack.reach(from + slots) };
                            self.stack.sure(clean);
                            self.opened(caller, from, pc);
                            keep_place!(pc);
                            self.plain = true;
                            continue 'frame;
                        }
                        if pc >= ops.len() {
                            return broken();
                        }
                        self.opened(chunk, base, pc);
                        if let Some(why) = self.handed.take() {
                            return Err(at_line(why, chunk.lines[pc]));
                        }
                        // (The instruction it handed back is carried out here whatever:
                        // taken from the instructions themselves, where no way into
                        // machine code stands in its place.)
                        ins = ops[pc];
                        continue;
                    }
                    // ---- values ----
                    Ins::Eval(tree, dst) => {
                        let v = tri!(self.eval(&chunk.exprs[tree as usize], base));
                        at!(dst) = v;
                    }
                    Ins::Do(tree) => {
                        tri!(self.eval(&chunk.exprs[tree as usize], base));
                    }
                    Ins::Move(dst, src) => {
                        let v = at!(src).clone();
                        at!(dst) = v;
                    }
                    Ins::Take(dst, src) => {
                        let v = core::mem::replace(&mut at!(src), Value::Nothing);
                        at!(dst) = v;
                    }
                    Ins::Clear(r) => at!(r) = Value::Nothing,
                    Ins::Small(dst, k) => at!(dst) = Value::Whole(k as i64),
                    Ins::Number(dst, n) => at!(dst) = Value::Number(n),
                    Ins::Truth(dst, t) => at!(dst) = Value::Truth(t),
                    // (Something joined onto a name's own value, `out = out & more`: where
                    // it lies, if nothing else holds it.)
                    Ins::Binary(Op::Join, dst, a, b) if dst == a && a != b => {
                        let more = at!(b).clone();
                        let room = &mut self.room;
                        if !tri!(join_onto(&mut self.stack[base + a as usize], &more, |bytes| room.takes(bytes))) {
                            let x = at!(a).clone();
                            let v = tri!(binary(Op::Join, x, more, chunk.lines[pc - 1], &mut self.room));
                            at!(dst) = v;
                        }
                    }
                    // (A number read out of bytes, with how many in a place of its own: the
                    // place and how many are in two working places in a row.)
                    // (A text made of a list's bytes, laid out the same: the word's own
                    // Rust, as for the word called any other way.)
                    Ins::Binary(Op::TextN, dst, a, b) => {
                        let line = chunk.lines[pc - 1];
                        let mut given: [Value; 8] = core::array::from_fn(|_| Value::Nothing);
                        (given[0], given[1], given[2]) = (at!(a).clone(), at!(b).clone(), at!(b + 1).clone());
                        let v = tri!(self.kit_given(super::kit::MACHINE_AT as u16, super::kit::TEXT_AT as u16, given, 3, line, None));
                        at!(dst) = v.unwrap_or(Value::Nothing);
                    }
                    Ins::Binary(op, dst, a, b) if op.read_many().is_some() => {
                        let v = tri!(read_many(op, &[at!(a).clone(), at!(b).clone(), at!(b + 1).clone()], chunk.lines[pc - 1]));
                        at!(dst) = v;
                    }
                    Ins::Binary(op, dst, a, b) => {
                        let v = match (op, &at!(a), &at!(b)) {
                            (Op::AddW, Value::Whole(x), Value::Whole(y)) => x.checked_add(*y).map(Value::Whole),
                            (Op::SubW, Value::Whole(x), Value::Whole(y)) => x.checked_sub(*y).map(Value::Whole),
                            (Op::MulW, Value::Whole(x), Value::Whole(y)) => x.checked_mul(*y).map(Value::Whole),
                            (Op::AndW, Value::Whole(x), Value::Whole(y)) => Some(Value::Whole(x & y)),
                            (Op::OrW, Value::Whole(x), Value::Whole(y)) => Some(Value::Whole(x | y)),
                            (Op::XorW, Value::Whole(x), Value::Whole(y)) => Some(Value::Whole(x ^ y)),
                            (Op::AddU, Value::Whole(x), Value::Whole(y)) => Some(Value::Whole(x.wrapping_add(*y))),
                            (Op::SubU, Value::Whole(x), Value::Whole(y)) => Some(Value::Whole(x.wrapping_sub(*y))),
                            (Op::LtU, Value::Whole(x), Value::Whole(y)) => Some(Value::Truth((*x as u64) < (*y as u64))),
                            (Op::ShrU, Value::Whole(x), Value::Whole(y)) if (0..=63).contains(y) => Some(Value::Whole(((*x as u64) >> y) as i64)),
                            (Op::AddN, Value::Number(x), Value::Number(y)) => Some(Value::Number(x + y)),
                            (Op::SubN, Value::Number(x), Value::Number(y)) => Some(Value::Number(x - y)),
                            (Op::MulN, Value::Number(x), Value::Number(y)) => Some(Value::Number(x * y)),
                            (Op::DivN, Value::Number(x), Value::Number(y)) if *y != 0.0 => Some(Value::Number(x / y)),
                            (Op::LtW, Value::Whole(x), Value::Whole(y)) => Some(Value::Truth(x < y)),
                            (Op::LeW, Value::Whole(x), Value::Whole(y)) => Some(Value::Truth(x <= y)),
                            (Op::GtW, Value::Whole(x), Value::Whole(y)) => Some(Value::Truth(x > y)),
                            (Op::GeW, Value::Whole(x), Value::Whole(y)) => Some(Value::Truth(x >= y)),
                            (Op::LtN, Value::Number(x), Value::Number(y)) => Some(Value::Truth(x < y)),
                            (Op::GtN, Value::Number(x), Value::Number(y)) => Some(Value::Truth(x > y)),
                            _ => None,
                        };
                        let v = match v {
                            Some(v) => v,
                            // (Everything else, and whatever goes past what a whole
                            // number holds.)
                            None => {
                                let (x, y) = (at!(a).clone(), at!(b).clone());
                                tri!(binary(op, x, y, chunk.lines[pc - 1], &mut self.room))
                            }
                        };
                        at!(dst) = v;
                    }
                    // (Something compared with a text written out: the text is the program's
                    // constant of that number.)
                    Ins::BinaryK(op, dst, a, k) if op.of_constant().is_some() => {
                        let so = tri!(compare_constant(op, &at!(a), &self.constants, k));
                        at!(dst) = Value::Truth(so);
                    }
                    Ins::BinaryK(op, dst, a, k) => {
                        let k = k as i64;
                        let v = match (op, &at!(a)) {
                            (Op::AddW, Value::Whole(x)) => x.checked_add(k).map(Value::Whole),
                            (Op::SubW, Value::Whole(x)) => x.checked_sub(k).map(Value::Whole),
                            (Op::MulW, Value::Whole(x)) => x.checked_mul(k).map(Value::Whole),
                            (Op::AndW, Value::Whole(x)) => Some(Value::Whole(x & k)),
                            (Op::OrW, Value::Whole(x)) => Some(Value::Whole(x | k)),
                            (Op::XorW, Value::Whole(x)) => Some(Value::Whole(x ^ k)),
                            (Op::AddU, Value::Whole(x)) => Some(Value::Whole(x.wrapping_add(k))),
                            (Op::SubU, Value::Whole(x)) => Some(Value::Whole(x.wrapping_sub(k))),
                            (Op::LtU, Value::Whole(x)) => Some(Value::Truth((*x as u64) < (k as u64))),
                            (Op::ShrU, Value::Whole(x)) if (0..=63).contains(&k) => Some(Value::Whole(((*x as u64) >> k) as i64)),
                            (Op::ShrW, Value::Whole(x)) if (0..=63).contains(&k) => Some(Value::Whole(x >> k)),
                            (Op::LowW, Value::Whole(x)) if (0..=63).contains(&k) => Some(Value::Whole((*x as u64 & ((1u64 << k) - 1)) as i64)),
                            (Op::OnesW, Value::Whole(x)) => Some(Value::Whole(x.count_ones() as i64)),
                            (Op::FirstW, Value::Whole(x)) => Some(Value::Whole(x.trailing_zeros() as i64)),
                            (Op::LastW, Value::Whole(x)) => Some(Value::Whole(63 - x.leading_zeros() as i64)),
                            (Op::LtW, Value::Whole(x)) => Some(Value::Truth(*x < k)),
                            (Op::LeW, Value::Whole(x)) => Some(Value::Truth(*x <= k)),
                            (Op::GtW, Value::Whole(x)) => Some(Value::Truth(*x > k)),
                            (Op::GeW, Value::Whole(x)) => Some(Value::Truth(*x >= k)),
                            _ => None,
                        };
                        let v = match v {
                            Some(v) => v,
                            None => {
                                let x = at!(a).clone();
                                tri!(binary(op, x, Value::Whole(k), chunk.lines[pc - 1], &mut self.room))
                            }
                        };
                        at!(dst) = v;
                    }
                    Ins::BinaryF(op, dst, a, k) => {
                        let k = k as f64;
                        let v = match (op, &at!(a)) {
                            (Op::AddN, Value::Number(x)) => Value::Number(x + k),
                            (Op::SubN, Value::Number(x)) => Value::Number(x - k),
                            (Op::MulN, Value::Number(x)) => Value::Number(x * k),
                            (Op::LtN, Value::Number(x)) => Value::Truth(*x < k),
                            (Op::GtN, Value::Number(x)) => Value::Truth(*x > k),
                            (Op::SingleN, Value::Number(x)) => Value::Number(*x as f32 as f64),
                            (Op::Maths(which), Value::Number(x)) => Value::Number(super::kit::maths_number(which as u64, *x, k)),
                            (Op::FiniteN, Value::Number(x)) => Value::Truth(x.is_finite()),
                            (Op::AbsN, Value::Number(x)) => Value::Number(real::fabs(*x)),
                            (Op::NegN, Value::Number(x)) => Value::Number(-*x),
                            _ => {
                                let x = at!(a).clone();
                                tri!(binary(op, x, Value::Number(k), chunk.lines[pc - 1], &mut self.room))
                            }
                        };
                        at!(dst) = v;
                    }
                    Ins::Not(dst, a) => {
                        let v = !matches!(at!(a), Value::Truth(true));
                        at!(dst) = Value::Truth(v);
                    }
                    Ins::Field(dst, record, k) => {
                        let Value::Record(_, fields) = &at!(record) else { return broken() };
                        let v = fields[k as usize].clone();
                        at!(dst) = v;
                    }
                    Ins::Item(dst, list, index) => {
                        let Value::Whole(i) = at!(index) else { return broken() };
                        let v = match &at!(list) {
                            Value::List(items) => tri!(item(items, i, chunk.lines[pc - 1])),
                            Value::Bytes(b) => tri!(byte_item(b, i, chunk.lines[pc - 1])),
                            Value::Int16s(b) => tri!(byte_item(b, i, chunk.lines[pc - 1])),
                            Value::Int32s(b) => tri!(byte_item(b, i, chunk.lines[pc - 1])),
                            _ => return broken(),
                        };
                        at!(dst) = v;
                    }
                    Ins::Put(p, src) => {
                        let v = grab!(src);
                        tri!(self.put(&chunk.places[p as usize], base, v));
                    }
                    Ins::SetField(record, k, src) => {
                        let v = grab!(src);
                        let Value::Record(_, fields) = &mut self.stack[base + record as usize] else { return broken() };
                        tri!(own_row(fields, &mut self.room))[k as usize] = v;
                    }
                    Ins::SetItem(list, index, src) => {
                        let v = grab!(src);
                        let Value::Whole(i) = at!(index) else { return broken() };
                        let line = chunk.lines[pc - 1];
                        match &mut self.stack[base + list as usize] {
                            Value::List(items) => {
                                if i < 1 || i as u64 > items.len() as u64 {
                                    return stop(line, no_item(i, items.len()));
                                }
                                tri!(own(items, &mut self.room))[(i - 1) as usize] = v;
                            }
                            Value::Bytes(b) => tri!(put_packed(b, i, &v, line, &mut self.room)),
                            Value::Int16s(b) => tri!(put_packed(b, i, &v, line, &mut self.room)),
                            Value::Int32s(b) => tri!(put_packed(b, i, &v, line, &mut self.room)),
                            _ => return broken(),
                        }
                    }
                    Ins::Count(dst, of) => {
                        let n = match &at!(of) {
                            Value::List(items) => items.len() as i64,
                            Value::Table(t) => t.len() as i64,
                            Value::Text(t) => t.chars().count() as i64,
                            v => match packed_len(v) {
                                Some(n) => n as i64,
                                None => return broken(),
                            },
                        };
                        at!(dst) = Value::Whole(n);
                    }
                    Ins::Push(list, src) => {
                        let v = grab!(src);
                        match &mut self.stack[base + list as usize] {
                            Value::List(items) => {
                                tri!(grows(items, &mut self.room));
                                push_own(tri!(own(items, &mut self.room)), v);
                            }
                            Value::Bytes(b) => tri!(push_packed(b, &v, chunk.lines[pc - 1], &mut self.room)),
                            Value::Int16s(b) => tri!(push_packed(b, &v, chunk.lines[pc - 1], &mut self.room)),
                            Value::Int32s(b) => tri!(push_packed(b, &v, chunk.lines[pc - 1], &mut self.room)),
                            _ => return broken(),
                        }
                    }
                    Ins::Shared(which, list, dst) => {
                        let share = &chunk.shares[which as usize];
                        let items = match &at!(list) {
                            Value::List(items) if self.shares && items.len() >= super::cores::LEAST => Some(items.clone()),
                            _ => None,
                        };
                        if let Some(items) = items {
                            if let Some(answer) = tri!(self.share_question(share, base, &items, chunk.lines[pc - 1])) {
                                drop(items);
                                at!(list) = Value::Nothing;
                                at!(dst) = answer;
                                pc = share.to as usize;
                            }
                        }
                    }
                    Ins::Sorted(..) => tri!(self.plain(chunk, base, ins, chunk.lines[pc - 1])),

                    // ---- which instruction is next ----
                    Ins::Jump(to) => pc = to as usize,
                    Ins::If(r, to) => {
                        if matches!(at!(r), Value::Truth(true)) {
                            pc = to as usize;
                        }
                    }
                    Ins::Unless(r, to) => {
                        if !matches!(at!(r), Value::Truth(true)) {
                            pc = to as usize;
                        }
                    }
                    Ins::IfOp(op, a, b, to) => {
                        if tri!(compare(op, &at!(a), &at!(b))) {
                            pc = to as usize;
                        }
                    }
                    Ins::UnlessOp(op, a, b, to) => {
                        if !tri!(compare(op, &at!(a), &at!(b))) {
                            pc = to as usize;
                        }
                    }
                    Ins::IfOpK(op, a, k, to) if op.of_constant().is_some() => {
                        if tri!(compare_constant(op, &at!(a), &self.constants, k)) {
                            pc = to as usize;
                        }
                    }
                    Ins::UnlessOpK(op, a, k, to) if op.of_constant().is_some() => {
                        if !tri!(compare_constant(op, &at!(a), &self.constants, k)) {
                            pc = to as usize;
                        }
                    }
                    Ins::IfOpK(op, a, k, to) => {
                        if compare_k(op, &at!(a), k as i64) {
                            pc = to as usize;
                        }
                    }
                    Ins::UnlessOpK(op, a, k, to) => {
                        if !compare_k(op, &at!(a), k as i64) {
                            pc = to as usize;
                        }
                    }
                    Ins::IfOpF(op, a, k, to) => {
                        if compare_f(op, &at!(a), k as f64) {
                            pc = to as usize;
                        }
                    }
                    Ins::UnlessOpF(op, a, k, to) => {
                        if !compare_f(op, &at!(a), k as f64) {
                            pc = to as usize;
                        }
                    }
                    Ins::IfNothing(r, to) => {
                        if matches!(at!(r), Value::Nothing) {
                            pc = to as usize;
                        }
                    }
                    Ins::IfSome(r, to) => {
                        if !matches!(at!(r), Value::Nothing) {
                            pc = to as usize;
                        }
                    }
                    Ins::Round => round!(pc),

                    // ---- loops ----
                    Ins::EachNext(list, slot, to) => {
                        let Value::Whole(i) = at!(list + 1) else { return broken() };
                        let next = match &at!(list) {
                            Value::List(items) => items.get(i as usize).cloned(),
                            Value::Bytes(b) => b.get(i as usize).map(|x| Value::Whole(*x as i64)),
                            Value::Int16s(b) => b.get(i as usize).map(|x| Value::Whole(*x as i64)),
                            Value::Int32s(b) => b.get(i as usize).map(|x| Value::Whole(*x as i64)),
                            _ => return broken(),
                        };
                        match next {
                            Some(v) => {
                                at!(slot) = v;
                                at!(list + 1) = Value::Whole(i + 1);
                                round!(pc);
                            }
                            None => pc = to as usize,
                        }
                    }
                    Ins::EntryNext(table, to) => {
                        let first = base + table as usize;
                        if tri!(next_entry(&mut self.stack[first..first + 4])) {
                            round!(pc);
                        } else {
                            pc = to as usize;
                        }
                    }
                    Ins::RangeStart(r) => {
                        if matches!(at!(r + 2), Value::Whole(0)) {
                            return stop(chunk.lines[pc - 1], "a step of 0 would never get there");
                        }
                    }
                    Ins::RangeNext(r, slot, to) => {
                        let (Value::Whole(i), Value::Whole(end), Value::Whole(by)) = (&at!(r), &at!(r + 1), &at!(r + 2)) else { return broken() };
                        let (i, end, by) = (*i, *end, *by);
                        if (by > 0 && i <= end) || (by < 0 && i >= end) {
                            at!(slot) = Value::Whole(i);
                            round!(pc);
                        } else {
                            pc = to as usize;
                        }
                    }
                    Ins::RangeStep(r, to) => {
                        let (Value::Whole(i), Value::Whole(by)) = (&at!(r), &at!(r + 2)) else { return broken() };
                        if let Some(next) = i.checked_add(*by) {
                            at!(r) = Value::Whole(next);
                            pc = to as usize;
                        }
                    }
                    Ins::RepeatNext(left, to) => {
                        let Value::Whole(n) = at!(left) else { return broken() };
                        if n > 0 {
                            at!(left) = Value::Whole(n - 1);
                            round!(pc);
                        } else {
                            pc = to as usize;
                        }
                    }
                    Ins::ChangeOpen(p, slot, state) => {
                        let mut steps = Vec::new();
                        let root = base + tri!(self.steps(&chunk.places[p as usize], base, &mut steps)) as usize;
                        let count = match tri!(place(&mut self.stack, &mut self.room, root, &steps)) {
                            Value::List(items) => items.len(),
                            v => match packed_len(v) {
                                Some(n) => n,
                                None => return broken(),
                            },
                        };
                        let frames = self.now.frames.len() as u32;
                        // How the loop stands is kept in three places of the frame: how
                        // many items it has taken out, whether one is out now, and how
                        // many there were to begin with.
                        let state = base + state as usize;
                        self.stack[state] = Value::Whole(0);
                        self.stack[state + 1] = Value::Truth(false);
                        self.stack[state + 2] = Value::Whole(count as i64);
                        self.now.outs.push(Out { frames, at: base + slot as usize, root, steps, out: false, looped: true, state });
                    }
                    Ins::ChangeNext(to) | Ins::ChangeNextIn(_, _, to) => {
                        let Some(o) = self.now.outs.last().filter(|o| o.looped) else { return broken() };
                        let state = o.state;
                        let (Value::Whole(item), Value::Whole(count)) = (&self.stack[state], &self.stack[state + 2]) else { return broken() };
                        let (item, count): (i64, i64) = (*item, *count);
                        if item < count {
                            tri!(self.step(0));
                            let Some(o) = self.now.outs.last_mut() else { return broken() };
                            // The item out of the list, to be worked on.
                            o.steps.push(Step::Item(item + 1, 0));
                            let taken = take_from(&mut self.stack, &mut self.room, o.root, &o.steps);
                            o.steps.pop();
                            match taken {
                                Ok(v) => {
                                    let at = o.at;
                                    self.stack[at] = v;
                                    self.stack[state] = Value::Whole(item + 1);
                                    self.stack[state + 1] = Value::Truth(true);
                                }
                                Err(e) => return Err(at_line(e, chunk.lines[pc - 1])),
                            }
                        } else {
                            self.now.outs.pop();
                            pc = to as usize;
                        }
                    }
                    Ins::ChangeBack | Ins::ChangeBackIn(..) => {
                        let Some(o) = self.now.outs.last_mut().filter(|o| o.looped) else { return broken() };
                        let state = o.state;
                        if matches!(self.stack[state + 1], Value::Truth(true)) {
                            let Value::Whole(item) = self.stack[state] else { return broken() };
                            let v = core::mem::replace(&mut self.stack[o.at], Value::Nothing);
                            o.steps.push(Step::Item(item, 0));
                            let put = put_in(&mut self.stack, &mut self.room, o.root, &o.steps, v);
                            o.steps.pop();
                            if let Err(e) = put {
                                return Err(at_line(e, chunk.lines[pc - 1]));
                            }
                            self.stack[state + 1] = Value::Truth(false);
                        }
                    }
                    Ins::ChangeClose => {
                        self.now.outs.pop();
                    }

                    // ---- `when` ----
                    Ins::UnlessCase(subject, k, to) => {
                        if !matches!(&at!(subject), Value::Case(_, case, _) if *case as u32 == k) {
                            pc = to as usize;
                        }
                    }
                    Ins::Held(dst, subject, k) => {
                        let v = match &at!(subject) {
                            Value::Case(_, _, Some(held)) => held.get(k as usize).cloned().unwrap_or(Value::Nothing),
                            _ => Value::Nothing,
                        };
                        at!(dst) = v;
                    }

                    // ---- calls ----
                    Ins::Open(p) => {
                        let mut steps = Vec::new();
                        let root = base + tri!(self.steps(&chunk.places[p as usize], base, &mut steps)) as usize;
                        self.now.found.push((root, steps));
                    }
                    Ins::Call(f, args, dst) => {
                        // (Counted before anything is moved: a task put down here comes
                        // back to this instruction.)
                        round!(pc - 1);
                        let line = chunk.lines[pc - 1];
                        let callee = &code.chunks[f as usize];
                        let top = self.stack.len();
                        if self.now.frames.len() as u32 >= self.limits.depth || top > STACK_MOST {
                            return stop(line, format!("`{}` was called with {} calls already inside each other, and there's no room for more (does something keep calling itself?)", code.functions[f as usize].name, self.now.frames.len()));
                        }
                        self.stack.places(top + callee.slots as usize);
                        for k in 0..callee.params as usize {
                            let v = core::mem::replace(&mut self.stack[base + args as usize + k], Value::Nothing);
                            self.stack[top + k] = v;
                        }
                        if !callee.changes.is_empty() {
                            if let Err(e) = self.hand_over(callee, &code.functions[f as usize].name, top, line) {
                                self.stack.let_go_down_to(top);
                                return Err(at_line(e, line));
                            }
                        }
                        #[cfg(feature = "counted")]
                        super::native::asked::called(f, (0..callee.params as usize).map(|k| self.stack[top + k].clone()));
                        keep_place!(pc);
                        self.now.frames.push(Frame { chunk: f, pc: 0, base: top as u32, dst });
                        continue 'frame;
                    }
                    Ins::Return(r) => give_back!(grab!(r)),
                    Ins::ReturnNothing => give_back!(Value::Nothing),
                    Ins::Fail(r) => {
                        let Value::Text(why) = grab!(r) else { return broken() };
                        match self.now.handlers.pop() {
                            Some(h) => {
                                tri!(self.caught(h, why));
                                continue 'frame;
                            }
                            None => return Err(Halt::Fail(why, chunk.lines[pc - 1])),
                        }
                    }
                    Ins::Try(to, slot) => {
                        let h = Handler { frames: self.now.frames.len() as u32, to, slot, outs: self.now.outs.len() as u32, found: self.now.found.len() as u32 };
                        self.now.handlers.push(h);
                    }
                    Ins::Tried => {
                        self.now.handlers.pop();
                    }
                    Ins::Kit(k, f, n, args, dst) => {
                        let line = chunk.lines[pc - 1];
                        let n = (n as usize).min(8);
                        // Alone, a wait is simply waited out. With others going, whoever
                        // runs the program is asked, and asked again after the others' turns.
                        let alone = self.awake <= 1 && !self.now.again;
                        let mut given: [Value; 8] = core::array::from_fn(|_| Value::Nothing);
                        for (j, slot) in given.iter_mut().enumerate().take(n) {
                            *slot = if alone { core::mem::replace(&mut at!(args + j as u32), Value::Nothing) } else { at!(args + j as u32).clone() };
                        }
                        let soon = if alone { None } else { Some((self.now.id, self.now.again)) };
                        match tri!(self.kit_given(k, f, given, n, line, soon)) {
                            Some(v) => {
                                for j in 0..n {
                                    at!(args + j as u32) = Value::Nothing;
                                }
                                if dst != NOWHERE {
                                    at!(dst) = v;
                                }
                                self.now.again = false;
                                if !alone && super::kit::KITS[k as usize].functions[f as usize].waits == super::kit::Waits::Always {
                                    keep_place!(pc);
                                    return Ok(Turn::Waited);
                                }
                            }
                            None => {
                                self.now.again = true;
                                keep_place!(pc - 1);
                                return Ok(Turn::Parked);
                            }
                        }
                    }
                    Ins::Ask(dst, question) => {
                        let line = chunk.lines[pc - 1];
                        let alone = self.awake <= 1 && !self.now.again;
                        let Value::Text(q) = (if alone { grab!(question) } else { at!(question).clone() }) else { return broken() };
                        let answer = if alone {
                            self.room.host.ask(&q).map(Some)
                        } else {
                            self.room.host.ask_soon(self.now.id, self.now.again, &q)
                        };
                        match answer {
                            Ok(Some(answer)) => {
                                tri!(self.room.takes(answer.len() + HEAD));
                                if !alone && question >= locals {
                                    at!(question) = Value::Nothing;
                                }
                                at!(dst) = Value::Text(Counted::new(answer));
                                self.now.again = false;
                                if !alone {
                                    keep_place!(pc);
                                    return Ok(Turn::Waited);
                                }
                            }
                            Ok(None) => {
                                self.now.again = true;
                                keep_place!(pc - 1);
                                return Ok(Turn::Parked);
                            }
                            Err(why) => return stop(line, why),
                        }
                    }
                    Ins::Show(r) => {
                        let v = grab!(r);
                        let line = tri!(self.shown(&v));
                        self.room.host.show(&line);
                    }

                    // ---- several things at once ----
                    Ins::Start(f, args, dst) => {
                        let line = chunk.lines[pc - 1];
                        if self.queue.len() >= TASKS_MOST {
                            return stop(line, "more than a thousand things are going on at once");
                        }
                        let callee = &code.chunks[f as usize];
                        tri!(self.room.takes(callee.slots as usize * VALUE + 4 * HEAD));
                        let mut stack = Stack::default();
                        stack.places(callee.slots as usize);
                        for k in 0..callee.params {
                            stack[k as usize] = core::mem::replace(&mut at!(args + k), Value::Nothing);
                        }
                        let id = self.next_task_id();
                        let into = if dst == NOWHERE { usize::MAX } else { base + dst as usize };
                        let frames = alloc::vec![Frame { chunk: f, pc: 0, base: 0, dst: NOWHERE }];
                        self.queue.push_back(Task { id, stack, frames, parent: self.now.id, into, ..Task::default() });
                        self.now.children += 1;
                        self.awake += 1;
                    }
                    Ins::Join => {
                        // (Tasks that only work values out are done on the cores, if there
                        // are cores: then there's nothing left to wait for.)
                        if self.now.children > 1 && self.shares {
                            tri!(self.share_tasks(chunk.lines[pc - 1]));
                        }
                        if self.now.children > 0 {
                            keep_place!(pc);
                            self.now.joining = true;
                            self.awake = self.awake.saturating_sub(1);
                            return Ok(Turn::Joining);
                        }
                    }

                    // ---- stepping ----
                    Ins::Line => {
                        let line = chunk.lines[pc - 1];
                        keep_place!(pc);
                        let (stack, frames, task) = (&self.stack, &self.now.frames, self.now.id);
                        // What whoever runs the program may ask for while it's kept here:
                        // 0 the names in sight, 1 the calls, 2 + n the names in sight n
                        // calls out.
                        let seen = |what: u32| -> Vec<(String, String)> {
                            // (The frames, innermost first: each with the line it's at.)
                            let at = |k: usize| -> Option<(&Chunk, usize, u32)> {
                                let f = frames.get(frames.len().checked_sub(1 + k)?)?;
                                let c = code.chunks.get(f.chunk as usize)?;
                                let at_line = if k == 0 { line } else { c.lines.get((f.pc as usize).saturating_sub(1)).copied().unwrap_or(0) };
                                Some((c, f.base as usize, at_line))
                            };
                            match what {
                                1 => (0..frames.len()).filter_map(|k| at(k)).map(|(c, _, l)| (c.name.clone(), alloc::format!("{}", l))).collect(),
                                0 => in_sight(code, chunk, stack, base, line),
                                n => at(n as usize - 2).map(|(c, b, l)| in_sight(code, c, stack, b, l)).unwrap_or_default(),
                            }
                        };
                        let queue = &self.queue;
                        let going = |which: u32| which == task || queue.iter().any(|t| t.id == which);
                        let here = Line { line, task, depth: frames.len() as u32, seen: &seen, going: &going };
                        if let Err(why) = self.room.host.line(&here) {
                            return stop(line, why);
                        }
                    }

                    // ---- a window's description ----
                    Ins::ColumnOpen => self.building.push(Vec::new()),
                    Ins::ColumnClose(row) => {
                        let inside = self.building.pop().unwrap_or_default();
                        tri!(self.thing(if row { Widget::Row(inside) } else { Widget::Column(inside) }));
                    }
                    Ins::Label(words) => {
                        let Value::Text(words) = grab!(words) else { return broken() };
                        tri!(self.thing(Widget::Label(words)));
                    }
                    Ins::Button(words, does, floor) => {
                        let Value::Text(words) = grab!(words) else { return broken() };
                        let n = code.app.as_ref().map_or(0, |a| a.remembers as usize);
                        let kept: Vec<Value> = self.stack[base + n..base + (floor as usize).max(n)].to_vec();
                        tri!(self.room.takes(kept.len() * VALUE + HEAD));
                        self.actions.push(Action::Press(does, kept));
                        tri!(self.thing(Widget::Button(words, self.actions.len() as u32 - 1)));
                    }
                    Ins::TypeOn(words, slot, lines) => {
                        let Value::Text(words) = grab!(words) else { return broken() };
                        let Value::Text(now) = &at!(slot) else { return broken() };
                        let now = now.clone();
                        self.actions.push(Action::Set(slot));
                        tri!(self.thing(Widget::Field(words, now, self.actions.len() as u32 - 1, lines.max(1))));
                    }
                    Ins::Slider(words, range, slot) => {
                        let Value::Text(words) = grab!(words) else { return broken() };
                        let (Value::Number(least), Value::Number(most)) = (grab!(range), grab!(range + 1)) else { return broken() };
                        if !least.is_finite() || !most.is_finite() || least == most {
                            return stop(chunk.lines[pc - 1], "a slider goes from one number to another (its least and its most are the same, or aren't numbers at all)");
                        }
                        let (whole, slot) = (slot >> 31 != 0, slot & 0x7FFF_FFFF);
                        let now = match at!(slot) {
                            Value::Whole(w) => w as f64,
                            Value::Number(n) => n,
                            _ => return broken(),
                        };
                        self.actions.push(Action::Slide(slot, whole, least, most));
                        tri!(self.thing(Widget::Slider(words, least, most, now, whole, self.actions.len() as u32 - 1)));
                    }
                    Ins::Tick(words, slot) => {
                        let Value::Text(words) = grab!(words) else { return broken() };
                        let Value::Truth(on) = at!(slot) else { return broken() };
                        self.actions.push(Action::Set(slot));
                        tri!(self.thing(Widget::Tick(words, on, self.actions.len() as u32 - 1)));
                    }
                    Ins::Space => tri!(self.thing(Widget::Space)),
                    Ins::Every(seconds, does, floor) => {
                        let Value::Number(every) = grab!(seconds) else { return broken() };
                        if !(every >= 0.01 && every <= 86_400.0) {
                            return stop(chunk.lines[pc - 1], "`every` wants from a hundredth of a second to a day");
                        }
                        let n = code.app.as_ref().map_or(0, |a| a.remembers as usize);
                        let kept: Vec<Value> = self.stack[base + n..base + (floor as usize).max(n)].to_vec();
                        tri!(self.room.takes(kept.len() * VALUE + HEAD));
                        self.actions.push(Action::Press(does, kept));
                        tri!(self.thing(Widget::Every(every, self.actions.len() as u32 - 1)));
                    }
                    Ins::Pick(words, slot) => {
                        let Value::List(items) = grab!(words) else { return broken() };
                        let Value::Whole(now) = at!(slot) else { return broken() };
                        tri!(self.room.takes(items.len() * VALUE + HEAD));
                        let mut list = Vec::with_capacity(items.len());
                        for item in items.iter() {
                            let Value::Text(t) = item else { return broken() };
                            list.push(t.clone());
                        }
                        self.actions.push(Action::Set(slot));
                        tri!(self.thing(Widget::Pick(list, now, self.actions.len() as u32 - 1)));
                    }
                    Ins::Typed(does, floor, at) => {
                        let n = code.app.as_ref().map_or(0, |a| a.remembers as usize);
                        let kept: Vec<Value> = self.stack[base + n..base + (floor as usize).max(n)].to_vec();
                        tri!(self.room.takes(kept.len() * VALUE + HEAD));
                        // (The top two bits: 2, what opening the app at one of its things
                        // does; 1, what closing its window does.)
                        let (which, at) = (at >> 30, at & 0x3FFF_FFFF);
                        self.actions.push(if which == 1 { Action::Press(does, kept) } else { Action::Key(does, kept, at) });
                        let id = self.actions.len() as u32 - 1;
                        tri!(self.thing(match which {
                            2 => Widget::Opened(id),
                            1 => Widget::Closing(id),
                            _ => Widget::Keys(id),
                        }));
                    }
                    Ins::CanvasOpen(wide, tall) => {
                        let line = chunk.lines[pc - 1];
                        if !self.canvases.is_empty() {
                            return stop(line, "a canvas can't be drawn while another is being drawn");
                        }
                        // (One that fills its window: as big as there's room for now.)
                        self.held.fills = wide == 0;
                        let (wide, tall) = if wide == 0 {
                            let (w, h) = self.room.host.canvas_room();
                            (w.clamp(16, 2000), h.clamp(16, 2000))
                        } else {
                            (wide, tall)
                        };
                        match self.room.host.canvas(wide, tall) {
                            Ok(picture) => self.canvases.push((wide, tall, picture)),
                            Err(why) => return stop(line, why),
                        }
                    }
                    Ins::CanvasHeld(does, floor, at) => {
                        // (As a press, kept until the canvas's end makes the canvas.)
                        let (which, at) = (at >> 30, at & 0x3FFF_FFFF);
                        let n = code.app.as_ref().map_or(0, |a| a.remembers as usize);
                        let kept: Vec<Value> = self.stack[base + n..base + (floor as usize).max(n)].to_vec();
                        tri!(self.room.takes(kept.len() * VALUE + HEAD));
                        self.actions.push(Action::PressAt(does, kept, at));
                        let id = Some(self.actions.len() as u32 - 1);
                        match which {
                            2 => self.held.released = id,
                            1 => self.held.scrolled = id,
                            _ => self.held.dragged = id,
                        }
                    }
                    Ins::CanvasClose(does, floor, at) => {
                        let Some((wide, tall, picture)) = self.canvases.pop() else { return broken() };
                        self.room.host.canvas_done();
                        let mut held = core::mem::take(&mut self.held);
                        if does != NOWHERE {
                            let n = code.app.as_ref().map_or(0, |a| a.remembers as usize);
                            let kept: Vec<Value> = self.stack[base + n..base + (floor as usize).max(n)].to_vec();
                            tri!(self.room.takes(kept.len() * VALUE + HEAD));
                            self.actions.push(Action::PressAt(does, kept, at));
                            held.pressed = Some(self.actions.len() as u32 - 1);
                        }
                        tri!(self.thing(Widget::Canvas(wide, tall, picture, held)));
                    }
                    Ins::WindowClose(title, size, slot) => {
                        let Value::Text(words) = grab!(title) else { return broken() };
                        let inside = self.building.pop().unwrap_or_default();
                        self.actions.push(Action::Set(slot));
                        tri!(self.thing(Widget::Window(words, (size >> 20, (size >> 8) & 0xFFF), inside, self.actions.len() as u32 - 1, size & 255)));
                    }
                    Ins::DialogClose(title) | Ins::MenuClose(title) => {
                        let Value::Text(words) = grab!(title) else { return broken() };
                        let inside = self.building.pop().unwrap_or_default();
                        tri!(self.thing(if matches!(ins, Ins::DialogClose(_)) { Widget::Dialog(words, inside) } else { Widget::Menu(words, inside) }));
                    }
                }
                ins = quick[pc];
            }
        }
    }

    // ---- expressions ------------------------------------------------------------------------

    /// A value worked out. (This calls itself as deep as values are written inside each other,
    /// so it's kept small: whatever needs room of its own to work in is done elsewhere.)
    fn eval(&mut self, e: &Expr, base: usize) -> Res<Value> {
        Ok(match e {
            Expr::Whole(v) => Value::Whole(*v),
            Expr::Number(v) => Value::Number(*v),
            Expr::Truth(v) => Value::Truth(*v),
            Expr::Text(t) => Value::Text(t.clone()),
            Expr::Nothing => Value::Nothing,
            Expr::Local(s) => self.stack[base + *s as usize].clone(),
            Expr::Take(s) => core::mem::replace(&mut self.stack[base + *s as usize], Value::Nothing),
            Expr::Constant(k) => match self.constants.get(*k as usize) {
                Some(v) => v.clone(),
                None => return broken(),
            },
            Expr::Field(inner, k) => {
                // (A local's field without first sharing the whole record.)
                if let Expr::Local(s) = &**inner {
                    if let Value::Record(_, fields) = &self.stack[base + *s as usize] {
                        return Ok(fields[*k as usize].clone());
                    }
                }
                match self.eval(inner, base)? {
                    Value::Record(_, fields) => fields[*k as usize].clone(),
                    _ => return broken(),
                }
            }
            Expr::Item(list, index, line) => {
                let Value::Whole(i) = self.eval(index, base)? else { return broken() };
                if let Expr::Local(s) = &**list {
                    match &self.stack[base + *s as usize] {
                        Value::List(items) => return item(items, i, *line),
                        Value::Bytes(b) => return byte_item(b, i, *line),
                        Value::Int16s(b) => return byte_item(b, i, *line),
                        Value::Int32s(b) => return byte_item(b, i, *line),
                        _ => {}
                    }
                }
                match self.eval(list, base)? {
                    Value::List(items) => return item(&items, i, *line),
                    Value::Bytes(b) => return byte_item(&b, i, *line),
                    Value::Int16s(b) => return byte_item(&b, i, *line),
                    Value::Int32s(b) => return byte_item(&b, i, *line),
                    _ => return broken(),
                }
            }
            Expr::Entry(table, key) => {
                let key = self.eval(key, base)?;
                if let Expr::Local(s) = &**table {
                    if let Value::Table(t) = &self.stack[base + *s as usize] {
                        return entry(t, key);
                    }
                }
                match self.eval(table, base)? {
                    Value::Table(t) => return entry(&t, key),
                    _ => return broken(),
                }
            }
            // (Calls of the program's own functions, and `try`, are instructions: none is
            // left in a tree.)
            Expr::Call(..) | Expr::Try(..) => return broken(),
            Expr::Builtin(b, args, line) => return self.builtin(*b, args, base, *line),
            Expr::Kit(k, f, args, line) => return self.kit(*k, *f, args, base, *line),
            Expr::Kept(name, ty, line) => return self.kept(name, ty, base, *line),
            Expr::From(q) => return self.query(q, base),
            Expr::Colour(c) => Value::Colour(*c),
            Expr::Record(..) | Expr::Case(..) | Expr::List(_) | Expr::Table(_) | Expr::Pieces(_) => return self.make(e, base),
            Expr::Neg(inner, _, line) => match self.eval(inner, base)? {
                Value::Whole(w) => match w.checked_neg() {
                    Some(n) => Value::Whole(n),
                    None => return stop(*line, TOO_BIG),
                },
                Value::Number(n) => Value::Number(-n),
                _ => return broken(),
            },
            Expr::Not(inner) => Value::Truth(!matches!(self.eval(inner, base)?, Value::Truth(true))),
            Expr::And(l, r) => Value::Truth(matches!(self.eval(l, base)?, Value::Truth(true)) && matches!(self.eval(r, base)?, Value::Truth(true))),
            Expr::Or(l, r) => Value::Truth(matches!(self.eval(l, base)?, Value::Truth(true)) || matches!(self.eval(r, base)?, Value::Truth(true))),
            Expr::Binary(op, l, r, line) => {
                let a = self.eval(l, base)?;
                let b = self.eval(r, base)?;
                // The commonest, done here; everything else (and whatever goes past what a
                // whole number holds) in `binary`.
                match (op, &a, &b) {
                    (Op::AddW, Value::Whole(x), Value::Whole(y)) => {
                        if let Some(v) = x.checked_add(*y) {
                            return Ok(Value::Whole(v));
                        }
                    }
                    (Op::SubW, Value::Whole(x), Value::Whole(y)) => {
                        if let Some(v) = x.checked_sub(*y) {
                            return Ok(Value::Whole(v));
                        }
                    }
                    (Op::LtW, Value::Whole(x), Value::Whole(y)) => return Ok(Value::Truth(x < y)),
                    (Op::LeW, Value::Whole(x), Value::Whole(y)) => return Ok(Value::Truth(x <= y)),
                    (Op::GtW, Value::Whole(x), Value::Whole(y)) => return Ok(Value::Truth(x > y)),
                    (Op::AddN, Value::Number(x), Value::Number(y)) => return Ok(Value::Number(x + y)),
                    (Op::SubN, Value::Number(x), Value::Number(y)) => return Ok(Value::Number(x - y)),
                    (Op::MulN, Value::Number(x), Value::Number(y)) => return Ok(Value::Number(x * y)),
                    (Op::LtN, Value::Number(x), Value::Number(y)) => return Ok(Value::Truth(x < y)),
                    (Op::GtN, Value::Number(x), Value::Number(y)) => return Ok(Value::Truth(x > y)),
                    _ => {}
                }
                return binary(*op, a, b, *line, &mut self.room);
            }
            Expr::OrElse(l, r) => match self.eval(l, base)? {
                Value::Nothing => return self.eval(r, base),
                v => v,
            },
        })
    }

    /// Something made of other values: a record, a case that holds things, a list, a table,
    /// a text with worked-out parts.
    #[inline(never)]
    fn make(&mut self, e: &Expr, base: usize) -> Res<Value> {
        let row = |m: &mut Self, of: &[Expr]| -> Res<Row<Value>> {
            m.room.takes(of.len() * VALUE + HEAD)?;
            Row::try_of(of.len(), |k| m.eval(&of[k], base))
        };
        Ok(match e {
            Expr::Record(r, fields) => Value::Record(*r, row(self, fields)?),
            Expr::Case(c, k, held) if held.is_empty() => Value::Case(*c as u16, *k as u16, None),
            Expr::Case(c, k, held) => Value::Case(*c as u16, *k as u16, Some(row(self, held)?)),
            Expr::List(items) => {
                self.room.takes(items.len() * VALUE + HEAD)?;
                let mut out = Vec::with_capacity(items.len());
                for e in items {
                    out.push(self.eval(e, base)?);
                }
                Value::List(Counted::new(Items(out)))
            }
            Expr::Table(pairs) => {
                self.room.takes(pairs.len() * ENTRY + HEAD)?;
                let mut out = BTreeMap::new();
                for (k, v) in pairs {
                    let key = key_of(self.eval(k, base)?)?;
                    out.insert(key, self.eval(v, base)?);
                }
                Value::Table(Counted::new(Entries(out)))
            }
            Expr::Pieces(pieces) => {
                let mut out = String::new();
                for p in pieces {
                    match p {
                        TextPiece::Lit(s) => {
                            self.room.takes(s.len())?;
                            out.push_str(s);
                        }
                        TextPiece::Code(e) => match self.eval(e, base)? {
                            Value::Text(t) => {
                                self.room.takes(t.len())?;
                                out.push_str(&t);
                            }
                            v => {
                                let before = out.len();
                                text_in(self.code, &v, false, 0, before + SHOWN_LONG, &mut out);
                                self.room.takes(out.len() - before)?;
                            }
                        },
                    }
                }
                Value::Text(Counted::new(out))
            }
            _ => return broken(),
        })
    }

    /// One of a sub-language's functions (`kit.rs`), in a tree: what it's given worked out,
    /// then done.
    #[inline(never)]
    fn kit(&mut self, k: u16, f: u16, args: &[Expr], base: usize, line: u32) -> Res<Value> {
        // One of `machine`'s words that are worked out here, given one to four things (all
        // of them but a few): what it's given is worked out into a row just that long. (A
        // row of eight places, most of them holding nothing, was made, handed on whole and
        // let go of at every word: a quarter of such a word's time, by the profiler.)
        if k as usize == super::kit::MACHINE_AT && super::kit::MACHINE_HERE.get(f as usize) == Some(&true) {
            match args {
                [a] => {
                    let given = [self.eval(a, base)?];
                    self.step(line)?;
                    return self.machine_given(f, &given, line);
                }
                [a, b] => {
                    let a = self.eval(a, base)?;
                    let given = [a, self.eval(b, base)?];
                    self.step(line)?;
                    return self.machine_given(f, &given, line);
                }
                [a, b, c] => {
                    let a = self.eval(a, base)?;
                    let b = self.eval(b, base)?;
                    let given = [a, b, self.eval(c, base)?];
                    self.step(line)?;
                    return self.machine_given(f, &given, line);
                }
                [a, b, c, d] => {
                    let a = self.eval(a, base)?;
                    let b = self.eval(b, base)?;
                    let c = self.eval(c, base)?;
                    let given = [a, b, c, self.eval(d, base)?];
                    self.step(line)?;
                    return self.machine_given(f, &given, line);
                }
                _ => {}
            }
        }
        let mut given: [Value; 8] = core::array::from_fn(|_| Value::Nothing);
        let n = args.len().min(given.len());
        for (slot, a) in given.iter_mut().zip(args) {
            *slot = self.eval(a, base)?;
        }
        Ok(self.kit_given(k, f, given, n, line, None)?.unwrap_or(Value::Nothing))
    }

    /// One of `machine`'s words that are worked out here, by its place among the
    /// sub-language's words, given what it takes: what it's given is counted (what it makes
    /// is about as big), and what it gives looked at, as `kit_given` does for any word.
    fn machine_given(&mut self, f: u16, given: &[Value], line: u32) -> Res<Value> {
        for v in given {
            match v {
                Value::List(items) => self.room.takes(items.len() * VALUE + HEAD)?,
                Value::Bytes(b) => self.room.takes(b.len() + HEAD)?,
                Value::Int16s(b) => self.room.takes(b.len() * 2 + HEAD)?,
                Value::Int32s(b) => self.room.takes(b.len() * 4 + HEAD)?,
                Value::Text(words) => self.room.takes(words.len() * VALUE + HEAD)?,
                _ => {}
            }
        }
        let word = &super::kit::MACHINE.functions[f as usize];
        match super::kit::machine_at(f as usize, given) {
            Some(Ok(v)) if !answers(word.gives, &v) => stop(line, format!("`{}` was answered with something that isn't what it gives (what's running this program went wrong)", word.name)),
            Some(Ok(v)) => Ok(v),
            Some(Err(why)) => stop(line, why),
            None => stop(line, format!("Bravo itself went wrong here (`{}` isn't done here)", word.name)),
        }
    }

    /// One of a sub-language's functions, given what it takes: done here if it's one
    /// anybody can do, else by whoever runs the program. `soon`: one task of several is
    /// asking (its number, and whether it has asked before), and mustn't be made to wait
    /// here; then `None` is "not yet".
    #[inline(never)]
    fn kit_given(&mut self, k: u16, f: u16, mut given: [Value; 8], n: usize, line: u32, soon: Option<(u32, bool)>) -> Res<Option<Value>> {
        self.step(line)?;
        // One of `machine`'s words that are worked out here (all but the files' and what the
        // computer says of itself): reached by its place, with none of what the other
        // sub-languages' words need looked into (`machine_given`).
        if k as usize == super::kit::MACHINE_AT && super::kit::MACHINE_HERE.get(f as usize) == Some(&true) {
            return self.machine_given(f, &given[..n], line).map(Some);
        }
        let the = super::kit::KITS[k as usize];
        let mut function = the.functions[f as usize].name;
        // What's kept is files in the program's own folder, and whoever runs the program
        // only ever sees those: a file's name (looked over here, so that it's the same
        // everywhere what can be one) and words. `keep`: the value as words first
        // (`keep.rs`).
        // (And a file read or written as bytes, by `machine`.)
        // (Not the words that reach past the program's folder, `files_of`, `open_file` and
        // `pdf_words`: theirs are the names files have in Theos storage, which whoever runs
        // the program looks up.)
        if (the.name == "store" && !matches!(function, "file_names" | "files_of" | "open_file" | "pdf_words")) || (the.name == "machine" && matches!(function, "read_bytes" | "write_bytes")) {
            let file = match &given[0] {
                Value::Text(name) => super::kit::file_name(name),
                _ => None,
            };
            match file {
                Some(file) => given[0] = Value::Text(Counted::new(file)),
                None => return stop(line, format!("{} can't be a name to keep things under", in_quotes(&given[0]))),
            }
            if function == "keep" {
                match super::keep::write(self.code, &given[1]) {
                    Ok(words) => {
                        self.room.takes(words.len() + HEAD)?;
                        given[1] = Value::Text(Counted::new(words));
                    }
                    Err(why) => return stop(line, format!("this can't be kept: {}", why)),
                }
                function = "write_file";
            }
        }
        // (A note's name: looked over here for the same reason.)
        if (the.name, function) == ("sound", "note") {
            if let Value::Text(name) = &given[0] {
                if super::kit::pitch(name).is_none() {
                    return stop(line, format!("{} isn't a note's name (they're like \"C4\", \"F#3\", \"Bb5\", and \"rest\")", in_quotes(&given[0])));
                }
            }
        }
        let done = if the.native || super::kit::here(the.name, function) {
            // (What it makes is about as big as what it's given: a value for each item,
            // and, where a text is made bytes, for each of its letters.)
            for v in &given[..n] {
                match v {
                    Value::List(items) => self.room.takes(items.len() * VALUE + HEAD)?,
                    Value::Bytes(b) => self.room.takes(b.len() + HEAD)?,
                    Value::Int16s(b) => self.room.takes(b.len() * 2 + HEAD)?,
                    Value::Int32s(b) => self.room.takes(b.len() * 4 + HEAD)?,
                    Value::Text(words) if !the.native => self.room.takes(words.len() * VALUE + HEAD)?,
                    _ => {}
                }
            }
            super::kit::native(the.name, function, &given[..n]).map(Some)
        } else {
            match soon {
                Some((task, again)) => self.room.host.kit_soon(task, again, the.name, function, &given[..n]),
                None => self.room.host.kit(the.name, function, &given[..n]).map(Some),
            }
        };
        match done {
            // (Whoever runs the program answered: with the kind of value the word gives,
            // which machine code goes by, `lower.rs`: `kit_kind`.)
            // (The program's own files: not the one Theos keeps the app's state in.)
            Ok(Some(Value::List(names))) if (the.name, function) == ("store", "file_names") && names.iter().any(|v| matches!(v, Value::Text(t) if t.eq_ignore_ascii_case(super::keep::STATE_FILE))) => {
                Ok(Some(Value::List(Counted::new(Items(names.iter().filter(|v| !matches!(v, Value::Text(t) if t.eq_ignore_ascii_case(super::keep::STATE_FILE))).cloned().collect())))))
            }
            Ok(Some(v)) if !answers(the.functions[f as usize].gives, &v) => stop(line, format!("`{}` was answered with something that isn't what it gives (what's running this program went wrong)", function)),
            Ok(v) => Ok(v),
            Err(why) => stop(line, why),
        }
    }

    /// A question asked of a list: each item in turn in its place, those the `where` is
    /// true of kept (as what `select` makes of them), in the order of what `sort by` gives
    /// (those it gives the same for stay in the list's order).
    #[cold]
    #[inline(never)]
    fn query(&mut self, q: &super::code::Query, base: usize) -> Res<Value> {
        let Some(items) = listed(self.eval(&q.over, base)?) else { return broken() };
        let at = base + q.slot as usize;
        let mut found: Vec<(Value, Value)> = Vec::new();
        for item in items.iter() {
            self.step(q.line)?;
            self.stack[at] = item.clone();
            if let Some(filter) = &q.filter {
                let Value::Truth(keep) = self.eval(filter, base)? else { return broken() };
                if !keep {
                    continue;
                }
            }
            let key = match &q.sort {
                Some(key) => self.eval(key, base)?,
                None => Value::Nothing,
            };
            let value = match &q.select {
                Some(select) => self.eval(select, base)?,
                None => item.clone(),
            };
            self.room.takes(2 * VALUE)?;
            found.push((key, value));
        }
        self.stack[at] = Value::Nothing;
        if q.sort.is_some() {
            found.sort_by(|x, y| by_key(&x.0, &y.0));
        }
        self.room.takes(HEAD)?;
        Ok(Value::List(Counted::new(Items(found.into_iter().map(|f| f.1).collect()))))
    }

    /// `kept(name)`: the words kept under a name, read as a value of the type the program
    /// says it is. Nothing, if nothing's kept there or what is isn't such a value.
    #[inline(never)]
    fn kept(&mut self, name: &Expr, ty: &super::code::Type, base: usize, line: u32) -> Res<Value> {
        self.step(line)?;
        let name = self.eval(name, base)?;
        let file = match &name {
            Value::Text(name) => super::kit::file_name(name),
            _ => None,
        };
        let Some(file) = file else { return stop(line, format!("{} can't be a name to keep things under", in_quotes(&name))) };
        let file = Value::Text(Counted::new(file));
        let words = match self.room.host.kit("store", "read_file", core::slice::from_ref(&file)) {
            Ok(Value::Text(words)) => words,
            Ok(_) => return Ok(Value::Nothing),
            Err(why) => return stop(line, why),
        };
        // (What it makes is about as big as its words.)
        self.room.takes(words.len() * 2 + HEAD)?;
        let code = self.code;
        Ok(super::keep::read(code, &words, ty, &mut |e| self.eval(e, 0).ok()).unwrap_or(Value::Nothing))
    }

    // ---- Theos's own functions --------------------------------------------------------------

    #[inline(never)]
    fn builtin(&mut self, b: Builtin, args: &[Arg], base: usize, line: u32) -> Res<Value> {
        // A place set to an empty list (`Builtin::Empty`: one of the function's names, or a
        // field of the record in one): the list that's there emptied where it is, if it's
        // that kind of list, held only here and without much room; else the empty list
        // worked out and put there, as an assignment does it.
        if b == Builtin::Empty {
            let [Arg::Change(p), Arg::Value(like)] = args else { return broken() };
            let at = empty_place(&mut self.stack, &mut self.room, base, p)?;
            if empty_like(at, like) && cleared(at) {
                return Ok(Value::Nothing);
            }
            let v = self.eval(like, base)?;
            // (Found again: working the list out came between.)
            *empty_place(&mut self.stack, &mut self.room, base, p)? = v;
            return Ok(Value::Nothing);
        }
        // The plain values first; then the list or table to be changed, if there is one.
        let mut vals: [Value; 3] = [Value::Nothing, Value::Nothing, Value::Nothing];
        let mut target: Option<(u32, Vec<Step>)> = None;
        for (k, a) in args.iter().enumerate().take(3) {
            match a {
                Arg::Value(e) => vals[k] = self.eval(e, base)?,
                Arg::Change(p) => {
                    let mut steps = Vec::new();
                    let root = self.steps(p, base, &mut steps)?;
                    target = Some((root, steps));
                }
            }
        }
        let [a, b2, c] = vals;
        if let Some((root, steps)) = target {
            let room = &mut self.room;
            let target = place(&mut self.stack, room, base + root as usize, &steps)?;
            return Ok(match (b, target) {
                (Builtin::Add, Value::List(items)) => {
                    grows(items, room)?;
                    push_own(own(items, room)?, b2);
                    Value::Nothing
                }
                (Builtin::Insert, Value::List(items)) => {
                    let Value::Whole(at) = b2 else { return broken() };
                    let n = items.len();
                    if at < 1 || at as u64 > n as u64 + 1 {
                        return stop(line, format!("there's no place {} to put it: the list has {} item{}, so the places go from 1 to {}", at, n, if n == 1 { "" } else { "s" }, n + 1));
                    }
                    grows(items, room)?;
                    own(items, room)?.insert((at - 1) as usize, c);
                    Value::Nothing
                }
                (Builtin::RemoveItem, Value::List(items)) => {
                    let Value::Whole(at) = b2 else { return broken() };
                    if at < 1 || at as u64 > items.len() as u64 {
                        return stop(line, no_item(at, items.len()));
                    }
                    own(items, room)?.remove((at - 1) as usize)
                }
                (Builtin::RemoveKey, Value::Table(t)) => {
                    let key = key_of(b2)?;
                    if t.contains_key(&key) {
                        own_entries(t, room)?.remove(&key);
                    }
                    Value::Nothing
                }
                (Builtin::Clear, list @ Value::List(_)) => {
                    // (Where it is, if it's held only here and hasn't much room.)
                    if !cleared(list) {
                        *list = Value::List(Counted::new(Items::default()));
                    }
                    Value::Nothing
                }
                (Builtin::Clear, Value::Table(t)) => {
                    *t = Counted::new(Entries::default());
                    Value::Nothing
                }
                (Builtin::Reverse, Value::List(items)) => {
                    own(items, room)?.reverse();
                    Value::Nothing
                }
                // A list of numbers of a size: what's put in has to fit.
                (_, Value::Bytes(l)) => packed_change(b, l, &b2, &c, line, room)?,
                (_, Value::Int16s(l)) => packed_change(b, l, &b2, &c, line, room)?,
                (_, Value::Int32s(l)) => packed_change(b, l, &b2, &c, line, room)?,
                (Builtin::Sort, Value::List(items)) => {
                    // (Sorting borrows half as much again to work in.)
                    room.takes(items.len() * VALUE / 2)?;
                    own(items, room)?.sort_by(|x, y| match (x, y) {
                        (Value::Whole(p), Value::Whole(q)) => p.cmp(q),
                        (Value::Number(p), Value::Number(q)) => p.partial_cmp(q).unwrap_or(core::cmp::Ordering::Equal),
                        (Value::Text(p), Value::Text(q)) => p.cmp(q),
                        _ => core::cmp::Ordering::Equal,
                    });
                    Value::Nothing
                }
                _ => return broken(),
            });
        }
        let number = |v: &Value| match v {
            Value::Number(n) => Ok(*n),
            _ => broken(),
        };
        let text = |v: &Value| match v {
            Value::Text(t) => Ok(t.clone()),
            _ => broken(),
        };
        // A number as a whole one, if it is one that fits.
        let whole = |n: f64| -> Res<Value> {
            if n.is_finite() && n >= -9.2e18 && n <= 9.2e18 {
                Ok(Value::Whole(n as i64))
            } else if n.is_nan() {
                stop(line, "this isn't a number at all, so it can't be a whole number")
            } else {
                stop(line, "a number this big can't be a whole number")
            }
        };
        Ok(match b {
            Builtin::Count => Value::Whole(match &a {
                Value::List(items) => items.len() as i64,
                Value::Table(t) => t.len() as i64,
                Value::Text(t) => t.chars().count() as i64,
                v => match packed_len(v) {
                    Some(n) => n as i64,
                    None => return broken(),
                },
            }),
            Builtin::Contains => Value::Truth(match (&a, &b2) {
                (Value::List(items), x) => items.iter().any(|i| same(i, x)),
                (Value::Bytes(b), Value::Whole(x)) => b.iter().any(|i| *i as i64 == *x),
                (Value::Int16s(b), Value::Whole(x)) => b.iter().any(|i| *i as i64 == *x),
                (Value::Int32s(b), Value::Whole(x)) => b.iter().any(|i| *i as i64 == *x),
                (Value::Text(t), Value::Text(x)) => t.contains(x.as_str()),
                _ => return broken(),
            }),
            Builtin::Find => match (&a, &b2) {
                (Value::List(items), x) => items.iter().position(|i| same(i, x)).map_or(Value::Nothing, |k| Value::Whole(k as i64 + 1)),
                (Value::Bytes(b), Value::Whole(x)) => b.iter().position(|i| *i as i64 == *x).map_or(Value::Nothing, |k| Value::Whole(k as i64 + 1)),
                (Value::Int16s(b), Value::Whole(x)) => b.iter().position(|i| *i as i64 == *x).map_or(Value::Nothing, |k| Value::Whole(k as i64 + 1)),
                (Value::Int32s(b), Value::Whole(x)) => b.iter().position(|i| *i as i64 == *x).map_or(Value::Nothing, |k| Value::Whole(k as i64 + 1)),
                (Value::Text(t), Value::Text(x)) => t.find(x.as_str()).map_or(Value::Nothing, |at| Value::Whole(t[..at].chars().count() as i64 + 1)),
                _ => return broken(),
            },
            Builtin::First | Builtin::Last => match &a {
                Value::List(items) => (if b == Builtin::First { items.first() } else { items.last() }).cloned().unwrap_or(Value::Nothing),
                Value::Bytes(bytes) => (if b == Builtin::First { bytes.first() } else { bytes.last() }).map_or(Value::Nothing, |x| Value::Whole(*x as i64)),
                Value::Int16s(l) => (if b == Builtin::First { l.first() } else { l.last() }).map_or(Value::Nothing, |x| Value::Whole(*x as i64)),
                Value::Int32s(l) => (if b == Builtin::First { l.first() } else { l.last() }).map_or(Value::Nothing, |x| Value::Whole(*x as i64)),
                _ => return broken(),
            },
            Builtin::Keys | Builtin::Values => match &a {
                Value::Table(t) => {
                    self.room.takes(t.len() * VALUE + HEAD)?;
                    Value::List(Counted::new(Items(if b == Builtin::Keys { t.keys().map(of_key).collect() } else { t.values().cloned().collect() })))
                }
                _ => return broken(),
            },
            // A list of whole numbers as bytes, or 16- or 32-bit numbers (each has to fit), and
            // any of them as whole numbers.
            Builtin::ToBytes | Builtin::ToInt16 | Builtin::ToInt32 => {
                let each = match b {
                    Builtin::ToBytes => 1,
                    Builtin::ToInt16 => 2,
                    _ => 4,
                };
                if let Value::List(items) = &a {
                    self.room.takes(items.len() * each + HEAD)?;
                }
                match b {
                    Builtin::ToBytes => to_packed::<u8>(a, line)?,
                    Builtin::ToInt16 => to_packed::<i16>(a, line)?,
                    _ => to_packed::<i32>(a, line)?,
                }
            }
            Builtin::FromBytes => {
                if let Some(n) = packed_len(&a) {
                    self.room.takes(n * VALUE + HEAD)?;
                }
                from_bytes(a)
            }
            Builtin::Has => match &a {
                Value::Table(t) => Value::Truth(t.contains_key(&key_of(b2)?)),
                _ => return broken(),
            },
            Builtin::Join => match (&a, &b2) {
                (Value::List(items), Value::Text(between)) => {
                    let mut long = between.len().saturating_mul(items.len());
                    for i in items.iter() {
                        long = long.saturating_add(text(i)?.len());
                    }
                    self.room.takes(long.saturating_add(HEAD))?;
                    let mut out = String::new();
                    for (k, i) in items.iter().enumerate() {
                        if k > 0 {
                            out.push_str(between);
                        }
                        out.push_str(&text(i)?);
                    }
                    Value::Text(Counted::new(out))
                }
                _ => return broken(),
            },
            Builtin::Split => {
                let (t, by) = (text(&a)?, text(&b2)?);
                let parts = if by.is_empty() { t.chars().count() } else { t.matches(by.as_str()).count() + 1 };
                self.room.takes(parts.saturating_mul(VALUE + 2 * HEAD).saturating_add(t.len()))?;
                let parts: Vec<Value> = if by.is_empty() {
                    t.chars().map(|c| Value::Text(Counted::new(String::from(c)))).collect()
                } else {
                    t.split(by.as_str()).map(|p| Value::Text(Counted::new(String::from(p)))).collect()
                };
                Value::List(Counted::new(Items(parts)))
            }
            Builtin::Upper | Builtin::Lower => {
                let t = text(&a)?;
                self.room.takes(t.len() + HEAD)?;
                Value::Text(Counted::new(if b == Builtin::Upper { t.to_uppercase() } else { t.to_lowercase() }))
            }
            Builtin::Trim => {
                let t = text(&a)?;
                let trimmed = t.trim();
                if trimmed.len() == t.len() {
                    Value::Text(t)
                } else {
                    self.room.takes(trimmed.len() + HEAD)?;
                    Value::Text(Counted::new(String::from(trimmed)))
                }
            }
            Builtin::Part => {
                let t = text(&a)?;
                let (Value::Whole(from), Value::Whole(to)) = (&b2, &c) else { return broken() };
                let n = t.chars().count() as i64;
                if *from < 1 || *to > n {
                    return stop(line, format!("letters {} to {} were asked for, but the text has {}", from, to, if n == 0 { String::from("none") } else { format!("letters 1 to {}", n) }));
                }
                self.room.takes(t.len() + HEAD)?;
                Value::Text(Counted::new(t.chars().skip((*from - 1) as usize).take((*to - *from + 1).max(0) as usize).collect::<String>()))
            }
            Builtin::StartsWith => Value::Truth(text(&a)?.starts_with(text(&b2)?.as_str())),
            Builtin::EndsWith => Value::Truth(text(&a)?.ends_with(text(&b2)?.as_str())),
            Builtin::Replace => {
                let (t, from, to) = (text(&a)?, text(&b2)?, text(&c)?);
                if from.is_empty() {
                    return stop(line, "there's nothing to replace: the text to look for is empty");
                }
                let times = t.matches(from.as_str()).count();
                self.room.takes(t.len().saturating_add(times.saturating_mul(to.len())).saturating_add(HEAD))?;
                Value::Text(Counted::new(t.replace(from.as_str(), &to)))
            }
            Builtin::WholeToNumber => match a {
                Value::Whole(w) => Value::Number(w as f64),
                _ => return broken(),
            },
            Builtin::TextToNumber => {
                let t = text(&a)?;
                let t = t.trim();
                // (Digits, with a sign, a point and an exponent if wanted: not "inf" or "nan".)
                let plain = !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'));
                match t.parse::<f64>() {
                    Ok(n) if plain && n.is_finite() => Value::Number(n),
                    _ => Value::Nothing,
                }
            }
            Builtin::TextToWhole => text(&a)?.trim().parse::<i64>().map_or(Value::Nothing, Value::Whole),
            Builtin::ToText => Value::Text(self.shown(&a)?),
            Builtin::Round => whole(real::round(number(&a)?))?,
            Builtin::Floor => whole(real::floor(number(&a)?))?,
            Builtin::Ceiling => whole(real::ceil(number(&a)?))?,
            Builtin::AbsW => match a {
                Value::Whole(w) => match w.checked_abs() {
                    Some(v) => Value::Whole(v),
                    None => return stop(line, TOO_BIG),
                },
                _ => return broken(),
            },
            Builtin::AbsN => Value::Number(real::fabs(number(&a)?)),
            Builtin::MinW | Builtin::MaxW => match (a, b2) {
                (Value::Whole(x), Value::Whole(y)) => Value::Whole(if b == Builtin::MinW { x.min(y) } else { x.max(y) }),
                _ => return broken(),
            },
            Builtin::MinN => Value::Number(number(&a)?.min(number(&b2)?)),
            Builtin::MaxN => Value::Number(number(&a)?.max(number(&b2)?)),
            Builtin::Ask => {
                let question = text(&a)?;
                match self.room.host.ask(&question) {
                    Ok(answer) => {
                        self.room.takes(answer.len() + HEAD)?;
                        Value::Text(Counted::new(answer))
                    }
                    Err(why) => return stop(line, why),
                }
            }
            Builtin::Copy => {
                let Value::Text(words) = &a else { return broken() };
                self.room.host.copy(words);
                Value::Nothing
            }
            Builtin::Copied => {
                let mut words = self.room.host.copied();
                // (No more of it than a program could sensibly want.)
                words.truncate(words.char_indices().nth(100_000).map_or(words.len(), |c| c.0));
                self.room.takes(words.len() + HEAD)?;
                Value::Text(Counted::new(words))
            }
            Builtin::Random => {
                let (Value::Whole(low), Value::Whole(high)) = (&a, &b2) else { return broken() };
                if low > high {
                    return stop(line, format!("a number at random from {} to {} was asked for: the first is the bigger", low, high));
                }
                let chance = match self.room.host.random() {
                    Some(c) => c,
                    None => {
                        // (xorshift: the same numbers every run.)
                        self.chance ^= self.chance << 13;
                        self.chance ^= self.chance >> 7;
                        self.chance ^= self.chance << 17;
                        self.chance
                    }
                };
                let span = (*high as i128 - *low as i128 + 1) as u128;
                Value::Whole((*low as i128 + (chance as u128 % span) as i128) as i64)
            }
            Builtin::Sqrt => {
                let n = number(&a)?;
                if n < 0.0 {
                    let mut said = String::new();
                    number_text(n, &mut said);
                    return stop(line, format!("the square root of a number below zero ({}) was asked for", said));
                }
                Value::Number(real::sqrt(n))
            }
            Builtin::Sin => Value::Number(real::sin(number(&a)?)),
            Builtin::Cos => Value::Number(real::cos(number(&a)?)),
            Builtin::Tan => Value::Number(real::tan(number(&a)?)),
            Builtin::Asin => Value::Number(real::asin(number(&a)?)),
            Builtin::Acos => Value::Number(real::acos(number(&a)?)),
            Builtin::Atan2 => Value::Number(real::atan2(number(&a)?, number(&b2)?)),
            Builtin::Power => Value::Number(real::pow(number(&a)?, number(&b2)?)),
            Builtin::Add | Builtin::Insert | Builtin::RemoveItem | Builtin::RemoveKey | Builtin::Clear | Builtin::Sort | Builtin::Reverse | Builtin::Empty => return broken(),
        })
    }
}

/// The order of two things a question's answers are sorted by.
pub(super) fn by_key(a: &Value, b: &Value) -> core::cmp::Ordering {
    match (a, b) {
        (Value::Whole(p), Value::Whole(q)) => p.cmp(q),
        (Value::Number(p), Value::Number(q)) => p.partial_cmp(q).unwrap_or(core::cmp::Ordering::Equal),
        (Value::Text(p), Value::Text(q)) => p.cmp(q),
        _ => core::cmp::Ordering::Equal,
    }
}

/// Do two values compare so?
#[inline]
pub(super) fn compare(op: Op, a: &Value, b: &Value) -> Res<bool> {
    Ok(match (op, a, b) {
        (Op::LtU, Value::Whole(x), Value::Whole(y)) => (*x as u64) < (*y as u64),
        (Op::LtW, Value::Whole(x), Value::Whole(y)) => x < y,
        (Op::LeW, Value::Whole(x), Value::Whole(y)) => x <= y,
        (Op::GtW, Value::Whole(x), Value::Whole(y)) => x > y,
        (Op::GeW, Value::Whole(x), Value::Whole(y)) => x >= y,
        (Op::LtN, Value::Number(x), Value::Number(y)) => x < y,
        (Op::LeN, Value::Number(x), Value::Number(y)) => x <= y,
        (Op::GtN, Value::Number(x), Value::Number(y)) => x > y,
        (Op::GeN, Value::Number(x), Value::Number(y)) => x >= y,
        (Op::Eq, x, y) => same(x, y),
        (Op::Ne, x, y) => !same(x, y),
        (Op::LtT, Value::Text(x), Value::Text(y)) => x < y,
        (Op::LeT, Value::Text(x), Value::Text(y)) => x <= y,
        (Op::GtT, Value::Text(x), Value::Text(y)) => x > y,
        (Op::GeT, Value::Text(x), Value::Text(y)) => x >= y,
        _ => return broken(),
    })
}

/// Does something compare so with a text written out, which is the program's constant of
/// that number (`Op::EqC` and the rest)? As `compare` says of the two.
fn compare_constant(op: Op, a: &Value, constants: &[Value], k: i32) -> Res<bool> {
    let (Some(op), Some(text)) = (op.of_constant(), constants.get(k as usize)) else { return broken() };
    compare(op, a, text)
}

/// Does a whole number compare so with one written in the instruction?
#[inline]
fn compare_k(op: Op, a: &Value, k: i64) -> bool {
    let Value::Whole(x) = a else { return false };
    match op {
        Op::LtU => (*x as u64) < (k as u64),
        Op::LtW => *x < k,
        Op::LeW => *x <= k,
        Op::GtW => *x > k,
        Op::GeW => *x >= k,
        Op::Eq => *x == k,
        Op::Ne => *x != k,
        _ => false,
    }
}

/// Does a number compare so with one written in the instruction?
#[inline]
fn compare_f(op: Op, a: &Value, k: f64) -> bool {
    let Value::Number(x) = a else { return false };
    match op {
        Op::LtN => *x < k,
        Op::LeN => *x <= k,
        Op::GtN => *x > k,
        Op::GeN => *x >= k,
        _ => false,
    }
}

/// A list's item (counted from 1).
#[inline(never)]
fn item(items: &Counted<Items>, i: i64, line: u32) -> Res<Value> {
    if i < 1 || i as u64 > items.len() as u64 {
        return stop(line, no_item(i, items.len()));
    }
    Ok(items[(i - 1) as usize].clone())
}

/// A table's entry for a key: the value, or nothing.
#[inline(never)]
fn entry(table: &Counted<Entries>, key: Value) -> Res<Value> {
    Ok(table.get(&key_of(key)?).cloned().unwrap_or(Value::Nothing))
}

/// A number read out of a list's bytes by the interpreter (`Op::read`): as `machine`'s word
/// reads it. (Apart from `binary`, which every sum goes through and is the quicker for
/// having no more to make room for than sums need.)
#[cold]
#[inline(never)]
fn read_number(op: Op, list: Value, place: i64, line: u32) -> Res<Value> {
    let (size, big) = op.read().unwrap_or((1, false));
    let word = match (op.read_signed(), big) {
        (false, false) => "unsigned",
        (false, true) => "unsigned_big",
        (true, false) => "signed",
        (true, true) => "signed_big",
    };
    match super::kit::machine(word, &[list, Value::Whole(place), Value::Whole(size as i64)]) {
        Some(Ok(v)) => Ok(v),
        Some(Err(e)) => stop(line, e),
        None => stop(line, "Bravo itself went wrong here (a number read out of bytes)"),
    }
}

/// The same with how many bytes in a place of its own (`Op::read_many`): the list, the
/// place and how many, as the word takes them.
#[cold]
#[inline(never)]
fn read_many(op: Op, given: &[Value; 3], line: u32) -> Res<Value> {
    let word = match op.read_many().unwrap_or((false, false)) {
        (false, false) => "unsigned",
        (true, false) => "unsigned_big",
        (false, true) => "signed",
        (true, true) => "signed_big",
    };
    match super::kit::machine(word, given) {
        Some(Ok(v)) => Ok(v),
        Some(Err(e)) => stop(line, e),
        None => stop(line, "Bravo itself went wrong here (a number read out of bytes)"),
    }
}

#[inline(never)]
fn binary(op: Op, a: Value, b: Value, line: u32, room: &mut Room) -> Res<Value> {
    let fits = |v: Option<i64>| match v {
        Some(v) => Ok(Value::Whole(v)),
        None => stop(line, TOO_BIG),
    };
    Ok(match (op, a, b) {
        (Op::AddW, Value::Whole(x), Value::Whole(y)) => fits(x.checked_add(y))?,
        (Op::SubW, Value::Whole(x), Value::Whole(y)) => fits(x.checked_sub(y))?,
        (Op::MulW, Value::Whole(x), Value::Whole(y)) => fits(x.checked_mul(y))?,
        // (Only ever machine code: `Code::alone`.)
        (Op::WordAt | Op::WordTo, ..) => return stop(line, String::from("this is done by a part of Theos that stands alone, and only in machine code")),
        // (`machine`'s words for bits, with the sentences they say: `kit.rs`.)
        (Op::AndW, Value::Whole(x), Value::Whole(y)) => Value::Whole(x & y),
        (Op::OrW, Value::Whole(x), Value::Whole(y)) => Value::Whole(x | y),
        (Op::XorW, Value::Whole(x), Value::Whole(y)) => Value::Whole(x ^ y),
        (Op::ShlW | Op::ShrW | Op::ShrU, Value::Whole(_), Value::Whole(p)) if !(0..=63).contains(&p) => return stop(line, format!("bits are moved from 0 to 63 places, and {} was asked for", p)),
        (Op::ShrU, Value::Whole(x), Value::Whole(p)) => Value::Whole(((x as u64) >> p) as i64),
        (Op::AddU, Value::Whole(x), Value::Whole(y)) => Value::Whole(x.wrapping_add(y)),
        (Op::SubU, Value::Whole(x), Value::Whole(y)) => Value::Whole(x.wrapping_sub(y)),
        (Op::MulU, Value::Whole(x), Value::Whole(y)) => Value::Whole(x.wrapping_mul(y)),
        (Op::LtU, Value::Whole(x), Value::Whole(y)) => Value::Truth((x as u64) < (y as u64)),
        (Op::ShlW, Value::Whole(x), Value::Whole(p)) => Value::Whole(((x as u64) << p) as i64),
        (Op::ShrW, Value::Whole(x), Value::Whole(p)) => Value::Whole(x >> p),
        (Op::LowW, Value::Whole(x), Value::Whole(64)) => Value::Whole(x),
        (Op::LowW, Value::Whole(x), Value::Whole(c @ 0..=63)) => Value::Whole((x as u64 & ((1u64 << c) - 1)) as i64),
        (Op::LowW, Value::Whole(_), Value::Whole(c)) => return stop(line, format!("a whole number has 64 bits, and its lowest {} were asked for", c)),
        // (A number read out of a list's bytes: as the word's own Rust reads it, and says
        // when it can't.)
        (Op::Un1 | Op::Un2 | Op::Un4 | Op::Un8 | Op::Big2 | Op::Big4 | Op::Big8 | Op::Si1 | Op::Si2 | Op::Si4 | Op::SiBig2 | Op::SiBig4, list, Value::Whole(place)) => read_number(op, list, place, line)?,
        // (The words a processor has an instruction for: of one whole number each.)
        (Op::OnesW, Value::Whole(x), _) => Value::Whole(x.count_ones() as i64),
        (Op::FirstW, Value::Whole(x), _) => Value::Whole(x.trailing_zeros() as i64),
        (Op::LastW, Value::Whole(x), _) => Value::Whole(63 - x.leading_zeros() as i64),
        (Op::DivW | Op::ModW | Op::DivWN, Value::Whole(_), Value::Whole(0)) => return stop(line, "something was divided by zero"),
        (Op::DivW, Value::Whole(x), Value::Whole(y)) => fits(div_floor(x, y).map(|d| d.0))?,
        (Op::ModW, Value::Whole(x), Value::Whole(y)) => fits(div_floor(x, y).map(|d| d.1))?,
        (Op::DivWN, Value::Whole(x), Value::Whole(y)) => Value::Number(x as f64 / y as f64),
        (Op::AddN, Value::Number(x), Value::Number(y)) => Value::Number(x + y),
        (Op::SubN, Value::Number(x), Value::Number(y)) => Value::Number(x - y),
        (Op::MulN, Value::Number(x), Value::Number(y)) => Value::Number(x * y),
        (Op::DivN, Value::Number(_), Value::Number(y)) if y == 0.0 => return stop(line, "something was divided by zero"),
        (Op::DivN, Value::Number(x), Value::Number(y)) => Value::Number(x / y),
        // (A number as four bytes can keep it: of the one number.)
        (Op::SingleN, Value::Number(x), _) => Value::Number(x as f32 as f64),
        // (One of `maths`'s words of numbers: Rust's own function for it.)
        (Op::Maths(which), Value::Number(x), Value::Number(y)) => Value::Number(super::kit::maths_number(which as u64, x, y)),
        // (`finite`: of the one number.)
        (Op::FiniteN, Value::Number(x), _) => Value::Truth(x.is_finite()),
        // (And `abs` of a number, and a minus sign before one.)
        (Op::AbsN, Value::Number(x), _) => Value::Number(real::fabs(x)),
        (Op::NegN, Value::Number(x), _) => Value::Number(-x),
        (Op::Join, Value::Text(x), Value::Text(y)) => {
            room.takes(x.len() + y.len() + HEAD)?;
            let mut out = String::with_capacity(x.len() + y.len());
            out.push_str(&x);
            out.push_str(&y);
            Value::Text(Counted::new(out))
        }
        (Op::Join, Value::List(x), Value::List(y)) => {
            room.takes((x.len() + y.len()) * VALUE + HEAD)?;
            let mut out = Vec::with_capacity(x.len() + y.len());
            out.extend(x.iter().cloned());
            out.extend(y.iter().cloned());
            Value::List(Counted::new(Items(out)))
        }
        (Op::Join, Value::Bytes(x), Value::Bytes(y)) => joined(&x, &y, room)?,
        (Op::Join, Value::Int16s(x), Value::Int16s(y)) => joined(&x, &y, room)?,
        (Op::Join, Value::Int32s(x), Value::Int32s(y)) => joined(&x, &y, room)?,
        (Op::Eq, x, y) => Value::Truth(same(&x, &y)),
        (Op::Ne, x, y) => Value::Truth(!same(&x, &y)),
        (Op::LtW, Value::Whole(x), Value::Whole(y)) => Value::Truth(x < y),
        (Op::LeW, Value::Whole(x), Value::Whole(y)) => Value::Truth(x <= y),
        (Op::GtW, Value::Whole(x), Value::Whole(y)) => Value::Truth(x > y),
        (Op::GeW, Value::Whole(x), Value::Whole(y)) => Value::Truth(x >= y),
        (Op::LtN, Value::Number(x), Value::Number(y)) => Value::Truth(x < y),
        (Op::LeN, Value::Number(x), Value::Number(y)) => Value::Truth(x <= y),
        (Op::GtN, Value::Number(x), Value::Number(y)) => Value::Truth(x > y),
        (Op::GeN, Value::Number(x), Value::Number(y)) => Value::Truth(x >= y),
        (Op::LtT, Value::Text(x), Value::Text(y)) => Value::Truth(x < y),
        (Op::LeT, Value::Text(x), Value::Text(y)) => Value::Truth(x <= y),
        (Op::GtT, Value::Text(x), Value::Text(y)) => Value::Truth(x > y),
        (Op::GeT, Value::Text(x), Value::Text(y)) => Value::Truth(x >= y),
        _ => return broken(),
    })
}
