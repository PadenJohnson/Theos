//! Machine code made from a program's instructions.
//!
//! Not all of them: the ones a processor does in an instruction or two of its own, on
//! values that take no room of their own (whole numbers, numbers, truths). Sums and
//! comparisons, which instruction is next, counting loops, and reading and writing such
//! values in lists and records. Those are where an interpreter loses most: each costs it
//! dozens of the processor's instructions to find out what to do before doing it.
//!
//! The rest stays with the interpreter, and the two hand over to each other. Machine code
//! runs until it comes to an instruction it has no code for (a call, a text, anything of
//! Theos's own) or to something that can't simply be done (a sum past what a whole number
//! holds, an item that isn't there, a list that's shared and would have to be copied
//! first); then it gives back the number of that instruction, and the interpreter carries
//! it out as it always has, with every check and every sentence it always had. So nothing
//! a program can do or say is decided here: machine code is the quick way through what
//! goes right.
//!
//! What it needs to know, and has: what kind of value each place of a frame holds
//! (`lower.rs`: `Chunk::kinds`), and how a value and a list are laid out in memory
//! (`Layout`, looked at once and checked, not assumed).
//!
//! A program's machine code is one stretch of bytes for all its chunks, with nothing in it
//! that depends on where it's put. Whoever runs the program puts it in memory that may be
//! run (`make`'s `place`); if there's nowhere, the program simply has none.

use alloc::vec;
use alloc::vec::Vec;

use super::code::{Arg, Chunk, Code, Expr, Ins, Kind, Op, Place, TextPiece, NOWHERE};
use super::run::{Items, Value};
use super::share::Counted;

/// What machine code is told as it's gone into, and tells back: how many rounds of loops
/// it may do before whoever runs the program is to be asked whether to carry on.
#[repr(C)]
pub struct Ctx {
    pub left: u64,
}

/// Machine code gone into: the frame, where to begin, and the `Ctx`. It gives back the
/// number of the instruction the interpreter is to carry on from (carrying that one out
/// itself).
pub type Enter = unsafe extern "C" fn(*mut Value, usize, *mut Ctx) -> u64;

/// How values are laid out in memory: the byte that says a value is a whole number, a
/// number or a truth; and, in what a list or record points at, which word is where its
/// items are and which is how many there are (the count of holders is the first).
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub whole: u8,
    pub number: u8,
    pub truth: u8,
    pub items: u32,
    pub len: u32,
}

/// How big a value is, where what it holds is, and where a truth's is.
const VALUE: u32 = 16;
const HELD: u32 = 8;
const TRUTH: u32 = 1;

/// The layout, looked at in values made for the purpose. `None` if anything isn't as
/// machine code will take it to be (then there's no machine code).
pub fn layout() -> Option<Layout> {
    if core::mem::size_of::<Value>() != VALUE as usize || core::mem::size_of::<usize>() != 8 {
        return None;
    }
    // A byte, and eight, of a value, where it's known they've been written.
    let byte = |v: &Value, at: u32| -> u8 {
        // SAFETY: `at` is 0 (the byte saying which kind it is, which every value has) or
        // 1 for a truth (its one byte): bytes that were written when the value was made.
        unsafe { *(v as *const Value as *const u8).add(at as usize) }
    };
    let word = |v: &Value| -> u64 {
        // SAFETY: only asked of values whose kind holds eight bytes at `HELD`.
        unsafe { ((v as *const Value as *const u8).add(HELD as usize) as *const u64).read_unaligned() }
    };
    let probe = 0x1122_3344_5566_7788u64;
    let (whole, number) = (Value::Whole(probe as i64), Value::Number(f64::from_bits(probe)));
    let (yes, no) = (Value::Truth(true), Value::Truth(false));
    if word(&whole) != probe || word(&number) != probe || byte(&yes, TRUTH) != 1 || byte(&no, TRUTH) != 0 || byte(&yes, 0) != byte(&no, 0) {
        return None;
    }
    let tags = (byte(&whole, 0), byte(&number, 0), byte(&yes, 0));
    if tags.0 == tags.1 || tags.0 == tags.2 || tags.1 == tags.2 {
        return None;
    }
    // A list of three with room for seven, held twice: the words after its count.
    let mut items = Vec::with_capacity(7);
    items.extend([Value::Whole(1), Value::Whole(2), Value::Whole(3)]);
    let (at, room) = (items.as_ptr() as usize, items.capacity());
    if room == 3 {
        return None;
    }
    let held = Counted::new(Items(items));
    let list = Value::List(held.clone());
    let record = Value::Record(0, held.clone());
    let place = Counted::address(&held);
    if word(&list) != place as u64 || word(&record) != place as u64 {
        return None;
    }
    // SAFETY: the place holds the count and then the list's three words (`share::Inner`
    // is laid out as written, and `Items` is its `Vec` and nothing else).
    let words: [usize; 4] = unsafe { (place as *const [usize; 4]).read() };
    if words[0] != 3 {
        return None;
    }
    let find = |want: usize| (1..4).find(|k| words[*k] == want).filter(|k| (1..4).filter(|j| words[*j] == want).count() == 1 && *k > 0);
    let (items, len) = (find(at)?, find(3)?);
    Some(Layout { whole: tags.0, number: tags.1, truth: tags.2, items: items as u32 * 8, len: len as u32 * 8 })
}

// ---- what a processor is asked for ---------------------------------------------------------------

/// How two whole numbers, or two numbers, compare.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cond {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Cond {
    fn not(self) -> Cond {
        match self {
            Cond::Eq => Cond::Ne,
            Cond::Ne => Cond::Eq,
            Cond::Lt => Cond::Ge,
            Cond::Le => Cond::Gt,
            Cond::Gt => Cond::Le,
            Cond::Ge => Cond::Lt,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sum {
    Add,
    Sub,
    Mul,
    Div,
}

/// A place in the code still to be made, to go to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Label(pub u32);

/// A processor's machine code, written a piece at a time. Four registers for whole
/// numbers (0 to 3) and two for numbers (0 and 1) are all that's asked of it; the frame and
/// the `Ctx` are kept where it likes.
pub trait Asm {
    /// The code so far, with every `jump` pointed at where its label was bound.
    fn bytes(&mut self) -> Vec<u8>;
    fn here(&self) -> usize;
    /// The way in: go to the address handed over.
    fn way_in(&mut self);
    fn label(&mut self) -> Label;
    fn bind(&mut self, l: Label);
    /// Where a label was bound.
    fn bound(&self, l: Label) -> Option<usize>;
    fn jump(&mut self, to: Label);
    /// Back to the interpreter, at an instruction.
    fn leave(&mut self, pc: u32);
    /// One more round of a loop: to `out` if no more may be done.
    fn round(&mut self, out: Label);
    /// Eight bytes of a frame's place (so many bytes into it) into a register, and back.
    fn load(&mut self, r: u8, slot: u32, at: u32);
    fn store(&mut self, slot: u32, at: u32, r: u8);
    /// One byte (a truth), and the byte that says what kind of value a place holds.
    fn load_byte(&mut self, r: u8, slot: u32, at: u32);
    fn store_byte(&mut self, slot: u32, at: u32, r: u8);
    fn store_kind(&mut self, slot: u32, kind: u8);
    fn number(&mut self, r: u8, v: i64);
    /// `a = a + b` (or less, or times): to `over` if it's past what a whole number holds.
    fn add(&mut self, a: u8, b: u8, over: Label);
    fn sub(&mut self, a: u8, b: u8, over: Label);
    fn mul(&mut self, a: u8, b: u8, over: Label);
    /// Register 0 divided by register 1, rounding down, into register 0: how many times,
    /// or (`rest`) what's left over. To `hard` if register 1 is 0 or -1 (which the
    /// interpreter deals with). Register 2 is used.
    fn div(&mut self, rest: bool, hard: Label);
    /// Go to, if two registers compare so (as numbers with signs, or as counts without).
    fn if_cmp(&mut self, c: Cond, a: u8, b: u8, to: Label);
    fn if_below(&mut self, a: u8, b: u8, below: bool, to: Label);
    /// Register `a` made 1 or 0 by how it compares with `b`.
    fn set_cmp(&mut self, c: Cond, a: u8, b: u8);
    /// Go to, if a register is nothing (or isn't).
    fn if_zero(&mut self, r: u8, zero: bool, to: Label);
    /// `r` flipped between 0 and 1.
    fn flip(&mut self, r: u8);
    /// Eight bytes at a register's address (so many bytes on) into another, and back; and
    /// an address moved on by sixteen bytes for each of a count.
    fn load_at(&mut self, r: u8, base: u8, at: u32);
    fn store_at(&mut self, base: u8, at: u32, r: u8);
    fn step_on(&mut self, base: u8, count: u8);
    /// Numbers: a place's into a register and back, one written out, a sum (`a` is `a`
    /// and `b`), go to if two compare so (or don't: `so` false, which is also where "not
    /// a number" goes), and go to if one is nothing.
    fn load_n(&mut self, f: u8, slot: u32);
    fn store_n(&mut self, slot: u32, f: u8);
    fn number_n(&mut self, f: u8, bits: u64);
    fn sum_n(&mut self, s: Sum, a: u8, b: u8);
    fn if_cmp_n(&mut self, c: Cond, a: u8, b: u8, so: bool, to: Label);
    fn if_zero_n(&mut self, f: u8, to: Label);
}

// ---- from instructions to machine code -------------------------------------------------------

/// A whole comparison's `Cond`, and a number's.
fn cond_of(op: Op) -> Option<(Cond, Kind)> {
    Some(match op {
        Op::LtW => (Cond::Lt, Kind::Whole),
        Op::LeW => (Cond::Le, Kind::Whole),
        Op::GtW => (Cond::Gt, Kind::Whole),
        Op::GeW => (Cond::Ge, Kind::Whole),
        Op::LtN => (Cond::Lt, Kind::Number),
        Op::LeN => (Cond::Le, Kind::Number),
        Op::GtN => (Cond::Gt, Kind::Number),
        Op::GeN => (Cond::Ge, Kind::Number),
        _ => return None,
    })
}

/// The most places a frame may have for its chunk to be given machine code (a processor
/// reaches so far from the frame's beginning in one instruction).
const PLACES: u32 = 250;
/// The furthest field of a record machine code reads.
const FIELDS: u32 = 1000;

/// What a working place of a frame holds at some instruction, as far as can be known
/// without running the program.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Holds {
    /// (The instruction is never come to.)
    Unreached,
    /// Nothing.
    Empty,
    Whole,
    Number,
    Truth,
    /// Nothing, or one of those three: it can be written over without a thought, but not
    /// read as any one of them.
    Plain,
    /// Anything: perhaps something that's counted, which has to be let go of properly.
    Other,
}

impl Holds {
    fn of(kind: Kind) -> Holds {
        match kind {
            Kind::Whole => Holds::Whole,
            Kind::Number => Holds::Number,
            Kind::Truth => Holds::Truth,
            Kind::Other => Holds::Other,
        }
    }

    /// What's held where two ways of getting here meet.
    fn or(self, other: Holds) -> Holds {
        match (self, other) {
            (a, b) if a == b => a,
            (Holds::Unreached, x) | (x, Holds::Unreached) => x,
            (Holds::Other, _) | (_, Holds::Other) => Holds::Other,
            _ => Holds::Plain,
        }
    }
}

/// The working places a tree empties as it's worked out.
fn taken(e: &Expr, out: &mut Vec<u32>) {
    let args = |a: &[Arg], out: &mut Vec<u32>| {
        for a in a {
            match a {
                Arg::Value(e) => taken(e, out),
                Arg::Change(p) => taken_in_place(p, out),
            }
        }
    };
    match e {
        Expr::Take(s) => out.push(*s),
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Local(_) | Expr::Constant(_) | Expr::Colour(_) => {}
        Expr::Call(_, a, _) | Expr::Builtin(_, a, _) => args(a, out),
        Expr::Kit(_, _, a, _) | Expr::Record(_, a) | Expr::Case(_, _, a) | Expr::List(a) => a.iter().for_each(|e| taken(e, out)),
        Expr::From(q) => {
            taken(&q.over, out);
            [&q.filter, &q.sort, &q.select].into_iter().flatten().for_each(|e| taken(e, out));
        }
        Expr::Field(inner, _) | Expr::Not(inner) | Expr::Neg(inner, ..) | Expr::Kept(inner, ..) => taken(inner, out),
        Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) | Expr::Binary(_, a, b, _) | Expr::Try(a, b, _) => {
            taken(a, out);
            taken(b, out);
        }
        Expr::Table(pairs) => pairs.iter().for_each(|(k, v)| {
            taken(k, out);
            taken(v, out);
        }),
        Expr::Pieces(pieces) => pieces.iter().for_each(|p| {
            if let TextPiece::Code(e) = p {
                taken(e, out);
            }
        }),
    }
}

fn taken_in_place(p: &Place, out: &mut Vec<u32>) {
    match p {
        Place::Local(_) => {}
        Place::Field(inner, _) => taken_in_place(inner, out),
        Place::Item(inner, e, _) | Place::Entry(inner, e) => {
            taken_in_place(inner, out);
            taken(e, out);
        }
    }
}

/// What each working place holds as each instruction is come to (a row for each
/// instruction, a `Holds` for each working place), followed along every way the
/// instructions can be gone through. `None` if that's too much to follow.
///
/// It has to be right in one direction: a place said to hold a whole number, a number or
/// a truth must hold one whenever the instruction is come to, because machine code will
/// read it as that. So every instruction that puts anything anywhere is gone through
/// here, none left to a catch-all, and wherever nothing sure can be said (after a failure
/// is caught, say) everything is `Other`. Saying `Other` of a place that holds a number
/// only costs speed.
fn follow(code: &Code, chunk: &Chunk) -> Option<Vec<Vec<Holds>>> {
    let (n, locals) = (chunk.ops.len(), chunk.locals);
    let working = chunk.slots.saturating_sub(locals) as usize;
    if n.saturating_mul(working.max(1)) > 2_000_000 {
        return None;
    }
    let mut at: Vec<Vec<Holds>> = vec![vec![Holds::Unreached; working]; n];
    if n == 0 {
        return Some(at);
    }
    // (A frame's working places begin with nothing in them.)
    at[0] = vec![Holds::Empty; working];
    // (Which instructions have been come to at all: a frame may have no working places
    // to tell by.)
    let mut come: Vec<bool> = vec![false; n];
    come[0] = true;
    let mut todo: Vec<usize> = vec![0];
    let mut emptied: Vec<u32> = Vec::new();
    while let Some(pc) = todo.pop() {
        let mut now = at[pc].clone();
        let ins = chunk.ops[pc];
        // What this instruction does to the working places: `put` and `empty`.
        macro_rules! put {
            ($slot:expr, $holds:expr) => {
                if $slot != NOWHERE && $slot >= locals {
                    if let Some(place) = now.get_mut(($slot - locals) as usize) {
                        *place = $holds;
                    }
                }
            };
        }
        // What a place holds now (one of the function's names: what its type says).
        let held = |slot: u32, now: &[Holds]| if slot < locals { Holds::of(chunk.kinds.get(slot as usize).copied().unwrap_or(Kind::Other)) } else { now.get((slot - locals) as usize).copied().unwrap_or(Holds::Other) };
        let reads = Holds::of(chunk.reads.get(pc).copied().unwrap_or(Kind::Other));
        // Where it may go next (the one after it, unless said otherwise), and the other
        // place it may go with something different held (`aside`).
        let mut next = true;
        let mut to: Option<u32> = None;
        let mut aside: Option<(u32, Vec<Holds>)> = None;
        emptied.clear();
        match ins {
            Ins::Eval(tree, d) => {
                if let Some(e) = chunk.exprs.get(tree as usize) {
                    taken(e, &mut emptied);
                }
                emptied.iter().for_each(|s| put!(*s, Holds::Empty));
                put!(d, Holds::Other);
            }
            Ins::Do(tree) => {
                if let Some(e) = chunk.exprs.get(tree as usize) {
                    taken(e, &mut emptied);
                }
                emptied.iter().for_each(|s| put!(*s, Holds::Empty));
            }
            Ins::Move(d, src) => {
                let h = held(src, &now);
                put!(d, if h == Holds::Empty { Holds::Plain } else { h });
            }
            Ins::Take(d, src) => {
                let h = held(src, &now);
                put!(d, if h == Holds::Empty { Holds::Plain } else { h });
                put!(src, Holds::Empty);
            }
            Ins::Clear(r) => put!(r, Holds::Empty),
            Ins::Small(d, _) | Ins::Count(d, _) => put!(d, Holds::Whole),
            Ins::Number(d, _) => put!(d, Holds::Number),
            Ins::Truth(d, _) | Ins::Not(d, _) => put!(d, Holds::Truth),
            Ins::Binary(_, d, ..) | Ins::BinaryK(_, d, ..) | Ins::BinaryF(_, d, ..) | Ins::Field(d, ..) | Ins::Item(d, ..) => put!(d, reads),
            Ins::Put(p, src) => {
                if let Some(p) = chunk.places.get(p as usize) {
                    taken_in_place(p, &mut emptied);
                }
                emptied.iter().for_each(|s| put!(*s, Holds::Empty));
                put!(src, Holds::Empty);
            }
            Ins::SetField(_, _, src) | Ins::SetItem(_, _, src) | Ins::Push(_, src) => put!(src, Holds::Empty),
            Ins::Sorted(d, keys, found) => {
                put!(keys, Holds::Empty);
                put!(found, Holds::Empty);
                put!(d, Holds::Other);
            }
            Ins::Shared(which, list, d) => {
                // (Done by the cores: the list is gone, the answer is there, and it goes
                // on from further down. Or not: as it was, and on to the next.)
                if let Some(share) = chunk.shares.get(which as usize) {
                    let mut done = now.clone();
                    for (slot, h) in [(list, Holds::Empty), (d, Holds::Other)] {
                        if slot != NOWHERE && slot >= locals {
                            if let Some(place) = done.get_mut((slot - locals) as usize) {
                                *place = h;
                            }
                        }
                    }
                    aside = Some((share.to, done));
                }
            }
            Ins::Jump(t) => {
                next = false;
                to = Some(t);
            }
            Ins::If(_, t) | Ins::Unless(_, t) | Ins::IfOp(_, _, _, t) | Ins::UnlessOp(_, _, _, t) | Ins::IfOpK(_, _, _, t) | Ins::UnlessOpK(_, _, _, t) | Ins::IfOpF(_, _, _, t) | Ins::UnlessOpF(_, _, _, t) | Ins::IfNothing(_, t) | Ins::IfSome(_, t) | Ins::UnlessCase(_, _, t) | Ins::ChangeNext(t) => to = Some(t),
            Ins::Round | Ins::RangeStart(_) | Ins::ChangeBack | Ins::ChangeClose | Ins::Tried | Ins::Join | Ins::ColumnOpen | Ins::ColumnClose(_) | Ins::Space | Ins::Native(_) => {}
            Ins::EachNext(list, slot, t) => {
                // (Over: nothing is touched. Another item: the count goes up, and the item
                // is in its place.)
                aside = Some((t, now.clone()));
                put!(list + 1, Holds::Whole);
                put!(slot, reads);
            }
            Ins::EntryNext(t, over) => {
                aside = Some((over, now.clone()));
                put!(t + 1, Holds::Other);
                put!(t + 2, Holds::Other);
                put!(t + 3, Holds::Other);
            }
            Ins::RangeNext(_, slot, t) => {
                aside = Some((t, now.clone()));
                put!(slot, Holds::Whole);
            }
            Ins::RangeStep(r, t) => {
                // (Past what a whole number holds, it goes on to the next with nothing
                // changed; otherwise back to the top with the next number.)
                let mut back = now.clone();
                if r >= locals {
                    if let Some(place) = back.get_mut((r - locals) as usize) {
                        *place = Holds::Whole;
                    }
                }
                aside = Some((t, back));
            }
            Ins::RepeatNext(left, t) => {
                aside = Some((t, now.clone()));
                put!(left, Holds::Whole);
            }
            Ins::ChangeOpen(p, slot) => {
                if let Some(p) = chunk.places.get(p as usize) {
                    taken_in_place(p, &mut emptied);
                }
                emptied.iter().for_each(|s| put!(*s, Holds::Empty));
                put!(slot, Holds::Other);
            }
            Ins::Held(d, ..) => put!(d, Holds::Other),
            Ins::Open(p) => {
                if let Some(p) = chunk.places.get(p as usize) {
                    taken_in_place(p, &mut emptied);
                }
                emptied.iter().for_each(|s| put!(*s, Holds::Empty));
            }
            Ins::Call(f, args, d) | Ins::Start(f, args, d) => {
                // (What it's handed is moved out of its places.)
                let handed = code.chunks.get(f as usize).map_or(0, |c| c.params);
                for k in 0..handed {
                    put!(args + k, Holds::Empty);
                }
                put!(d, Holds::Other);
            }
            Ins::Return(_) | Ins::ReturnNothing | Ins::Fail(_) => next = false,
            Ins::Try(t, slot) => {
                // (Where a failure is caught, part way through anything: nothing is known.)
                aside = Some((t, vec![Holds::Other; working]));
                put!(slot, Holds::Other);
            }
            Ins::Kit(_, _, count, args, d) => {
                for k in 0..count as u32 {
                    put!(args + k, Holds::Empty);
                }
                put!(d, Holds::Other);
            }
            Ins::Ask(d, question) => {
                put!(question, Holds::Empty);
                put!(d, Holds::Other);
            }
            Ins::Show(r) | Ins::Label(r) | Ins::Button(r, ..) | Ins::TypeOn(r, ..) | Ins::Tick(r, _) | Ins::Every(r, ..) | Ins::Pick(r, _) | Ins::DialogClose(r) | Ins::MenuClose(r) | Ins::WindowClose(r, ..) => put!(r, Holds::Empty),
            // (A slider's words, and the two places for its least and most.)
            Ins::Slider(r, at, _) => {
                put!(r, Holds::Empty);
                put!(at, Holds::Empty);
                put!(at + 1, Holds::Empty);
            }
            Ins::CanvasOpen(..) | Ins::CanvasClose(..) | Ins::CanvasHeld(..) | Ins::Line => {}
        }
        // What's held there joins what's held along every other way to where it goes.
        let mut reach = |pc: usize, with: &[Holds], todo: &mut Vec<usize>| {
            let Some(there) = at.get_mut(pc) else { return };
            let mut changed = false;
            for (was, now) in there.iter_mut().zip(with) {
                let joined = was.or(*now);
                if joined != *was {
                    *was = joined;
                    changed = true;
                }
            }
            if changed || !come[pc] {
                come[pc] = true;
                todo.push(pc);
            }
        };
        if let Some((pc, with)) = &aside {
            reach(*pc as usize, with, &mut todo);
        }
        if let Some(t) = to {
            reach(t as usize, &now, &mut todo);
        }
        if next {
            reach(pc + 1, &now, &mut todo);
        }
    }
    // (An instruction never come to: marked so in its first place, if it has one.)
    for (row, come) in at.iter_mut().zip(&come) {
        if !come {
            row.iter_mut().for_each(|h| *h = Holds::Unreached);
        }
    }
    Some(at)
}

struct Maker<'a, A: Asm> {
    a: &'a mut A,
    lay: Layout,
    chunk: &'a Chunk,
    /// What each working place holds as each instruction is come to.
    holds: Vec<Vec<Holds>>,
    /// The instruction being made.
    pc: usize,
    /// Where each instruction's machine code begins, and where "back to the interpreter at
    /// this instruction" is for each that might need it.
    at: Vec<Label>,
    out: Vec<Option<Label>>,
}

impl<A: Asm> Maker<'_, A> {
    /// What a place holds as this instruction is come to.
    fn held(&self, slot: u32) -> Holds {
        if slot < self.chunk.locals {
            Holds::of(self.chunk.kinds.get(slot as usize).copied().unwrap_or(Kind::Other))
        } else {
            self.holds.get(self.pc).and_then(|row| row.get((slot - self.chunk.locals) as usize)).copied().unwrap_or(Holds::Other)
        }
    }

    /// The kind of value a place is sure to hold now (to read it as that).
    fn kind(&self, slot: u32) -> Kind {
        match self.held(slot) {
            Holds::Whole => Kind::Whole,
            Holds::Number => Kind::Number,
            Holds::Truth => Kind::Truth,
            _ => Kind::Other,
        }
    }

    /// May a value of this kind be written in a place with nothing to let go of first?
    /// One of the function's names: if that's its kind. A working place: if it holds
    /// nothing now, or something that isn't counted.
    fn free(&self, slot: u32, kind: Kind) -> bool {
        if kind == Kind::Other {
            return false;
        }
        if slot < self.chunk.locals {
            self.chunk.kinds.get(slot as usize).copied() == Some(kind)
        } else {
            matches!(self.held(slot), Holds::Empty | Holds::Whole | Holds::Number | Holds::Truth | Holds::Plain)
        }
    }

    /// The kind this instruction reads or works out, where the types say.
    fn reads(&self) -> Kind {
        self.chunk.reads.get(self.pc).copied().unwrap_or(Kind::Other)
    }

    /// Back to the interpreter at this instruction, from wherever in its code.
    fn out(&mut self, pc: usize) -> Label {
        match self.out[pc] {
            Some(l) => l,
            None => {
                let l = self.a.label();
                self.out[pc] = Some(l);
                l
            }
        }
    }

    /// A whole number into a place: what it holds, and that it's a whole number.
    fn put_whole(&mut self, slot: u32, r: u8) {
        self.a.store(slot, HELD, r);
        self.a.store_kind(slot, self.lay.whole);
    }

    fn put_truth(&mut self, slot: u32, r: u8) {
        self.a.store_byte(slot, TRUTH, r);
        self.a.store_kind(slot, self.lay.truth);
    }

    fn put_number(&mut self, slot: u32, f: u8) {
        self.a.store_n(slot, f);
        self.a.store_kind(slot, self.lay.number);
    }

    /// Sixteen bytes from one place to another.
    fn copy(&mut self, to: u32, from: u32) {
        self.a.load(2, from, 0);
        self.a.store(to, 0, 2);
        self.a.load(2, from, HELD);
        self.a.store(to, HELD, 2);
    }

    /// Where a list's (or a record's) items are, into register 0, from the list in a
    /// place; how many there are into register 2 if wanted. `mine`: to `out` unless this
    /// is its only holder (so it may be written to where it is). Register 1 is left alone;
    /// 2 and 3 are used.
    fn items(&mut self, slot: u32, count: bool, mine: Option<Label>) {
        self.a.load(0, slot, HELD);
        if let Some(out) = mine {
            // (Held once, and not shown to other cores: the count is exactly one.)
            self.a.load_at(2, 0, 0);
            self.a.number(3, 1);
            self.a.if_cmp(Cond::Ne, 2, 3, out);
        }
        if count {
            self.a.load_at(2, 0, self.lay.len);
        }
        self.a.load_at(0, 0, self.lay.items);
    }

    /// A sum or a comparison into a place: the place it goes, the first thing's place, and
    /// the second's (or, with none, a whole number or a number written out).
    fn binary(&mut self, pc: usize, op: Op, d: u32, x: u32, y: Option<u32>, whole: i64, number: f64) -> bool {
        use Kind::{Number, Truth, Whole};
        let (kx, ky) = (self.kind(x), y.map(|y| self.kind(y)));
        // (What it works out, if that can be written where it goes.)
        let kd = self.reads();
        if !self.free(d, kd) {
            return false;
        }
        match op {
            Op::AddW | Op::SubW | Op::MulW | Op::DivW | Op::ModW if kd == Whole && kx == Whole && ky.is_none_or(|k| k == Whole) => {
                let out = self.out(pc);
                self.a.load(0, x, HELD);
                match y {
                    Some(y) => self.a.load(1, y, HELD),
                    None => self.a.number(1, whole),
                }
                match op {
                    Op::AddW => self.a.add(0, 1, out),
                    Op::SubW => self.a.sub(0, 1, out),
                    Op::MulW => self.a.mul(0, 1, out),
                    _ => self.a.div(op == Op::ModW, out),
                }
                self.put_whole(d, 0);
            }
            Op::AddN | Op::SubN | Op::MulN | Op::DivN if kd == Number && kx == Number && ky.is_none_or(|k| k == Number) => {
                self.a.load_n(0, x);
                match y {
                    Some(y) => self.a.load_n(1, y),
                    None => self.a.number_n(1, number.to_bits()),
                }
                if op == Op::DivN {
                    // (Dividing by nothing is the interpreter's to say.)
                    let out = self.out(pc);
                    self.a.if_zero_n(1, out);
                }
                self.a.sum_n(
                    match op {
                        Op::AddN => Sum::Add,
                        Op::SubN => Sum::Sub,
                        Op::MulN => Sum::Mul,
                        _ => Sum::Div,
                    },
                    0,
                    1,
                );
                self.put_number(d, 0);
            }
            _ if kd == Truth => {
                // A comparison: 1 or 0 by how the two compare.
                let Some((cond, kind)) = self.compares(op, kx, ky) else { return false };
                match kind {
                    Number => {
                        self.a.load_n(0, x);
                        match y {
                            Some(y) => self.a.load_n(1, y),
                            None => self.a.number_n(1, number.to_bits()),
                        }
                        let yes = self.a.label();
                        self.a.number(0, 1);
                        self.a.if_cmp_n(cond, 0, 1, true, yes);
                        self.a.number(0, 0);
                        self.a.bind(yes);
                    }
                    _ => {
                        self.both(kind, x, y, whole);
                        self.a.set_cmp(cond, 0, 1);
                    }
                }
                self.put_truth(d, 0);
            }
            _ => return false,
        }
        true
    }

    /// How an instruction's two things are compared, if machine code can: the `Cond`, and
    /// the kind both are. (With no second place the second is written out: a whole number
    /// for whole comparisons and `is`, a number for numbers'.)
    fn compares(&self, op: Op, kx: Kind, ky: Option<Kind>) -> Option<(Cond, Kind)> {
        let (cond, kind) = match op {
            Op::Eq | Op::Ne => {
                // (Two of the same kind: with nothing second, a whole number is meant.)
                let kind = ky.unwrap_or(Kind::Whole);
                (if op == Op::Eq { Cond::Eq } else { Cond::Ne }, kind)
            }
            _ => cond_of(op)?,
        };
        (kind != Kind::Other && kx == kind && ky.is_none_or(|k| k == kind)).then_some((cond, kind))
    }

    /// Two whole numbers, or two truths, into registers 0 and 1.
    fn both(&mut self, kind: Kind, x: u32, y: Option<u32>, whole: i64) {
        if kind == Kind::Truth {
            self.a.load_byte(0, x, TRUTH);
            match y {
                Some(y) => self.a.load_byte(1, y, TRUTH),
                None => self.a.number(1, whole),
            }
        } else {
            self.a.load(0, x, HELD);
            match y {
                Some(y) => self.a.load(1, y, HELD),
                None => self.a.number(1, whole),
            }
        }
    }

    /// Go to an instruction if two things compare so (`so`), or if they don't.
    fn branch(&mut self, op: Op, x: u32, y: Option<u32>, whole: i64, number: f64, so: bool, to: u32) -> bool {
        let (kx, ky) = (self.kind(x), y.map(|y| self.kind(y)));
        // (A number written out is for numbers' comparisons only.)
        let Some((cond, kind)) = self.compares(op, kx, ky) else { return false };
        let to = self.at[to as usize];
        if kind == Kind::Number {
            self.a.load_n(0, x);
            match y {
                Some(y) => self.a.load_n(1, y),
                None => self.a.number_n(1, number.to_bits()),
            }
            self.a.if_cmp_n(cond, 0, 1, so, to);
        } else {
            self.both(kind, x, y, whole);
            self.a.if_cmp(if so { cond } else { cond.not() }, 0, 1, to);
        }
        true
    }

    /// One instruction's machine code: true if it has some (false: it's the interpreter's,
    /// and nothing was written).
    fn one(&mut self, pc: usize, ins: Ins) -> bool {
        use Kind::{Number, Other, Truth, Whole};
        self.pc = pc;
        // (Never come to: nothing to make.)
        if self.holds.get(pc).is_some_and(|row| row.first() == Some(&Holds::Unreached)) {
            return false;
        }
        match ins {
            Ins::Small(d, v) if self.free(d, Whole) => {
                self.a.number(0, v as i64);
                self.put_whole(d, 0);
            }
            Ins::Number(d, v) if self.free(d, Number) => {
                self.a.number_n(0, v.to_bits());
                self.put_number(d, 0);
            }
            Ins::Truth(d, v) if self.free(d, Truth) => {
                self.a.number(0, v as i64);
                self.put_truth(d, 0);
            }
            Ins::Move(d, s) | Ins::Take(d, s) if self.kind(s) != Other && self.free(d, self.kind(s)) => self.copy(d, s),
            Ins::Not(d, s) if self.kind(s) == Truth && self.free(d, Truth) => {
                self.a.load_byte(0, s, TRUTH);
                self.a.flip(0);
                self.put_truth(d, 0);
            }
            Ins::Binary(op, d, x, y) => return self.binary(pc, op, d, x, Some(y), 0, 0.0),
            Ins::BinaryK(op, d, x, v) => return self.binary(pc, op, d, x, None, v as i64, 0.0),
            Ins::BinaryF(op, d, x, v) => return self.binary(pc, op, d, x, None, 0, v as f64),
            Ins::Jump(to) => self.a.jump(self.at[to as usize]),
            Ins::If(r, to) | Ins::Unless(r, to) if self.kind(r) == Truth => {
                self.a.load_byte(0, r, TRUTH);
                self.a.if_zero(0, matches!(ins, Ins::Unless(..)), self.at[to as usize]);
            }
            Ins::IfOp(op, x, y, to) => return self.branch(op, x, Some(y), 0, 0.0, true, to),
            Ins::UnlessOp(op, x, y, to) => return self.branch(op, x, Some(y), 0, 0.0, false, to),
            Ins::IfOpK(op, x, v, to) if self.kind(x) == Whole => return self.branch(op, x, None, v as i64, 0.0, true, to),
            Ins::UnlessOpK(op, x, v, to) if self.kind(x) == Whole => return self.branch(op, x, None, v as i64, 0.0, false, to),
            Ins::IfOpF(op, x, v, to) if cond_of(op).is_some() => return self.branch(op, x, None, 0, v as f64, true, to),
            Ins::UnlessOpF(op, x, v, to) if cond_of(op).is_some() => return self.branch(op, x, None, 0, v as f64, false, to),
            Ins::Round => {
                let out = self.out(pc);
                self.a.round(out);
            }
            Ins::RepeatNext(left, to) if self.kind(left) == Whole => {
                let out = self.out(pc);
                self.a.load(0, left, HELD);
                self.a.number(1, 0);
                self.a.if_cmp(Cond::Le, 0, 1, self.at[to as usize]);
                self.a.round(out);
                self.a.number(1, 1);
                self.a.sub(0, 1, out);
                self.put_whole(left, 0);
            }
            Ins::RangeNext(r, slot, to) if self.kind(r) == Whole && self.kind(r + 1) == Whole && self.kind(r + 2) == Whole && self.free(slot, Whole) => {
                let out = self.out(pc);
                let (down, on) = (self.a.label(), self.a.label());
                let over = self.at[to as usize];
                self.a.load(0, r, HELD);
                self.a.load(1, r + 1, HELD);
                self.a.load(2, r + 2, HELD);
                self.a.number(3, 0);
                // (Going up, past the end is over; going down, below it is.)
                self.a.if_cmp(Cond::Lt, 2, 3, down);
                self.a.if_cmp(Cond::Gt, 0, 1, over);
                self.a.jump(on);
                self.a.bind(down);
                self.a.if_cmp(Cond::Lt, 0, 1, over);
                self.a.bind(on);
                self.a.round(out);
                self.put_whole(slot, 0);
            }
            Ins::RangeStep(r, top) if self.kind(r) == Whole && self.kind(r + 2) == Whole => {
                // (Past what a whole number holds: the loop is over, as it is for the
                // interpreter.)
                let done = self.a.label();
                self.a.load(0, r, HELD);
                self.a.load(1, r + 2, HELD);
                self.a.add(0, 1, done);
                self.put_whole(r, 0);
                self.a.jump(self.at[top as usize]);
                self.a.bind(done);
            }
            Ins::EachNext(list, slot, to) if self.reads() != Other && self.free(slot, self.reads()) && self.kind(list + 1) == Whole => {
                let out = self.out(pc);
                self.a.load(1, list + 1, HELD);
                self.items(list, true, None);
                self.a.if_below(1, 2, false, self.at[to as usize]);
                self.a.round(out);
                self.a.step_on(0, 1);
                self.a.load_at(3, 0, 0);
                self.a.store(slot, 0, 3);
                self.a.load_at(3, 0, HELD);
                self.a.store(slot, HELD, 3);
                self.a.number(3, 1);
                self.a.add(1, 3, out);
                self.put_whole(list + 1, 1);
            }
            Ins::Item(d, list, index) if self.reads() != Other && self.free(d, self.reads()) && self.kind(index) == Whole => {
                // (Item 1 is the first: one less, and it has to be below how many there are.)
                let out = self.out(pc);
                self.a.load(1, index, HELD);
                self.a.number(3, 1);
                self.a.sub(1, 3, out);
                self.items(list, true, None);
                self.a.if_below(1, 2, false, out);
                self.a.step_on(0, 1);
                self.a.load_at(3, 0, 0);
                self.a.store(d, 0, 3);
                self.a.load_at(3, 0, HELD);
                self.a.store(d, HELD, 3);
            }
            Ins::SetItem(list, index, src) if self.kind(src) != Other && self.kind(index) == Whole => {
                let out = self.out(pc);
                self.a.load(1, index, HELD);
                self.a.number(3, 1);
                self.a.sub(1, 3, out);
                self.items(list, true, Some(out));
                self.a.if_below(1, 2, false, out);
                self.a.step_on(0, 1);
                self.a.load(3, src, 0);
                self.a.store_at(0, 0, 3);
                self.a.load(3, src, HELD);
                self.a.store_at(0, HELD, 3);
            }
            Ins::Field(d, record, field) if self.reads() != Other && self.free(d, self.reads()) && field < FIELDS => {
                self.items(record, false, None);
                self.a.load_at(3, 0, field * VALUE);
                self.a.store(d, 0, 3);
                self.a.load_at(3, 0, field * VALUE + HELD);
                self.a.store(d, HELD, 3);
            }
            Ins::SetField(record, field, src) if self.kind(src) != Other && field < FIELDS => {
                let out = self.out(pc);
                self.items(record, false, Some(out));
                self.a.load(3, src, 0);
                self.a.store_at(0, field * VALUE, 3);
                self.a.load(3, src, HELD);
                self.a.store_at(0, field * VALUE + HELD, 3);
            }
            _ => return false,
        }
        true
    }
}

/// The instruction an instruction may go to (besides the one after it).
fn goes_to(ins: &Ins) -> Option<u32> {
    match *ins {
        Ins::Jump(t) | Ins::If(_, t) | Ins::Unless(_, t) | Ins::IfNothing(_, t) | Ins::IfSome(_, t) | Ins::ChangeNext(t) | Ins::EntryNext(_, t) | Ins::RepeatNext(_, t) | Ins::RangeStep(_, t) | Ins::Try(t, _) => Some(t),
        Ins::IfOp(_, _, _, t) | Ins::UnlessOp(_, _, _, t) | Ins::IfOpK(_, _, _, t) | Ins::UnlessOpK(_, _, _, t) | Ins::IfOpF(_, _, _, t) | Ins::UnlessOpF(_, _, _, t) | Ins::EachNext(_, _, t) | Ins::RangeNext(_, _, t) | Ins::UnlessCase(_, _, t) => Some(t),
        _ => None,
    }
}

/// A chunk's machine code, written after what's there already: where it begins, and the
/// chunk's instructions with `Ins::Native` where machine code is to be gone into. `None`:
/// it has none worth having.
pub fn chunk_code<A: Asm>(a: &mut A, lay: Layout, code: &Code, chunk: &Chunk) -> Option<(usize, Vec<Ins>)> {
    let n = chunk.ops.len();
    if chunk.slots > PLACES || n == 0 || chunk.kinds.len() < chunk.slots as usize || chunk.reads.len() < n {
        return None;
    }
    let holds = follow(code, chunk)?;
    let begins = a.here();
    let at: Vec<Label> = (0..=n).map(|_| a.label()).collect();
    let mut m = Maker { a, lay, chunk, holds, pc: 0, at, out: vec![None; n] };
    let mut made = vec![false; n];
    for (pc, ins) in chunk.ops.iter().enumerate() {
        let here = m.at[pc];
        m.a.bind(here);
        made[pc] = m.one(pc, *ins);
        if !made[pc] {
            m.a.leave(pc as u32);
        }
    }
    let end = m.at[n];
    m.a.bind(end);
    m.a.leave(n as u32);
    for pc in 0..n {
        if let Some(l) = m.out[pc] {
            m.a.bind(l);
            m.a.leave(pc as u32);
        }
    }
    // Where it's worth going in: where the interpreter arrives at two or more instructions
    // in a row that have machine code (the first of them, or one that's gone to).
    let mut aimed = vec![false; n + 1];
    for ins in &chunk.ops {
        if let Some(t) = goes_to(ins) {
            if let Some(a) = aimed.get_mut(t as usize) {
                *a = true;
            }
        }
    }
    let mut fast = chunk.ops.clone();
    let mut any = false;
    for pc in 0..n {
        let arrives = pc == 0 || !made[pc - 1] || aimed[pc];
        if made[pc] && arrives && made.get(pc + 1).copied().unwrap_or(false) {
            let Some(place) = m.a.bound(m.at[pc]) else { continue };
            fast[pc] = Ins::Native((place - begins) as u32);
            any = true;
        }
    }
    any.then_some((begins, fast))
}

/// Machine code for the whole of a program, for the processor this is built for, put in
/// memory by `place` (which is handed the bytes and says where they are, in memory that
/// may be run; `None` if there's nowhere). How many bytes there are: 0 if the program has
/// none (then it's as it was).
pub fn make(code: &mut Code, place: &mut dyn FnMut(&[u8]) -> Option<usize>) -> usize {
    // (One made to be stepped through stays as instructions: a line at a time.)
    if code.stepping {
        return 0;
    }
    let Some(lay) = layout() else { return 0 };
    #[cfg(target_arch = "aarch64")]
    let mut a = super::arm64::Arm64::default();
    #[cfg(target_arch = "x86_64")]
    let mut a = super::x64::X64::default();
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        let _ = (lay, place, code);
        return 0;
    }
    #[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
    {
        a.way_in();
        let mut made = Vec::new();
        for (k, chunk) in code.chunks.iter().enumerate() {
            if let Some((begins, fast)) = chunk_code(&mut a, lay, code, chunk) {
                made.push((k, begins, fast));
            }
        }
        if made.is_empty() {
            return 0;
        }
        let bytes = a.bytes();
        let Some(at) = place(&bytes) else { return 0 };
        for (k, begins, fast) in made {
            code.chunks[k].fast = fast;
            code.chunks[k].native = at + begins;
        }
        code.enter = at;
        bytes.len()
    }
}
