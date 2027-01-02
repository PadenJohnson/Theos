//! The maker of machine code: a program's instructions (`lower.rs`) turned into bytes a
//! processor runs by itself. `native.rs` says what those do, how they and the interpreter hand
//! over to each other, and has what they need as they run; here is how they're made.
//!
//! What a processor is asked for (`Asm`) is the same for both kinds, `arm64.rs` and `x64.rs`.
//! What each instruction reads, writes and leaves, and what each place is sure to hold, is
//! worked out first (`follow`, `liveness`, `loops`); then each chunk's code is written
//! (`chunk_code`, `Maker`), with the pieces a program shares (`shared`).
//!
//! It's part of the compiler, so Theos's kernel hasn't it (`mod.rs`): what's made there is made
//! by the compiler in Bravo, which has the same as this in `src/parts/compiler_code.bravo` to
//! `compiler_native.bravo`, held to it byte for byte by `tools/bravotest`.

use alloc::vec;
use alloc::vec::Vec;

use super::code::{Arg, Chunk, Code, Expr, Ins, Kind, Op, Place, TextPiece, NOWHERE};
use super::native::*;
use super::share::ROW_ITEMS;
#[cfg(feature = "watched")]
use super::run::Value;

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
    /// Below, and not below, with no sign (`below64`).
    Lo,
    Hs,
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
            Cond::Lo => Cond::Hs,
            Cond::Hs => Cond::Lo,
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

/// What's done to a whole number's bits (`Asm::bits`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bit {
    And,
    Or,
    Xor,
    Left,
    Right,
    Low,
}

/// A place in the code still to be made, to go to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Label(pub u32);

/// Where a value of sixteen bytes is: a place of the frame, or so many bytes on from the
/// address in a register (under 4096).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum At {
    Place(u32),
    On(u8, u32),
}

/// A processor's machine code, written a piece at a time. Four registers for whole
/// numbers (0 to 3) and two for numbers (0 and 1) are what every piece works in; seven more
/// (4 to 10) keep whole numbers from one instruction to the next, and one (11) where a
/// record's fields are, and those are only moved to and from, and read from and written to
/// a frame's place. The frame and the `Ctx` are kept where it likes.
pub trait Asm {
    /// The code so far, with every `jump` pointed at where its label was bound.
    fn bytes(&mut self) -> Vec<u8>;
    fn here(&self) -> usize;
    /// The way in: go to the address handed over.
    fn way_in(&mut self);
    fn label(&mut self) -> Label;
    fn bind(&mut self, l: Label);
    /// Instructions that do nothing, until the code so far is a multiple of so many bytes
    /// long (where a loop's top goes: a processor fetches its code in lines of that many).
    fn align(&mut self, bytes: usize);
    /// Where a label was bound.
    fn bound(&self, l: Label) -> Option<usize>;
    fn jump(&mut self, to: Label);
    /// Back to the interpreter, at an instruction.
    fn leave(&mut self, pc: u32);
    /// The same by way of code shared with other ways back (which writes what was only in
    /// registers to memory first): the instruction is put aside in working register 0,
    /// and `tail` is gone to; it ends with `leave_held`, back with the instruction put
    /// aside. (Neither touches a register values are kept in.)
    fn leave_to(&mut self, pc: u32, tail: Label);
    fn leave_held(&mut self);
    /// A piece of code every function shares (`Shared`) gone to, to come back from (`back`)
    /// to what's after this; and back to the interpreter from inside one, at the
    /// instruction a register holds.
    fn call(&mut self, piece: Label);
    fn back(&mut self);
    fn leave_from_piece(&mut self, r: u8);
    /// The shared piece that asks Rust (`help_piece`) gone to, with `which`: the chunk in its
    /// top half, the instruction in its lower.
    fn ask(&mut self, piece: Label, which: u32);
    /// That piece: Rust's `help` called as `help` below calls it, one way in for each thing it
    /// may be asked. `keeping`: every register values are kept in is as it was after. `leaves`:
    /// if Rust says no, back to the interpreter at the instruction; else its answer is in
    /// working register 0.
    fn help_piece(&mut self, keeping: bool, leaves: bool, whats: &[(u64, Label)]);
    /// Inside a shared piece: Rust's `help` called for the place whose address is in working
    /// register 3, every register values are kept in as it was after.
    fn help_place(&mut self, what: u64);
    /// One more round of a loop: to `none` if there are none left. `on`: bound where it's
    /// counted, for when there are some after all.
    fn round(&mut self, none: Label, on: Label);
    /// Inside a shared piece: Rust asked for more rounds (`HELP_ROUND`), with every register as
    /// it was after, the four worked in too. Then (`if_rounds`): to `on` if there are some, to
    /// `none` if not.
    fn more_rounds(&mut self);
    fn if_rounds(&mut self, on: Label, none: Label);
    /// One register's eight bytes into another (any of 0 to 11).
    fn mov(&mut self, to: u8, from: u8);
    /// Eight bytes of a frame's place (so many bytes into it) into a register, and back
    /// (any of 0 to 11).
    fn load(&mut self, r: u8, slot: u32, at: u32);
    fn store(&mut self, slot: u32, at: u32, r: u8);
    /// One byte (a truth), and the byte that says what kind of value a place holds.
    fn load_byte(&mut self, r: u8, slot: u32, at: u32);
    fn store_byte(&mut self, slot: u32, at: u32, r: u8);
    fn store_kind(&mut self, slot: u32, kind: u8);
    /// The same for several places, all of one kind.
    fn store_kinds(&mut self, slots: &[u32], kind: u8);
    /// A value copied from one place to another; one put in a place from two registers; and a
    /// whole number put in one, its kind with it. None touches a working register.
    fn copy16(&mut self, to: At, from: At);
    fn store_two(&mut self, to: At, a: u8, b: u8);
    fn store_whole(&mut self, to: At, kind: u8, r: u8);
    /// `d = base` and so many bytes more (under sixteen million).
    fn plus(&mut self, d: u8, base: u8, bytes: u32);
    /// `d = a + 1`, with no check (a count, or a loop's place in a list).
    fn one_more(&mut self, d: u8, a: u8);
    /// One more holder of what a register points at, where other cores may be counting it too:
    /// the count, the first eight bytes there, made one more in one step nothing can come
    /// between.
    fn count_shared(&mut self, at: u8);
    /// The number a whole number is.
    fn to_number(&mut self, f: u8, a: u8);
    /// A label put where another is.
    fn same(&mut self, l: Label, there: Label);
    /// Rust's `help` called with the frame, `which` and the `Ctx` (from the `Ctx`'s
    /// `help`): its answer in working register 0. Only the frame's and the `Ctx`'s
    /// registers are as they were after it.
    fn help(&mut self, which: u64);
    /// The same with every register values are kept in as it was after it (and the
    /// record's fields' address): for a way through an instruction that's seldom taken,
    /// in the middle of it. Only the working registers may be anything after.
    fn help_keeping(&mut self, which: u64);
    fn number(&mut self, r: u8, v: i64);
    /// `d = a - 1`, with no check (an item's number counted from 0: one that was the least
    /// whole number comes round to the greatest, which the count of items it's then
    /// compared with as a count catches).
    fn less_one(&mut self, d: u8, a: u8);
    /// `a = a + b` (or less, or times): to `over` if it's past what a whole number holds.
    fn add(&mut self, a: u8, b: u8, over: Label);
    fn sub(&mut self, a: u8, b: u8, over: Label);
    fn mul(&mut self, a: u8, b: u8, over: Label);
    /// `d = a + b` (or less, or times) for any `a` and `b`, into `d`, one of 0 to 3 that
    /// isn't `b`: to `over` if it's past what a whole number holds (with `a` and `b` as
    /// they were).
    fn sum3(&mut self, s: Sum, d: u8, a: u8, b: u8, over: Label);
    /// `d = a + k` or `a - k`, for a whole number written out.
    fn sum_k(&mut self, sub: bool, d: u8, a: u8, k: i64, over: Label);
    /// Go to, if a register compares so with a whole number written out.
    fn if_cmp_k(&mut self, c: Cond, a: u8, k: i64, to: Label);
    /// `d = a` and, or, or either-but-not-both `b`, for any of them.
    fn logic(&mut self, b: Bit, d: u8, a: u8, bb: u8);
    /// The same with a whole number written out.
    fn logic_k(&mut self, b: Bit, d: u8, a: u8, k: i64);
    /// `d = a` moved left (bits off the top gone) or right (the sign kept) by `k`, 0 to 63;
    /// and `d` = the lowest `k` bits of `a`, 0 to 64.
    fn shift_k(&mut self, left: bool, d: u8, a: u8, k: u32);
    fn low_k(&mut self, d: u8, a: u8, k: u32);
    /// Register 0's bits with register 1's into register 0: and, or, either but not both;
    /// moved left (bits off the top gone) or right (the sign kept) as many places as
    /// register 1 says, or kept to that many of the lowest. To `out` if register 1 isn't
    /// from 0 to 63 for the last three (the interpreter says so, or keeps all 64). Register
    /// 3 is used.
    fn bits(&mut self, b: Bit, out: Label);
    /// Register 0 divided by register 1, rounding down, into register 0: how many times,
    /// or (`rest`) what's left over. To `hard` if register 1 is 0 or -1 (which the
    /// interpreter deals with). Register 2 is used.
    fn div(&mut self, rest: bool, hard: Label);
    /// Go to, if two registers compare so (as numbers with signs, or as counts without).
    fn if_cmp(&mut self, c: Cond, a: u8, b: u8, to: Label);
    fn if_below(&mut self, a: u8, b: u8, below: bool, to: Label);
    /// Register `a` made 1 or 0 by how it compares with `b`.
    fn set_cmp(&mut self, c: Cond, a: u8, b: u8);
    /// d = a + b, a - b or a * b, wrapping round (`add64`, `sub64`, `mul64`): nothing to check.
    fn wrap3(&mut self, s: Sum, d: u8, a: u8, b: u8);
    /// d = how many of a's bits are 1; to `out`, with nothing changed, on a processor that
    /// has no instruction for it (`can`, bit 0).
    fn ones(&mut self, d: u8, a: u8, out: Label);
    /// d = the place of a's lowest bit that's 1 (64 when none is), and of its highest (-1
    /// when none is).
    fn first_one(&mut self, d: u8, a: u8);
    fn last_one(&mut self, d: u8, a: u8);
    /// d = a moved right k places (0 to 63), noughts coming in (`shift_down`).
    fn shift_k_u(&mut self, d: u8, a: u8, k: u32);
    /// Register 0 moved right by register 1's count, noughts coming in; to `out` if the count
    /// isn't 0 to 63.
    fn shift_u(&mut self, out: Label);
    /// Go to, if a register is nothing (or isn't).
    fn if_zero(&mut self, r: u8, zero: bool, to: Label);
    /// `r` flipped between 0 and 1.
    fn flip(&mut self, r: u8);
    /// Eight bytes at a register's address (so many bytes on) into another, and back; and
    /// an address moved on by sixteen bytes for each of a count.
    fn load_at(&mut self, r: u8, base: u8, at: u32);
    fn store_at(&mut self, base: u8, at: u32, r: u8);
    fn step_on(&mut self, base: u8, count: u8);
    /// An address moved on by a byte for each of a count; and a register's lowest byte
    /// written at an address (so many bytes on).
    fn step_bytes(&mut self, base: u8, count: u8);
    fn store_byte_at(&mut self, base: u8, at: u32, r: u8);
    /// An address moved on by `size` bytes (1, 2 or 4) for each of a count; a number of
    /// that many bytes read there as a whole number (a byte as it is, 16 and 32 bits with
    /// their sign); and a register's lowest that many bytes written there.
    fn step_sized(&mut self, base: u8, count: u8, size: u8);
    fn load_sized(&mut self, r: u8, base: u8, at: u32, size: u8);
    fn store_sized(&mut self, base: u8, at: u32, r: u8, size: u8);
    /// The same at an address and a count from it, in one instruction: item `index`
    /// (counted from 0) of numbers of `size` bytes read as `load_sized` reads one, and a
    /// register's lowest that many bytes written there. `base` and `index` are two of the
    /// four working registers.
    fn load_item(&mut self, r: u8, base: u8, index: u8, size: u8);
    fn store_item(&mut self, base: u8, index: u8, r: u8, size: u8);
    /// Two or four bytes read as a whole number without a sign (eight are `load_at`'s),
    /// wherever they lie; and a register's eight bytes turned end for end.
    fn load_wide(&mut self, r: u8, base: u8, at: u32, size: u8);
    fn reverse(&mut self, d: u8, a: u8);
    /// Numbers: a place's into a register and back, one written out, a sum (`a` is `a`
    /// and `b`), go to if two compare so (or don't: `so` false, which is also where "not
    /// a number" goes), and go to if one is nothing.
    fn load_n(&mut self, f: u8, slot: u32);
    fn store_n(&mut self, slot: u32, f: u8);
    fn number_n(&mut self, f: u8, bits: u64);
    fn sum_n(&mut self, s: Sum, a: u8, b: u8);
    /// A number made the nearest that four bytes can keep (rounded to one of 32 bits, and
    /// made one of 64 again).
    fn single_n(&mut self, f: u8);
    /// A number's sign taken off (`turned` false: `abs`) or turned over (true: a minus sign
    /// before it), whatever the number is (nought, infinity and what isn't a number too).
    fn sign_n(&mut self, f: u8, turned: bool);
    /// One of `maths`'s words of numbers (`which`: its place among them): the numbers in
    /// number registers 0 and 1 handed to Rust's function for them, as they are, by the
    /// address the `Ctx` keeps (`Ctx::maths`); its answer in number register 0. Whatever a
    /// register keeps from one instruction to the next is kept, and the frame's address
    /// and the `Ctx`'s; the working registers and number register 1 may hold anything
    /// after.
    fn maths_n(&mut self, which: u8);
    /// Rust's function for what's asked of two things where they lie (`straight`), called
    /// by the address the `Ctx` keeps (`Ctx::straight`): working registers 0, 1 and 2 are
    /// what it's handed (the two addresses, and which question), with the `Ctx`'s address
    /// after them; its answer in working register 0. Whatever a register keeps from one
    /// instruction to the next is kept, and the frame's address and the `Ctx`'s; the other
    /// working registers and the number registers may hold anything after.
    fn straight(&mut self);
    fn if_cmp_n(&mut self, c: Cond, a: u8, b: u8, so: bool, to: Label);
    fn if_zero_n(&mut self, f: u8, to: Label);
    /// Eight bytes of the `Ctx` (so many bytes into it) into a register, and back.
    fn ctx_load(&mut self, r: u8, at: u32);
    fn ctx_store(&mut self, at: u32, r: u8);
    /// The frame's address, so many bytes on (under 4096), into a register; and the
    /// frame from now on is where a register says.
    fn frame_plus(&mut self, r: u8, bytes: u32);
    fn set_frame(&mut self, r: u8);
    /// Where a label is in memory, wherever the code has been put, into a register; and
    /// go to where a register says.
    fn address(&mut self, r: u8, of: Label);
    fn jump_to(&mut self, r: u8);
    /// The byte that says what kind of value a place holds, written at a register's
    /// address so many bytes on (under 4096); and one byte read from there.
    fn store_kind_at(&mut self, base: u8, at: u32, kind: u8);
    fn load_byte_at(&mut self, r: u8, base: u8, at: u32);
    /// Everything gone to was near enough to go to (asked once `bytes` has been).
    fn sound(&self) -> bool;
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
        Op::LtU => (Cond::Lo, Kind::Whole),
        _ => return None,
    })
}

/// The most places a frame may have for its chunk to be given machine code (a processor
/// reaches so far from the frame's beginning in one instruction).
pub const PLACES: u32 = 250;
/// The registers that keep whole numbers from one instruction to the next (`Asm`: 4 to
/// 9), and the one for where a record's fields are.
const KEPT: usize = 7;
const FIRST_KEPT: u8 = 4;
const FIELDS_REG: u8 = 11;
/// How many of them a loop keeps its own values in, from one round to the next (the rest
/// are for what's worked out inside it).
const PINS: usize = 5;
/// Which of a frame's places may be read again, a bit each (a frame has at most `PLACES`).
type Live = [u64; 4];
const ALL_LIVE: Live = [u64::MAX; 4];

/// Among what's kept in registers, not a whole number's place but where the list of bytes
/// in one of the function's names is held (the address the place holds, or `NOUGHT`'s if
/// it doesn't hold such a list): the name's place with this bit.
const LIST: u32 = 1 << 30;

/// The name whose list a kept register is where it's held, if it's that.
fn listed(slot: u32) -> Option<u32> {
    (slot != NOWHERE && slot & LIST != 0).then_some(slot & !LIST)
}

/// For each of the function's names: how many bytes each item takes, if it's a list of
/// numbers of a size by its type wherever an instruction reads an item of it, sets one or
/// adds one (0: it isn't, or nothing does).
fn list_sizes(chunk: &Chunk) -> Vec<u8> {
    let n = chunk.locals as usize;
    let (mut sizes, mut mixed) = (vec![0u8; n], vec![false; n]);
    for (pc, ins) in chunk.ops.iter().enumerate() {
        let Some(l) = list_used(*ins) else { continue };
        let l = l as usize;
        if l >= n {
            continue;
        }
        let size = chunk.bytes.get(pc).copied().unwrap_or(0);
        if size == 0 || sizes[l] != 0 && sizes[l] != size {
            mixed[l] = true;
        }
        sizes[l] = size;
    }
    for (size, mixed) in sizes.iter_mut().zip(mixed) {
        if mixed {
            *size = 0;
        }
    }
    sizes
}

/// The list an instruction reads an item of, sets one of or adds one to, or reads a number
/// out of the bytes of.
fn list_used(ins: Ins) -> Option<u32> {
    match ins {
        Ins::Item(_, l, _) | Ins::Push(l, _) | Ins::SetItem(l, _, _) => Some(l),
        Ins::Binary(op, _, l, _) | Ins::BinaryK(op, _, l, _) if op.read().is_some() => Some(l),
        _ => None,
    }
}

/// Is the step of the counting loop whose top is at `top` written out (so nothing reads
/// the place it's in as the loop goes round)?
fn step_written(chunk: &Chunk, top: usize) -> bool {
    let Some(&Ins::RangeNext(r, _, _)) = chunk.ops.get(top) else { return false };
    matches!(top.checked_sub(1).and_then(|before| chunk.ops.get(before)), Some(&Ins::Small(s, k)) if s == r + 2 && k != 0)
}

fn has(live: &Live, k: u32) -> bool {
    live.get(k as usize / 64).is_some_and(|w| w >> (k % 64) & 1 == 1)
}
/// The furthest field of a record machine code reads.
const FIELDS: u32 = 1000;

/// A place machine code hands over to be changed (`Maker::handing`): one of the function's
/// names, or a field of the record it is, or of a record in that, and so on.
#[derive(Default)]
struct Handed {
    slot: u32,
    fields: Vec<u32>,
}

impl Handed {
    /// Neither is the other, nor in it.
    fn apart(&self, other: &Handed) -> bool {
        self.slot != other.slot || self.fields.iter().zip(&other.fields).any(|(a, b)| a != b)
    }
}

fn handed_place(p: &Place) -> Option<Handed> {
    match p {
        Place::Local(s) => Some(Handed { slot: *s, fields: Vec::new() }),
        // (No further than one instruction reaches a field's first byte.)
        Place::Field(inner, k) if *k < 250 => {
            let mut h = handed_place(inner)?;
            h.fields.push(*k);
            Some(h)
        }
        _ => None,
    }
}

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
    /// Nothing, or something counted that's held as a list is (a text, a list, a table,
    /// a record): one holder more or fewer is a sum on its count.
    Counted,
    /// Anything: perhaps something that's counted, which has to be let go of properly.
    Other,
}

impl Holds {
    fn of(kind: Kind) -> Holds {
        match kind {
            Kind::Whole => Holds::Whole,
            Kind::Number => Holds::Number,
            Kind::Truth => Holds::Truth,
            Kind::Counted => Holds::Counted,
            Kind::Nothing => Holds::Empty,
            Kind::Other => Holds::Other,
        }
    }

    /// What's held where two ways of getting here meet.
    fn or(self, other: Holds) -> Holds {
        match (self, other) {
            (a, b) if a == b => a,
            (Holds::Unreached, x) | (x, Holds::Unreached) => x,
            (Holds::Other, _) | (_, Holds::Other) => Holds::Other,
            (Holds::Counted, Holds::Empty) | (Holds::Empty, Holds::Counted) => Holds::Counted,
            (Holds::Counted, _) | (_, Holds::Counted) => Holds::Other,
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

/// The places an instruction reads, and those it writes (after reading what it reads),
/// into `r` and `w`, where that's plain; false for one that may read any of them, or go
/// anywhere (a call, a failure, anything of the interpreter's own), and for giving back
/// (a question's part leaves its answer in the frame for whoever ran it).
fn uses(chunk: &Chunk, ins: Ins, r: &mut Vec<u32>, w: &mut Vec<u32>) -> bool {
    r.clear();
    w.clear();
    match ins {
        Ins::Small(d, _) | Ins::Number(d, _) | Ins::Truth(d, _) | Ins::Clear(d) => w.push(d),
        Ins::Move(d, s) | Ins::Not(d, s) | Ins::Count(d, s) | Ins::Field(d, s, _) | Ins::BinaryK(_, d, s, _) | Ins::BinaryF(_, d, s, _) => {
            r.push(s);
            w.push(d);
        }
        // (What's taken is empty after.)
        Ins::Take(d, s) => {
            r.push(s);
            w.extend([d, s]);
        }
        // (A number read out of bytes with how many in a place of its own: the place and
        // how many are in two working places in a row.)
        Ins::Binary(op, d, x, y) if op.read_many().is_some() || op == Op::TextN => {
            r.extend([x, y, y + 1]);
            w.push(d);
        }
        Ins::Binary(_, d, x, y) | Ins::Item(d, x, y) => {
            r.extend([x, y]);
            w.push(d);
        }
        Ins::SetField(x, _, s) | Ins::Push(x, s) => r.extend([x, s]),
        Ins::SetItem(l, i, s) => r.extend([l, i, s]),
        Ins::Put(p, s) => {
            r.push(s);
            match chunk.places.get(p as usize) {
                Some(p) if read_in_place(p, r) => {}
                _ => return false,
            }
        }
        Ins::Jump(_) | Ins::Round | Ins::Try(..) | Ins::Tried => {}
        Ins::Eval(tree, d) => {
            match chunk.exprs.get(tree as usize) {
                Some(e) if tree_reads(e, r) => {}
                _ => return false,
            }
            w.push(d);
        }
        Ins::Do(tree) => match chunk.exprs.get(tree as usize) {
            Some(e) if tree_reads(e, r) => {}
            _ => return false,
        },
        Ins::Open(p) => match chunk.places.get(p as usize) {
            Some(p) if read_in_place(p, r) => {}
            _ => return false,
        },
        Ins::If(x, _) | Ins::Unless(x, _) | Ins::IfNothing(x, _) | Ins::IfSome(x, _) | Ins::IfOpK(_, x, _, _) | Ins::UnlessOpK(_, x, _, _) | Ins::IfOpF(_, x, _, _) | Ins::UnlessOpF(_, x, _, _) | Ins::RepeatNext(x, _) => r.push(x),
        Ins::IfOp(_, x, y, _) | Ins::UnlessOp(_, x, y, _) => r.extend([x, y]),
        Ins::RangeNext(x, slot, _) => {
            r.extend([x, x + 1, x + 2]);
            w.push(slot);
        }
        Ins::RangeStep(x, _) => r.extend([x, x + 2]),
        Ins::EachNext(list, slot, _) => {
            r.extend([list, list + 1]);
            w.push(slot);
        }
        Ins::UnlessCase(x, _, _) => r.push(x),
        Ins::Held(d, s, _) => {
            r.push(s);
            w.push(d);
        }
        _ => return false,
    }
    true
}

/// Every place a tree that's only worked out reads (false for a question, which has a
/// place of its own, or anything handed over to be changed).
fn tree_reads(e: &Expr, out: &mut Vec<u32>) -> bool {
    tree_reads_with(e, out, false)
}

/// The same; with `changing`, a place handed over to be changed is read too (its name,
/// which is still there after, and whatever its item numbers and keys are worked out
/// from), and the tree isn't given up on for it.
fn tree_reads_with(e: &Expr, out: &mut Vec<u32>, changing: bool) -> bool {
    match e {
        Expr::Local(s) | Expr::Take(s) => {
            out.push(*s);
            true
        }
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Constant(_) | Expr::Colour(_) => true,
        Expr::Call(_, a, _) | Expr::Builtin(_, a, _) => a.iter().all(|a| match a {
            Arg::Value(e) => tree_reads_with(e, out, changing),
            Arg::Change(p) => changing && place_reads(p, out),
        }),
        Expr::Kit(_, _, a, _) | Expr::Record(_, a) | Expr::Case(_, _, a) | Expr::List(a) => a.iter().all(|e| tree_reads_with(e, out, changing)),
        Expr::Table(pairs) => pairs.iter().all(|(k, v)| tree_reads_with(k, out, changing) && tree_reads_with(v, out, changing)),
        Expr::Pieces(pieces) => pieces.iter().all(|p| match p {
            TextPiece::Code(e) => tree_reads_with(e, out, changing),
            TextPiece::Lit(_) => true,
        }),
        Expr::Field(a, _) | Expr::Not(a) | Expr::Neg(a, ..) | Expr::Kept(a, ..) => tree_reads_with(a, out, changing),
        Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) | Expr::Binary(_, a, b, _) => tree_reads_with(a, out, changing) && tree_reads_with(b, out, changing),
        Expr::From(_) | Expr::Try(..) => false,
    }
}

/// Every place a place's way there reads (its variable, and the places its item numbers
/// and keys are in); false if an item number or key is worked out there (it may read
/// anything).
fn read_in_place(p: &Place, out: &mut Vec<u32>) -> bool {
    match p {
        Place::Local(s) => {
            out.push(*s);
            true
        }
        Place::Field(inner, _) => read_in_place(inner, out),
        Place::Item(inner, e, _) | Place::Entry(inner, e) => {
            match &**e {
                Expr::Local(s) | Expr::Take(s) => out.push(*s),
                Expr::Whole(_) | Expr::Text(_) | Expr::Constant(_) => {}
                _ => return false,
            }
            read_in_place(inner, out)
        }
    }
}

/// The same where an item number or a key is worked out there: what the tree reads too
/// (false if that's a question's, or a `try`'s, which may read anything).
fn place_reads(p: &Place, out: &mut Vec<u32>) -> bool {
    match p {
        Place::Local(s) => {
            out.push(*s);
            true
        }
        Place::Field(inner, _) => place_reads(inner, out),
        Place::Item(inner, e, _) | Place::Entry(inner, e) => tree_reads_with(e, out, true) && place_reads(inner, out),
    }
}

/// For which places may be read again (`liveness`), the instructions `uses` can't say of
/// that read only what they name all the same: a tree that hands places over to be changed
/// (`add(change names, n)`: the name is read, and is still there after), something put
/// where an item number or a key is worked out, something shown or asked, what a question
/// found put in order. Every place they may read, and those they write whatever happens.
/// False for the rest: a question (its parts read the frame as they like), a `try`, tasks,
/// a window's description, whatever isn't the function's own to say.
fn reads(chunk: &Chunk, ins: Ins, r: &mut Vec<u32>, w: &mut Vec<u32>) -> bool {
    r.clear();
    w.clear();
    match ins {
        Ins::Eval(tree, d) => {
            w.push(d);
            chunk.exprs.get(tree as usize).is_some_and(|e| tree_reads_with(e, r, true))
        }
        Ins::Do(tree) => chunk.exprs.get(tree as usize).is_some_and(|e| tree_reads_with(e, r, true)),
        Ins::Put(p, s) => {
            r.push(s);
            chunk.places.get(p as usize).is_some_and(|p| place_reads(p, r))
        }
        Ins::Open(p) => chunk.places.get(p as usize).is_some_and(|p| place_reads(p, r)),
        Ins::Show(x) => {
            r.push(x);
            true
        }
        Ins::Ask(d, x) => {
            r.push(x);
            w.push(d);
            true
        }
        Ins::Sorted(d, by, found) => {
            r.extend([by, found]);
            w.push(d);
            true
        }
        _ => false,
    }
}

/// The name a place to put something is in (`a.b[3].c`: `a`).
fn root_of(p: &Place) -> u32 {
    match p {
        Place::Local(s) => *s,
        Place::Field(inner, _) | Place::Item(inner, _, _) | Place::Entry(inner, _) => root_of(inner),
    }
}

/// The places a tree may put something in besides its answer's: the names it hands over to
/// be changed. False for a question (which has places of its own) or a `try` (not a tree's
/// to do).
fn tree_puts(e: &Expr, out: &mut Vec<u32>) -> bool {
    match e {
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Local(_) | Expr::Take(_) | Expr::Constant(_) | Expr::Colour(_) => true,
        Expr::Call(_, a, _) | Expr::Builtin(_, a, _) => a.iter().all(|a| match a {
            Arg::Value(e) => tree_puts(e, out),
            Arg::Change(p) => {
                out.push(root_of(p));
                place_puts(p, out)
            }
        }),
        Expr::Kit(_, _, a, _) | Expr::Record(_, a) | Expr::Case(_, _, a) | Expr::List(a) => a.iter().all(|e| tree_puts(e, out)),
        Expr::Table(pairs) => pairs.iter().all(|(k, v)| tree_puts(k, out) && tree_puts(v, out)),
        Expr::Pieces(pieces) => pieces.iter().all(|p| match p {
            TextPiece::Code(e) => tree_puts(e, out),
            TextPiece::Lit(_) => true,
        }),
        Expr::Field(a, _) | Expr::Not(a) | Expr::Neg(a, ..) | Expr::Kept(a, ..) => tree_puts(a, out),
        Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) | Expr::Binary(_, a, b, _) => tree_puts(a, out) && tree_puts(b, out),
        Expr::From(_) | Expr::Try(..) => false,
    }
}

/// The same for the trees in a place's way there (an item's number, an entry's key).
fn place_puts(p: &Place, out: &mut Vec<u32>) -> bool {
    match p {
        Place::Local(_) => true,
        Place::Field(inner, _) => place_puts(inner, out),
        Place::Item(inner, e, _) | Place::Entry(inner, e) => tree_puts(e, out) && place_puts(inner, out),
    }
}

/// The places an instruction may leave something in (what it writes, the name a place it
/// puts something in belongs to, the names a tree in it hands over to be changed); false
/// for one that may write any of them. A place it takes something out of isn't counted
/// empty after: machine code leaves a plain value's bytes where they were.
fn puts(chunk: &Chunk, ins: Ins, w: &mut Vec<u32>) -> bool {
    w.clear();
    match ins {
        Ins::Small(d, _) | Ins::Number(d, _) | Ins::Truth(d, _) => w.push(d),
        Ins::Move(d, _) | Ins::Take(d, _) | Ins::Not(d, _) | Ins::Count(d, _) | Ins::Field(d, _, _) | Ins::BinaryK(_, d, _, _) | Ins::BinaryF(_, d, _, _) | Ins::Binary(_, d, _, _) | Ins::Item(d, _, _) | Ins::Held(d, _, _) | Ins::Sorted(d, _, _) => w.push(d),
        // (Changed where they are: they held something already, or the instruction stops.)
        Ins::SetField(x, _, _) | Ins::Push(x, _) | Ins::SetItem(x, _, _) => w.push(x),
        Ins::Put(p, _) | Ins::Open(p) => match chunk.places.get(p as usize) {
            Some(p) if place_puts(p, w) => w.push(root_of(p)),
            _ => return false,
        },
        Ins::Eval(tree, d) => {
            match chunk.exprs.get(tree as usize) {
                Some(e) if tree_puts(e, w) => {}
                _ => return false,
            }
            w.push(d);
        }
        Ins::Do(tree) => match chunk.exprs.get(tree as usize) {
            Some(e) if tree_puts(e, w) => {}
            _ => return false,
        },
        Ins::Clear(_) | Ins::Jump(_) | Ins::Round | Ins::Tried | Ins::Line | Ins::Show(_) | Ins::Join | Ins::RangeStart(_) | Ins::UnlessCase(..) => {}
        Ins::If(..) | Ins::Unless(..) | Ins::IfNothing(..) | Ins::IfSome(..) | Ins::IfOp(..) | Ins::UnlessOp(..) | Ins::IfOpK(..) | Ins::UnlessOpK(..) | Ins::IfOpF(..) | Ins::UnlessOpF(..) => {}
        Ins::Return(_) | Ins::ReturnNothing | Ins::Fail(_) => {}
        // (What a failure said, as it's caught.)
        Ins::Try(_, d) => w.push(d),
        Ins::RangeNext(_, slot, _) => w.push(slot),
        Ins::RangeStep(x, _) | Ins::RepeatNext(x, _) => w.push(x),
        Ins::EachNext(list, slot, _) => w.extend([slot, list + 1]),
        Ins::EntryNext(table, _) => w.extend([table + 1, table + 2, table + 3]),
        // (A loop that changes a list's items: the item out, and how the loop stands. The
        // instructions that go round it write the same places.)
        Ins::ChangeOpen(_, slot, state) => w.extend([slot, state, state + 1, state + 2]),
        Ins::ChangeNext(_) | Ins::ChangeNextIn(..) | Ins::ChangeBack | Ins::ChangeBackIn(..) | Ins::ChangeClose => {}
        Ins::Call(_, _, d) | Ins::Kit(_, _, _, _, d) | Ins::Ask(d, _) | Ins::Start(_, _, d) | Ins::Shared(_, _, d) => w.push(d),
        _ => return false,
    }
    true
}

/// Which of a frame's places may hold something as each instruction is come to: those some
/// way there has put something in since the function was called (its parameters from the
/// start). Every other place holds nothing then, as each place past the parameters does
/// when the frame is made; so a function giving back has only these to leave empty. It
/// has to be right in one direction: a place that holds something must be among them. An
/// instruction `puts` can't say of may have written any place; a place is never taken out
/// again, whatever empties it.
///
/// `also`: places machine code itself writes from an instruction on though no instruction
/// puts anything there on that way: a loop's whole numbers kept in registers (`loops`) are
/// written back as the loop is left, with "a whole number" said of each, whether or not
/// this time round got as far as giving one of the function's names its first value.
fn assigned(chunk: &Chunk, also: &[(usize, Vec<u32>)]) -> Vec<Live> {
    let n = chunk.ops.len();
    let bit = |set: &mut Live, slot: u32| {
        if slot < 256 {
            set[slot as usize / 64] |= 1 << (slot % 64);
        }
    };
    let mut at: Vec<Live> = vec![[0u64; 4]; n + 1];
    for p in 0..chunk.params {
        bit(&mut at[0], p);
    }
    // (Where a failure caught in this frame goes on: each `try`'s other way, with the
    // instructions it may come from, those between the `try` and there.)
    let tries: Vec<(usize, usize)> = chunk.ops.iter().enumerate().filter_map(|(pc, ins)| if let Ins::Try(t, _) = ins { Some((pc, *t as usize)) } else { None }).collect();
    let mut w = Vec::new();
    let mut changed = true;
    while changed {
        changed = false;
        for pc in 0..n {
            let ins = chunk.ops[pc];
            let mut out = at[pc];
            if puts(chunk, ins, &mut w) {
                w.iter().for_each(|s| bit(&mut out, *s));
            } else {
                out = ALL_LIVE;
            }
            for (_, slots) in also.iter().filter(|(top, _)| *top == pc) {
                slots.iter().for_each(|s| bit(&mut out, *s));
            }
            let mut flow = |to: usize, from: &Live, at: &mut Vec<Live>| {
                if let Some(there) = at.get_mut(to) {
                    for k in 0..4 {
                        if there[k] | from[k] != there[k] {
                            there[k] |= from[k];
                            changed = true;
                        }
                    }
                }
            };
            if !matches!(ins, Ins::Jump(_) | Ins::Return(_) | Ins::ReturnNothing | Ins::Fail(_)) {
                flow(pc + 1, &out, &mut at);
            }
            if let Some(t) = goes_to(&ins) {
                flow(t as usize, &out, &mut at);
            }
            if let Ins::Shared(which, _, _) = ins {
                match chunk.shares.get(which as usize) {
                    Some(share) => flow(share.to as usize, &out, &mut at),
                    None => flow(pc + 1, &ALL_LIVE, &mut at),
                }
            }
            for &(from, to) in &tries {
                // (A `try` whose other way isn't after it: any instruction may come there.)
                if (from < pc && pc < to) || to <= from {
                    flow(to, &out, &mut at);
                }
            }
        }
    }
    at.truncate(n);
    at
}

/// Which of a frame's places may be read again after each instruction, and as each
/// begins: followed back from every instruction's reads along every way there is to go.
/// An instruction `uses` can't say of reads every place; so does the end, and giving back
/// from a question's part (which leaves its answer in the frame). Giving back from one
/// of the program's own functions (`own`) reads its names (a `change` parameter's is put
/// back where it came from) and the answer.
fn liveness(code: &Code, chunk: &Chunk, own: bool) -> (Vec<Live>, Vec<Live>) {
    let n = chunk.ops.len();
    // (Where a failure may go in this frame: each `try`'s other way.)
    let handlers: Vec<usize> = chunk.ops.iter().filter_map(|ins| if let Ins::Try(t, _) = ins { Some(*t as usize) } else { None }).collect();
    let bit = |live: &mut Live, slot: u32, on: bool| {
        if slot != NOWHERE && slot < 256 {
            let k = slot as usize;
            if on {
                live[k / 64] |= 1 << (k % 64);
            } else {
                live[k / 64] &= !(1 << (k % 64));
            }
        }
    };
    // How a `for each change` loop stands is read from its three places whenever the loop is
    // cut short: by a failure, by the function giving back, by the program stopping where it
    // is (`run.rs`, `put_back`: the item that's out goes back into its list). No instruction
    // says so, and any of them may be where it happens: the three are read at every one.
    let mut always = [0u64; 4];
    for ins in &chunk.ops {
        let state = match *ins {
            Ins::ChangeOpen(_, _, state) => Some(state),
            Ins::ChangeNextIn(_, both, _) | Ins::ChangeBackIn(_, both) => Some(both >> 16),
            _ => None,
        };
        if let Some(state) = state {
            for k in 0..3 {
                bit(&mut always, state + k, true);
            }
        }
    }
    let (mut live_in, mut live_out) = (vec![[0u64; 4]; n], vec![[0u64; 4]; n]);
    let (mut r, mut w) = (Vec::new(), Vec::new());
    let mut changed = true;
    while changed {
        changed = false;
        for pc in (0..n).rev() {
            let ins = chunk.ops[pc];
            let mut out = [0u64; 4];
            // (Past the last instruction, whoever ran the code may read any of them: a
            // question's part leaves its answer in the frame.)
            let mut join = |to: usize| {
                let l = live_in.get(to).copied().unwrap_or(ALL_LIVE);
                for k in 0..4 {
                    out[k] |= l[k];
                }
            };
            if !matches!(ins, Ins::Jump(_) | Ins::Return(_) | Ins::ReturnNothing | Ins::Fail(_)) {
                join(pc + 1);
            }
            if let Some(t) = goes_to(&ins) {
                join(t as usize);
            }
            let mut inn = out;
            // What a failure reads: the function's names (put back where they came from, or
            // read by a `try` here), and what each `try`'s other way reads.
            let failing = |inn: &mut Live, live_in: &[Live]| {
                for s in 0..chunk.locals {
                    bit(inn, s, true);
                }
                for h in &handlers {
                    let l = live_in.get(*h).copied().unwrap_or(ALL_LIVE);
                    for k in 0..4 {
                        inn[k] |= l[k];
                    }
                }
            };
            // What a call (or one of a sub-language's words) reads: what it's handed; it
            // writes its answer, and may fail.
            let handed = match ins {
                Ins::Call(f, args, d) if own => code.chunks.get(f as usize).map(|c| (args, c.params, d)),
                Ins::Kit(_, _, many, args, d) if own => Some((args, many as u32, d)),
                _ => None,
            };
            if own && matches!(ins, Ins::Return(_) | Ins::ReturnNothing) {
                inn = [0; 4];
                for s in 0..chunk.locals {
                    bit(&mut inn, s, true);
                }
                if let Ins::Return(x) = ins {
                    bit(&mut inn, x, true);
                }
            } else if own && matches!(ins, Ins::Fail(_)) {
                inn = [0; 4];
                failing(&mut inn, &live_in);
                if let Ins::Fail(x) = ins {
                    bit(&mut inn, x, true);
                }
            } else if let Some((args, many, d)) = handed {
                bit(&mut inn, d, false);
                failing(&mut inn, &live_in);
                for a in args..args + many {
                    bit(&mut inn, a, true);
                }
            } else if uses(chunk, ins, &mut r, &mut w) || reads(chunk, ins, &mut r, &mut w) {
                w.iter().for_each(|s| bit(&mut inn, *s, false));
                r.iter().for_each(|s| bit(&mut inn, *s, true));
            } else {
                inn = ALL_LIVE;
            }
            for k in 0..4 {
                inn[k] |= always[k];
                out[k] |= always[k];
            }
            if inn != live_in[pc] || out != live_out[pc] {
                (live_in[pc], live_out[pc]) = (inn, out);
                changed = true;
            }
        }
    }
    (live_in, live_out)
}

/// The loops among a chunk's instructions (from an instruction gone back to, to the last
/// that goes back there), each with the whole numbers it keeps in registers from one round
/// to the next and which register: those it reads and writes most of the ones that may be
/// read as a round begins (a `for`'s count, end and step among them), at most `PINS`. An
/// inner loop keeps a place in the register the loop around it does, where it can. And for
/// each instruction, the loop it's innermost in.
fn loops(chunk: &Chunk, holds: &[Vec<Holds>], live_in: &[Live], sizes: &[u8]) -> (Vec<(usize, usize, Vec<(u32, usize)>)>, Vec<Option<usize>>) {
    let (n, locals) = (chunk.ops.len(), chunk.locals);
    let mut found: Vec<(usize, usize, Vec<(u32, usize)>)> = Vec::new();
    for (pc, ins) in chunk.ops.iter().enumerate() {
        if let Some(t) = goes_to(ins) {
            let t = t as usize;
            if t <= pc && t > 0 {
                match found.iter_mut().find(|l| l.0 == t) {
                    Some(l) => l.1 = l.1.max(pc),
                    None => found.push((t, pc, Vec::new())),
                }
            }
        }
    }
    // (Outer ones first, so an inner one knows what's around it.)
    found.sort_by_key(|l| (core::cmp::Reverse(l.1 - l.0), l.0));
    let whole = |slot: u32, pc: usize| {
        if slot < locals {
            chunk.kinds.get(slot as usize) == Some(&Kind::Whole)
        } else {
            holds.get(pc).and_then(|row| row.get((slot - locals) as usize)) == Some(&Holds::Whole)
        }
    };
    let (mut r, mut w) = (Vec::new(), Vec::new());
    for i in 0..found.len() {
        let (top, last) = (found[i].0, found[i].1);
        let mut uses_of: Vec<(u32, u32)> = Vec::new();
        // (Lists the loop puts something else in the place of, or may: not worth keeping.)
        let mut spoiled: Vec<u32> = Vec::new();
        let mut put = Vec::new();
        for pc in top..=last.min(n - 1) {
            let ins = chunk.ops[pc];
            // (A list of bytes read, added to or changed where it is: its address serves
            // every time round, and saves more than a whole number in a register does.)
            let own = list_used(ins).filter(|l| sizes.get(*l as usize).is_some_and(|size| *size != 0));
            let mut bump = |s: u32, weight: u32| match uses_of.iter_mut().find(|(slot, _)| *slot == s) {
                Some(u) => u.1 += weight,
                None => uses_of.push((s, weight)),
            };
            if uses(chunk, ins, &mut r, &mut w) {
                // (A step that's written out is in the code: its place isn't read.)
                match ins {
                    Ins::RangeNext(x, _, _) if step_written(chunk, pc) => r.retain(|s| *s != x + 2),
                    Ins::RangeStep(x, to) if step_written(chunk, to as usize) => r.retain(|s| *s != x + 2),
                    _ => {}
                }
                // (The loop's own going round is done every round; most else isn't.)
                let weight = if matches!(ins, Ins::RangeNext(..) | Ins::RangeStep(..) | Ins::RepeatNext(..) | Ins::EachNext(..)) { 4 } else { 1 };
                for s in r.iter().chain(w.iter()) {
                    bump(*s, weight);
                }
                spoiled.extend(w.iter().filter(|s| Some(**s) != own));
            }
            if puts(chunk, ins, &mut put) {
                spoiled.extend(put.iter().filter(|s| Some(**s) != own));
            }
            if let Some(l) = own {
                bump(LIST | l, 4);
            }
        }
        let start = live_in.get(top).copied().unwrap_or([0; 4]);
        // (The name a counting loop gives each number in turn has a register of its own all
        // the way round, though nothing reads it as a round begins: counted here so that
        // what's kept besides is no more than there are registers for.)
        let counted = match chunk.ops.get(top) {
            Some(&Ins::RangeNext(_, slot, _)) if slot < locals && chunk.kinds.get(slot as usize) == Some(&Kind::Whole) => Some(slot),
            _ => None,
        };
        uses_of.retain(|(s, _)| match listed(*s) {
            Some(l) => has(&start, l) && !spoiled.contains(&l),
            None => *s != NOWHERE && (has(&start, *s) || Some(*s) == counted) && whole(*s, top),
        });
        uses_of.sort_by_key(|(s, count)| (core::cmp::Reverse(*count), *s));
        uses_of.truncate(PINS);
        // (The loop around it, if any: the nearest one already done that holds this one.)
        let around: Option<Vec<(u32, usize)>> = (0..i).rev().find(|&j| found[j].0 <= top && found[j].1 >= last).map(|j| found[j].2.clone());
        let mut pins: Vec<(u32, usize)> = Vec::new();
        for &(s, _) in &uses_of {
            let taken = |k: usize, pins: &Vec<(u32, usize)>| pins.iter().any(|(_, r)| *r == k);
            let theirs = around.as_ref().and_then(|a| a.iter().find(|(slot, _)| *slot == s)).map(|(_, k)| *k).filter(|k| !taken(*k, &pins));
            let free = (0..KEPT).filter(|k| !taken(*k, &pins));
            let k = theirs.or_else(|| free.clone().find(|k| around.as_ref().is_none_or(|a| !a.iter().any(|(_, r)| r == k)))).or_else(|| free.clone().next());
            if let Some(k) = k {
                pins.push((s, k));
            }
        }
        found[i].2 = pins;
    }
    let mut inner: Vec<Option<usize>> = vec![None; n + 1];
    for (pc, slot) in inner.iter_mut().enumerate() {
        *slot = found.iter().enumerate().filter(|(_, l)| l.0 <= pc && pc <= l.1).min_by_key(|(_, l)| l.1 - l.0).map(|(i, _)| i);
    }
    (found, inner)
}

/// May an instruction's machine code keep what's kept in registers as it is? Not a call,
/// or giving back (which go to other code), nor the few with a way through them that
/// misses writing a place (those are made with nothing kept, and keep nothing).
fn keeps(ins: &Ins) -> bool {
    !matches!(ins, Ins::Call(..) | Ins::Return(_) | Ins::ReturnNothing | Ins::ChangeOpen(..) | Ins::ChangeNextIn(..) | Ins::ChangeBackIn(..) | Ins::EntryNext(..))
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
/// What `follow` finds for a chunk, kept for a build that watches (`run.rs`: `watched`): the
/// interpreter, running the program by itself, looks at what each working place of the frame
/// really holds as each instruction is come to, against what machine code would be made to
/// go by there. `tools/bravotest` runs its programs so, which holds `follow` to the
/// interpreter whatever the programs do.
/// With it, which places may hold something as each instruction is come to (`assigned`):
/// a place of a function's frame that holds anything must be among them, or a function
/// giving back in machine code would leave it behind.
/// And which places may be read again as each instruction is come to (`liveness`), for the
/// chunks that can have machine code: the interpreter spoils the rest (`spoil`).
#[cfg(feature = "watched")]
pub struct Believed(Option<Vec<Vec<Holds>>>, Vec<Live>, Vec<Live>);

#[cfg(feature = "watched")]
impl Believed {
    pub fn of(code: &Code, k: usize) -> Believed {
        let live = code.chunks.get(k).filter(|chunk| fits(chunk)).map_or(Vec::new(), |chunk| liveness(code, chunk, k < code.functions.len() && !chunk.part).0);
        Believed(code.chunks.get(k).and_then(|chunk| follow(code, chunk)), code.chunks.get(k).map_or(Vec::new(), |chunk| assigned(chunk, &[])), live)
    }

    /// Every place of the frame that's said not to be read again as this instruction is come
    /// to, and holds a whole number, a number or a truth, is given another one. Machine code
    /// leaves such a place's memory behind (what it last worked out for it stays in a
    /// register and is dropped): if the place were read after all, by an instruction of the
    /// interpreter's or by machine code come back into, the program would go on with a value
    /// it never had. Here it does so every time, where the checks that hold programs to what
    /// they should say and do can see it.
    pub fn spoil(&self, code: &Code, k: usize, pc: usize, frame: &mut [Value]) {
        let (Some(chunk), Some(live)) = (code.chunks.get(k), self.2.get(pc)) else { return };
        for slot in 0..chunk.slots {
            if has(live, slot) {
                continue;
            }
            match frame.get_mut(slot as usize) {
                Some(Value::Whole(n)) => *n = 0x5EAD_5EAD_0000 + slot as i64,
                Some(Value::Number(x)) => *x = -7.25e200 - slot as f64,
                Some(Value::Truth(b)) => *b = !*b,
                _ => {}
            }
        }
    }

    /// What's wrong at an instruction, if anything, in words. (A place said to hold nothing
    /// may hold something plain: machine code leaves a number where it was when it's used.)
    pub fn wrong(&self, code: &Code, k: usize, pc: usize, frame: &[Value]) -> Option<alloc::string::String> {
        let chunk = code.chunks.get(k)?;
        // (A function's own frame, made holding nothing; not an app's part's or a
        // question's, which work in a frame that was there before them.)
        if !chunk.part {
            if let Some(may) = self.1.get(pc) {
                for slot in 0..chunk.slots {
                    if !has(may, slot) && !matches!(frame.get(slot as usize), Some(Value::Nothing) | None) {
                        return Some(alloc::format!("Bravo itself went wrong here (instruction {} of chunk {}, {:?}: place {} holds something, and no way here is known to have put anything in it)", pc, k, chunk.ops.get(pc), slot));
                    }
                }
            }
        }
        let row = self.0.as_ref()?.get(pc)?;
        for (j, h) in row.iter().enumerate() {
            let slot = chunk.locals as usize + j;
            let v = frame.get(slot)?;
            let plain = matches!(v, Value::Nothing | Value::Whole(_) | Value::Number(_) | Value::Truth(_));
            let counted = matches!(v, Value::Nothing | Value::Text(_) | Value::List(_) | Value::Table(_) | Value::Record(..) | Value::Case(..) | Value::Bytes(_) | Value::Int16s(_) | Value::Int32s(_));
            let right = match h {
                Holds::Unreached => j != 0,
                Holds::Empty | Holds::Plain => plain,
                Holds::Whole => matches!(v, Value::Whole(_)),
                Holds::Number => matches!(v, Value::Number(_)),
                Holds::Truth => matches!(v, Value::Truth(_)),
                Holds::Counted => counted,
                Holds::Other => true,
            };
            if !right {
                let what = match v {
                    Value::Nothing => "nothing",
                    Value::Whole(_) => "a whole number",
                    Value::Number(_) => "a number",
                    Value::Truth(_) => "a truth",
                    Value::Colour(_) => "a colour",
                    _ => "something counted",
                };
                return Some(alloc::format!("Bravo itself went wrong here (instruction {} of chunk {}, {:?}: place {} would be taken to hold {:?} by machine code, and holds {})", pc, k, chunk.ops.get(pc), slot, h, what));
            }
        }
        None
    }
}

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
    // The `try`s each instruction is inside: where a failure there is caught, and the place
    // what it said goes. (A `try` and its `Tried` are a stretch of the instructions, one
    // inside another. `None` if they aren't found so: then nothing is known of the working
    // places where a failure is caught.)
    let catchers: Option<Vec<Vec<(u32, u32)>>> = {
        let mut open: Vec<(u32, u32)> = Vec::new();
        let mut per: Vec<Vec<(u32, u32)>> = Vec::with_capacity(n);
        let mut paired = true;
        for ins in &chunk.ops {
            per.push(open.clone());
            match ins {
                Ins::Try(t, slot) => open.push((*t, *slot)),
                Ins::Tried => paired &= open.pop().is_some(),
                _ => {}
            }
        }
        (paired && open.is_empty()).then_some(per)
    };
    while let Some(pc) = todo.pop() {
        let mut now = at[pc].clone();
        let ins = chunk.ops[pc];
        // A failure is caught from a `fail` here or in a function called from here, and
        // nowhere else: the working places are then as they stood before the instruction,
        // or (a call: what it was handed gone from its places, its answer's place made
        // ready) as they stand after it.
        let caught: &[(u32, u32)] = match &catchers {
            Some(per) if matches!(ins, Ins::Call(..) | Ins::Fail(_)) => per.get(pc).map_or(&[], |c| &c[..]),
            _ => &[],
        };
        let before = if caught.is_empty() { None } else { Some(now.clone()) };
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
                // (What kind of value the tree works out, where its shape says.)
                put!(d, reads);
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
            Ins::If(_, t) | Ins::Unless(_, t) | Ins::IfOp(_, _, _, t) | Ins::UnlessOp(_, _, _, t) | Ins::IfOpK(_, _, _, t) | Ins::UnlessOpK(_, _, _, t) | Ins::IfOpF(_, _, _, t) | Ins::UnlessOpF(_, _, _, t) | Ins::IfNothing(_, t) | Ins::IfSome(_, t) | Ins::UnlessCase(_, _, t) | Ins::ChangeNext(t) | Ins::ChangeNextIn(_, _, t) => to = Some(t),
            Ins::Round | Ins::RangeStart(_) | Ins::ChangeBack | Ins::ChangeBackIn(..) | Ins::ChangeClose | Ins::Tried | Ins::Join | Ins::ColumnOpen | Ins::ColumnClose(_) | Ins::Space | Ins::Native(_) => {}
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
            Ins::ChangeOpen(p, slot, state) => {
                if let Some(p) = chunk.places.get(p as usize) {
                    taken_in_place(p, &mut emptied);
                }
                emptied.iter().for_each(|s| put!(*s, Holds::Empty));
                put!(slot, Holds::Other);
                // (How the loop stands: two counts and a truth, from here on.)
                put!(state, Holds::Whole);
                put!(state + 1, Holds::Truth);
                put!(state + 2, Holds::Whole);
            }
            Ins::Held(d, ..) => put!(d, reads),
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
                // (A call's answer is of the kind the function's type says, whoever
                // carries the call out. Something started gives its answer later.)
                let gives = match (ins, code.chunks.get(f as usize)) {
                    (Ins::Call(..), Some(callee)) => callee.gives.map_or(Holds::Empty, Holds::of),
                    _ => Holds::Other,
                };
                put!(d, gives);
            }
            Ins::Return(_) | Ins::ReturnNothing | Ins::Fail(_) => next = false,
            Ins::Try(t, slot) => {
                // (Where a failure is caught: what's held there comes from the `fail`s and
                // the calls inside the `try`, below. Unless the `try`s weren't found as
                // stretches: then nothing is known there.)
                if catchers.is_none() {
                    aside = Some((t, vec![Holds::Other; working]));
                }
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
            Ins::CanvasOpen(..) | Ins::CanvasClose(..) | Ins::CanvasHeld(..) | Ins::Typed(..) | Ins::Line => {}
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
        if let Some(before) = &before {
            for &(t, slot) in caught {
                for state in [&before[..], &now[..]] {
                    let mut there = state.to_vec();
                    if slot >= locals {
                        if let Some(h) = there.get_mut((slot - locals) as usize) {
                            *h = Holds::Other;
                        }
                    }
                    reach(t as usize, &there, &mut todo);
                }
            }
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

/// What machine code is made by, of every chunk of a program, as numbers: for holding the
/// compiler in Bravo to this one (`bravotest compiler`; `flows_of` in
/// `src/parts/compiler.bravo` has the same and says what they are).
#[allow(dead_code)]
pub fn flows(code: &Code) -> Vec<i64> {
    let mut out = Vec::new();
    for (k, chunk) in code.chunks.iter().enumerate() {
        let Some(holds) = (if fits(chunk) { follow(code, chunk) } else { None }) else {
            out.push(0);
            continue;
        };
        let (live_in, live_out) = liveness(code, chunk, k < code.functions.len() && !chunk.part);
        let sizes = list_sizes(chunk);
        let (found, inner) = loops(chunk, &holds, &live_in, &sizes);
        let kept: Vec<(usize, Vec<u32>)> = found.iter().map(|(top, _, pins)| (*top, pins.iter().map(|p| p.0).filter(|slot| listed(*slot).is_none()).collect())).collect();
        let filled = assigned(chunk, &kept);
        out.extend([chunk.ops.len() as i64, chunk.slots as i64]);
        for part in 0..chunk.slots.div_ceil(64) as usize {
            let left = chunk.slots as usize - part * 64;
            let of = if left < 64 { (1u64 << left) - 1 } else { u64::MAX };
            for pc in 0..chunk.ops.len() {
                out.extend([live_in[pc][part] & of, live_out[pc][part] & of, filled[pc][part] & of].map(|w| w as i64));
            }
        }
        out.extend(holds.iter().flatten().map(|h| *h as i64));
        out.extend(sizes.iter().map(|s| *s as i64));
        out.push(found.len() as i64);
        for (top, last, pins) in &found {
            out.extend([*top as i64, *last as i64, pins.len() as i64]);
            out.extend(pins.iter().map(|(slot, r)| *slot as i64 * 8 + *r as i64));
        }
        out.extend(inner.iter().map(|l| l.map_or(0, |i| i as i64 + 1)));
    }
    out
}

/// Where `Maker::out_of` reads a list or a record out of: a field of the record in a place, or
/// one of the program's own values.
#[derive(Clone, Copy)]
enum Whence {
    Field(u32, u32),
    Constant(u32),
}

struct Maker<'a, A: Asm> {
    a: &'a mut A,
    lay: Layout,
    code: &'a Code,
    chunk: &'a Chunk,
    /// Which of the program's chunks it is.
    index: usize,
    /// Where each chunk's machine code is gone into by a call, and which of them can be.
    entries: &'a [Label],
    callable: &'a [bool],
    /// What each working place holds as each instruction is come to.
    holds: Vec<Vec<Holds>>,
    /// The instruction being made.
    pc: usize,
    /// Where each instruction's machine code begins, and where "back to the interpreter at
    /// this instruction" is for each that might need it.
    at: Vec<Label>,
    out: Vec<Option<Label>>,
    /// Whole numbers kept in registers from one instruction to the next (`FIRST_KEPT` on):
    /// for each register, the place it's the value of, and whether that place's memory is
    /// behind it (written in the register only). Nothing is kept where code may be come to
    /// from elsewhere, so the interpreter, and every jump, find everything in memory.
    kept: [Option<(u32, bool)>; KEPT],
    /// Whether this instruction may keep what it works out in a register.
    keeping: bool,
    /// The places that were only in a register as this instruction began, and which: what
    /// its way back to the interpreter writes to memory first (`stubs`, for each).
    snap: Vec<(u32, usize)>,
    stubs: Vec<Vec<(u32, usize)>>,
    /// The record (one of the function's names) whose fields' address is in `FIELDS_REG`,
    /// and whether it's known to be held only here.
    fields_of: Option<(u32, bool)>,
    /// Which working places may be read again after each instruction, and as it begins.
    live_out: Vec<Live>,
    live_in: Vec<Live>,
    /// Which places may hold something as each instruction is come to (`assigned`).
    assigned: Vec<Live>,
    /// Where an instruction may be come to other than from the one before it.
    aimed: Vec<bool>,
    /// For each instruction that's gone to: the places it expects kept, in which register,
    /// and whether memory may be behind (a loop's own values, kept from one round to the
    /// next). Every way there puts them so.
    expect: Vec<Vec<(u32, usize, bool)>>,
    /// For each instruction, the places the loop it's in keeps, and in which registers.
    home: Vec<Vec<(u32, usize)>>,
    /// Jumps that have to put registers right on their way, made after the rest: where,
    /// what was kept as the jump was made, and the instruction it goes to.
    tramps: Vec<(Label, [Option<(u32, bool)>; KEPT], u32)>,
    /// The ways of giving back made so far: what's given back, the places let go of, the
    /// instruction (whose way back to the interpreter they share), and where the code is.
    /// A `return` like one of them goes there.
    gave: Vec<(Option<u32>, Vec<u32>, Vec<u32>, bool, Label)>,
    /// The pieces every function shares.
    shared: Shared,
    /// For each of the function's trees, which of the program's texts is the first it has written
    /// out in it (`texts_of`).
    texts: Vec<u32>,
    /// How many of the instructions after this one its machine code has done too.
    skip: usize,
    /// Kept registers this instruction reads straight from (`src`): none of them may be
    /// given to anything else until it's done.
    busy: Vec<usize>,
    /// For each of the function's names, how many bytes an item of it takes if it's a list
    /// of numbers of a size wherever it's read or changed (`list_sizes`): the lists whose
    /// address may be kept in a register.
    sizes: Vec<u8>,
    /// The list this instruction's code changes where it is, keeping the register that
    /// says where it's held right itself (`settle` leaves that one alone).
    own_list: Option<u32>,
    /// What's to be made the program's own before an instruction can change it: where its
    /// code goes for that, the instruction, and where it goes on.
    owned: Vec<(Label, usize, Label)>,
    /// The rounds of loops so far: where each goes when there are none left, where it goes on
    /// when there are more after all, and its way back to the interpreter when there aren't.
    rounds: Vec<(Label, Label, Label)>,
}

impl<A: Asm> Maker<'_, A> {
    // ---- whole numbers kept in registers ----

    fn kept_of(&self, slot: u32) -> Option<usize> {
        self.kept.iter().position(|e| e.is_some_and(|(s, _)| s == slot))
    }

    /// A kept place's memory brought up to date, if it's behind (it stays kept).
    fn write_back(&mut self, k: usize) {
        if let Some((slot, true)) = self.kept[k] {
            self.a.store_whole(At::Place(slot), self.lay.whole, FIRST_KEPT + k as u8);
            self.kept[k] = Some((slot, false));
        }
    }

    /// Before going where something else may read the frame: each place only in a
    /// register written to memory, if it may be read there (one of the function's names,
    /// or a working place in `live`); one that won't be is simply let go of.
    fn flush(&mut self, live: Live) {
        for k in 0..KEPT {
            if let Some((slot, true)) = self.kept[k] {
                if has(&live, slot) {
                    self.write_back(k);
                } else {
                    self.kept[k] = None;
                }
            }
        }
    }

    /// What a jump to an instruction has to do on its way, from what's kept as it's made:
    /// registers whose places are written to memory (ahead of it, and read there, and not
    /// expected kept ahead), registers moved to others, and places loaded from memory.
    fn plan(&self, kept: &[Option<(u32, bool)>; KEPT], target: usize) -> (Vec<usize>, Vec<(u8, u8)>, Vec<(u32, usize)>) {
        let want: &[(u32, usize, bool)] = self.expect.get(target).map_or(&[], |w| &w[..]);
        let live = self.live_in.get(target).copied().unwrap_or(ALL_LIVE);
        let mut stores = Vec::new();
        for (j, e) in kept.iter().enumerate() {
            if let Some((slot, true)) = *e {
                if has(&live, slot) && !want.iter().any(|(s, _, behind)| *s == slot && *behind) {
                    stores.push(j);
                }
            }
        }
        let (mut moves, mut loads) = (Vec::new(), Vec::new());
        for &(slot, k, _) in want {
            match kept.iter().position(|e| e.is_some_and(|(s, _)| s == slot)) {
                Some(j) if j == k => {}
                Some(j) => moves.push((FIRST_KEPT + j as u8, FIRST_KEPT + k as u8)),
                None => loads.push((slot, k)),
            }
        }
        (stores, moves, loads)
    }

    fn planned(&self, target: usize) -> bool {
        let (stores, moves, loads) = self.plan(&self.kept, target);
        stores.is_empty() && moves.is_empty() && loads.is_empty()
    }

    /// A plan carried out. The moves are made as if all at once: a register is read before
    /// it's written over, and a ring of them is broken through register 3.
    fn carry_out(&mut self, kept: &[Option<(u32, bool)>; KEPT], target: usize) {
        let (stores, mut moves, loads) = self.plan(kept, target);
        for j in stores {
            if let Some((slot, _)) = kept[j] {
                self.a.store_whole(At::Place(slot), self.lay.whole, FIRST_KEPT + j as u8);
            }
        }
        while !moves.is_empty() {
            match moves.iter().position(|(_, to)| !moves.iter().any(|(from, _)| from == to)) {
                Some(i) => {
                    let (from, to) = moves.remove(i);
                    self.a.mov(to, from);
                }
                None => {
                    let (_, to) = moves[0];
                    self.a.mov(3, to);
                    for m in moves.iter_mut() {
                        if m.0 == to {
                            m.0 = 3;
                        }
                    }
                }
            }
        }
        for (slot, k) in loads {
            self.fill(k, slot);
        }
    }

    /// A kept register given what it's to hold, from memory: a place's whole number, or
    /// where a list is held (`derive`). Register 2 is used.
    fn fill(&mut self, k: usize, slot: u32) {
        match listed(slot) {
            Some(l) => self.derive(FIRST_KEPT + k as u8, l),
            None => self.a.load(FIRST_KEPT + k as u8, slot, HELD),
        }
    }

    /// Where the list of bytes in one of the function's names is held, into a register: the
    /// address its place holds if the place holds a list of numbers of the size its type
    /// says, and `NOUGHT`'s if it holds anything else (nothing yet, a list of values, which
    /// an empty list written out is until something is added). Whatever reads through the
    /// register then finds no items and no room, and nobody's list, and goes to the
    /// interpreter as it does for anything out of the ordinary. Register 2 is used.
    fn derive(&mut self, reg: u8, l: u32) {
        let size = self.sizes.get(l as usize).copied().unwrap_or(1);
        let fine = self.a.label();
        self.a.load_byte(2, l, 0);
        self.a.load(reg, l, HELD);
        self.a.if_cmp_k(Cond::Eq, 2, self.packed(size) as i64, fine);
        self.a.ctx_load(reg, CTX_NOUGHT);
        self.a.bind(fine);
    }

    /// The register that says where the list this instruction reads or changes is held, if
    /// there's one: the one that's kept, or one given it now where the list is one whose
    /// address may be kept and is read again soon. (Before anything is put in register 2.)
    fn list_reg(&mut self, l: u32) -> Option<u8> {
        let size = self.sizes.get(l as usize).copied().unwrap_or(0);
        if size == 0 || size != self.on_bytes(self.pc) {
            return None;
        }
        if let Some(k) = self.kept_of(LIST | l) {
            self.busy.push(k);
            return Some(FIRST_KEPT + k as u8);
        }
        if !self.keeping || !self.list_soon(l) {
            return None;
        }
        let home = self.home_of(LIST | l).filter(|k| self.kept[*k].is_none() && !self.snap.iter().any(|(_, r)| r == k) && !self.busy.contains(k));
        let k = home.or_else(|| self.free_reg(0))?;
        self.derive(FIRST_KEPT + k as u8, l);
        self.kept[k] = Some((LIST | l, false));
        self.busy.push(k);
        Some(FIRST_KEPT + k as u8)
    }

    /// Is a list of bytes read or changed again by one of the next few instructions (or
    /// kept by the loop this one is in)? Only then is its address worth a register.
    fn list_soon(&self, l: u32) -> bool {
        if self.home_of(LIST | l).is_some() {
            return true;
        }
        let (mut r, mut w) = (Vec::new(), Vec::new());
        for q in self.pc + 1..(self.pc + 12).min(self.chunk.ops.len()) {
            let ins = self.chunk.ops[q];
            if self.aimed.get(q) != Some(&false) || !keeps(&ins) || !uses(self.chunk, ins, &mut r, &mut w) {
                return false;
            }
            match ins {
                _ if list_used(ins) == Some(l) => return self.on_bytes(q) != 0,
                Ins::Jump(_) => return false,
                _ if w.contains(&l) => return false,
                _ => {}
            }
        }
        false
    }

    /// After an instruction's code: where a list is held is no longer known if the
    /// instruction may have put something else in its place, or taken it out (anything
    /// `uses` and `puts` can't say of may have), unless its code is of the kind that keeps
    /// the register right itself (`own_list`).
    fn settle(&mut self, q: usize) {
        if !self.kept.iter().any(|e| e.is_some_and(|(slot, _)| listed(slot).is_some())) {
            return;
        }
        let ins = self.chunk.ops[q];
        let (mut r, mut w, mut put) = (Vec::new(), Vec::new(), Vec::new());
        let known = uses(self.chunk, ins, &mut r, &mut w) && puts(self.chunk, ins, &mut put);
        for k in 0..KEPT {
            if let Some(l) = self.kept[k].and_then(|(slot, _)| listed(slot)) {
                if Some(l) != self.own_list && (!known || w.contains(&l) || put.contains(&l)) {
                    self.kept[k] = None;
                }
            }
        }
    }

    /// Where a branch to an instruction goes: the instruction itself, if nothing has to be
    /// put right first; or a way there that does, made after the rest (so the way that
    /// doesn't branch keeps everything as it is).
    fn to(&mut self, target: u32) -> Label {
        if self.planned(target as usize) {
            return self.at[target as usize];
        }
        let l = self.a.label();
        self.tramps.push((l, self.kept, target));
        l
    }

    /// Go to an instruction, putting registers right on the way.
    fn go(&mut self, target: u32) {
        let kept = self.kept;
        self.carry_out(&kept, target as usize);
        self.a.jump(self.at[target as usize]);
    }

    /// What's kept where an instruction that's gone to begins: what it expects.
    fn expected(&mut self, pc: usize) {
        self.kept = [None; KEPT];
        for &(slot, k, behind) in &self.expect[pc] {
            self.kept[k] = Some((slot, behind));
        }
        self.fields_of = None;
    }

    /// The register the loop this instruction is in keeps a place in, if it does.
    fn home_of(&self, slot: u32) -> Option<usize> {
        self.home.get(self.pc).and_then(|h| h.iter().find(|(s, _)| *s == slot)).map(|(_, k)| *k)
    }

    /// Nothing kept any more.
    fn forget(&mut self) {
        self.kept = [None; KEPT];
        self.fields_of = None;
    }

    /// A register to keep something in, the cheapest to give up first: a free one (one the
    /// loop doesn't keep its own values in, before one it does); one whose place's memory is
    /// up to date and that the loop doesn't keep that place in (a whole number's before a
    /// list's, which takes more to find again). With `hard` 1: also one written back first,
    /// if it isn't where its loop keeps it. With 2: any, a whole number the loop keeps before
    /// a list it keeps. Never one this instruction's way back to the interpreter will write
    /// from, or one it reads straight from.
    fn free_reg(&mut self, hard: u8) -> Option<usize> {
        let mine = |m: &Self, k: usize| m.snap.iter().any(|(_, r)| *r == k) || m.busy.contains(&k);
        let homes: Vec<(u32, usize)> = self.home.get(self.pc).cloned().unwrap_or_default();
        let home = |k: usize| homes.iter().any(|(_, r)| *r == k);
        let at_home = |m: &Self, k: usize| m.kept[k].is_some_and(|(slot, _)| homes.iter().any(|(s, r)| *r == k && *s == slot));
        if let Some(k) = (0..KEPT).find(|k| self.kept[*k].is_none() && !mine(self, *k) && !home(*k)) {
            return Some(k);
        }
        if let Some(k) = (0..KEPT).find(|k| self.kept[*k].is_none() && !mine(self, *k)) {
            return Some(k);
        }
        let clean = |m: &Self, k: usize, list: bool| m.kept[k].is_some_and(|(slot, dirty)| !dirty && listed(slot).is_some() == list) && !mine(m, k);
        if let Some(k) = (0..KEPT).find(|k| clean(self, *k, false) && !at_home(self, *k)).or_else(|| (0..KEPT).find(|k| clean(self, *k, true) && !at_home(self, *k))) {
            self.kept[k] = None;
            return Some(k);
        }
        if hard >= 1 {
            if let Some(k) = (0..KEPT).find(|k| !mine(self, *k) && !at_home(self, *k)) {
                self.write_back(k);
                self.kept[k] = None;
                return Some(k);
            }
        }
        if hard >= 2 {
            let whole = |m: &Self, k: usize| m.kept[k].is_none_or(|(slot, _)| listed(slot).is_none());
            if let Some(k) = (0..KEPT).find(|k| !mine(self, *k) && whole(self, *k)).or_else(|| (0..KEPT).find(|k| !mine(self, *k))) {
                self.write_back(k);
                self.kept[k] = None;
                return Some(k);
            }
        }
        None
    }

    /// A register that keeps a place nothing reads after this instruction (one of the
    /// places it reads, most often): free for what the instruction works out, once nothing
    /// more of its code can go back to the interpreter.
    fn dead_reg(&self, but: u32) -> Option<usize> {
        let live = self.live_out.get(self.pc).copied().unwrap_or(ALL_LIVE);
        (0..KEPT).find(|k| self.kept[*k].is_some_and(|(slot, _)| slot != but && listed(slot).is_none() && !has(&live, slot)))
    }

    /// Is a place read by one of the next few instructions, before anything that has
    /// everything written to memory (a call, giving back, a place come to from elsewhere)?
    /// Only then is it worth keeping in a register.
    fn read_soon(&self, slot: u32) -> bool {
        if self.home_of(slot).is_some() {
            return true;
        }
        let (mut r, mut w) = (Vec::new(), Vec::new());
        for q in self.pc + 1..(self.pc + 12).min(self.chunk.ops.len()) {
            let ins = self.chunk.ops[q];
            if self.aimed.get(q) != Some(&false) || !keeps(&ins) || !uses(self.chunk, ins, &mut r, &mut w) {
                return false;
            }
            if r.contains(&slot) {
                return true;
            }
            if w.contains(&slot) || matches!(ins, Ins::Jump(_)) {
                return false;
            }
        }
        false
    }

    /// A place written: what's kept of it goes, and so does its record's fields' address.
    fn release(&mut self, slot: u32) {
        if let Some(k) = self.kept_of(slot) {
            self.kept[k] = None;
        }
        if let Some(k) = self.kept_of(LIST | slot) {
            self.kept[k] = None;
        }
        if self.fields_of.is_some_and(|(s, _)| s == slot) {
            self.fields_of = None;
        }
    }

    /// Eight bytes of a place into a register: from the register it's kept in (or, for the
    /// first eight, what a whole number's are), or from memory. One of the function's
    /// whole-number names read from memory is kept as it is, for the next time.
    fn ld(&mut self, r: u8, slot: u32, at: u32) {
        if let Some(k) = self.kept_of(slot) {
            match at {
                HELD => return self.a.mov(r, FIRST_KEPT + k as u8),
                0 => return self.a.number(r, self.lay.whole as i64),
                _ => self.write_back(k),
            }
        }
        self.a.load(r, slot, at);
        if self.keeping && at == HELD && r < FIRST_KEPT && slot < self.chunk.locals && self.chunk.kinds.get(slot as usize) == Some(&Kind::Whole) && self.read_soon(slot) {
            let home = self.home_of(slot).filter(|k| self.kept[*k].is_none() && !self.snap.iter().any(|(_, r)| r == k) && !self.busy.contains(k));
            if let Some(k) = home.or_else(|| self.free_reg(0)) {
                self.a.mov(FIRST_KEPT + k as u8, r);
                self.kept[k] = Some((slot, false));
            }
        }
    }

    /// The register a whole number is in, to read it from: the one it's kept in, or `r`
    /// (one of 0 to 3) with it loaded there.
    fn src(&mut self, slot: u32, r: u8) -> u8 {
        if let Some(k) = self.kept_of(slot) {
            self.busy.push(k);
            return FIRST_KEPT + k as u8;
        }
        self.ld(r, slot, HELD);
        // (Loading it may have kept it: that register's busy too, though `r` is read.)
        if let Some(k) = self.kept_of(slot) {
            self.busy.push(k);
        }
        r
    }

    fn ld_byte(&mut self, r: u8, slot: u32, at: u32) {
        if let Some(k) = self.kept_of(slot) {
            if at == 0 {
                return self.a.number(r, self.lay.whole as i64);
            }
            self.write_back(k);
        }
        self.a.load_byte(r, slot, at);
    }

    fn ld_n(&mut self, f: u8, slot: u32) {
        if let Some(k) = self.kept_of(slot) {
            self.write_back(k);
        }
        self.a.load_n(f, slot);
    }

    fn st(&mut self, slot: u32, at: u32, r: u8) {
        self.release(slot);
        self.a.store(slot, at, r);
    }

    fn st_byte(&mut self, slot: u32, at: u32, r: u8) {
        self.release(slot);
        self.a.store_byte(slot, at, r);
    }

    fn st_kind(&mut self, slot: u32, kind: u8) {
        self.release(slot);
        self.a.store_kind(slot, kind);
    }

    fn st_n(&mut self, slot: u32, f: u8) {
        self.release(slot);
        self.a.store_n(slot, f);
    }

    /// The record in a place, into register 0 (`mine`: to `out` unless it's held only here):
    /// its fields are in the same piece of memory, each where `field` says.
    fn row(&mut self, slot: u32, mine: Option<Label>) {
        self.ld(0, slot, HELD);
        if let Some(out) = mine {
            // (Held once, and not shown to other cores: the count is exactly one.)
            self.a.load_at(2, 0, 0);
            self.a.if_cmp_k(Cond::Ne, 2, 1, out);
        }
    }

    /// Where a field is, from where its record is.
    fn field(&self, k: u32) -> u32 {
        self.lay.fields + k * VALUE
    }

    /// Where a record is, by the place it's in (`mine`: to `out` unless it's held only
    /// here): the register its address is in. For one of the function's names, that's
    /// `FIELDS_REG`, where it's kept from one instruction to the next, and whether it's held
    /// only here is remembered once found (until anything gets one more holder); else 0.
    fn fields_at(&mut self, slot: u32, mine: Option<Label>) -> u8 {
        if slot >= self.chunk.locals {
            self.row(slot, mine);
            return 0;
        }
        if let Some((s, alone)) = self.fields_of {
            if s == slot && (alone || mine.is_none()) {
                return FIELDS_REG;
            }
        }
        let alone = mine.is_some() || self.fields_of.is_some_and(|(s, alone)| s == slot && alone);
        self.row(slot, mine);
        self.a.mov(FIELDS_REG, 0);
        self.fields_of = Some((slot, alone));
        FIELDS_REG
    }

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
        if !kind.plain() {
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
    /// (On the way, what was only in a register as the instruction began is written to
    /// memory: the interpreter carries the instruction out from there.)
    fn out(&mut self, pc: usize) -> Label {
        match self.out[pc] {
            Some(l) => l,
            None => {
                let l = self.a.label();
                self.out[pc] = Some(l);
                self.stubs[pc] = self.snap.clone();
                l
            }
        }
    }

    /// The kept register a whole number worked out for a place can be written straight
    /// into, with what's kept updated (the place kept there, ahead of memory); `None`: into
    /// a working register and `put_whole`. `early`: a way back to the interpreter may
    /// still be taken after it's written, so not the register that way writes the place
    /// from.
    fn dest(&mut self, slot: u32, early: bool) -> Option<u8> {
        if !self.keeping || !self.read_soon(slot) {
            return None;
        }
        let own = self.kept_of(slot);
        if early && own.is_some_and(|k| self.snap.iter().any(|(_, r)| *r == k)) {
            return None;
        }
        self.release(slot);
        let k = match own {
            Some(k) => Some(k),
            None => match self.home_of(slot).filter(|k| !self.snap.iter().any(|(_, r)| r == k) && !self.busy.contains(k)) {
                Some(k) => {
                    self.write_back(k);
                    self.kept[k] = None;
                    Some(k)
                }
                None => self.free_reg(1),
            },
        };
        let k = k?;
        self.kept[k] = Some((slot, true));
        Some(FIRST_KEPT + k as u8)
    }

    /// The same for a whole number that's written by the very last thing the instruction's
    /// code does, from nothing kept (a byte read from where it lies): the register of a
    /// place nothing reads after this instruction will do too, even one the instruction
    /// read from.
    fn dest_last(&mut self, slot: u32) -> Option<u8> {
        if let Some(r) = self.dest(slot, false) {
            return Some(r);
        }
        if !self.keeping || !self.read_soon(slot) {
            return None;
        }
        let k = self.dead_reg(slot)?;
        self.release(slot);
        self.kept[k] = Some((slot, true));
        Some(FIRST_KEPT + k as u8)
    }

    /// A whole number into a place: kept in a register where there's one (memory is
    /// written later, where something else may read it), or what it holds and that it's
    /// a whole number written to memory. Done last in an instruction, after anything that
    /// may go back to the interpreter.
    fn put_whole(&mut self, slot: u32, r: u8) {
        // (The register it's in already, which nothing after this in the instruction reads;
        // or the one its loop keeps it in, written back first if that's taken; or another.)
        let own = self.kept_of(slot);
        self.release(slot);
        let k = if self.keeping && self.read_soon(slot) {
            let home = self.home_of(slot).filter(|k| !self.snap.iter().any(|(_, r)| r == k) && (!self.busy.contains(k) || self.kept[*k].is_some_and(|(s, _)| s == slot)));
            match (own, home) {
                (Some(k), _) => Some(k),
                (None, Some(k)) => {
                    self.write_back(k);
                    self.kept[k] = None;
                    Some(k)
                }
                _ => self.dead_reg(slot).or_else(|| self.free_reg(2)),
            }
        } else {
            None
        };
        match k {
            Some(k) => {
                self.a.mov(FIRST_KEPT + k as u8, r);
                self.kept[k] = Some((slot, true));
            }
            None => {
                self.a.store_whole(At::Place(slot), self.lay.whole, r);
            }
        }
    }

    fn put_truth(&mut self, slot: u32, r: u8) {
        self.st_byte(slot, TRUTH, r);
        self.st_kind(slot, self.lay.truth);
    }

    fn put_number(&mut self, slot: u32, f: u8) {
        self.st_n(slot, f);
        self.st_kind(slot, self.lay.number);
    }

    /// Sixteen bytes from one place to another.
    fn copy(&mut self, to: u32, from: u32) {
        self.copy_from(to, At::Place(from));
    }

    /// The same from wherever it is.
    fn copy_from(&mut self, to: u32, from: At) {
        if let At::Place(slot) = from {
            if let Some(k) = self.kept_of(slot) {
                self.release(to);
                return self.a.store_whole(At::Place(to), self.lay.whole, FIRST_KEPT + k as u8);
            }
        }
        self.release(to);
        self.a.copy16(At::Place(to), from);
    }

    /// And from a place to wherever it's to go.
    fn copy_to(&mut self, to: At, from: u32) {
        match self.kept_of(from) {
            Some(k) => self.a.store_whole(to, self.lay.whole, FIRST_KEPT + k as u8),
            None => self.a.copy16(to, At::Place(from)),
        }
    }

    /// Where a list's (or a record's) items are, into register 0, from the list in a
    /// place; how many there are into register 2 if wanted. `mine`: to `out` unless this
    /// is its only holder (so it may be written to where it is). Register 1 is left alone;
    /// 2 and 3 are used.
    fn items(&mut self, slot: u32, count: bool, mine: Option<Label>) {
        self.ld(0, slot, HELD);
        if let Some(out) = mine {
            // (Held once, and not shown to other cores: the count is exactly one.)
            self.a.load_at(2, 0, 0);
            self.a.if_cmp_k(Cond::Ne, 2, 1, out);
        }
        if count {
            self.a.load_at(2, 0, self.lay.len);
        }
        self.a.load_at(0, 0, self.lay.items);
    }

    /// To `out` unless a place holds a list of values (not a list of bytes, which is held
    /// another way); and unless it holds a list of bytes. Registers 2 and 3 are used.
    fn a_list(&mut self, slot: u32, out: Label) {
        self.ld_byte(2, slot, 0);
        self.a.if_cmp_k(Cond::Ne, 2, self.lay.list as i64, out);
    }

    /// Unless it holds a list of numbers of `size` bytes each. Registers 2 and 3 are used.
    fn a_bytes(&mut self, slot: u32, size: u8, out: Label) {
        self.ld_byte(2, slot, 0);
        self.a.if_cmp_k(Cond::Ne, 2, self.packed(size) as i64, out);
    }

    /// The byte that says a place holds a list of numbers of so many bytes each.
    fn packed(&self, size: u8) -> u8 {
        match size {
            1 => self.lay.bytes,
            2 => self.lay.int16,
            _ => self.lay.int32,
        }
    }

    /// How many bytes each item of the list this instruction reads or changes takes, if
    /// it's a list of numbers of a size, by its type (0: a list of values).
    fn on_bytes(&self, pc: usize) -> u8 {
        self.chunk.bytes.get(pc).copied().unwrap_or(0)
    }

    /// Unless the whole number in register `v` fits an item of `size` bytes (from 0 to 255,
    /// or a 16- or 32-bit number), to `out`. Register 2 is used.
    fn fits_size(&mut self, v: u8, size: u8, out: Label) {
        if size == 1 {
            self.a.number(2, 256);
            self.a.if_below(v, 2, false, out);
            return;
        }
        let (least, most) = if size == 2 { (i16::MIN as i64, i16::MAX as i64) } else { (i32::MIN as i64, i32::MAX as i64) };
        self.a.number(2, least);
        self.a.if_cmp(Cond::Lt, v, 2, out);
        self.a.number(2, most);
        self.a.if_cmp(Cond::Gt, v, 2, out);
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
            // Something compared with a text written out, or two things that aren't numbers
            // compared: Rust's own comparison, asked straight (`ask_straight`).
            _ if kd == Truth && self.straight_of(op, x, y, whole).is_some() => {
                let what = self.straight_of(op, x, y, whole).unwrap_or(0);
                let out = self.out(pc);
                self.ask_straight(what, op, x, y, whole, out);
                self.put_truth(d, 0);
            }
            // A number read out of a list of bytes (`unsigned`, `unsigned_big`, `signed`,
            // `signed_big`): so many bytes at a place, which have to be there, in one
            // instruction (two with the highest byte first: turned end for end, and moved
            // down; with a sign, moved up to the top and down again, the sign coming in).
            // Anything else (not a list of bytes after all, bytes that aren't there) is the
            // interpreter's.
            _ if op.read().is_some() && self.on_bytes(pc) == 1 && kd == Whole && x < self.chunk.locals && ky.is_none_or(|k| k == Whole) => {
                let (size, big) = op.read().unwrap_or((1, false));
                let out = self.out(pc);
                let held = match self.list_reg(x) {
                    Some(held) => held,
                    None => {
                        self.a_bytes(x, 1, out);
                        self.ld(0, x, HELD);
                        0
                    }
                };
                match y {
                    Some(y) => {
                        let i = self.src(y, 1);
                        self.a.less_one(1, i);
                    }
                    None => self.a.number(1, whole.wrapping_sub(1)),
                }
                // (The first of them is there, and so is the last: both below how many
                // there are, which a place before the first isn't either.)
                self.a.load_at(2, held, self.lay.b_len);
                self.a.if_below(1, 2, false, out);
                if size > 1 {
                    self.a.sum_k(false, 3, 1, size as i64 - 1, out);
                    self.a.if_below(3, 2, false, out);
                }
                self.a.load_at(0, held, self.lay.b_items);
                self.a.step_bytes(0, 1);
                let to = self.dest_last(d);
                let t = to.unwrap_or(3);
                match size {
                    1 => self.a.load_byte_at(t, 0, 0),
                    8 => self.a.load_at(t, 0, 0),
                    _ => self.a.load_wide(t, 0, 0, size),
                }
                let (sign, up) = (op.read_signed(), 64 - 8 * size as u32);
                if big {
                    self.a.reverse(t, t);
                    if size < 8 && sign {
                        self.a.shift_k(false, t, t, up);
                    } else if size < 8 {
                        self.a.shift_k_u(t, t, up);
                    }
                } else if sign {
                    self.a.shift_k(true, t, t, up);
                    self.a.shift_k(false, t, t, up);
                }
                if to.is_none() {
                    self.put_whole(d, 3);
                }
            }
            Op::AddW | Op::SubW | Op::MulW if kd == Whole && kx == Whole && ky.is_none_or(|k| k == Whole) => {
                let out = self.out(pc);
                let a = self.src(x, 0);
                let s = match op {
                    Op::AddW => Sum::Add,
                    Op::SubW => Sum::Sub,
                    _ => Sum::Mul,
                };
                let b = match y {
                    Some(y) => Some(self.src(y, 1)),
                    None if s == Sum::Mul => {
                        self.a.number(1, whole);
                        Some(1)
                    }
                    None => None,
                };
                let to = self.dest(d, true);
                let r = to.unwrap_or(0);
                match b {
                    Some(b) => self.a.sum3(s, r, a, b, out),
                    None => self.a.sum_k(s == Sum::Sub, r, a, whole, out),
                }
                if to.is_none() {
                    self.put_whole(d, 0);
                }
            }
            // Bits with how many written out, and dividing by a power of two (rounding down,
            // as moving right does; what's left over is the lowest bits): one instruction,
            // straight into where the answer goes, nothing to check.
            Op::ShlW | Op::ShrW | Op::LowW | Op::DivW | Op::ModW | Op::AndW | Op::OrW | Op::XorW
                if y.is_none()
                    && kd == Whole
                    && kx == Whole
                    && match op {
                        Op::ShlW | Op::ShrW => (0..64).contains(&whole),
                        Op::LowW => (0..=64).contains(&whole),
                        Op::DivW | Op::ModW => whole > 0 && whole & (whole - 1) == 0,
                        _ => true,
                    } =>
            {
                let a = self.src(x, 0);
                let to = self.dest(d, false);
                let t = to.unwrap_or(0);
                let log = whole.trailing_zeros();
                match op {
                    Op::ShlW => self.a.shift_k(true, t, a, whole as u32),
                    Op::ShrW => self.a.shift_k(false, t, a, whole as u32),
                    Op::LowW => self.a.low_k(t, a, whole as u32),
                    Op::DivW => self.a.shift_k(false, t, a, log),
                    Op::ModW => self.a.low_k(t, a, log),
                    Op::AndW => self.a.logic_k(Bit::And, t, a, whole),
                    Op::OrW => self.a.logic_k(Bit::Or, t, a, whole),
                    _ => self.a.logic_k(Bit::Xor, t, a, whole),
                }
                if to.is_none() {
                    self.put_whole(d, 0);
                }
            }
            Op::AndW | Op::OrW | Op::XorW if kd == Whole && kx == Whole && ky == Some(Whole) => {
                let a = self.src(x, 0);
                let b = self.src(y.unwrap_or(x), 1);
                let to = self.dest(d, false);
                let t = to.unwrap_or(0);
                let bit = match op {
                    Op::AndW => Bit::And,
                    Op::OrW => Bit::Or,
                    _ => Bit::Xor,
                };
                self.a.logic(bit, t, a, b);
                if to.is_none() {
                    self.put_whole(d, 0);
                }
            }
            // `machine`'s 64-bit words: sums that wrap round as the hardware's do (nothing to
            // check), and bits moved down with noughts coming in.
            Op::AddU | Op::SubU | Op::MulU if kd == Whole && kx == Whole && ky.is_none_or(|k| k == Whole) => {
                let a = self.src(x, 0);
                let b = match y {
                    Some(y) => self.src(y, 1),
                    None => {
                        self.a.number(1, whole);
                        1
                    }
                };
                let to = self.dest(d, false);
                let t = to.unwrap_or(0);
                let s = match op {
                    Op::AddU => Sum::Add,
                    Op::SubU => Sum::Sub,
                    _ => Sum::Mul,
                };
                self.a.wrap3(s, t, a, b);
                if to.is_none() {
                    self.put_whole(d, 0);
                }
            }
            // What a processor has an instruction of its own for, of one whole number:
            // straight into where the answer goes. (Counting bits is asked about first: a
            // PC's processor from before about 2008 hasn't the instruction, and there the
            // interpreter's own code does it.)
            Op::OnesW | Op::FirstW | Op::LastW if y.is_none() && kd == Whole && kx == Whole => {
                let out = (op == Op::OnesW).then(|| self.out(pc));
                let a = self.src(x, 0);
                let to = self.dest(d, false);
                let t = to.unwrap_or(0);
                match (op, out) {
                    (Op::OnesW, Some(out)) => self.a.ones(t, a, out),
                    (Op::FirstW, _) => self.a.first_one(t, a),
                    _ => self.a.last_one(t, a),
                }
                if to.is_none() {
                    self.put_whole(d, 0);
                }
            }
            // `memory`'s words, in a part that stands alone: eight bytes at an address read
            // straight into where the answer goes, or written there. (Nothing to check, and no
            // way back to the interpreter: what such a part does is between it and the
            // processor. Nobody reads what writing gives.)
            Op::WordAt if kd == Whole && kx == Whole && y.is_none() => {
                let a = self.src(x, 0);
                let to = self.dest(d, false);
                let t = to.unwrap_or(0);
                self.a.load_at(t, a, 0);
                if to.is_none() {
                    self.put_whole(d, 0);
                }
            }
            Op::WordTo if kx == Whole && ky.is_none_or(|k| k == Whole) => {
                let a = self.src(x, 0);
                let b = match y {
                    Some(y) => self.src(y, 1),
                    None => {
                        self.a.number(1, whole);
                        1
                    }
                };
                self.a.store_at(a, 0, b);
            }
            Op::ShrU if y.is_none() && kd == Whole && kx == Whole && (0..64).contains(&whole) => {
                let a = self.src(x, 0);
                let to = self.dest(d, false);
                let t = to.unwrap_or(0);
                self.a.shift_k_u(t, a, whole as u32);
                if to.is_none() {
                    self.put_whole(d, 0);
                }
            }
            Op::ShrU if kd == Whole && kx == Whole && ky.is_none_or(|k| k == Whole) => {
                let out = self.out(pc);
                self.ld(0, x, HELD);
                match y {
                    Some(y) => self.ld(1, y, HELD),
                    None => self.a.number(1, whole),
                }
                self.a.shift_u(out);
                self.put_whole(d, 0);
            }
            Op::DivW | Op::ModW if kd == Whole && kx == Whole && ky.is_none_or(|k| k == Whole) => {
                let out = self.out(pc);
                self.ld(0, x, HELD);
                match y {
                    Some(y) => self.ld(1, y, HELD),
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
            Op::AndW | Op::OrW | Op::XorW | Op::ShlW | Op::ShrW | Op::LowW if kd == Whole && kx == Whole && ky.is_none_or(|k| k == Whole) => {
                let out = self.out(pc);
                self.ld(0, x, HELD);
                match y {
                    Some(y) => self.ld(1, y, HELD),
                    None => self.a.number(1, whole),
                }
                self.a.bits(
                    match op {
                        Op::AndW => Bit::And,
                        Op::OrW => Bit::Or,
                        Op::XorW => Bit::Xor,
                        Op::ShlW => Bit::Left,
                        Op::ShrW => Bit::Right,
                        _ => Bit::Low,
                    },
                    out,
                );
                self.put_whole(d, 0);
            }
            Op::SingleN if kd == Number && kx == Number => {
                self.ld_n(0, x);
                self.a.single_n(0);
                self.put_number(d, 0);
            }
            // One of `maths`'s words of numbers: Rust's own function for it, called
            // straight with the numbers as they are (it gives a number whatever it's
            // given, so there's no way to the interpreter from here).
            Op::Maths(which) if kd == Number && kx == Number && ky.is_none_or(|k| k == Number) => {
                self.ld_n(0, x);
                match y {
                    Some(y) => self.ld_n(1, y),
                    None => self.a.number_n(1, number.to_bits()),
                }
                self.a.maths_n(which);
                self.put_number(d, 0);
            }
            Op::AddN | Op::SubN | Op::MulN | Op::DivN if kd == Number && kx == Number && ky.is_none_or(|k| k == Number) => {
                self.ld_n(0, x);
                match y {
                    Some(y) => self.ld_n(1, y),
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
            // A number without its sign, and with its sign turned over: an instruction each.
            // (Where the place isn't sure to hold a number by what's known of the ways here,
            // as after a function that can fail was written in, what it holds is looked at
            // as the code runs, and anything but a number is the interpreter's to answer.)
            Op::AbsN | Op::NegN if kd == Number && (kx == Number || !kx.plain()) => {
                if kx != Number {
                    let out = self.out(pc);
                    self.ld_byte(2, x, 0);
                    self.a.if_cmp_k(Cond::Ne, 2, self.lay.number as i64, out);
                }
                self.ld_n(0, x);
                self.a.sign_n(0, op == Op::NegN);
                self.put_number(d, 0);
            }
            // `finite`: the number less itself is nought, or isn't a number if it was infinity
            // or wasn't one; and nought is under one, which what isn't a number never is.
            Op::FiniteN if kd == Truth && kx == Number => {
                self.ld_n(0, x);
                self.a.sum_n(Sum::Sub, 0, 0);
                self.a.number_n(1, 1.0f64.to_bits());
                let yes = self.a.label();
                self.a.number(0, 1);
                self.a.if_cmp_n(Cond::Lt, 0, 1, true, yes);
                self.a.number(0, 0);
                self.a.bind(yes);
                self.put_truth(d, 0);
            }
            _ if kd == Truth => {
                // A comparison: 1 or 0 by how the two compare.
                let Some((cond, kind)) = self.compares(op, kx, ky) else { return false };
                match kind {
                    Number => {
                        self.ld_n(0, x);
                        match y {
                            Some(y) => self.ld_n(1, y),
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

    /// The number `straight` knows a comparison by, where it's one that's asked of it:
    /// something compared with one of the program's constants (a text written out,
    /// `Op::EqC` and the rest: `whole` is the constant's number), or two places compared
    /// neither of which is sure to hold a whole number, a number or a truth (those, machine
    /// code compares itself): whether they're the same, or which of two texts comes first.
    fn straight_of(&self, op: Op, x: u32, y: Option<u32>, whole: i64) -> Option<u64> {
        let (two, on) = match (op.of_constant(), y) {
            (Some(two), None) if (0..0x1_0000).contains(&whole) => (two, 6),
            (None, Some(y)) if !self.kind(y).plain() && matches!(op, Op::Eq | Op::Ne | Op::LtT | Op::LeT | Op::GtT | Op::GeT) => (op, 0),
            _ => return None,
        };
        if self.kind(x).plain() {
            return None;
        }
        STRAIGHT.iter().position(|o| *o == two).map(|n| n as u64 + on)
    }

    /// `straight` asked its question `what` of a place and another place, or one of the
    /// program's constants: the answer in working register 0, 1 for yes and 0 for no. (Which
    /// of two texts comes first can only be asked of texts: with anything else there the
    /// answer is neither, and it's to `out`, for the interpreter to say what's wrong.)
    fn ask_straight(&mut self, what: u64, op: Op, x: u32, y: Option<u32>, whole: i64, out: Label) {
        // (Rust reads them where they lie in the frame: whatever is only in a register
        // goes there first.)
        for slot in [Some(x), y].into_iter().flatten() {
            if let Some(k) = self.kept_of(slot) {
                self.write_back(k);
            }
        }
        self.a.frame_plus(0, 0);
        self.a.number(1, x as i64 | (y.map_or(whole, |y| y as i64)) << 16);
        self.a.number(2, what as i64);
        self.a.straight();
        if !matches!(op.of_constant().unwrap_or(op), Op::Eq | Op::Ne) {
            self.a.if_cmp_k(Cond::Ge, 0, 2, out);
        }
    }

    /// Two places' things joined into a third (`a & b`), by `straight`: back to the
    /// interpreter for the instruction if it says it didn't (they aren't two that join, or
    /// whoever runs the program is to be asked about the room first).
    fn join(&mut self, pc: usize, d: u32, x: u32, y: u32) {
        let out = self.out(pc);
        for slot in [x, y, d] {
            if let Some(k) = self.kept_of(slot) {
                self.write_back(k);
            }
        }
        // (One more holder of something, perhaps, or one fewer: a record held only here
        // may not be any more.)
        self.fields_of = self.fields_of.map(|(s, _)| (s, false));
        self.a.frame_plus(0, 0);
        self.a.number(1, x as i64 | (y as i64) << 16 | (d as i64) << 32);
        self.a.number(2, STRAIGHT_JOIN as i64);
        self.a.straight();
        self.a.if_cmp_k(Cond::Ne, 0, 1, out);
        self.release(d);
    }

    /// A number read out of a list of bytes with how many in a place of its own
    /// (`Op::read_many`: the list in `x`, the place and how many in `y` and the place
    /// after it), by `straight`, which writes it where it goes: back to the interpreter
    /// for the instruction if it says it didn't (it isn't a list of bytes after all, or
    /// the bytes aren't there, or more than eight were asked for), which says what's wrong.
    fn read_many(&mut self, pc: usize, op: Op, d: u32, x: u32, y: u32) -> bool {
        let Some((big, sign)) = op.read_many() else { return false };
        if self.reads() != Kind::Whole || [x, y, y + 1, d].iter().any(|s| *s >= 0x1_0000) {
            return false;
        }
        let out = self.out(pc);
        // (Rust reads them where they lie in the frame, and writes the answer there:
        // whatever is only in a register goes there first.)
        for slot in [x, y, y + 1, d] {
            if let Some(k) = self.kept_of(slot) {
                self.write_back(k);
            }
        }
        self.a.frame_plus(0, 0);
        self.a.number(1, x as i64 | (y as i64) << 16 | (d as i64) << 32);
        self.a.number(2, (STRAIGHT_READ + big as u64 + 2 * sign as u64) as i64);
        self.a.straight();
        self.a.if_cmp_k(Cond::Ne, 0, 1, out);
        self.release(d);
        true
    }

    /// A text made of some of a list's bytes (`Op::TextN`: the list in `x`, the place and
    /// how many in `y` and the place after it), by `straight`, which writes it where it
    /// goes: back to the interpreter for the instruction if it says it didn't (it isn't a
    /// list of bytes, or the bytes aren't there, or whoever runs the program is to be asked
    /// about the room first), which does it or says what's wrong.
    fn text_many(&mut self, pc: usize, d: u32, x: u32, y: u32) -> bool {
        if [x, y, y + 1, d].iter().any(|s| *s >= 0x1_0000) {
            return false;
        }
        let out = self.out(pc);
        for slot in [x, y, y + 1, d] {
            if let Some(k) = self.kept_of(slot) {
                self.write_back(k);
            }
        }
        // (One fewer holder of something, perhaps: what was where the text goes.)
        self.fields_of = self.fields_of.map(|(s, _)| (s, false));
        self.a.frame_plus(0, 0);
        self.a.number(1, x as i64 | (y as i64) << 16 | (d as i64) << 32);
        self.a.number(2, STRAIGHT_TEXT as i64);
        self.a.straight();
        self.a.if_cmp_k(Cond::Ne, 0, 1, out);
        self.release(d);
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
        (kind.plain() && kx == kind && ky.is_none_or(|k| k == kind)).then_some((cond, kind))
    }

    /// Two whole numbers, or two truths, into registers 0 and 1.
    fn both(&mut self, kind: Kind, x: u32, y: Option<u32>, whole: i64) {
        if kind == Kind::Truth {
            self.ld_byte(0, x, TRUTH);
            match y {
                Some(y) => self.ld_byte(1, y, TRUTH),
                None => self.a.number(1, whole),
            }
        } else {
            self.ld(0, x, HELD);
            match y {
                Some(y) => self.ld(1, y, HELD),
                None => self.a.number(1, whole),
            }
        }
    }

    /// Go to an instruction if two things compare so (`so`), or if they don't.
    fn branch(&mut self, op: Op, x: u32, y: Option<u32>, whole: i64, number: f64, so: bool, to: u32) -> bool {
        // (Something compared with a text written out, or two things that aren't numbers:
        // asked straight of Rust, and gone by its answer.)
        if let Some(what) = self.straight_of(op, x, y, whole) {
            let out = self.out(self.pc);
            self.ask_straight(what, op, x, y, whole, out);
            let to = self.to(to);
            self.a.if_cmp_k(Cond::Eq, 0, so as i64, to);
            return true;
        }
        let (kx, ky) = (self.kind(x), y.map(|y| self.kind(y)));
        // (A number written out is for numbers' comparisons only.)
        let Some((cond, kind)) = self.compares(op, kx, ky) else { return false };
        if kind == Kind::Number {
            self.ld_n(0, x);
            match y {
                Some(y) => self.ld_n(1, y),
                None => self.a.number_n(1, number.to_bits()),
            }
            let to = self.to(to);
            self.a.if_cmp_n(cond, 0, 1, so, to);
        } else if kind == Kind::Whole {
            let c = if so { cond } else { cond.not() };
            let a = self.src(x, 0);
            match y {
                Some(y) => {
                    let b = self.src(y, 1);
                    let to = self.to(to);
                    self.a.if_cmp(c, a, b, to);
                }
                None => {
                    let to = self.to(to);
                    self.a.if_cmp_k(c, a, whole, to);
                }
            }
        } else {
            self.both(kind, x, y, whole);
            let to = self.to(to);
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
        self.make_room(pc, ins);
        let from = match ins {
            Ins::Field(t, record, field) => Some((t, Whence::Field(record, field))),
            Ins::Eval(tree, t) => match self.chunk.exprs.get(tree as usize) {
                Some(Expr::Constant(k)) => Some((t, Whence::Constant(*k))),
                _ => None,
            },
            _ => None,
        };
        if from.is_some_and(|(t, from)| self.out_of(pc, t, from)) {
            return true;
        }
        match ins {
            // A value written out, and one of the program's own, read where it lies (one more
            // holder of it, if it's counted).
            Ins::Eval(tree, d) if self.plain_tree(tree, d) => match self.chunk.exprs.get(tree as usize) {
                Some(&Expr::Whole(v)) => {
                    self.a.number(0, v);
                    self.put_whole(d, 0);
                }
                Some(&Expr::Number(v)) => {
                    self.a.number_n(0, v.to_bits());
                    self.put_number(d, 0);
                }
                Some(&Expr::Constant(k)) => {
                    if self.reads() == Kind::Counted {
                        self.make_way(d);
                    }
                    self.a.ctx_load(0, CTX_CONSTANTS);
                    self.put_read(pc, d, At::On(0, k * VALUE), 0);
                }
                _ => return false,
            },
            // A whole number made a number.
            Ins::Eval(tree, d) if self.made_number(tree).is_some_and(|s| self.kind(s) == Whole) && self.free(d, Number) => {
                let s = self.made_number(tree).unwrap_or(d);
                let r = self.src(s, 0);
                self.a.to_number(0, r);
                self.put_number(d, 0);
            }
            // A case that holds nothing (`dot`), written where it goes: its kind, its choice's
            // number and its own (in its first eight bytes), and nought for what it holds.
            Ins::Eval(tree, d) if matches!(self.chunk.exprs.get(tree as usize), Some(Expr::Case(c, k, held)) if held.is_empty() && *c <= 0xFFFF && *k <= 0xFFFF) && self.takes_counted(d) => {
                let Some(&Expr::Case(c, k, _)) = self.chunk.exprs.get(tree as usize) else { return false };
                self.make_way(d);
                let word = self.lay.case as i64 | (c as i64) << (self.lay.choice_at as u32 * 8) | (k as i64) << (self.lay.case_at * 8);
                self.a.number(3, word);
                self.st(d, 0, 3);
                self.a.number(3, 0);
                self.st(d, HELD, 3);
            }
            // A record, a case that holds things or a list, of values in places, written out or
            // the program's own; a text written out; nothing: made here (`made_here`).
            Ins::Eval(tree, d) if self.made_here(tree, d) => {
                if !self.make_value(pc, tree, d) {
                    return false;
                }
            }
            // A value Rust makes for machine code (`help`): one like those that's too big for
            // the stock, or two texts joined. (Nothing is kept in registers across it: `keeps`.)
            Ins::Eval(tree, _) if self.chunk.exprs.get(tree as usize).is_some_and(helps) => {
                self.ask(0, pc);
            }
            // A list of bytes (by its type): a byte read as a whole number, or a whole number
            // from 0 to 255 put in or added as a byte. Anything out of the ordinary (not a
            // list of bytes after all, held elsewhere too, full, an item that isn't there,
            // a number that isn't a byte) is the interpreter's.
            Ins::Item(d, list, index) if self.on_bytes(pc) != 0 && self.free(d, Whole) && self.kind(index) == Whole => {
                let size = self.on_bytes(pc);
                let out = self.out(pc);
                // (Where the list is held: in a register already, with what kind of list
                // it is seen to when the register was given it; or found now.)
                let held = match self.list_reg(list) {
                    Some(held) => held,
                    None => {
                        self.a_bytes(list, size, out);
                        self.ld(0, list, HELD);
                        0
                    }
                };
                let i = self.src(index, 1);
                self.a.less_one(1, i);
                self.a.load_at(2, held, self.lay.b_len);
                self.a.if_below(1, 2, false, out);
                self.a.load_at(0, held, self.lay.b_items);
                match self.dest_last(d) {
                    Some(r) => self.a.load_item(r, 0, 1, size),
                    None => {
                        self.a.load_item(3, 0, 1, size);
                        self.put_whole(d, 3);
                    }
                }
            }
            Ins::Push(list, src) if self.on_bytes(pc) != 0 && self.kind(src) == Whole => {
                let size = self.on_bytes(pc);
                let out = self.out(pc);
                // (Just read from a list of numbers no bigger, by the instruction before,
                // which nothing else comes to: it fits. And if that was this list, it's
                // known to be one.)
                let read = match self.chunk.ops.get(pc.wrapping_sub(1)) {
                    Some(&Ins::Item(d, from, _)) if pc > 0 && !self.aimed[pc] && d == src && self.on_bytes(pc - 1) != 0 => Some((from, self.on_bytes(pc - 1))),
                    _ => None,
                };
                // (Or the lowest eight bits of something, or fewer, taken by the instruction
                // before: a byte.)
                let low = matches!(self.chunk.ops.get(pc.wrapping_sub(1)), Some(&Ins::BinaryK(Op::LowW, d, _, k)) if pc > 0 && !self.aimed[pc] && d == src && (0..=8).contains(&k));
                if let Some(held) = self.list_reg(list) {
                    // (Where it's held is in a register: nobody else's and with room, by
                    // what's read through it, or the long way, which sees to what kind of
                    // list it is before asking for room, and finds where it's held again
                    // after, since making room may have moved it.)
                    self.own_list = Some(list);
                    let (slow, fits) = (self.a.label(), self.a.label());
                    self.a.load_at(2, held, 0);
                    self.a.if_cmp_k(Cond::Ne, 2, 1, slow);
                    self.a.load_at(1, held, self.lay.b_len);
                    self.a.load_at(2, held, self.lay.b_room);
                    self.a.if_below(1, 2, true, fits);
                    self.a.bind(slow);
                    self.a_bytes(list, size, out);
                    self.ask_room(out, false);
                    self.a.load(held, list, HELD);
                    self.a.load_at(1, held, self.lay.b_len);
                    self.a.bind(fits);
                    let v = self.src(src, 3);
                    if !read.is_some_and(|(_, s)| s <= size) && !low {
                        self.fits_size(v, size, out);
                    }
                    self.a.load_at(2, held, self.lay.b_items);
                    self.a.store_item(2, 1, v, size);
                    self.a.one_more(1, 1);
                    self.a.store_at(held, self.lay.b_len, 1);
                    return true;
                }
                if !read.is_some_and(|(from, s)| from == list && s == size) {
                    self.a_bytes(list, size, out);
                }
                self.ld(0, list, HELD);
                self.own_room(list, true, out);
                let v = self.src(src, 3);
                if !read.is_some_and(|(_, s)| s <= size) && !low {
                    self.fits_size(v, size, out);
                }
                self.a.load_at(2, 0, self.lay.b_items);
                self.a.store_item(2, 1, v, size);
                self.a.sum_k(false, 1, 1, 1, out);
                self.a.store_at(0, self.lay.b_len, 1);
            }
            Ins::SetItem(list, index, src) if self.on_bytes(pc) != 0 && self.kind(src) == Whole && self.kind(index) == Whole => {
                let size = self.on_bytes(pc);
                let out = self.out(pc);
                // (Changed where it is, or not at all here: where it's held stays the same.)
                let held = match self.list_reg(list) {
                    Some(held) => {
                        self.own_list = Some(list);
                        held
                    }
                    None => {
                        self.a_bytes(list, size, out);
                        self.ld(0, list, HELD);
                        0
                    }
                };
                let i = self.src(index, 1);
                self.a.less_one(1, i);
                self.a.load_at(2, held, 0);
                self.a.if_cmp_k(Cond::Ne, 2, 1, out);
                self.a.load_at(2, held, self.lay.b_len);
                self.a.if_below(1, 2, false, out);
                let v = self.src(src, 3);
                self.fits_size(v, size, out);
                // (Register 2 was the fitting's: where the items are goes in 0.)
                self.a.load_at(0, held, self.lay.b_items);
                self.a.store_item(0, 1, v, size);
            }
            // Going round a list whose items are whole numbers, held either way: which is
            // seen as it goes (the list is in a working place, whose type isn't known).
            Ins::EachNext(list, slot, to) if self.reads() == Whole && self.free(slot, Whole) && self.kind(list + 1) == Whole => {
                let out = self.out(pc);
                let (bytes, join) = (self.a.label(), self.a.label());
                self.ld(1, list + 1, HELD);
                self.ld(0, list, HELD);
                let to = self.to(to);
                self.ld_byte(2, list, 0);
                self.a.if_cmp_k(Cond::Ne, 2, self.lay.list as i64, bytes);
                self.a.load_at(2, 0, self.lay.len);
                self.a.if_below(1, 2, false, to);
                self.a.load_at(0, 0, self.lay.items);
                self.a.step_on(0, 1);
                self.a.load_at(3, 0, HELD);
                self.a.jump(join);
                self.a.bind(bytes);
                // (A list of bytes, or of 16- or 32-bit numbers: whichever its kind says.)
                for size in [1u8, 2, 4] {
                    let next = if size == 4 { out } else { self.a.label() };
                    if size != 1 {
                        self.ld_byte(2, list, 0);
                    }
                    self.a.if_cmp_k(Cond::Ne, 2, self.packed(size) as i64, next);
                    self.a.load_at(2, 0, self.lay.b_len);
                    self.a.if_below(1, 2, false, to);
                    self.a.load_at(0, 0, self.lay.b_items);
                    self.a.step_sized(0, 1, size);
                    self.a.load_sized(3, 0, 0, size);
                    self.a.jump(join);
                    if size != 4 {
                        self.a.bind(next);
                    }
                }
                self.a.bind(join);
                self.round(out);
                self.a.sum_k(false, 1, 1, 1, out);
                self.put_whole(slot, 3);
                self.put_whole(list + 1, 1);
            }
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
            Ins::Move(d, s) | Ins::Take(d, s) if self.kind(s) == Whole && self.free(d, Whole) => {
                self.ld(0, s, HELD);
                self.put_whole(d, 0);
            }
            Ins::Move(d, s) | Ins::Take(d, s) if self.kind(s) != Other && self.free(d, self.kind(s)) => self.copy(d, s),
            // Something counted, to a place with nothing to let go of: there's one more
            // holder of it.
            Ins::Move(d, s) if self.held(s) == Holds::Counted && d != s && self.takes_counted(d) => {
                self.make_way(d);
                self.fetch(At::Place(s), d);
            }
            // Whatever a working place holds, moved to a place with nothing to let go
            // of: nobody holds it more or less than before.
            Ins::Take(d, s) if s >= self.chunk.locals && d != s && self.clear(d) => {
                self.copy(d, s);
                self.st_kind(s, self.lay.nothing);
            }
            // Whatever a working place holds moved into a place that holds something counted
            // (or nothing), which is let go of first. (What's moved needn't be known: nobody
            // holds it more or less than before.)
            Ins::Take(d, s) if s >= self.chunk.locals && d != s && self.held(d) == Holds::Counted => {
                self.let_go(d);
                self.copy(d, s);
                self.st_kind(s, self.lay.nothing);
            }
            // A working place's value into one of the function's names that holds whole
            // numbers by its type (or numbers, or truths): that's what it is then, whatever
            // is known of the working place (what a `maybe` turned out to have, say).
            Ins::Take(d, s) if s >= self.chunk.locals && d < self.chunk.locals && self.chunk.kinds.get(d as usize) == Some(&Whole) => {
                self.ld(0, s, HELD);
                self.put_whole(d, 0);
            }
            Ins::Take(d, s) if s >= self.chunk.locals && d < self.chunk.locals && matches!(self.chunk.kinds.get(d as usize), Some(Number | Truth)) => self.copy(d, s),
            Ins::Clear(r) if self.clear(r) => self.st_kind(r, self.lay.nothing),
            Ins::Clear(r) if self.held(r) == Holds::Counted => {
                self.let_go(r);
            }
            // (A place that may hold anything: what's counted is let go of, whatever it
            // is, and the place says it holds nothing.)
            Ins::Clear(r) if self.held(r) == Holds::Other => {
                self.let_go_any(r);
                self.st_kind(r, self.lay.nothing);
            }
            Ins::Not(d, s) if self.kind(s) == Truth && self.free(d, Truth) => {
                self.ld_byte(0, s, TRUTH);
                self.a.flip(0);
                self.put_truth(d, 0);
            }
            // Two things joined: neither a number or a truth (the interpreter says what's
            // wrong with those).
            Ins::Binary(Op::Join, d, x, y) if !self.kind(x).plain() && !self.kind(y).plain() => self.join(pc, d, x, y),
            Ins::Binary(op, d, x, y) if op.read_many().is_some() => return self.read_many(pc, op, d, x, y),
            Ins::Binary(Op::TextN, d, x, y) => return self.text_many(pc, d, x, y),
            Ins::Binary(op, d, x, y) => return self.binary(pc, op, d, x, Some(y), 0, 0.0),
            Ins::BinaryK(op, d, x, v) => return self.binary(pc, op, d, x, None, v as i64, 0.0),
            Ins::BinaryF(op, d, x, v) => return self.binary(pc, op, d, x, None, 0, v as f64),
            Ins::Jump(to) => {
                // (To where the function gives back: given back from here instead, where
                // only what this way through the function has put in its places is looked
                // at. Where every way comes together, all of it would be.)
                let given = match self.chunk.ops.get(to as usize) {
                    Some(Ins::Return(r)) => self.give_back(pc, Some(*r)),
                    Some(Ins::ReturnNothing) => self.give_back(pc, None),
                    _ => false,
                };
                if !given {
                    self.go(to);
                }
            }
            Ins::If(r, to) | Ins::Unless(r, to) if self.kind(r) == Truth => {
                self.ld_byte(0, r, TRUTH);
                let to = self.to(to);
                self.a.if_zero(0, matches!(ins, Ins::Unless(..)), to);
            }
            // (What holds it may hold anything: it's a truth, and true, or it isn't.)
            Ins::If(r, to) | Ins::Unless(r, to) if self.kind(r) == Other => {
                let (so, next) = (matches!(ins, Ins::If(..)), self.a.label());
                let there = self.to(to);
                self.ld_byte(0, r, 0);
                self.a.if_cmp_k(Cond::Ne, 0, self.lay.truth as i64, if so { next } else { there });
                self.ld_byte(0, r, TRUTH);
                self.a.if_zero(0, !so, there);
                self.a.bind(next);
            }
            Ins::IfOp(op, x, y, to) => return self.branch(op, x, Some(y), 0, 0.0, true, to),
            Ins::UnlessOp(op, x, y, to) => return self.branch(op, x, Some(y), 0, 0.0, false, to),
            Ins::IfOpK(op, x, v, to) if self.kind(x) == Whole || op.of_constant().is_some() => return self.branch(op, x, None, v as i64, 0.0, true, to),
            Ins::UnlessOpK(op, x, v, to) if self.kind(x) == Whole || op.of_constant().is_some() => return self.branch(op, x, None, v as i64, 0.0, false, to),
            // (What's compared may be anything: looked at first, and one that isn't a whole number
            // is the interpreter's.)
            Ins::IfOpK(op, x, v, to) | Ins::UnlessOpK(op, x, v, to) if self.kind(x) == Other => {
                let Some((cond, Whole)) = self.compares(op, Whole, None) else { return false };
                let out = self.out(pc);
                self.ld_byte(0, x, 0);
                self.a.if_cmp_k(Cond::Ne, 0, self.lay.whole as i64, out);
                self.ld(0, x, HELD);
                let to = self.to(to);
                self.a.if_cmp_k(if matches!(ins, Ins::IfOpK(..)) { cond } else { cond.not() }, 0, v as i64, to);
            }
            Ins::IfOpF(op, x, v, to) if cond_of(op).is_some() => return self.branch(op, x, None, 0, v as f64, true, to),
            Ins::UnlessOpF(op, x, v, to) if cond_of(op).is_some() => return self.branch(op, x, None, 0, v as f64, false, to),
            Ins::Round => {
                let out = self.out(pc);
                self.round(out);
            }
            Ins::RepeatNext(left, to) if self.kind(left) == Whole => {
                let out = self.out(pc);
                let a = self.src(left, 0);
                let to = self.to(to);
                self.a.if_cmp_k(Cond::Le, a, 0, to);
                self.round(out);
                self.a.sum_k(true, 0, a, 1, out);
                self.put_whole(left, 0);
            }
            Ins::RangeNext(r, slot, to) if self.kind(r) == Whole && self.kind(r + 1) == Whole && self.kind(r + 2) == Whole && self.free(slot, Whole) => {
                let out = self.out(pc);
                let (down, on) = (self.a.label(), self.a.label());
                let (now, end) = (self.src(r, 0), self.src(r + 1, 1));
                let over = self.to(to);
                // (Going up, past the end is over; going down, below it is. A step written
                // out says which, once and for all.)
                match self.step_of(pc) {
                    Some(k) if k > 0 => self.a.if_cmp(Cond::Gt, now, end, over),
                    Some(_) => self.a.if_cmp(Cond::Lt, now, end, over),
                    None => {
                        let step = self.src(r + 2, 2);
                        self.a.if_cmp_k(Cond::Lt, step, 0, down);
                        self.a.if_cmp(Cond::Gt, now, end, over);
                        self.a.jump(on);
                        self.a.bind(down);
                        self.a.if_cmp(Cond::Lt, now, end, over);
                    }
                }
                self.a.bind(on);
                self.round(out);
                self.put_whole(slot, now);
            }
            // A step that was worked out: one of nothing would never get there, which is the
            // interpreter's to say.
            Ins::RangeStart(r) if self.kind(r + 2) == Whole => {
                let out = self.out(pc);
                let step = self.src(r + 2, 0);
                self.a.if_cmp_k(Cond::Eq, step, 0, out);
            }
            // A table's next entry, which Rust finds and puts in its places; or there are no
            // more.
            Ins::EntryNext(_, to) => {
                let out = self.out(pc);
                self.round(out);
                let over = self.to(to);
                self.a.help(HELP_INS << 56 | (self.index as u64) << 32 | pc as u64);
                self.a.if_cmp_k(Cond::Eq, 0, NO_MORE as i64, over);
                self.a.if_zero(0, false, out);
            }
            Ins::RangeStep(r, top) if self.kind(r) == Whole && self.kind(r + 2) == Whole => {
                // (Past what a whole number holds: the loop is over, as it is for the
                // interpreter, with nothing changed: what's kept is as it was before the
                // sum, on that way.)
                let done = self.a.label();
                let now = self.src(r, 0);
                match self.step_of(top as usize) {
                    Some(k) => self.a.sum_k(false, 0, now, k, done),
                    None => {
                        let step = self.src(r + 2, 1);
                        self.a.sum3(Sum::Add, 0, now, step, done);
                    }
                }
                let before = (self.kept, self.fields_of);
                self.put_whole(r, 0);
                self.go(top);
                (self.kept, self.fields_of) = before;
                self.a.bind(done);
            }
            Ins::EachNext(list, slot, to) if self.reads().plain() && self.free(slot, self.reads()) && self.kind(list + 1) == Whole => {
                let out = self.out(pc);
                self.a_list(list, out);
                self.ld(1, list + 1, HELD);
                self.items(list, true, None);
                let to = self.to(to);
                self.a.if_below(1, 2, false, to);
                self.round(out);
                self.a.step_on(0, 1);
                self.copy_from(slot, At::On(0, 0));
                self.a.one_more(1, 1);
                self.put_whole(list + 1, 1);
            }
            Ins::Item(d, list, index) if self.reads().plain() && self.free(d, self.reads()) && self.kind(index) == Whole => {
                // (Item 1 is the first: one less, and it has to be below how many there are.)
                let out = self.out(pc);
                self.a_list(list, out);
                let i = self.src(index, 1);
                self.a.less_one(1, i);
                self.items(list, true, None);
                self.a.if_below(1, 2, false, out);
                self.a.step_on(0, 1);
                if self.reads() == Whole {
                    match self.dest(d, false) {
                        Some(r) => self.a.load_at(r, 0, HELD),
                        None => {
                            self.a.load_at(3, 0, HELD);
                            self.put_whole(d, 3);
                        }
                    }
                } else {
                    self.copy_from(d, At::On(0, 0));
                }
            }
            // The same three for a list of texts, lists, tables or records, and a field
            // that's one: there's one more holder of what's read.
            Ins::EachNext(list, slot, to) if self.reads() == Kind::Counted && self.takes_counted(slot) && self.kind(list + 1) == Whole => {
                let out = self.out(pc);
                self.a_list(list, out);
                self.ld(1, list + 1, HELD);
                self.items(list, true, None);
                let to = self.to(to);
                self.a.if_below(1, 2, false, to);
                self.round(out);
                self.make_way(slot);
                self.ld(1, list + 1, HELD);
                self.items(list, false, None);
                self.a.step_on(0, 1);
                self.fetch(At::On(0, 0), slot);
                self.ld(1, list + 1, HELD);
                self.a.one_more(1, 1);
                self.put_whole(list + 1, 1);
            }
            Ins::Item(d, list, index) if self.reads() == Kind::Counted && self.takes_counted(d) && self.kind(index) == Whole => {
                let out = self.out(pc);
                self.a_list(list, out);
                let at = self.src(index, 1);
                self.a.less_one(1, at);
                self.items(list, true, None);
                self.a.if_below(1, 2, false, out);
                self.make_way(d);
                let at = self.src(index, 1);
                self.a.less_one(1, at);
                self.items(list, false, None);
                self.a.step_on(0, 1);
                self.fetch(At::On(0, 0), d);
            }
            Ins::Field(d, record, field) if self.reads() == Kind::Counted && self.takes_counted(d) && field < 250 => {
                self.make_way(d);
                let base = self.fields_at(record, None);
                self.fetch(At::On(base, self.field(field)), d);
            }
            Ins::SetItem(list, index, src) if self.kind(src) != Other && self.kind(index) == Whole => {
                let out = self.out(pc);
                self.a_list(list, out);
                let at = self.src(index, 1);
                self.a.less_one(1, at);
                self.items(list, true, Some(out));
                self.a.if_below(1, 2, false, out);
                self.a.step_on(0, 1);
                self.copy_to(At::On(0, 0), src);
            }
            // `when`: on to `to` unless a place holds this case of its choice (its kind and its
            // number, in its first eight bytes, as one comparison).
            Ins::UnlessCase(subject, k, to) if k <= u16::MAX as u32 && self.lay.case_at <= 6 => {
                let shift = self.lay.case_at * 8;
                self.ld(0, subject, 0);
                self.a.number(1, 0xFF | 0xFFFF << shift);
                self.a.logic(Bit::And, 0, 0, 1);
                self.a.number(1, self.lay.case as i64 | (k as i64) << shift);
                let to = self.to(to);
                self.a.if_cmp(Cond::Ne, 0, 1, to);
            }
            // What a case holds, into a name of its pattern's: something plain copied, something
            // counted with one more holder. (Not a case, or one holding nothing there: the
            // interpreter's.)
            Ins::Held(d, subject, i) if i < FIELDS && (self.reads().plain() && self.free(d, self.reads()) || self.reads() == Kind::Counted && self.takes_counted(d)) => {
                let out = self.out(pc);
                let reads = self.reads();
                if reads == Kind::Counted {
                    self.make_way(d);
                }
                self.ld_byte(0, subject, 0);
                self.a.if_cmp_k(Cond::Ne, 0, self.lay.case as i64, out);
                self.ld(0, subject, HELD);
                self.a.if_zero(0, true, out);
                self.a.load_at(2, 0, self.lay.fields_len);
                self.a.number(1, i as i64);
                self.a.if_below(1, 2, false, out);
                match reads {
                    Whole => match self.dest(d, false) {
                        Some(r) => self.a.load_at(r, 0, self.field(i) + HELD),
                        None => {
                            self.a.load_at(3, 0, self.field(i) + HELD);
                            self.put_whole(d, 3);
                        }
                    },
                    Kind::Counted => self.fetch(At::On(0, self.field(i)), d),
                    _ => self.copy_from(d, At::On(0, self.field(i))),
                }
            }
            Ins::Field(d, record, field) if self.reads() == Whole && self.free(d, Whole) && field < FIELDS => {
                let base = self.fields_at(record, None);
                match self.dest(d, false) {
                    Some(r) => self.a.load_at(r, base, self.field(field) + HELD),
                    None => {
                        self.a.load_at(3, base, self.field(field) + HELD);
                        self.put_whole(d, 3);
                    }
                }
            }
            Ins::Field(d, record, field) if self.reads().plain() && self.free(d, self.reads()) && field < FIELDS => {
                let base = self.fields_at(record, None);
                self.copy_from(d, At::On(base, self.field(field)));
            }
            Ins::SetField(record, field, src) if self.kind(src) != Other && field < FIELDS => {
                let out = self.out(pc);
                let base = self.fields_at(record, Some(out));
                self.copy_to(At::On(base, self.field(field)), src);
            }
            // The same with anything else (something counted, or nothing, or what the types
            // don't say): what was in the field is let go of, and it's moved in from a working
            // place, or held once more.
            Ins::SetField(record, field, src) if field < FIELDS && src != record => {
                let out = self.out(pc);
                let base = self.fields_at(record, Some(out));
                self.a.plus(3, base, self.field(field));
                self.put_over(src, |m| {
                    let base = m.fields_at(record, None);
                    At::On(base, m.field(field))
                });
            }
            Ins::SetItem(list, index, src) if self.on_bytes(pc) == 0 && self.kind(index) == Whole && src != list => {
                let out = self.out(pc);
                self.a_list(list, out);
                let at = self.src(index, 1);
                self.a.less_one(1, at);
                self.items(list, true, Some(out));
                self.a.if_below(1, 2, false, out);
                self.a.step_on(0, 1);
                self.a.plus(3, 0, 0);
                self.put_over(src, |m| {
                    let at = m.src(index, 1);
                    m.a.less_one(1, at);
                    m.items(list, false, None);
                    m.a.step_on(0, 1);
                    At::On(0, 0)
                });
            }
            // A changing loop over a list that's one of the function's own names, begun: how it
            // stands is written in its three places. Nobody else is told: the interpreter, if
            // it's gone back to, finds out which are going on (`Chunk::note_loops`).
            Ins::ChangeOpen(p, _, state) if matches!(self.chunk.ops.get(pc + 1), Some(Ins::ChangeNextIn(..))) && self.free(state, Whole) && self.free(state + 1, Truth) && self.free(state + 2, Whole) => {
                let Some(&Place::Local(list)) = self.chunk.places.get(p as usize) else { return false };
                let out = self.out(pc);
                self.a_list(list, out);
                self.ld(0, list, HELD);
                self.a.load_at(1, 0, self.lay.len);
                self.put_whole(state + 2, 1);
                self.a.number(3, 0);
                self.put_truth(state + 1, 3);
                self.put_whole(state, 3);
            }
            // (Left part way: its item was put back by the instruction before.)
            Ins::ChangeClose if pc > 0 && matches!(self.chunk.ops[pc - 1], Ins::ChangeBackIn(..)) => {}
            // The next item out of the list into its place (the list's own place holds
            // nothing meanwhile), and the item back again. A list that somebody else holds too
            // is made the program's own first; anything else out of the ordinary is the
            // interpreter's.
            Ins::ChangeNextIn(list, both, to) if self.kind(both >> 16) == Whole && self.kind((both >> 16) + 1) == Truth && self.kind((both >> 16) + 2) == Whole => {
                let (slot, state) = (both & 0xFFFF, both >> 16);
                let (out, own) = (self.out(pc), self.owning(pc));
                let over = self.to(to);
                // (Something still out: not this code's to see to.)
                self.a_list(list, out);
                self.ld_byte(0, state + 1, TRUTH);
                self.a.if_zero(0, false, out);
                self.ld(1, state, HELD);
                self.ld(2, state + 2, HELD);
                self.a.if_cmp(Cond::Ge, 1, 2, over);
                // (The list must be this holder's alone, and still have that item.)
                self.items(list, true, Some(own));
                self.a.if_below(1, 2, false, out);
                self.round(out);
                self.a.step_on(0, 1);
                self.a.load_at(3, 0, 0);
                self.st(slot, 0, 3);
                self.a.load_at(3, 0, HELD);
                self.st(slot, HELD, 3);
                self.a.store_kind_at(0, 0, self.lay.nothing);
                self.a.number(3, 1);
                self.a.add(1, 3, out);
                self.put_whole(state, 1);
                self.put_truth(state + 1, 3);
            }
            Ins::ChangeBackIn(list, both) if self.kind(both >> 16) == Whole && self.kind((both >> 16) + 1) == Truth => {
                let (slot, state) = (both & 0xFFFF, both >> 16);
                let out = self.out(pc);
                let done = self.a.label();
                self.a_list(list, out);
                self.ld_byte(0, state + 1, TRUTH);
                self.a.if_zero(0, true, done);
                self.ld(1, state, HELD);
                self.a.number(3, 1);
                self.a.sub(1, 3, out);
                self.items(list, true, Some(out));
                self.a.if_below(1, 2, false, out);
                self.a.step_on(0, 1);
                // (Its place in the list holds nothing, as it was left: anything else
                // there would have to be let go of, which is the interpreter's.)
                self.a.load_byte_at(2, 0, 0);
                self.a.if_cmp_k(Cond::Ne, 2, self.lay.nothing as i64, out);
                self.ld(3, slot, 0);
                self.a.store_at(0, 0, 3);
                self.ld(3, slot, HELD);
                self.a.store_at(0, HELD, 3);
                self.st_kind(slot, self.lay.nothing);
                self.a.number(3, 0);
                self.put_truth(state + 1, 3);
                self.a.bind(done);
            }
            // Something that may be nothing, looked at: which way to go.
            Ins::IfNothing(r, to) | Ins::IfSome(r, to) => {
                self.ld_byte(0, r, 0);
                self.a.number(1, self.lay.nothing as i64);
                let to = self.to(to);
                self.a.if_cmp(if matches!(ins, Ins::IfNothing(..)) { Cond::Eq } else { Cond::Ne }, 0, 1, to);
            }
            // How many items a list has (a text's letters and a table's entries are the
            // interpreter's to count).
            Ins::Count(d, s) if self.free(d, Whole) => {
                let out = self.out(pc);
                let (tag, len) = match self.on_bytes(pc) {
                    0 => (self.lay.list, self.lay.len),
                    size => (self.packed(size), self.lay.b_len),
                };
                self.ld_byte(0, s, 0);
                self.a.number(1, tag as i64);
                self.a.if_cmp(Cond::Ne, 0, 1, out);
                self.ld(0, s, HELD);
                self.a.load_at(2, 0, len);
                self.put_whole(d, 2);
            }
            // A whole number, a number or a truth added to the end of a list held only
            // here that has room for it. A list held elsewhere too (which gets a copy of
            // its own first) or a full one (which moves to a bigger place) is the
            // interpreter's. The item is written before the count says it's there.
            Ins::Push(list, src) if self.kind(src) != Other => {
                let out = self.out(pc);
                self.ld_byte(0, list, 0);
                self.a.if_cmp_k(Cond::Ne, 0, self.lay.list as i64, out);
                self.ld(0, list, HELD);
                self.own_room(list, false, out);
                self.a.load_at(2, 0, self.lay.items);
                self.a.step_on(2, 1);
                self.ld(3, src, 0);
                self.a.store_at(2, 0, 3);
                let v = self.src(src, 3);
                self.a.store_at(2, HELD, v);
                self.a.sum_k(false, 1, 1, 1, out);
                self.a.store_at(0, self.lay.len, 1);
            }
            // Anything else added to the end of a list held only here that has room: moved in
            // from a working place, or one more holder of it from one of the function's names.
            Ins::Push(list, src) if self.on_bytes(pc) == 0 && src != list => {
                let out = self.out(pc);
                self.ld_byte(0, list, 0);
                self.a.if_cmp_k(Cond::Ne, 0, self.lay.list as i64, out);
                self.ld(0, list, HELD);
                self.own_room(list, false, out);
                if src < self.chunk.locals {
                    if self.held(src) != Holds::Counted {
                        // (Whatever it is, in registers 2 and 3; the list's count stays in 1.)
                        self.held_more(At::Place(src), true);
                        self.ld(0, list, HELD);
                        self.put_last();
                        self.ld(0, list, HELD);
                        self.a.one_more(1, 1);
                        self.a.store_at(0, self.lay.len, 1);
                        return true;
                    }
                    // (One more holder. The list and its count stay in their registers.)
                    self.hold(src);
                }
                self.a.load_at(2, 0, self.lay.items);
                self.a.step_on(2, 1);
                self.copy_to(At::On(2, 0), src);
                self.a.one_more(1, 1);
                self.a.store_at(0, self.lay.len, 1);
                if src >= self.chunk.locals {
                    self.st_kind(src, self.lay.nothing);
                }
            }
            Ins::Put(p, src) => return self.put_item(pc, p, src),
            Ins::Do(tree) if self.chunk.exprs.get(tree as usize).and_then(removed_last).is_some() => {
                let Some(l) = self.chunk.exprs.get(tree as usize).and_then(removed_last) else { return false };
                return self.remove_last(pc, l, None);
            }
            Ins::Do(tree) if self.chunk.exprs.get(tree as usize).and_then(removed_at).is_some() => {
                let Some((l, n)) = self.chunk.exprs.get(tree as usize).and_then(removed_at) else { return false };
                return self.remove_last(pc, l, Some(n));
            }
            Ins::Do(tree) if self.chunk.exprs.get(tree as usize).and_then(emptied).is_some() => {
                let Some((slot, field)) = self.chunk.exprs.get(tree as usize).and_then(emptied) else { return false };
                return self.empty_here(pc, slot, field);
            }
            Ins::Do(tree) if self.chunk.exprs.get(tree as usize).and_then(added_to_field).is_some() => {
                let Some((r, k, v, take)) = self.chunk.exprs.get(tree as usize).and_then(added_to_field) else { return false };
                return self.add_to_field(pc, r, k, v, take);
            }
            Ins::Call(f, args, d) => return self.call(pc, f, args, d),
            // (The first place a call's handed to change: the call, made from here.)
            Ins::Open(_) => return self.handing(pc),
            Ins::Return(r) => return self.give_back(pc, Some(r)),
            Ins::ReturnNothing => return self.give_back(pc, None),
            _ => return false,
        }
        true
    }

    /// An item of a list that's a field of one of the function's records, set to a whole
    /// number, a number or a truth (`c.quick[j + 1] = v`; the item's number is in a place).
    /// The record and the list must each be held only here (else they're the
    /// interpreter's, which gives each its own copy first), and what the item held is
    /// written over only if it's of the same kind (nothing to let go of).
    fn put_item(&mut self, pc: usize, p: u32, src: u32) -> bool {
        let Some(Place::Item(inner, index, _)) = self.chunk.places.get(p as usize) else { return false };
        let (Place::Field(record, k), Expr::Local(i) | Expr::Take(i)) = (&**inner, &**index) else { return false };
        let Place::Local(r) = **record else { return false };
        let (k, i) = (*k, *i);
        let tag = match self.kind(src) {
            Kind::Whole => Some(self.lay.whole),
            Kind::Number => Some(self.lay.number),
            Kind::Truth => Some(self.lay.truth),
            _ => None,
        };
        if self.kind(i) != Kind::Whole || k >= FIELDS || src == r {
            return false;
        }
        let out = self.out(pc);
        let size = self.on_bytes(pc);
        if size != 0 {
            // (A list of numbers of a size: the number has to fit.)
            if tag != Some(self.lay.whole) {
                return false;
            }
            let base = self.fields_at(r, Some(out));
            self.a.load_byte_at(2, base, self.field(k));
            self.a.if_cmp_k(Cond::Ne, 2, self.packed(size) as i64, out);
            self.a.load_at(0, base, self.field(k) + HELD);
            self.a.load_at(2, 0, 0);
            self.a.if_cmp_k(Cond::Ne, 2, 1, out);
            let at = self.src(i, 1);
            self.a.less_one(1, at);
            self.a.load_at(2, 0, self.lay.b_len);
            self.a.if_below(1, 2, false, out);
            let v = self.src(src, 3);
            self.fits_size(v, size, out);
            self.a.load_at(2, 0, self.lay.b_items);
            self.a.step_sized(2, 1, size);
            self.a.store_sized(2, 0, v, size);
            return true;
        }
        let base = self.fields_at(r, Some(out));
        self.a.load_byte_at(2, base, self.field(k));
        self.a.if_cmp_k(Cond::Ne, 2, self.lay.list as i64, out);
        self.a.load_at(0, base, self.field(k) + HELD);
        self.a.load_at(2, 0, 0);
        self.a.if_cmp_k(Cond::Ne, 2, 1, out);
        let at = self.src(i, 1);
        self.a.less_one(1, at);
        self.a.load_at(2, 0, self.lay.len);
        self.a.if_below(1, 2, false, out);
        self.a.load_at(0, 0, self.lay.items);
        self.a.step_on(0, 1);
        let Some(tag) = tag else {
            // (Anything else: what the item held is let go of first.)
            self.a.plus(3, 0, 0);
            self.put_over(src, |m| {
                let base = m.fields_at(r, None);
                m.a.load_at(0, base, m.field(k) + HELD);
                let at = m.src(i, 1);
                m.a.less_one(1, at);
                m.a.load_at(0, 0, m.lay.items);
                m.a.step_on(0, 1);
                At::On(0, 0)
            });
            return true;
        };
        self.a.load_byte_at(2, 0, 0);
        self.a.number(3, tag as i64);
        self.a.if_cmp(Cond::Ne, 2, 3, out);
        self.ld(3, src, 0);
        self.a.store_at(0, 0, 3);
        let v = self.src(src, 3);
        self.a.store_at(0, HELD, v);
        true
    }

    /// What a place holds (something that isn't a number or a truth for sure) put where something
    /// was whose address is in register 3: that's let go of, and it's moved there from a working
    /// place, or held once more. `to`: where it goes worked out again, in registers 0 and 1.
    fn put_over(&mut self, src: u32, to: impl Fn(&mut Self) -> At) {
        let any = self.held(src) != Holds::Counted;
        self.a.call(if any { self.shared.let_go_any } else { self.shared.let_go });
        if src >= self.chunk.locals {
            let to = to(self);
            self.copy_to(to, src);
            self.st_kind(src, self.lay.nothing);
        } else {
            self.held_more(At::Place(src), any);
            let to = to(self);
            self.a.store_two(to, 2, 3);
        }
    }

    /// What's in registers 2 and 3 put at the end of a list that has room for it, whose address is
    /// in register 0: how many items it has is in 1.
    fn put_last(&mut self) {
        self.a.load_at(0, 0, self.lay.items);
        self.a.step_on(0, 1);
        self.a.store_two(At::On(0, 0), 2, 3);
    }

    /// Something read out of a list or a record that's itself a field of a record, or one of
    /// the program's own values, by the three instructions that is: it into a working place, what's
    /// wanted out of that (an item, how many there are, a field), and the place emptied. Done
    /// here as one, reading where it lies: nothing gets one more holder and one fewer again.
    /// False, with nothing written, if they aren't that.
    fn out_of(&mut self, pc: usize, t: u32, from: Whence) -> bool {
        let ops = &self.chunk.ops;
        let (Some(next), Some(Ins::Clear(c))) = (ops.get(pc + 1).copied(), ops.get(pc + 2).copied()) else { return false };
        let known = match from {
            Whence::Field(_, field) => field < FIELDS,
            Whence::Constant(k) => k < FIELDS,
        };
        if c != t || t < self.chunk.locals || !known || !self.clear(t) || self.reads() != Kind::Counted || self.aimed.get(pc + 1) != Some(&false) || self.aimed.get(pc + 2) != Some(&false) {
            return false;
        }
        // (What's asked of the second instruction is asked as it's come to.)
        self.pc = pc + 1;
        let (reads, size) = (self.reads(), self.on_bytes(pc + 1));
        // (The record it's read out of isn't let go of to make way for what's read.)
        let fits = |m: &Self, d: u32| d != t && (reads.plain() && m.free(d, reads) || reads == Kind::Counted && m.takes_counted(d) && !matches!(from, Whence::Field(record, _) if record == d));
        let fine = match next {
            Ins::Item(d, l, i) => l == t && i != t && self.kind(i) == Kind::Whole && fits(self, d) && (size == 0 || reads == Kind::Whole),
            Ins::Count(d, l) => l == t && d != t && self.free(d, Kind::Whole),
            Ins::Field(d, l, k) => l == t && k < FIELDS && fits(self, d),
            _ => false,
        };
        let let_go = match next {
            Ins::Item(d, ..) | Ins::Field(d, ..) if reads == Kind::Counted && self.held(d) == Holds::Counted => Some(d),
            _ => None,
        };
        self.pc = pc;
        if !fine {
            return false;
        }
        // Where the value that's read out of is: the register its address is in, and how
        // many bytes on.
        let place = |m: &mut Self| match from {
            Whence::Field(record, field) => (m.fields_at(record, None), m.field(field)),
            Whence::Constant(k) => {
                m.a.ctx_load(0, CTX_CONSTANTS);
                (0, k * VALUE)
            }
        };
        if let Ins::Field(d, _, k) = next {
            if let Some(d) = let_go {
                self.let_go(d);
            }
            let (base, at) = place(self);
            self.a.load_at(0, base, at + HELD);
            self.put_read(pc + 1, d, At::On(0, self.field(k)), 0);
            return self.three_done();
        }
        let out = self.out(pc);
        let kind = if size != 0 { self.packed(size) } else { self.lay.list };
        let (len, items) = if size != 0 { (self.lay.b_len, self.lay.b_items) } else { (self.lay.len, self.lay.items) };
        let (base, at) = place(self);
        self.a.load_byte_at(2, base, at);
        self.a.if_cmp_k(Cond::Ne, 2, kind as i64, out);
        self.a.load_at(0, base, at + HELD);
        match next {
            Ins::Item(d, _, i) => {
                let n = self.src(i, 1);
                self.a.less_one(1, n);
                self.a.load_at(2, 0, len);
                self.a.if_below(1, 2, false, out);
                if let Some(d) = let_go {
                    // (There is such an item, so what was in its place can go; and then the way
                    // to it again.)
                    self.let_go(d);
                    let (base, at) = place(self);
                    self.a.load_at(0, base, at + HELD);
                    let n = self.src(i, 1);
                    self.a.less_one(1, n);
                }
                self.a.load_at(0, 0, items);
                if size != 0 {
                    self.a.step_sized(0, 1, size);
                } else {
                    self.a.step_on(0, 1);
                }
                self.put_read(pc + 1, d, At::On(0, 0), size);
            }
            Ins::Count(d, _) => match self.dest_at(pc + 1, d) {
                Some(r) => self.a.load_at(r, 0, len),
                None => {
                    self.a.load_at(3, 0, len);
                    self.put_whole(d, 3);
                }
            },
            _ => return false,
        }
        self.three_done()
    }

    fn three_done(&mut self) -> bool {
        self.skip = 2;
        true
    }

    /// What the instruction at `pc` reads, by its type, from where it is into its place (one
    /// that has nothing to let go of): `size`, bytes each, where it's from a list of numbers of
    /// a size. Register 0 may be where it is; all the working registers may be anything after.
    fn put_read(&mut self, pc: usize, d: u32, from: At, size: u8) {
        let reads = self.chunk.reads.get(pc).copied().unwrap_or(Kind::Other);
        let At::On(base, at) = from else { return };
        match reads {
            Kind::Whole => match (self.dest_at(pc, d), size) {
                (Some(r), 0) => self.a.load_at(r, base, at + HELD),
                (Some(r), size) => self.a.load_sized(r, base, at, size),
                (None, size) => {
                    if size == 0 {
                        self.a.load_at(3, base, at + HELD);
                    } else {
                        self.a.load_sized(3, base, at, size);
                    }
                    self.put_whole(d, 3);
                }
            },
            Kind::Counted => self.fetch(from, d),
            _ => self.copy_from(d, from),
        }
    }

    /// `dest`, asked as the instruction at `pc` would ask it.
    fn dest_at(&mut self, pc: usize, d: u32) -> Option<u8> {
        let now = core::mem::replace(&mut self.pc, pc);
        let to = self.dest(d, false);
        self.pc = now;
        to
    }

    /// The place whose whole number a tree makes a number of, if that's what it does.
    fn made_number(&self, tree: u32) -> Option<u32> {
        match self.chunk.exprs.get(tree as usize) {
            Some(Expr::Builtin(super::code::Builtin::WholeToNumber, args, _)) => match args.as_slice() {
                [Arg::Value(Expr::Local(s) | Expr::Take(s))] => Some(*s),
                _ => None,
            },
            _ => None,
        }
    }

    /// Has `one` code of its own for a tree worked out into a place, where Rust would be asked
    /// to otherwise (`helps`): a whole number, a number, one of the program's own values?
    fn plain_tree(&self, tree: u32, d: u32) -> bool {
        match self.chunk.exprs.get(tree as usize) {
            Some(Expr::Whole(_)) => self.free(d, Kind::Whole),
            Some(Expr::Number(_)) => self.free(d, Kind::Number),
            Some(Expr::Constant(k)) => *k < FIELDS && (self.free(d, self.reads()) || self.reads() == Kind::Counted && self.takes_counted(d)),
            _ => false,
        }
    }

    /// Is this tree a value machine code makes itself (`make_value`): a record, a case that holds
    /// things or a list, no bigger than there's a stock for, each of its parts a value written
    /// out, a place's or one of the program's own; or a text written out, or nothing? Not one
    /// that's put in a place it's made from.
    fn made_here(&self, tree: u32, d: u32) -> bool {
        let Some(e) = self.chunk.exprs.get(tree as usize) else { return false };
        let of = match e {
            Expr::Record(_, of) => of,
            Expr::Case(c, k, of) if !of.is_empty() && *c <= 0xFFFF && *k <= 0xFFFF => of,
            Expr::List(of) => of,
            Expr::Text(_) | Expr::Nothing => return true,
            _ => return false,
        };
        let most = if matches!(e, Expr::List(_)) { STOCKED / 16 } else { STOCKED / 16 - 1 };
        of.len() <= most && helps(e) && !of.iter().any(|x| matches!(x, Expr::Local(s) | Expr::Take(s) if *s == d))
    }

    /// The same made, and put in its place.
    fn make_value(&mut self, pc: usize, tree: u32, d: u32) -> bool {
        let chunk = self.chunk;
        let Some(e) = chunk.exprs.get(tree as usize) else { return false };
        // What's in the place goes first: its memory may be what this is made in. (If it can't be
        // made here after all, the interpreter makes it, and finds the place empty.)
        match self.held(d) {
            Holds::Counted => self.let_go(d),
            Holds::Other => self.let_go_any(d),
            _ => {}
        }
        let mut text = self.texts.get(tree as usize).copied().unwrap_or(0);
        let word = match e {
            Expr::Nothing => {
                self.st_kind(d, self.lay.nothing);
                return true;
            }
            Expr::Text(_) => {
                self.text_written(text);
                self.release(d);
                self.a.store_two(At::Place(d), 2, 3);
                return true;
            }
            Expr::List(of) if of.is_empty() => {
                // (The place holds nothing, or something plain that's been used.)
                let out = self.out(pc);
                self.st_kind(d, self.lay.nothing);
                self.a.frame_plus(3, d * VALUE);
                self.a.call(self.shared.empty);
                self.a.if_zero(0, true, out);
                return true;
            }
            Expr::Record(r, _) => self.lay.record as i64 | (*r as i64) << (self.lay.record_at as u32 * 8),
            Expr::Case(c, k, _) => self.lay.case as i64 | (*c as i64) << (self.lay.choice_at as u32 * 8) | (*k as i64) << (self.lay.case_at * 8),
            _ => self.lay.list as i64,
        };
        let (Expr::Record(_, of) | Expr::Case(_, _, of) | Expr::List(of)) = e else { return false };
        let list = matches!(e, Expr::List(_));
        let out = self.out(pc);
        // Its memory, in register 1: where its things go begins so far into it.
        let begins = if list { 0 } else { self.lay.fields };
        self.a.number(0, (begins + of.len() as u32 * VALUE) as i64);
        self.a.call(if list { self.shared.list } else { self.shared.row });
        self.a.if_zero(1, true, out);
        for (k, x) in of.iter().enumerate() {
            let to = At::On(1, begins + k as u32 * VALUE);
            self.put_part(to, x, text);
            text += matches!(x, Expr::Text(_)) as u32;
        }
        if list {
            self.a.ctx_load(1, CTX_ASIDE + 16);
        }
        self.release(d);
        self.a.number(0, word);
        self.a.store_two(At::Place(d), 0, 1);
        true
    }

    /// One of the parts a value is made of, written where it goes, an address from register 1
    /// (which stays as it is). `text`: which of the program's texts it is, if it's one.
    fn put_part(&mut self, to: At, x: &Expr, text: u32) {
        match *x {
            Expr::Whole(v) => {
                self.a.number(0, v);
                self.a.store_whole(to, self.lay.whole, 0);
            }
            Expr::Number(v) => {
                self.a.number(0, v.to_bits() as i64);
                self.a.store_whole(to, self.lay.number, 0);
            }
            Expr::Truth(v) => {
                let At::On(base, at) = to else { return };
                self.a.number(0, self.lay.truth as i64 | (v as i64) << (TRUTH * 8));
                self.a.store_at(base, at, 0);
            }
            Expr::Local(s) | Expr::Take(s) => {
                let taken = matches!(x, Expr::Take(_));
                match self.held(s) {
                    h @ (Holds::Counted | Holds::Other) => {
                        if taken {
                            self.copy_to(to, s);
                            self.st_kind(s, self.lay.nothing);
                        } else {
                            self.held_more(At::Place(s), h == Holds::Other);
                            self.a.store_two(to, 2, 3);
                        }
                    }
                    _ => self.copy_to(to, s),
                }
            }
            Expr::Constant(k) => {
                self.a.ctx_load(3, CTX_CONSTANTS);
                self.held_more(At::On(3, k * VALUE), true);
                self.a.store_two(to, 2, 3);
            }
            Expr::Text(_) => {
                self.text_written(text);
                self.a.store_two(to, 2, 3);
            }
            _ => {
                let At::On(base, at) = to else { return };
                self.a.store_kind_at(base, at, self.lay.nothing);
            }
        }
    }

    /// One of the texts written out in the program, in registers 2 and 3, held once more.
    fn text_written(&mut self, which: u32) {
        self.a.ctx_load(3, CTX_TEXTS);
        self.held_more(At::On(3, which * VALUE), false);
    }

    /// What's somewhere, in registers 2 and 3, with one more holder if it's counted (`any`: it may
    /// be anything; else it's something counted, or nothing). Register 0 may be anything after.
    fn held_more(&mut self, from: At, any: bool) {
        self.fields_of = self.fields_of.map(|(s, _)| (s, false));
        match from {
            At::Place(slot) => self.a.frame_plus(3, slot * VALUE),
            At::On(r, bytes) => self.a.plus(3, r, bytes),
        }
        self.a.call(if any { self.shared.fetch_any } else { self.shared.fetch });
    }

    /// A working place that can be written over without a thought, whatever goes there.
    fn clear(&self, slot: u32) -> bool {
        slot >= self.chunk.locals && matches!(self.held(slot), Holds::Empty | Holds::Whole | Holds::Number | Holds::Truth | Holds::Plain)
    }

    /// A call of one of the program's functions, made here: a frame for it after this
    /// one, what it's handed moved in, a note of where to come back to, and into its
    /// machine code. Back to the interpreter at this instruction (which then makes the
    /// call itself, or says why not) if there's no room for the note or the frame, or no
    /// rounds left.
    fn call(&mut self, pc: usize, f: u32, args: u32, d: u32) -> bool {
        // (A function handed something to change: only with its places, `handing`.)
        if self.code.chunks.get(f as usize).is_some_and(|c| c.changes.iter().any(|c| *c)) {
            return false;
        }
        self.call_handing(pc, pc, f, args, d, &[])
    }

    /// A call handed places to change (`Open` for each, then `Call`), made here: where
    /// each place is one of this function's names, or a field of a record one of them is
    /// (or of a record in that), opened one after another just before the call, and nothing
    /// comes to the instructions between from elsewhere. What's handed over is moved into
    /// the new frame and moved back when the function is done in machine code; where it's
    /// done by the interpreter instead (a failure, or something machine code doesn't do),
    /// the interpreter puts it back, from the call's note (`run.rs`). Back to the
    /// interpreter at the first `Open` if anything's missing (a record held elsewhere too
    /// among it: it needs a copy first): it opens them and makes the call itself.
    fn handing(&mut self, first: usize) -> bool {
        let ops = &self.chunk.ops;
        let mut places: Vec<Handed> = Vec::new();
        let mut at = first;
        while let Some(Ins::Open(p)) = ops.get(at).copied() {
            if at > first && self.aimed.get(at) != Some(&false) {
                return false;
            }
            let Some(place) = self.chunk.places.get(p as usize).and_then(handed_place) else { return false };
            if place.slot >= self.chunk.locals || places.iter().any(|p| !p.apart(&place)) {
                return false;
            }
            places.push(place);
            at += 1;
        }
        let Some(Ins::Call(f, args, d)) = ops.get(at).copied() else { return false };
        let Some(callee) = self.code.chunks.get(f as usize) else { return false };
        let params: Vec<u32> = callee.changes.iter().enumerate().filter(|(_, c)| **c).map(|(k, _)| k as u32).collect();
        if self.aimed.get(at) != Some(&false) || params.is_empty() || params.len() != places.len() || places.iter().any(|p| p.slot == d) {
            return false;
        }
        let handed: Vec<(Handed, u32)> = places.into_iter().zip(params).collect();
        // (The call reads and writes the frame: nothing kept in registers across it.)
        let live = self.live_in[first];
        self.flush(live);
        self.forget();
        self.snap.clear();
        self.keeping = false;
        if !self.call_handing(first, at, f, args, d, &handed) {
            return false;
        }
        self.skip = at - first;
        true
    }

    /// A call made here (`call`, `handing`): back to the interpreter at `first` if it
    /// can't be.
    fn call_handing(&mut self, first: usize, pc: usize, f: u32, args: u32, d: u32, handed: &[(Handed, u32)]) -> bool {
        let Some(callee) = self.code.chunks.get(f as usize) else { return false };
        if self.chunk.part || !self.callable.get(f as usize).copied().unwrap_or(false) || callee.params > callee.slots {
            return false;
        }
        // The answer is written into its place when the function is done, with nothing
        // let go of first: it has to be a place where that's right. One that may hold
        // something that has to be let go of is emptied first.
        let gives_plain = callee.gives.is_some_and(|k| k.plain());
        let ready = d == NOWHERE || if gives_plain { self.free(d, callee.gives.unwrap_or_default()) } else { self.clear(d) };
        let readied = !ready && (!gives_plain || d >= self.chunk.locals) && matches!(self.held(d), Holds::Counted | Holds::Other);
        if !ready && !readied {
            return false;
        }
        if readied {
            if self.held(d) == Holds::Counted {
                self.let_go(d);
            } else {
                self.let_go_any(d);
            }
        }
        // (Each record something's taken out of is there, and held only here, or made so.)
        if handed.iter().any(|(p, _)| !p.fields.is_empty()) {
            let own = self.owning(first);
            for (place, _) in handed.iter().filter(|(p, _)| !p.fields.is_empty()) {
                self.way_to(place, Some(own));
            }
        }
        let back = self.a.label();
        // Room for one more note, and for the frame? Then it's written (`Shared::calling`);
        // else back to the interpreter, which finds nothing done.
        self.a.number(FIRST_KEPT, first as i64);
        self.a.number(FIRST_KEPT + 1, (callee.slots * VALUE) as i64);
        self.a.number(FIRST_KEPT + 2, f as i64 | (pc as i64 + 1) << 32);
        self.a.number(FIRST_KEPT + 3, d as i64);
        self.a.address(FIRST_KEPT + 4, back);
        self.a.frame_plus(2, self.chunk.slots * VALUE);
        self.a.call(self.shared.calling);
        // What it's handed is moved into the new frame's first places (and gone from
        // here): a value from where it was worked out, a place to change from the name it
        // is, or the field. Its other places hold nothing already: the room past a frame is kept so
        // (`run.rs`: `Stack`), by the interpreter and by every function that gives back
        // here (`give_back`), so a frame is made by saying where it is.
        for k in 0..callee.params {
            let place = handed.iter().find(|(_, p)| *p == k).map(|(place, _)| place);
            if let Some(field) = place.and_then(|p| p.fields.last()) {
                self.way_to(place.unwrap_or(&Handed::default()), None);
                self.a.copy16(At::On(2, k * VALUE), At::On(0, self.field(*field)));
                self.a.store_kind_at(0, self.field(*field), self.lay.nothing);
                continue;
            }
            let from = place.map_or(args + k, |p| p.slot);
            self.a.copy16(At::On(2, k * VALUE), At::Place(from));
            self.st_kind(from, self.lay.nothing);
        }
        self.a.set_frame(2);
        self.a.jump(self.entries[f as usize]);
        self.a.bind(back);
        // Given back in machine code: what was handed over to change, back from the
        // function's frame (just past this one, as it left it) to the names it came from
        // (or the fields: their records are as they were, no one else having had them),
        // and its places there left holding nothing, as the function left the rest.
        if !handed.is_empty() {
            self.a.frame_plus(2, self.chunk.slots * VALUE);
            for (place, k) in handed {
                match place.fields.last() {
                    None => self.copy_from(place.slot, At::On(2, k * VALUE)),
                    Some(field) => {
                        self.way_to(place, None);
                        self.a.copy16(At::On(0, self.field(*field)), At::On(2, k * VALUE));
                    }
                }
                self.a.store_kind_at(2, k * VALUE, self.lay.nothing);
            }
        }
        true
    }

    /// The record whose field a place to change is, into register 0. `mine`: to there
    /// unless it and every record on the way to it is one, held only here; register 2 may
    /// be anything after then, and is left alone otherwise.
    fn way_to(&mut self, place: &Handed, mine: Option<Label>) {
        if let Some(out) = mine {
            self.ld_byte(2, place.slot, 0);
            self.a.if_cmp_k(Cond::Eq, 2, self.lay.nothing as i64, out);
        }
        self.row(place.slot, mine);
        for field in place.fields.iter().rev().skip(1).rev() {
            if let Some(out) = mine {
                self.a.load_byte_at(2, 0, self.field(*field));
                self.a.if_cmp_k(Cond::Eq, 2, self.lay.nothing as i64, out);
            }
            self.a.load_at(0, 0, self.field(*field) + HELD);
            if let Some(out) = mine {
                self.a.load_at(2, 0, 0);
                self.a.if_cmp_k(Cond::Ne, 2, 1, out);
            }
        }
    }

    /// One more holder of what a place holds, something counted or nothing (`Shared::hold`).
    /// Registers 2 and 3 may be anything after.
    fn hold(&mut self, slot: u32) {
        // (Whatever it is, it may be the record whose fields' address is kept.)
        self.fields_of = self.fields_of.map(|(s, _)| (s, false));
        self.a.frame_plus(3, slot * VALUE);
        self.a.call(self.shared.hold);
    }

    /// A value that's something counted or nothing, from wherever it is into a place that
    /// has nothing to let go of: one more holder of it (`Shared::fetch`). Registers 0, 2 and 3
    /// may be anything after.
    fn fetch(&mut self, from: At, to: u32) {
        self.held_more(from, false);
        self.release(to);
        self.a.store_two(At::Place(to), 2, 3);
    }

    /// Is a place one that something counted can be put in: empty of anything counted
    /// (a working place), or holding something counted that's let go of first?
    fn takes_counted(&self, slot: u32) -> bool {
        self.clear(slot) || self.held(slot) == Holds::Counted
    }

    /// The step of the `for` whose `RangeNext` is at `pc`, where it's written out: the
    /// instruction before puts it in its place (`lower.rs` does, for a step written out or
    /// none), and nothing writes that place while the loop goes round (it's the loop's own).
    fn step_of(&self, pc: usize) -> Option<i64> {
        let Some(&Ins::RangeNext(r, _, _)) = self.chunk.ops.get(pc) else { return None };
        match self.chunk.ops.get(pc.checked_sub(1)?) {
            Some(&Ins::Small(s, k)) if s == r + 2 && k != 0 => Some(k as i64),
            _ => None,
        }
    }

    /// A working place an instruction writes a value into (and doesn't read), that may
    /// hold something on some way here (a list left in it by a `return` out of a loop, the
    /// way being followed, say): room made in it first, so the instruction is made as if
    /// it held nothing: whatever is in it that has to be let go of is. If the instruction
    /// is the interpreter's after all, it finds the place emptied, which it would have
    /// written over anyway.
    fn make_room(&mut self, pc: usize, ins: Ins) {
        let d = match ins {
            Ins::Small(d, _) | Ins::Number(d, _) | Ins::Truth(d, _) | Ins::Move(d, _) | Ins::Take(d, _) | Ins::Not(d, _) | Ins::Count(d, _) | Ins::Field(d, _, _) | Ins::Item(d, _, _) | Ins::Binary(_, d, _, _) | Ins::BinaryK(_, d, _, _) | Ins::BinaryF(_, d, _, _) => d,
            Ins::Eval(tree, d) if self.made_number(tree).is_some() || matches!(self.chunk.exprs.get(tree as usize), Some(Expr::Whole(_) | Expr::Number(_) | Expr::Constant(_))) => d,
            _ => return,
        };
        if d < self.chunk.locals || d == NOWHERE {
            return;
        }
        let held = self.held(d);
        if !matches!(held, Holds::Counted | Holds::Other) {
            return;
        }
        let (mut r, mut w) = (Vec::new(), Vec::new());
        if !uses(self.chunk, ins, &mut r, &mut w) || r.contains(&d) {
            return;
        }
        if held == Holds::Counted {
            self.let_go(d);
        } else {
            self.let_go_any(d);
        }
        if let Some(h) = self.holds.get_mut(pc).and_then(|row| row.get_mut((d - self.chunk.locals) as usize)) {
            *h = Holds::Empty;
        }
    }

    /// `add(change r.f, v)`: something added to the end of a list that's a field of a record
    /// in a place of this frame, the record and the list each held only here, as `Push` adds
    /// to a list of the function's own. A full list is made room in by Rust (`help`); a list
    /// of bytes, or one held elsewhere too, is the interpreter's, with nothing done.
    fn add_to_field(&mut self, pc: usize, r: u32, k: u32, v: u32, take: bool) -> bool {
        let plain = self.kind(v) != Kind::Other;
        let counted = self.held(v) == Holds::Counted;
        if k >= FIELDS || v == r || take && v < self.chunk.locals {
            return false;
        }
        let out = self.out(pc);
        // The record (there, held only here), then its field's list, into register 0; its
        // count into 1. (A list held elsewhere too gets its own copy from Rust, as a full one
        // gets room: `HELP_GROW`.)
        self.ld_byte(2, r, 0);
        self.a.if_cmp_k(Cond::Eq, 2, self.lay.nothing as i64, out);
        self.row(r, Some(out));
        self.a.load_byte_at(2, 0, self.field(k));
        self.a.if_cmp_k(Cond::Ne, 2, self.lay.list as i64, out);
        self.a.load_at(0, 0, self.field(k) + HELD);
        let (slow, fits) = (self.a.label(), self.a.label());
        self.a.load_at(2, 0, 0);
        self.a.if_cmp_k(Cond::Ne, 2, 1, slow);
        self.a.load_at(1, 0, self.lay.len);
        self.a.load_at(2, 0, self.lay.room);
        self.a.if_below(1, 2, true, fits);
        self.a.bind(slow);
        self.ask_room(out, true);
        self.fields_of = None;
        // (The list again: it may be another one now.)
        self.row(r, None);
        self.a.load_at(0, 0, self.field(k) + HELD);
        self.a.load_at(1, 0, self.lay.len);
        self.a.bind(fits);
        if !(plain || counted || take) {
            // (Whatever it is, in registers 2 and 3; the list's count stays in 1.)
            self.held_more(At::Place(v), true);
            self.row(r, None);
            self.a.load_at(0, 0, self.field(k) + HELD);
            self.put_last();
            self.row(r, None);
            self.a.load_at(0, 0, self.field(k) + HELD);
            self.a.one_more(1, 1);
            self.a.store_at(0, self.lay.len, 1);
            return true;
        }
        if counted && !take {
            // (One more holder. The list and its count stay in their registers.)
            self.hold(v);
        }
        self.a.load_at(2, 0, self.lay.items);
        self.a.step_on(2, 1);
        self.copy_to(At::On(2, 0), v);
        self.a.one_more(1, 1);
        self.a.store_at(0, self.lay.len, 1);
        if take {
            self.st_kind(v, self.lay.nothing);
        }
        true
    }

    /// `remove(change l, count(l))`: the last item of one of the function's lists taken off,
    /// the list held only here, and the item let go of (one holder fewer). An empty list, one
    /// held elsewhere too, or an item whose last holder this is (Rust lets it go): the
    /// interpreter's, with nothing done.
    /// (`at`: `remove(change l, n)` with the item's number in a place, `removed_at`: the same
    /// where that number is how many there are; any other item is Rust's, with nothing done.)
    fn remove_last(&mut self, pc: usize, l: u32, at: Option<u32>) -> bool {
        let item = self.reads();
        if !(item.plain() || item == Kind::Counted) || l >= self.chunk.locals || at.is_some_and(|n| self.kind(n) != Kind::Whole) {
            return false;
        }
        let out = self.out(pc);
        self.ld_byte(0, l, 0);
        self.a.if_cmp_k(Cond::Ne, 0, self.lay.list as i64, out);
        self.ld(0, l, HELD);
        self.a.load_at(2, 0, 0);
        self.a.if_cmp_k(Cond::Ne, 2, 1, out);
        self.a.load_at(1, 0, self.lay.len);
        self.a.if_zero(1, true, out);
        if let Some(n) = at {
            let n = self.src(n, 2);
            self.a.if_cmp(Cond::Ne, n, 1, out);
        }
        self.a.less_one(1, 1);
        if item == Kind::Counted {
            let done = self.a.label();
            self.a.load_at(2, 0, self.lay.items);
            self.a.step_on(2, 1);
            self.a.load_byte_at(3, 2, 0);
            self.a.if_cmp_k(Cond::Eq, 3, self.lay.nothing as i64, done);
            self.a.load_at(3, 2, HELD);
            self.a.if_zero(3, true, done);
            self.a.load_at(2, 3, 0);
            self.a.if_cmp_k(Cond::Lt, 2, 2, out);
            self.a.sum_k(true, 2, 2, 1, out);
            self.a.store_at(3, 0, 2);
            self.a.bind(done);
        }
        self.a.store_at(0, self.lay.len, 1);
        true
    }

    /// `name = []` and `r.field = []` (`emptied`). A list of whole numbers, numbers or truths,
    /// held only here and without much room, is emptied where it is: it has no items now, and
    /// keeps its room. Anything else there (a list of things to let go of, one held elsewhere
    /// too, nothing yet) is for the piece every function shares (`Shared::empty`), by the place's
    /// address; and what that leaves (a list with much room, no more to be made without asking),
    /// and a record held elsewhere too, is Rust's, as the interpreter does it (`run.rs`:
    /// `Builtin::Empty`, which goes by the same).
    fn empty_here(&mut self, pc: usize, slot: u32, field: Option<u32>) -> bool {
        if slot >= self.chunk.locals || field.is_some_and(|k| k >= FIELDS) {
            return false;
        }
        let out = self.out(pc);
        let (other, done) = (self.a.label(), self.a.label());
        let plain = self.reads().plain();
        if field.is_some() {
            // (The record, there and held only here.)
            self.ld_byte(2, slot, 0);
            self.a.if_cmp_k(Cond::Eq, 2, self.lay.nothing as i64, out);
            self.row(slot, Some(out));
        }
        if plain {
            match field {
                None => {
                    self.ld_byte(0, slot, 0);
                    self.a.if_cmp_k(Cond::Ne, 0, self.lay.list as i64, other);
                    self.ld(0, slot, HELD);
                }
                Some(k) => {
                    self.a.load_byte_at(2, 0, self.field(k));
                    self.a.if_cmp_k(Cond::Ne, 2, self.lay.list as i64, other);
                    self.a.load_at(0, 0, self.field(k) + HELD);
                }
            }
            self.a.load_at(2, 0, 0);
            self.a.if_cmp_k(Cond::Ne, 2, 1, other);
            self.a.load_at(2, 0, self.lay.room);
            self.a.if_cmp_k(Cond::Gt, 2, (super::run::ROOM_KEPT / super::run::VALUE) as i64, other);
            self.a.number(1, 0);
            self.a.store_at(0, self.lay.len, 1);
            self.a.jump(done);
            self.a.bind(other);
        }
        match field {
            None => self.a.frame_plus(3, slot * VALUE),
            Some(k) => {
                if plain {
                    self.row(slot, None);
                }
                self.a.plus(3, 0, self.field(k));
            }
        }
        self.a.call(self.shared.empty);
        self.a.if_zero(0, true, out);
        self.a.bind(done);
        // (The place may hold another list than it did: where one was held isn't kept in a
        // register past here.)
        if let Some(k) = self.kept_of(LIST | slot) {
            self.kept[k] = None;
        }
        true
    }

    /// With a list's address in register 0: unless it's held only here and has room for
    /// one more, Rust makes it so (`help`: its own copy of a list that's shared, room for
    /// more in one that's full; to `out` if that isn't machine code's to do). After, the
    /// list's address is in register 0 and how many items it has in 1. `bytes`: a list of
    /// numbers of a size.
    fn own_room(&mut self, list: u32, bytes: bool, out: Label) {
        let (slow, fits) = (self.a.label(), self.a.label());
        self.a.load_at(2, 0, 0);
        self.a.if_cmp_k(Cond::Ne, 2, 1, slow);
        self.a.load_at(1, 0, if bytes { self.lay.b_len } else { self.lay.len });
        self.a.load_at(2, 0, if bytes { self.lay.b_room } else { self.lay.room });
        self.a.if_below(1, 2, true, fits);
        self.a.bind(slow);
        self.ask_room(out, !bytes);
        self.ld(0, list, HELD);
        self.a.load_at(1, 0, if bytes { self.lay.b_len } else { self.lay.len });
        self.a.bind(fits);
    }

    /// Before something counted is put in a place: what's there is let go of, if it's
    /// something counted.
    fn make_way(&mut self, slot: u32) {
        if self.held(slot) == Holds::Counted {
            self.let_go(slot);
        }
    }

    /// A place that holds something counted, or nothing, emptied: one holder fewer
    /// (`Shared::let_go`). The working registers may be anything after.
    fn let_go(&mut self, slot: u32) {
        let piece = self.shared.let_go;
        self.let_go_by(piece, slot);
    }

    /// A place that may hold anything, as its frame goes: nothing, or something plain, is
    /// left as it is; anything else is let go of, whatever it is (the place holds nothing
    /// after).
    fn let_go_any(&mut self, slot: u32) {
        let piece = self.shared.let_go_any;
        self.let_go_by(piece, slot);
    }

    fn let_go_by(&mut self, piece: Label, slot: u32) {
        // (Whatever it is, the place holds nothing after: if it was the record whose fields'
        // address is kept, that's forgotten.)
        if self.fields_of.is_some_and(|(s, _)| s == slot) {
            self.fields_of = None;
        }
        self.a.frame_plus(3, slot * VALUE);
        self.a.call(piece);
    }

    /// Rust asked to do the instruction at `pc` (`help`: `what` says how), with everything in
    /// memory and nothing kept in registers; back to the interpreter there if it says no.
    fn ask(&mut self, what: u64, pc: usize) {
        let k = self.index;
        if k < 1 << 16 && pc < 1 << 16 {
            let piece = self.shared.ask[what as usize];
            return self.a.ask(piece, (k as u32) << 16 | pc as u32);
        }
        let fine = self.a.label();
        self.a.help(what << 56 | (k as u64) << 32 | pc as u64);
        self.a.if_zero(0, true, fine);
        self.a.leave(pc as u32);
        self.a.bind(fine);
    }

    /// Where to go when something an instruction is about to change is held by somebody else
    /// too: Rust makes it the program's own (`HELP_OWN`), and the instruction's code is gone
    /// through again from here, with nothing kept in registers; or it's the interpreter's.
    fn owning(&mut self, pc: usize) -> Label {
        let (again, own) = (self.a.label(), self.a.label());
        self.a.bind(again);
        self.owned.push((own, pc, again));
        own
    }

    /// One more round of a loop: when there are none left, more are asked for (`Shared::more`,
    /// from after the function's own code), and only if there are to be none is it `out`.
    fn round(&mut self, out: Label) {
        let (none, on) = (self.a.label(), self.a.label());
        self.a.round(none, on);
        self.rounds.push((none, on, out));
    }

    /// Rust asked for room for one more in the list this instruction adds to; to `out` if it
    /// says no. Every kept register is as it was. (`values`: a list of values, whose address is in
    /// register 0, which is moved to more room without Rust where it can be.)
    fn ask_room(&mut self, out: Label, values: bool) {
        let (k, pc) = (self.index, self.pc);
        if k < 1 << 16 && pc < 1 << 16 {
            let piece = if values { self.shared.grow_list } else { self.shared.grow };
            self.a.ask(piece, (k as u32) << 16 | pc as u32);
        } else {
            self.a.help_keeping(HELP_GROW << 56 | (k as u64) << 32 | pc as u64);
        }
        self.a.if_zero(0, false, out);
    }

    /// A function done, in machine code: its answer into the place its caller named, and
    /// back into the caller's machine code. Only for a call machine code made itself (the
    /// interpreter gives back from the frames it knows of), and only where the frame can
    /// be left behind: what's in it is plain, or counted things with other holders (each
    /// has one fewer), or the answer itself, which is moved out. (Such a frame has only
    /// ever been in machine code, so nothing of the interpreter's is waiting on it.)
    ///
    /// The frame is left with nothing in any place: the room past a frame is kept so, and
    /// the next frame made there is made by saying where it is (`call_handing`). Only the
    /// places some way here may have put something in are looked at (`assigned`); the
    /// rest hold nothing as they did when the frame was made.
    fn give_back(&mut self, pc: usize, src: Option<u32>) -> bool {
        if self.chunk.part {
            return false;
        }
        // (Not what it was handed to change: the caller takes that back from where it is
        // and empties the place, `call_handing`. Giving one of those back is the
        // interpreter's to do.)
        let handed = |slot: u32| self.chunk.changes.get(slot as usize) == Some(&true);
        if src.is_some_and(handed) {
            return false;
        }
        // What each place that may hold something holds here: what's counted is let go
        // of (and holds nothing after); what's plain, or was and has been used, is said to
        // hold nothing. (A place that may hold anything, a `maybe`'s say, is looked at as
        // the frame goes, let go of by Rust if it's neither nothing nor plain, and then
        // said to hold nothing too. Marked among the counted by its top bit.)
        const ANY: u32 = 1 << 31;
        let may = self.assigned.get(pc).copied().unwrap_or(ALL_LIVE);
        let (mut counted, mut plain): (Vec<u32>, Vec<u32>) = (Vec::new(), Vec::new());
        for slot in 0..self.chunk.slots {
            if Some(slot) == src || handed(slot) || !has(&may, slot) {
                continue;
            }
            match self.held(slot) {
                Holds::Counted => counted.push(slot),
                Holds::Other => {
                    counted.push(slot | ANY);
                    plain.push(slot);
                }
                Holds::Unreached => {}
                _ => plain.push(slot),
            }
        }
        // (A part that stands alone holds nothing but whole numbers, in room of its own that
        // nobody looks at after: nothing's said of its places.)
        if self.code.alone {
            plain.clear();
        }
        // (The answer's own place, once the answer is out of it.)
        plain.extend(src);
        // (What was only in registers is in memory from here on: the shared pieces read it
        // there.)
        self.flush(self.live_in.get(pc).copied().unwrap_or(ALL_LIVE));
        // (What's given back: something plain, copied; or something that may be counted,
        // moved out of its place, which isn't let go of then.)
        let moved = src.is_some_and(|r| !matches!(self.held(r), Holds::Whole | Holds::Number | Holds::Truth));
        // (The same as a way of giving back made already, from what's held the same way:
        // that one. A long function's many `return`s of a text, say, are one piece of code.
        // Its way back to the interpreter is that instruction's, which does the same.)
        if let Some(&(_, _, _, _, there)) = self.gave.iter().find(|(s, c, p, m, _)| *s == src && *c == counted && *p == plain && *m == moved) {
            self.a.jump(there);
            return true;
        }
        let here = self.a.label();
        self.a.bind(here);
        self.gave.push((src, counted.clone(), plain.clone(), moved, here));
        // (Everything's in memory, so the registers values are kept in are free. Which
        // instruction to go back to the interpreter at, if it's to be done there after all.)
        self.a.number(FIRST_KEPT, pc as i64);
        if moved || !counted.is_empty() {
            // (Asked before anything is let go of: is it machine code's to do, and is there
            // a place for an answer that can't just be left behind?)
            self.a.call(if moved { self.shared.begun_moved } else { self.shared.begun });
            for slot in &counted {
                if slot & ANY != 0 {
                    self.let_go_any(slot & !ANY);
                } else {
                    self.let_go(*slot);
                }
            }
        }
        // (The places that held something plain hold nothing, and the answer's once it's out.)
        plain.retain(|slot| Some(*slot) != src);
        if !plain.is_empty() {
            self.a.store_kinds(&plain, self.lay.nothing);
        }
        match src {
            Some(r) => {
                self.a.frame_plus(3, r * VALUE);
                self.a.call(self.shared.given);
            }
            None => self.a.call(self.shared.given_nothing),
        }
        self.a.jump_to(2);
        true
    }
}

/// Pieces of code every function of a program shares, made once, before the functions, and gone
/// to from each place that needs one (`Asm::call`) instead of being written out there: until 24
/// December 2026 they were, and letting go of what a place holds was a fifth of all the parts'
/// machine code by itself, asking Rust a sixth.
#[derive(Clone, Copy)]
struct Shared {
    /// What the place whose address is in register 3 holds let go of: something counted (one
    /// holder fewer; Rust does it for the last holder, and for a count other cores may be
    /// counting too), or nothing, or something plain. The place holds nothing after. And the
    /// same for a place that may hold anything, where something plain is left as it is. Every
    /// working register may be anything after; those values are kept in are as they were.
    let_go: Label,
    let_go_any: Label,
    /// One more holder of what the place whose address is in register 3 holds: something
    /// counted, or nothing. Registers 2 and 3 may be anything after. And the same (`fetch`)
    /// with the value in registers 2 and 3 after it, to be put somewhere else; 0 may be
    /// anything then.
    hold: Label,
    fetch: Label,
    /// The same as `fetch` of a place that may hold anything.
    fetch_any: Label,
    /// Memory for what machine code makes (`Stock`): a record's or a case's, whose size in bytes
    /// is in register 0, with its count and how many things it has written in it; and a list's
    /// whose items take as many bytes as are in register 0, where its items go (its head, which
    /// says so, is in `CTX_ASIDE`'s third word). It's in register 1 after, or nought is, if the
    /// program may have no more. Registers 0, 2 and 3 may be anything after.
    row: Label,
    list: Label,
    /// The place whose address is in register 3 given an empty list: nothing, or a list, is there.
    /// One held only there, without much room, is emptied where it is. 1 in register 0 if it's
    /// done; 0 if it's for Rust to do (then it's as it was, or holds nothing).
    empty: Label,
    /// A call about to be made: its note written, if there's room for one and for the new
    /// frame, whose address is in register 2, and a round left; else back to the interpreter
    /// at the instruction in the first kept register. The next four have how many bytes the
    /// frame takes, the chunk called with the instruction to go on from after it, the place for
    /// the answer, and where to come back to. (Nothing's kept in registers as a call's made.)
    calling: Label,
    /// Rust asked to do an instruction, by what it's asked (`HELP_TREE`, `HELP_TRY`,
    /// `HELP_TRIED`, `HELP_INS`, `HELP_OWN`; 0: to make a value), with everything in memory: back to the
    /// interpreter there if it says no.
    ask: [Label; 8],
    /// Rust asked for room in a list (`HELP_GROW`), every kept register kept: its answer in 0.
    /// And (`grow_list`) a list of values, whose head's address is in register 0, moved to twice
    /// the room here, Rust being asked only where it can't be.
    grow: Label,
    grow_list: Label,
    /// Rust asked for more rounds, every register as it was (`Asm::more_rounds`).
    more: Label,
    /// A function about to give back (the instruction it's at in the first kept register): back
    /// to the interpreter if machine code didn't make the call (and `begun_moved`: or if nobody
    /// wants the answer, which can't just be left behind).
    begun: Label,
    begun_moved: Label,
    /// The answer, whose place's address is in register 3, put where the caller wants it (or
    /// `given_nothing`: nothing put there), and the frame the caller's again: where to go on
    /// in it is in register 2. Back to the interpreter as `begun` if that hasn't been asked.
    given: Label,
    given_nothing: Label,
}

/// Go to, if the byte in register `r` says a value is a whole number, a number or a truth; or if it
/// says it's nothing, or a colour: none of them is held anywhere else, or counted.
fn if_plain<A: Asm>(a: &mut A, lay: Layout, r: u8, to: Label) {
    let mut plain = [lay.whole, lay.number, lay.truth];
    plain.sort();
    if plain == [0, 1, 2] {
        a.if_cmp_k(Cond::Lt, r, 3, to);
    } else {
        for kind in plain {
            a.if_cmp_k(Cond::Eq, r, kind as i64, to);
        }
    }
    a.if_cmp_k(Cond::Eq, r, lay.nothing as i64, to);
    a.if_cmp_k(Cond::Eq, r, lay.colour as i64, to);
}

/// The three words the shared pieces put things aside in, after the one Rust answers in.
const SECOND: u32 = CTX_ASIDE + 8;
const THIRD: u32 = CTX_ASIDE + 16;
const FOURTH: u32 = CTX_ASIDE + 24;

/// What `let_go` and `let_go_any` do (`Shared`), and the emptying of a list, which lets go of what's
/// in it.
///
/// The last holder of a record, a case or a list lets go of everything in it, and its memory goes to
/// the program's stock. Something in it whose last holder that was is let go of likewise, before the
/// rest: a record waits, its count's word saying who waits for it (nought: nobody) and the top half
/// of how many things it has saying how many are left; so this goes no deeper however deep they do,
/// and asks for no memory. Texts, tables and lists of bytes are Rust's to let go of, and so is
/// something other cores may be counting.
fn shared_letting_go<A: Asm>(a: &mut A, lay: Layout, s: Shared) {
    let (done, last, bare, held) = (a.label(), a.label(), a.label(), a.label());
    a.bind(s.let_go);
    a.load_byte_at(0, 3, 0);
    a.if_cmp_k(Cond::Eq, 0, lay.nothing as i64, done);
    // (A working place may still have the bytes of a whole number, a number or a truth
    // that was taken from it and used, on one of the ways here: it's said to hold
    // nothing then, and nothing's let go of. Machine code doesn't wipe what's plain.)
    let mut plain = [lay.whole, lay.number, lay.truth];
    plain.sort();
    if plain == [0, 1, 2] {
        a.number(1, 3);
        a.if_below(0, 1, true, bare);
    } else {
        for kind in plain {
            a.if_cmp_k(Cond::Eq, 0, kind as i64, bare);
        }
    }
    a.bind(held);
    a.load_at(1, 3, HELD);
    // (A case that holds nothing: nothing to let go of.)
    a.if_zero(1, true, bare);
    a.load_at(0, 1, 0);
    // (Two or more, and no mark that others may be counting, which is the sign: one fewer.)
    a.if_cmp_k(Cond::Lt, 0, 2, last);
    a.less_one(0, 0);
    a.store_at(1, 0, 0);
    a.bind(bare);
    a.store_kind_at(3, 0, lay.nothing);
    a.bind(done);
    a.back();
    a.bind(s.let_go_any);
    a.load_byte_at(0, 3, 0);
    for kind in [lay.nothing, lay.whole, lay.number, lay.truth, lay.colour] {
        a.if_cmp_k(Cond::Eq, 0, kind as i64, done);
    }
    a.jump(held);
    // ---- the last holder (or a count other cores may be changing)
    let (by_rust, row, row_in, fields, deeper, aside, go_on, row_done, big_row, next) = (a.label(), a.label(), a.label(), a.label(), a.label(), a.label(), a.label(), a.label(), a.label(), a.label());
    let (list, list_in, items, item_last, list_done, head, big_list, emptied) = (a.label(), a.label(), a.label(), a.label(), a.label(), a.label(), a.label(), a.label());
    let (item_rust, list_to_row, list_to_list, list_on) = (a.label(), a.label(), a.label(), a.label());
    a.bind(last);
    a.if_cmp_k(Cond::Ne, 0, 1, by_rust);
    a.load_byte_at(0, 3, 0);
    a.if_cmp_k(Cond::Eq, 0, lay.list as i64, list);
    a.if_cmp_k(Cond::Eq, 0, lay.record as i64, row);
    a.if_cmp_k(Cond::Eq, 0, lay.case as i64, row);
    a.bind(by_rust);
    a.help_place(HELP_LET_GO);
    a.back();
    // (From here on: what's being let go of is in register 1, how many of its things are left in 2.)
    let one = |a: &mut A, next: Label, last: Label| {
        // The thing at the address in register 3: to `next` once it's let go of, to `last` if this
        // was its last holder (or that isn't known).
        a.load_byte_at(0, 3, 0);
        if_plain(a, lay, 0, next);
        a.load_at(3, 3, HELD);
        a.if_zero(3, true, next);
        a.load_at(0, 3, 0);
        a.if_cmp_k(Cond::Lt, 0, 2, last);
        a.less_one(0, 0);
        a.store_at(3, 0, 0);
        a.jump(next);
    };
    // A block whose address is in a register put in the stock, its size in register 2.
    let give = |a: &mut A, block: u8| {
        a.ctx_load(0, CTX_STOCK);
        a.wrap3(Sum::Add, 2, 2, 0);
        a.load_at(0, 2, 0);
        a.store_at(block, 0, 0);
        a.store_at(2, 0, block);
    };
    a.bind(row);
    a.store_kind_at(3, 0, lay.nothing);
    a.number(0, 0);
    a.store_at(1, 0, 0);
    a.bind(row_in);
    a.load_at(2, 1, lay.fields_len);
    a.bind(fields);
    a.if_zero(2, true, row_done);
    // (The last of those left: its address.)
    a.mov(3, 1);
    a.step_on(3, 2);
    a.less_one(2, 2);
    one(a, fields, deeper);
    // What this was the last holder of: its address is in 3.
    a.bind(deeper);
    a.if_cmp_k(Cond::Ne, 0, 1, aside);
    a.mov(0, 1);
    a.step_on(0, 2);
    a.load_byte_at(0, 0, lay.fields);
    let (to_row, to_list) = (a.label(), a.label());
    a.if_cmp_k(Cond::Eq, 0, lay.list as i64, to_list);
    a.if_cmp_k(Cond::Eq, 0, lay.record as i64, to_row);
    a.if_cmp_k(Cond::Eq, 0, lay.case as i64, to_row);
    a.bind(aside);
    a.shift_k(true, 0, 2, 32);
    a.load_at(3, 1, lay.fields_len);
    a.low_k(3, 3, 32);
    a.logic(Bit::Or, 3, 3, 0);
    a.store_at(1, lay.fields_len, 3);
    a.mov(3, 1);
    a.step_on(3, 2);
    a.plus(3, 3, lay.fields);
    a.ctx_store(THIRD, 1);
    a.help_place(HELP_LET_GO);
    a.ctx_load(1, THIRD);
    a.bind(go_on);
    a.load_at(2, 1, lay.fields_len);
    a.shift_k_u(2, 2, 32);
    a.jump(fields);
    for (to, into) in [(to_row, row_in), (to_list, list_in)] {
        a.bind(to);
        a.shift_k(true, 0, 2, 32);
        a.load_at(2, 1, lay.fields_len);
        a.low_k(2, 2, 32);
        a.logic(Bit::Or, 2, 2, 0);
        a.store_at(1, lay.fields_len, 2);
        a.store_at(3, 0, 1);
        a.mov(1, 3);
        a.jump(into);
    }
    a.bind(row_done);
    a.load_at(2, 1, lay.fields_len);
    a.low_k(2, 2, 32);
    a.one_more(2, 2);
    a.shift_k(true, 2, 2, 4);
    a.load_at(3, 1, 0);
    a.if_cmp_k(Cond::Gt, 2, STOCKED as i64, big_row);
    give(a, 1);
    a.bind(next);
    a.if_zero(3, true, done);
    a.mov(1, 3);
    // (A list that waits is said by an odd address.)
    a.low_k(0, 3, 1);
    a.if_zero(0, true, go_on);
    a.less_one(1, 1);
    a.jump(list_on);
    a.bind(big_row);
    a.ctx_store(SECOND, 2);
    a.ctx_store(THIRD, 3);
    a.mov(3, 1);
    a.help_place(HELP_BIG);
    a.ctx_load(3, THIRD);
    a.jump(next);
    a.bind(list);
    a.store_kind_at(3, 0, lay.nothing);
    a.number(0, 0);
    a.store_at(1, 0, 0);
    a.bind(list_in);
    a.load_at(2, 1, lay.len);
    a.bind(items);
    a.if_zero(2, true, list_done);
    a.less_one(2, 2);
    a.load_at(3, 1, lay.items);
    a.step_on(3, 2);
    one(a, items, item_last);
    // (How many items it has says how many are left, and the list itself is what the item's
    // count says waits for it.)
    a.bind(item_last);
    a.store_at(1, lay.len, 2);
    a.if_cmp_k(Cond::Ne, 0, 1, item_rust);
    a.load_at(0, 1, lay.items);
    a.step_on(0, 2);
    a.load_byte_at(0, 0, 0);
    a.if_cmp_k(Cond::Eq, 0, lay.list as i64, list_to_list);
    a.if_cmp_k(Cond::Eq, 0, lay.record as i64, list_to_row);
    a.if_cmp_k(Cond::Eq, 0, lay.case as i64, list_to_row);
    a.bind(item_rust);
    a.load_at(3, 1, lay.items);
    a.step_on(3, 2);
    a.ctx_store(THIRD, 1);
    a.help_place(HELP_LET_GO);
    a.ctx_load(1, THIRD);
    a.bind(list_on);
    a.load_at(2, 1, lay.len);
    a.jump(items);
    for (to, into) in [(list_to_row, row_in), (list_to_list, list_in)] {
        a.bind(to);
        a.one_more(0, 1);
        a.store_at(3, 0, 0);
        a.mov(1, 3);
        a.jump(into);
    }
    a.bind(list_done);
    // (Its count's word is 1 still: it's only being emptied, `empty`, and is held as it was.)
    a.load_at(3, 1, 0);
    a.if_cmp_k(Cond::Eq, 3, 1, emptied);
    a.load_at(2, 1, lay.room);
    a.if_zero(2, true, head);
    a.load_at(3, 1, lay.items);
    a.shift_k(true, 2, 2, 4);
    a.if_cmp_k(Cond::Gt, 2, STOCKED as i64, big_list);
    give(a, 3);
    a.bind(head);
    a.load_at(3, 1, 0);
    a.ctx_load(0, CTX_STOCK);
    a.load_at(2, 0, LIST_HEAD);
    a.store_at(1, 0, 2);
    a.store_at(0, LIST_HEAD, 1);
    a.jump(next);
    a.bind(big_list);
    a.ctx_store(SECOND, 2);
    a.ctx_store(THIRD, 1);
    a.help_place(HELP_BIG);
    a.ctx_load(1, THIRD);
    a.jump(head);
    // ---- emptying
    let (other, make, no) = (a.label(), a.label(), a.label());
    a.bind(s.empty);
    a.load_byte_at(0, 3, 0);
    a.if_cmp_k(Cond::Eq, 0, lay.nothing as i64, make);
    a.if_cmp_k(Cond::Ne, 0, lay.list as i64, no);
    a.load_at(1, 3, HELD);
    a.load_at(0, 1, 0);
    a.if_cmp_k(Cond::Ne, 0, 1, other);
    a.load_at(2, 1, lay.room);
    a.if_cmp_k(Cond::Gt, 2, (super::run::ROOM_KEPT / super::run::VALUE) as i64, no);
    a.jump(list_in);
    a.bind(emptied);
    a.number(0, 0);
    a.store_at(1, lay.len, 0);
    a.number(0, 1);
    a.back();
    // (Held by others too: one holder fewer, and a new one here.)
    a.bind(other);
    a.if_cmp_k(Cond::Lt, 0, 2, no);
    a.less_one(0, 0);
    a.store_at(1, 0, 0);
    a.store_kind_at(3, 0, lay.nothing);
    a.bind(make);
    a.ctx_store(THIRD, 3);
    a.number(0, LIST_HEAD as i64);
    a.number(1, super::run::HEAD as i64);
    let slow = take_block(a, true);
    a.if_zero(1, true, no);
    a.ctx_load(3, THIRD);
    a.number(0, 1);
    a.store_at(1, 0, 0);
    a.number(0, 0);
    a.store_at(1, lay.len, 0);
    a.store_at(1, lay.room, 0);
    a.number(0, NO_ROOM);
    a.store_at(1, lay.items, 0);
    a.store_at(3, HELD, 1);
    a.store_kind_at(3, 0, lay.list);
    a.number(0, 1);
    a.back();
    a.bind(no);
    a.number(0, 0);
    a.back();
    take_slow(a, slow);
}

/// A block of memory from the stock, of the size in register 0 (which is as it was after), into
/// register 1: or nought, if the program may have no more. `counted`: register 1 says how many bytes
/// to count for it, and whoever runs the program is asked first if it's time to. 2 and 3 may be
/// anything after. What it does when there's none in stock, or it's time to ask, is written by
/// `take_slow`, somewhere nothing goes on into.
fn take_block<A: Asm>(a: &mut A, counted: bool) -> (Option<Label>, Label, Label) {
    let (time, none, got) = (counted.then(|| a.label()), a.label(), a.label());
    if let Some(time) = time {
        a.ctx_load(2, CTX_BYTES);
        a.wrap3(Sum::Add, 2, 2, 1);
        a.ctx_load(3, CTX_BUDGET);
        a.if_below(3, 2, true, time);
        a.ctx_store(CTX_BYTES, 2);
    }
    a.ctx_load(2, CTX_STOCK);
    a.wrap3(Sum::Add, 2, 2, 0);
    a.load_at(1, 2, 0);
    a.if_zero(1, true, none);
    a.load_at(3, 1, 0);
    a.store_at(2, 0, 3);
    a.bind(got);
    (time, none, got)
}

fn take_slow<A: Asm>(a: &mut A, (time, none, got): (Option<Label>, Label, Label)) {
    // (Said to Rust in one number: the size, and how many bytes are still to be counted.)
    let rust = a.label();
    if let Some(time) = time {
        a.bind(time);
        a.shift_k(true, 3, 1, 32);
        a.logic(Bit::Or, 3, 3, 0);
        a.jump(rust);
    }
    a.bind(none);
    a.mov(3, 0);
    a.bind(rust);
    a.ctx_store(SECOND, 0);
    a.help_place(HELP_STOCK);
    a.ctx_load(1, CTX_ASIDE);
    a.ctx_load(0, SECOND);
    a.jump(got);
}

/// What `row`, `list`, `grow_list` and `fetch_any` do (`Shared`).
fn shared_making<A: Asm>(a: &mut A, lay: Layout, s: Shared) {
    // A record's: counted as the interpreter counts one, sixteen bytes a thing and 48 more.
    let no = a.label();
    a.bind(s.row);
    a.plus(1, 0, super::run::HEAD as u32 - ROW_ITEMS as u32);
    let slow = take_block(a, true);
    a.if_zero(1, true, no);
    a.number(2, 1);
    a.store_at(1, 0, 2);
    a.shift_k_u(0, 0, 4);
    a.less_one(0, 0);
    a.store_at(1, lay.fields_len, 0);
    a.bind(no);
    a.back();
    take_slow(a, slow);
    // A list's head and its room, counted together.
    let no = a.label();
    a.bind(s.list);
    a.ctx_store(FOURTH, 0);
    a.plus(1, 0, super::run::HEAD as u32);
    a.number(0, LIST_HEAD as i64);
    let first = take_block(a, true);
    a.if_zero(1, true, no);
    a.ctx_store(THIRD, 1);
    a.ctx_load(0, FOURTH);
    let second = take_block(a, false);
    a.ctx_load(2, THIRD);
    a.store_at(2, lay.items, 1);
    a.shift_k_u(0, 0, 4);
    a.store_at(2, lay.len, 0);
    a.store_at(2, lay.room, 0);
    a.number(0, 1);
    a.store_at(2, 0, 0);
    a.bind(no);
    a.back();
    take_slow(a, first);
    take_slow(a, second);
    // A full list moved to twice the room (eight items' at least). What isn't held only here, or
    // would be too big for the stock, or there's none of that size for, or it's time to ask about:
    // Rust's (which puts some of that size in the stock). What Rust would be told is in register 3
    // on a PC, and is put aside meanwhile.
    let (rust, enough, moving, moved, much) = (a.label(), a.label(), a.label(), a.label(), a.label());
    a.bind(s.grow_list);
    a.ctx_store(THIRD, 3);
    a.load_at(2, 0, 0);
    a.if_cmp_k(Cond::Ne, 2, 1, rust);
    a.load_at(1, 0, lay.room);
    a.if_cmp_k(Cond::Gt, 1, (STOCKED / 32) as i64, rust);
    a.if_cmp_k(Cond::Ge, 1, 4, enough);
    a.number(1, 4);
    a.bind(enough);
    a.shift_k(true, 1, 1, 5);
    a.ctx_load(2, CTX_BYTES);
    a.wrap3(Sum::Add, 2, 2, 1);
    a.ctx_load(3, CTX_BUDGET);
    a.if_below(3, 2, true, rust);
    a.ctx_load(3, CTX_STOCK);
    a.wrap3(Sum::Add, 1, 1, 3);
    a.load_at(3, 1, 0);
    a.if_zero(3, true, rust);
    a.ctx_store(CTX_BYTES, 2);
    a.load_at(2, 3, 0);
    a.store_at(1, 0, 2);
    a.load_at(2, 0, lay.items);
    a.store_at(0, lay.items, 3);
    a.load_at(1, 0, lay.room);
    a.if_zero(1, true, moved);
    a.bind(moving);
    a.copy16(At::On(3, 0), At::On(2, 0));
    a.plus(3, 3, VALUE);
    a.plus(2, 2, VALUE);
    a.less_one(1, 1);
    a.if_zero(1, false, moving);
    // (Where its items were, given to the stock: register 2 is past the last of them.)
    a.load_at(1, 0, lay.room);
    a.shift_k(true, 1, 1, 4);
    a.wrap3(Sum::Sub, 2, 2, 1);
    a.ctx_load(3, CTX_STOCK);
    a.wrap3(Sum::Add, 3, 3, 1);
    a.load_at(1, 3, 0);
    a.store_at(2, 0, 1);
    a.store_at(3, 0, 2);
    a.bind(moved);
    a.load_at(1, 0, lay.room);
    a.if_cmp_k(Cond::Ge, 1, 4, much);
    a.number(1, 4);
    a.bind(much);
    a.shift_k(true, 1, 1, 1);
    a.store_at(0, lay.room, 1);
    a.number(0, 0);
    a.back();
    a.bind(rust);
    a.ctx_load(3, THIRD);
    a.jump(s.grow);
    // One more holder of whatever a place holds, and that in registers 2 and 3.
    let plain = a.label();
    a.bind(s.fetch_any);
    a.load_byte_at(2, 3, 0);
    if_plain(a, lay, 2, plain);
    a.jump(s.fetch);
    a.bind(plain);
    a.load_at(2, 3, 0);
    a.load_at(3, 3, HELD);
    a.back();
}

/// Those pieces written.
fn shared<A: Asm>(a: &mut A, lay: Layout) -> Shared {
    let mut l = || a.label();
    let s = Shared { let_go: l(), let_go_any: l(), hold: l(), fetch: l(), fetch_any: l(), row: l(), list: l(), empty: l(), calling: l(), ask: [l(), l(), l(), l(), l(), l(), l(), l()], grow: l(), grow_list: l(), more: l(), begun: l(), begun_moved: l(), given: l(), given_nothing: l() };
    shared_letting_go(a, lay, s);
    // ---- holding
    for (piece, fetched) in [(s.hold, false), (s.fetch, true)] {
        let (done, others) = (a.label(), a.label());
        a.bind(piece);
        if fetched {
            a.mov(0, 3);
        }
        a.load_byte_at(2, 3, 0);
        a.if_cmp_k(Cond::Eq, 2, lay.nothing as i64, done);
        a.load_at(3, 3, HELD);
        // (A case that holds nothing: nothing to count.)
        a.if_zero(3, true, done);
        a.load_at(2, 3, 0);
        a.if_cmp_k(Cond::Lt, 2, 0, others);
        a.one_more(2, 2);
        a.store_at(3, 0, 2);
        a.bind(done);
        let end = |a: &mut A| {
            if fetched {
                a.load_at(2, 0, 0);
                a.load_at(3, 0, HELD);
            }
            a.back();
        };
        end(a);
        a.bind(others);
        a.count_shared(3);
        end(a);
    }
    // ---- calls
    let no = a.label();
    a.bind(s.calling);
    a.ctx_load(0, CTX_MADE);
    a.ctx_load(1, CTX_ROOM);
    a.if_below(0, 1, false, no);
    a.ctx_load(1, CTX_LIMIT);
    a.wrap3(Sum::Add, 3, 2, FIRST_KEPT + 1);
    a.if_below(1, 3, true, no);
    // (A call counts as a round, as it does for the interpreter. From here on it's made.)
    let (none, on) = (a.label(), a.label());
    a.round(none, on);
    a.ctx_load(1, CTX_CALLS);
    a.step_on(1, 0);
    a.step_on(1, 0);
    a.store_at(1, CALLED_BACK, FIRST_KEPT + 4);
    a.frame_plus(3, 0);
    a.store_at(1, CALLED_FRAME, 3);
    a.store_at(1, CALLED_CHUNK, FIRST_KEPT + 2);
    a.store_at(1, CALLED_DST, FIRST_KEPT + 3);
    a.one_more(0, 0);
    a.ctx_store(CTX_MADE, 0);
    a.back();
    a.bind(no);
    a.leave_from_piece(FIRST_KEPT);
    a.bind(none);
    a.more_rounds();
    a.if_rounds(on, no);
    a.bind(s.more);
    a.more_rounds();
    a.back();
    // ---- asking Rust
    a.help_piece(false, true, &[0, HELP_TREE, HELP_TRY, HELP_TRIED, HELP_INS, HELP_OWN].map(|what| (what, s.ask[what as usize])));
    a.help_piece(true, false, &[(HELP_GROW, s.grow)]);
    shared_making(a, lay, s);
    // ---- giving back
    let here = a.label();
    a.bind(s.begun);
    a.ctx_load(0, CTX_MADE);
    a.if_zero(0, true, here);
    a.back();
    a.bind(s.begun_moved);
    a.ctx_load(0, CTX_MADE);
    a.if_zero(0, true, here);
    a.less_one(0, 0);
    // The note of a call by its number in register 0: 32 bytes each.
    let record = |a: &mut A| {
        a.ctx_load(1, CTX_CALLS);
        a.step_on(1, 0);
        a.step_on(1, 0);
        a.load_at(2, 1, CALLED_DST);
    };
    record(a);
    a.number(0, NOWHERE as i64);
    a.if_cmp(Cond::Eq, 2, 0, here);
    a.back();
    a.bind(here);
    a.leave_from_piece(FIRST_KEPT);
    for (piece, answer) in [(s.given, true), (s.given_nothing, false)] {
        let (here, none) = (a.label(), a.label());
        a.bind(piece);
        a.ctx_load(0, CTX_MADE);
        a.if_zero(0, true, here);
        a.less_one(0, 0);
        record(a);
        a.ctx_store(CTX_MADE, 0);
        a.number(0, NOWHERE as i64);
        a.if_cmp(Cond::Eq, 2, 0, none);
        // (Where the answer goes: a place of the caller's frame, which holds nothing that
        // has to be let go of.)
        a.load_at(0, 1, CALLED_FRAME);
        a.step_on(0, 2);
        if answer {
            a.load_at(2, 3, 0);
            a.store_at(0, 0, 2);
            a.load_at(2, 3, HELD);
            a.store_at(0, HELD, 2);
        } else {
            a.store_kind_at(0, 0, lay.nothing);
        }
        a.bind(none);
        if answer {
            a.store_kind_at(3, 0, lay.nothing);
        }
        a.load_at(2, 1, CALLED_BACK);
        a.load_at(3, 1, CALLED_FRAME);
        a.set_frame(3);
        a.back();
        a.bind(here);
        a.leave_from_piece(FIRST_KEPT);
    }
    s
}

/// For each of a chunk's trees, how many texts written out (`texts_of`) come before its own, with
/// so many in the chunks before this one (and in this one too, after).
fn texts_before(chunk: &Chunk, seen: &mut u32) -> Vec<u32> {
    let mut before = Vec::with_capacity(chunk.exprs.len());
    for e in &chunk.exprs {
        before.push(*seen);
        *seen += texts_in(e).count() as u32;
    }
    before
}

/// The instruction an instruction may go to (besides the one after it).
pub(super) fn goes_to(ins: &Ins) -> Option<u32> {
    ins.goes_to()
}

/// Can a chunk have machine code at all?
fn fits(chunk: &Chunk) -> bool {
    let n = chunk.ops.len();
    chunk.slots <= PLACES && n > 0 && chunk.kinds.len() >= chunk.slots as usize && chunk.reads.len() >= n
}

/// A chunk's machine code, written after what's there already: where it begins, and the
/// chunk's instructions with `Ins::Native` where machine code is to be gone into. `None`:
/// it has none worth having. (`holds`: what `follow` found; `entries` and `callable`: each
/// chunk's way in for a call, and whether it has one. This chunk's is bound here.)
fn chunk_code<A: Asm>(a: &mut A, shared: Shared, lay: Layout, code: &Code, k: usize, holds: Vec<Vec<Holds>>, entries: &[Label], callable: &[bool], texts: Vec<u32>, covered: &mut Vec<bool>, laid: &mut Vec<u32>) -> Option<(usize, Vec<Ins>)> {
    let chunk = &code.chunks[k];
    let n = chunk.ops.len();
    let begins = a.here();
    let at: Vec<Label> = (0..=n).map(|_| a.label()).collect();
    a.bind(entries[k]);
    // Where an instruction may be come to other than from the one before it: gone to, or
    // the one after a call (where the interpreter arrives when it was the one to give
    // back). Those, and where the interpreter goes into machine code, have nothing kept.
    let mut aimed = vec![false; n + 1];
    for (pc, ins) in chunk.ops.iter().enumerate() {
        if let Some(t) = goes_to(ins) {
            if let Some(a) = aimed.get_mut(t as usize) {
                *a = true;
            }
        }
        if matches!(ins, Ins::Call(..)) {
            aimed[pc + 1] = true;
        }
    }
    let (live_in, live_out) = liveness(code, chunk, k < code.functions.len() && !chunk.part);
    // What each loop keeps from one round to the next, and so what each instruction that's
    // gone to inside one expects kept (what may be read there, and is a whole number
    // there), with whether memory may be behind (written somewhere in the loop).
    let sizes = list_sizes(chunk);
    let (found, inner) = loops(chunk, &holds, &live_in, &sizes);
    // (What each loop keeps in registers is written back as it's left: `assigned`. Where a
    // list is held isn't a place's value: nothing of it is written back.)
    let kept_by_loops: Vec<(usize, Vec<u32>)> = found.iter().map(|(top, _, pins)| (*top, pins.iter().map(|&(slot, _)| slot).filter(|slot| listed(*slot).is_none()).collect())).collect();
    let home: Vec<Vec<(u32, usize)>> = inner.iter().map(|l| l.map_or(Vec::new(), |i| found[i].2.clone())).collect();
    let mut expect: Vec<Vec<(u32, usize, bool)>> = vec![Vec::new(); n + 1];
    let (mut r, mut w) = (Vec::new(), Vec::new());
    for pc in 1..n {
        let Some(i) = inner[pc].filter(|_| aimed[pc]) else { continue };
        let (top, last, pins) = &found[i];
        for &(slot, k) in pins {
            if let Some(l) = listed(slot) {
                if has(&live_in[pc], l) {
                    expect[pc].push((slot, k, false));
                }
                continue;
            }
            let whole = if slot < chunk.locals { chunk.kinds.get(slot as usize) == Some(&Kind::Whole) } else { holds.get(pc).and_then(|row| row.get((slot - chunk.locals) as usize)) == Some(&Holds::Whole) };
            if !whole || !has(&live_in[pc], slot) {
                continue;
            }
            let behind = (*top..=*last).any(|q| !uses(chunk, chunk.ops[q], &mut r, &mut w) || w.contains(&slot) || matches!(chunk.ops[q], Ins::RepeatNext(..) | Ins::RangeStep(..) | Ins::EachNext(..)) && r.contains(&slot));
            expect[pc].push((slot, k, behind));
        }
    }
    let mut m = Maker { a, lay, code, chunk, index: k, entries, callable, holds, pc: 0, at, out: vec![None; n], kept: [None; KEPT], keeping: true, snap: Vec::new(), stubs: vec![Vec::new(); n], fields_of: None, live_out, live_in, assigned: assigned(chunk, &kept_by_loops), aimed: aimed.clone(), texts, skip: 0, expect, home, tramps: Vec::new(), busy: Vec::new(), gave: Vec::new(), shared, sizes, own_list: None, owned: Vec::new(), rounds: Vec::new() };
    let mut made = vec![false; n];
    // What's kept in registers as each instruction's code is come to (and the fields'
    // address), for a way back in after the interpreter's own code has done the
    // instruction before (`HELP_INS`, below): `None` where there's no such way (an
    // instruction done with another's code).
    type Kept = ([Option<(u32, bool)>; KEPT], Option<(u32, bool)>);
    let mut entry: Vec<Option<Kept>> = vec![None; n + 1];
    // (Instructions whose code is nothing but that asking: asked once, not again on the
    // way out.)
    let mut asked = vec![false; n];
    // (Whether the code made last goes on into the next instruction's.)
    let mut falls = false;
    let mut pc = 0;
    while pc < n {
        let ins = &chunk.ops[pc];
        m.pc = pc;
        let live = m.live_in[pc];
        if pc == 0 {
            m.forget();
        } else if aimed[pc] {
            // (Come to from elsewhere too: what it expects, put so on the way from above.)
            if falls {
                let kept = m.kept;
                m.carry_out(&kept, pc);
            }
            m.expected(pc);
        } else if !falls {
            m.forget();
        }
        // (A loop's top lined up with where the processor fetches from.)
        if found.iter().any(|l| l.0 == pc) {
            m.a.align(16);
        }
        let here = m.at[pc];
        m.a.bind(here);
        entry[pc] = Some((m.kept, m.fields_of));
        m.keeping = keeps(ins) && !matches!(ins, Ins::Eval(tree, d) if chunk.exprs.get(*tree as usize).is_some_and(helps) && !m.plain_tree(*tree, *d) && !m.made_here(*tree, *d));
        if !m.keeping {
            m.flush(live);
            m.forget();
        }
        m.snap = (0..KEPT).filter_map(|k| m.kept[k].filter(|(_, dirty)| *dirty).map(|(slot, _)| (slot, k))).collect();
        m.busy.clear();
        m.own_list = None;
        made[pc] = m.one(pc, *ins);
        // What `one` has no code for, and the interpreter's own code can do from here
        // (`help`): a tree, a `try`'s beginning and its end. Everything's in memory first,
        // and nothing's kept across it; if it can't be done after all (or the tree stops
        // the program), the interpreter is gone back to at this instruction.
        let helped = match *ins {
            Ins::Eval(tree, _) | Ins::Do(tree) if chunk.exprs.get(tree as usize).is_some_and(treed) => Some(HELP_TREE),
            Ins::Try(..) => Some(HELP_TRY),
            Ins::Tried => Some(HELP_TRIED),
            ref plain if plain_one(plain) => Some(HELP_INS),
            // (A question that might be shared out over the cores: asked whether it is. It
            // isn't, nearly always: then there's nothing to do here.)
            Ins::Shared(..) => Some(HELP_INS),
            _ => None,
        };
        if let (false, Some(what), false) = (made[pc], helped, m.holds.get(pc).is_some_and(|row| row.first() == Some(&Holds::Unreached))) {
            m.flush(live);
            // (A way back to the interpreter made already, by the room made in the place the
            // instruction writes: it writes from registers, which are kept through this.)
            let kept = m.out[pc].is_some();
            if !kept {
                m.snap.clear();
            }
            m.forget();
            m.keeping = false;
            if kept {
                let out = m.out(pc);
                m.a.help_keeping(what << 56 | (k as u64) << 32 | pc as u64);
                m.a.if_zero(0, false, out);
            } else {
                m.ask(what, pc);
            }
            made[pc] = true;
            asked[pc] = true;
        }
        // (Instructions done with this one's machine code: made, with none of their own.)
        let first = pc;
        for _ in 0..core::mem::take(&mut m.skip) {
            pc += 1;
            let here = m.at[pc];
            m.a.bind(here);
            made[pc] = true;
            entry[pc] = None;
        }
        let ins = &chunk.ops[pc];
        if !made[first] {
            m.flush(live);
            m.forget();
            m.a.leave(pc as u32);
        } else if !m.keeping {
            m.forget();
        } else {
            // (Where a list is held, if what these instructions did may have put something
            // else in its place.)
            for q in first..=pc {
                m.settle(q);
            }
            // (Places not read again let go of, written or not.)
            for k in 0..KEPT {
                if let Some((slot, _)) = m.kept[k] {
                    if !has(&m.live_out[pc], listed(slot).unwrap_or(slot)) {
                        m.kept[k] = None;
                    }
                }
            }
        }
        falls = made[pc] && !matches!(ins, Ins::Jump(_) | Ins::Return(_) | Ins::ReturnNothing);
        pc += 1;
    }
    if falls {
        m.flush(ALL_LIVE);
    }
    let end = m.at[n];
    m.a.bind(end);
    m.a.leave(n as u32);
    entry[n] = Some(([None; KEPT], None));
    // What's held by somebody else too, made the program's own, and the instruction again.
    for (own, pc, again) in core::mem::take(&mut m.owned) {
        m.a.bind(own);
        m.ask(HELP_OWN, pc);
        m.a.jump(again);
    }
    // Loops' rounds done, as many as there were: on with more, or back to the interpreter.
    for (none, on, out) in core::mem::take(&mut m.rounds) {
        m.a.bind(none);
        m.a.call(m.shared.more);
        m.a.if_rounds(on, out);
    }
    // The ways back to the interpreter: each writes what was only in registers to memory,
    // so those that write the same share the code that does it.
    let mut tails: Vec<(Vec<(u32, usize)>, Label)> = Vec::new();
    for pc in 0..n {
        if let Some(l) = m.out[pc] {
            m.a.bind(l);
            let stores = core::mem::take(&mut m.stubs[pc]);
            // One of the plain instructions, come to something its code doesn't do (a
            // record or a list that's shared, the last holder of something): with what was
            // only in registers written to memory, the interpreter's own code does it from
            // here (`help`), and machine code goes on at the next instruction, what that
            // one's code keeps in registers read back from memory. (Nothing of the
            // instruction is done before its code comes here.) Only if that fails is the
            // interpreter gone back to.
            // (Only where that's something a program does in the ordinary way, and often:
            // a field or an item set in something held twice (or an item of a field's list,
            // where the list is), something added to a list,
            // a text's letters counted, a place emptied. For the rest, coming here means
            // the program is about to stop, or something rare: not worth the code.)
            // (And a tree done for what it does that machine code does itself only when things
            // are as they usually are, `mostly_here`: Rust works the tree out from here.)
            let tree = matches!(chunk.ops[pc], Ins::Do(tree) if chunk.exprs.get(tree as usize).is_some_and(|e| mostly_here(e) && treed(e)));
            let often = tree || matches!(chunk.ops[pc], Ins::SetField(..) | Ins::SetItem(..) | Ins::Put(..) | Ins::Push(..) | Ins::Count(..) | Ins::Clear(_));
            // (And what's counted read straight out of a record, `out_of`: a text there, or a table,
            // is as ordinary as a list. The three instructions are done one after another.)
            let three = made[pc] && entry[pc + 1].is_none() && matches!(chunk.ops[pc..], [Ins::Field(..), Ins::Count(..), ..]);
            let many = if three { 3 } else { 1 };
            if let (true, false, true, Some((kept, fields))) = (made[pc], asked[pc], often || three, entry.get(pc + many).copied().flatten()) {
                for &(slot, j) in &stores {
                    m.a.store_whole(At::Place(slot), m.lay.whole, FIRST_KEPT + j as u8);
                }
                for pc in pc..pc + many {
                    m.ask(if tree { HELP_TREE } else { HELP_INS }, pc);
                }
                let mut past = None;
                for (j, e) in kept.iter().enumerate() {
                    if let Some((slot, _)) = e {
                        m.fill(j, *slot);
                    }
                }
                if let Some((slot, alone)) = fields {
                    // (The record whose fields' address the next instruction's code has
                    // kept: found again, and held only here still if that's gone by.)
                    m.a.load(0, slot, HELD);
                    if alone {
                        let shared = m.a.label();
                        past = Some(shared);
                        m.a.load_at(2, 0, 0);
                        m.a.if_cmp_k(Cond::Ne, 2, 1, shared);
                    }
                    m.a.mov(FIELDS_REG, 0);
                }
                let next = m.at[pc + many];
                m.a.jump(next);
                if let Some(shared) = past {
                    m.a.bind(shared);
                    m.a.leave((pc + many) as u32);
                }
                continue;
            }
            if stores.is_empty() {
                m.a.leave(pc as u32);
                continue;
            }
            let tail = match tails.iter().find(|(s, _)| *s == stores) {
                Some((_, t)) => *t,
                None => {
                    let t = m.a.label();
                    tails.push((stores, t));
                    t
                }
            };
            m.a.leave_to(pc as u32, tail);
        }
    }
    write_tails(m.a, m.lay, tails);
    // The ways to instructions that put registers right first.
    for (l, kept, target) in core::mem::take(&mut m.tramps) {
        m.a.bind(l);
        m.carry_out(&kept, target as usize);
        let to = m.at[target as usize];
        m.a.jump(to);
    }
    covered.clone_from(&made);
    // (In a part that stands alone: which it does by itself. What can't be come to, after a
    // `return`, asks nothing of anybody.)
    if code.alone {
        for (pc, does) in covered.iter_mut().enumerate() {
            let never = m.holds.get(pc).is_some_and(|row| row.first() == Some(&Holds::Unreached));
            *does = never || *does && !asked[pc];
        }
    }
    // (Where each instruction's code begins, and where the chunk's ends: `laid`.)
    laid.clear();
    laid.extend(m.at.iter().take(n).map(|&l| m.a.bound(l).map_or(u32::MAX, |p| (p - begins) as u32)));
    laid.push((m.a.here() - begins) as u32);
    let mut fast = chunk.ops.clone();
    let mut any = false;
    // How many instructions with machine code there are in a row from one (following
    // jumps, and as many as could be wanted where a loop goes round among them).
    let stretch = |mut at: usize| -> usize {
        let mut count = 0;
        while count < 8 && at < n && made[at] {
            count += 1;
            let ins = chunk.ops[at];
            if matches!(ins, Ins::Return(_) | Ins::ReturnNothing) {
                break;
            }
            match goes_to(&ins) {
                Some(t) if (t as usize) <= at => return 8,
                Some(t) if matches!(ins, Ins::Jump(_)) => at = t as usize,
                _ => at += 1,
            }
        }
        count
    };
    for pc in 0..n {
        let arrives = pc == 0 || !made[pc - 1] || aimed[pc];
        // (Worth going in for: three or more in a row, or a loop going round in them, or a
        // call by itself. Going in and out again costs more than an instruction or two
        // saves. Giving back only does anything in machine code when machine code made
        // the call.)
        let alone = matches!(chunk.ops[pc], Ins::Call(..));
        // (A part that stands alone is only ever gone into by its functions' beginnings, and
        // has to be.)
        let worth = alone || stretch(pc) >= 3 || code.alone && pc == 0;
        if made[pc] && arrives && worth && !matches!(chunk.ops[pc], Ins::Return(_) | Ins::ReturnNothing) {
            // (Where it expects things kept, the interpreter comes in by a way that loads
            // them: everything's in memory when it's the interpreter's.)
            let way_in = if m.expect[pc].is_empty() {
                m.at[pc]
            } else {
                let l = m.a.label();
                m.a.bind(l);
                for (slot, k, _) in m.expect[pc].clone() {
                    m.fill(k, slot);
                }
                let to = m.at[pc];
                m.a.jump(to);
                l
            };
            let Some(place) = m.a.bound(way_in) else { continue };
            fast[pc] = Ins::Native((place - begins) as u32);
            any = true;
        }
    }
    any.then_some((begins, fast))
}

/// The ways back to the interpreter that write registers to memory first (`Asm::leave_to`): for
/// each, which places' values are only in which registers, and its label. Those that end the
/// same share the ending, and what most of them write is written last, so that many do.
fn write_tails<A: Asm>(a: &mut A, lay: Layout, mut tails: Vec<(Vec<(u32, usize)>, Label)>) {
    let often = |of: &(u32, usize)| tails.iter().filter(|(stores, _)| stores.contains(of)).count();
    let mut order: Vec<((u32, usize), usize)> = Vec::new();
    for (stores, _) in &tails {
        for pair in stores {
            if !order.iter().any(|(p, _)| p == pair) {
                order.push((*pair, often(pair)));
            }
        }
    }
    order.sort_by_key(|&(pair, n)| (n, pair));
    let place = |pair: &(u32, usize)| order.iter().position(|(p, _)| p == pair).unwrap_or(0);
    for (stores, _) in tails.iter_mut() {
        stores.sort_by_key(place);
    }
    // (The longest first: the shorter ones are endings of theirs as often as they can be.)
    tails.sort_by_key(|(stores, _)| core::cmp::Reverse(stores.len()));
    let mut written: Vec<(Vec<(u32, usize)>, Label)> = Vec::new();
    for (stores, l) in tails {
        if let Some((_, there)) = written.iter().find(|(s, _)| *s == stores) {
            a.same(l, *there);
            continue;
        }
        a.bind(l);
        written.push((stores.clone(), l));
        let mut ended = false;
        for k in 0..stores.len() {
            let (slot, r) = stores[k];
            a.store_whole(At::Place(slot), lay.whole, FIRST_KEPT + r as u8);
            let rest = &stores[k + 1..];
            if let Some((_, there)) = written.iter().find(|(s, _)| s == rest) {
                a.jump(*there);
                ended = true;
                break;
            }
            let here = a.label();
            a.bind(here);
            written.push((rest.to_vec(), here));
        }
        if !ended {
            a.leave_held();
        }
    }
}

/// Machine code for the whole of a program, for the processor this is built for, put in
/// memory by `place` (which is handed the bytes and says where they are, in memory that
/// may be run; `None` if there's nowhere). How many bytes there are: 0 if the program has
/// none (then it's as it was).
pub fn make(code: &mut Code, place: &mut dyn FnMut(&[u8]) -> Option<usize>) -> usize {
    let Some(lay) = layout() else { return 0 };
    #[cfg(target_arch = "aarch64")]
    return make_for(&mut super::arm64::Arm64::default(), lay, code, place);
    #[cfg(target_arch = "x86_64")]
    return make_for(&mut super::x64::X64::default(), lay, code, place);
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        let _ = (lay, place, code);
        0
    }
}

/// The same for a processor named (`"aarch64"`, `"x86_64"`), whichever this is, with
/// values laid out as `lay` says: machine code made ahead of time, when Theos is built, for
/// the kernel to run (it can't be put where it's made, so `place` only keeps the bytes).
/// The kernel uses it only if its own values are laid out the same (`image.rs`).
pub fn make_named(processor: &str, lay: Layout, code: &mut Code, place: &mut dyn FnMut(&[u8]) -> Option<usize>) -> usize {
    match processor {
        "aarch64" => make_for(&mut super::arm64::Arm64::default(), lay, code, place),
        "x86_64" => make_for(&mut super::x64::X64::default(), lay, code, place),
        _ => 0,
    }
}

fn make_for<A: Asm>(a: &mut A, lay: Layout, code: &mut Code, place: &mut dyn FnMut(&[u8]) -> Option<usize>) -> usize {
    make_seeing(a, lay, code, place, &mut Vec::new(), &mut Vec::new())
}

/// A part that stands alone's (`alone.rs`), for a processor named: the bytes, as if they were
/// put at a place of their own, and which of each chunk's instructions it does by itself.
pub fn make_alone(processor: &str, lay: Layout, code: &mut Code) -> (Vec<u8>, Vec<Vec<bool>>) {
    let (mut machine, mut seen) = (Vec::new(), Vec::new());
    let mut place = |bytes: &[u8]| {
        machine = bytes.to_vec();
        Some(0x1000)
    };
    match processor {
        "aarch64" => make_seeing(&mut super::arm64::Arm64::default(), lay, code, &mut place, &mut seen, &mut Vec::new()),
        "x86_64" => make_seeing(&mut super::x64::X64::default(), lay, code, &mut place, &mut seen, &mut Vec::new()),
        _ => 0,
    };
    (machine, seen)
}

/// Which of each chunk's instructions have machine code of their own (for whoever works on
/// Bravo: `bravotest ins` marks them), as it would be made here.
pub fn covered(code: &Code) -> Vec<Vec<bool>> {
    let mut seen = Vec::new();
    let Some(lay) = layout() else { return seen };
    let mut code = code.clone();
    #[cfg(target_arch = "aarch64")]
    make_seeing(&mut super::arm64::Arm64::default(), lay, &mut code, &mut |_| Some(1), &mut seen, &mut Vec::new());
    #[cfg(target_arch = "x86_64")]
    make_seeing(&mut super::x64::X64::default(), lay, &mut code, &mut |_| Some(1), &mut seen, &mut Vec::new());
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    let _ = (lay, &mut code);
    seen
}

/// Where each instruction's machine code begins in its chunk's, as it would be made here
/// (bytes from the chunk's beginning, `u32::MAX` for one with no code of its own), and
/// after the last, where the chunk's code ends; empty for a chunk with none. For whoever
/// measures where machine code's time goes: `bravotest`'s map for a profiler.
pub fn laid(code: &Code) -> Vec<Vec<u32>> {
    let mut laid = Vec::new();
    let Some(lay) = layout() else { return laid };
    let mut code = code.clone();
    #[cfg(target_arch = "aarch64")]
    make_seeing(&mut super::arm64::Arm64::default(), lay, &mut code, &mut |_| Some(1), &mut Vec::new(), &mut laid);
    #[cfg(target_arch = "x86_64")]
    make_seeing(&mut super::x64::X64::default(), lay, &mut code, &mut |_| Some(1), &mut Vec::new(), &mut laid);
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    let _ = (lay, &mut code);
    laid
}

/// The same for a processor named and values laid out as `lay` says, for whoever holds
/// another maker of machine code to this one: `bravotest compiler`.
#[allow(dead_code)]
pub fn laid_for(processor: &str, lay: Layout, code: &Code) -> Vec<Vec<u32>> {
    let (mut laid, mut code) = (Vec::new(), code.clone());
    match processor {
        "aarch64" => make_seeing(&mut super::arm64::Arm64::default(), lay, &mut code, &mut |_| Some(1), &mut Vec::new(), &mut laid),
        "x86_64" => make_seeing(&mut super::x64::X64::default(), lay, &mut code, &mut |_| Some(1), &mut Vec::new(), &mut laid),
        _ => 0,
    };
    laid
}

fn make_seeing<A: Asm>(a: &mut A, lay: Layout, code: &mut Code, place: &mut dyn FnMut(&[u8]) -> Option<usize>, seen: &mut Vec<Vec<bool>>, laid: &mut Vec<Vec<u32>>) -> usize {
    // (One made to be stepped through stays as instructions: a line at a time.)
    if code.stepping {
        return 0;
    }
    {
        a.way_in();
        let pieces = shared(a, lay);
        // What's held where in each chunk that can have machine code, and which of them
        // a call can go straight into: a function (not one of an app's parts, which share
        // a frame) that's handed nothing to change (which the interpreter has to put back).
        let mut held: Vec<Option<Vec<Vec<Holds>>>> = code.chunks.iter().map(|chunk| if fits(chunk) { follow(code, chunk) } else { None }).collect();
        // (One handed something to change is gone into only by a call that hands it over
        // itself, `Maker::handing`.)
        let callable: Vec<bool> = code.chunks.iter().zip(&held).map(|(chunk, held)| held.is_some() && !chunk.part).collect();
        let entries: Vec<Label> = code.chunks.iter().map(|_| a.label()).collect();
        let mut made = Vec::new();
        seen.resize(code.chunks.len(), Vec::new());
        laid.resize(code.chunks.len(), Vec::new());
        let mut texts = 0;
        for k in 0..code.chunks.len() {
            let before = texts_before(&code.chunks[k], &mut texts);
            let Some(holds) = held[k].take() else { continue };
            if let Some((begins, fast)) = chunk_code(a, pieces, lay, code, k, holds, &entries, &callable, before, &mut seen[k], &mut laid[k]) {
                made.push((k, begins, fast));
            }
        }
        if made.is_empty() {
            return 0;
        }
        let bytes = a.bytes();
        if !a.sound() {
            return 0;
        }
        let Some(at) = place(&bytes) else { return 0 };
        for (k, begins, fast) in made {
            code.chunks[k].fast = fast;
            code.chunks[k].note_loops();
            code.chunks[k].native = at + begins;
        }
        code.enter = at;
        code.texts = texts_of(code);
        bytes.len()
    }
}
