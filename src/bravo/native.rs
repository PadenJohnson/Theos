//! Machine code made from a program's instructions.
//!
//! Not all of them: the ones a processor does in an instruction or two of its own, on
//! values that take no room of their own (whole numbers, numbers, truths). Sums and
//! comparisons, which instruction is next, counting loops, and reading and writing such
//! values in lists and records. Those are where an interpreter loses most: each costs it
//! dozens of the processor's instructions to find out what to do before doing it.
//!
//! And calls: a function calling another whose machine code is here goes straight into it,
//! in a frame made after its own, and comes straight back with the answer, as long as
//! there's room and nothing in the finished frame needs letting go of. The interpreter is
//! told of the calls still open only when machine code goes back to it (`Called`).
//!
//! A frame costs what's put in it, not what it has room for. The room past the last frame
//! is kept with nothing in any place (by the interpreter: `run.rs`, `Stack`), so a call
//! writes only what it hands over; and a function giving back leaves its frame so again,
//! looking only at the places some way through it may have put something in (`assigned`,
//! worked out for every instruction as the machine code is made). A function of two
//! hundred names that gives back on its fifth line pays for five.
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
use super::share::{Counted, Row, ROW_ITEMS, ROW_LEN};

/// What machine code is told as it's gone into, and tells back: how many rounds of loops
/// it may do before whoever runs the program is to be asked whether to carry on.
#[repr(C)]
pub struct Ctx {
    pub left: u64,
    /// The calls machine code has made and not come back from, which the interpreter
    /// doesn't know of yet (their records are at `calls`, the outermost first); how many
    /// it may make at the most; and where the frames it makes may not reach past (the
    /// end of the room the interpreter keeps holding nothing: `run.rs`, `Stack::spare`).
    pub made: u64,
    pub room: u64,
    pub calls: *mut Called,
    pub limit: *mut Value,
    /// What machine code calls to have Rust make a value it can't make itself (`help`),
    /// and what that needs: the program, its constants, how many bytes of memory such
    /// values have taken so far, and how many they may take before whoever runs the
    /// program is to be asked for more (then the interpreter makes it, and asks).
    pub help: usize,
    pub code: *const Code,
    pub constants: *const Value,
    pub constants_len: u64,
    pub bytes: u64,
    pub budget: u64,
    /// Whose program this is (`run::Machine`, as a number; 0: nobody's), for what `help`
    /// has the interpreter's own code do (`HELP_TREE`, `HELP_TRY`, `HELP_TRIED`).
    pub machine: usize,
    /// What this processor can do that machine code asks about before doing it (`can`).
    pub can: u64,
    /// Where `NOUGHT` is: what a register that keeps where a list of bytes is held holds
    /// instead, when its place turns out not to hold one (`Maker::derive`).
    pub nought: *const u64,
    /// Where Rust's function for `maths`'s words of numbers is (`kit::maths_number`), which
    /// machine code calls straight (`Op::Maths`).
    pub maths: usize,
    /// Where Rust's function is for what machine code asks straight of two things where
    /// they lie (`straight`): whether they're the same, and which of two texts comes first.
    pub straight: usize,
}

/// What stands in for a list of bytes where a place doesn't hold one: nobody's (so nothing
/// is written to it where it is), with no items and no room. Machine code that reads an item
/// of it, or adds one, finds the item isn't there, or that there's no room, and goes the way
/// it goes for anything out of the ordinary.
pub static NOUGHT: [u64; 16] = [0; 16];

const CTX_MADE: u32 = 8;
const CTX_ROOM: u32 = 16;
const CTX_CALLS: u32 = 24;
const CTX_LIMIT: u32 = 32;
const CTX_CONSTANTS: u32 = 56;
pub(super) const CTX_HELP: u32 = 40;
pub(super) const CTX_CAN: u32 = 96;
const CTX_NOUGHT: u32 = 104;
pub(super) const CTX_MATHS: u32 = 112;
pub(super) const CTX_STRAIGHT: u32 = 120;
const _: () = assert!(core::mem::offset_of!(Ctx, maths) == CTX_MATHS as usize && core::mem::offset_of!(Ctx, straight) == CTX_STRAIGHT as usize);

/// What the processor can do that not every processor machine code is made for can, a bit
/// each: machine code is made before it's known where it will run (a kernel part's is made
/// when Theos is built), so it asks (`Ctx::can`) and goes back to the interpreter for the
/// instruction if the answer is no. Bit 0: counting the bits of a whole number that are 1
/// in one instruction (every 64-bit ARM processor; PCs since about 2008).
pub fn can() -> u64 {
    use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
    // (Asked of the processor once: the asking is slow, and slower still in a virtual
    // machine. The top bit says it has been.)
    static CAN: AtomicU64 = AtomicU64::new(0);
    let known = CAN.load(Relaxed);
    if known != 0 {
        return known & !(1 << 63);
    }
    #[cfg(target_arch = "x86_64")]
    let can = (core::arch::x86_64::__cpuid(1).ecx >> 23 & 1) as u64;
    #[cfg(not(target_arch = "x86_64"))]
    let can = 1u64;
    CAN.store(can | 1 << 63, Relaxed);
    can
}

/// A call made in machine code: where machine code goes on in the caller when it's over,
/// the caller's frame, the chunk called (the low half) with the caller's instruction to
/// go on from (the high half), and the place in the caller's frame for the answer
/// (`NOWHERE`: none). The called function's frame begins where the caller's ends.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Called {
    pub back: u64,
    pub frame: u64,
    pub chunk_pc: u64,
    pub dst: u64,
}

/// Can `help` make this value? A record, a case that holds things or a list, each of whose
/// parts is a value written out, a place's value (or taken from its place) or a constant;
/// or one of those by itself. Nothing that can stop the program, nothing that waits.
pub fn helps(e: &Expr) -> bool {
    let part = |x: &Expr| matches!(x, Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Local(_) | Expr::Take(_) | Expr::Constant(_));
    match e {
        Expr::Record(_, v) | Expr::List(v) => v.len() <= 4096 && v.iter().all(part),
        Expr::Case(_, _, v) => !v.is_empty() && v.len() <= 4096 && v.iter().all(part),
        Expr::Builtin(super::code::Builtin::Join, args, _) => args.len() == 2 && args.iter().all(|a| matches!(a, Arg::Value(x) if part(x))),
        Expr::Local(_) | Expr::Take(_) => false,
        x => part(x),
    }
}

/// `remove(change l, count(l))` as `Ins::Do` has it: the last item of one of the function's
/// lists taken off (`remove_last`). The list's place.
pub fn removed_last(e: &Expr) -> Option<u32> {
    let Expr::Builtin(super::code::Builtin::RemoveItem, args, _) = e else { return None };
    let [Arg::Change(Place::Local(l)), Arg::Value(Expr::Builtin(super::code::Builtin::Count, of, _))] = args.as_slice() else { return None };
    matches!(of.as_slice(), [Arg::Value(Expr::Local(m))] if m == l).then_some(*l)
}

/// `remove(change l, n)` as `Ins::Do` has it, with the item's number in one of the frame's
/// places: where that turns out to be the last item's (a pile's top taken off, with how
/// high the pile is in a name), machine code takes it off as it does for `removed_last`;
/// any other item is Rust's to take out (`help`). The list's place and the number's.
pub fn removed_at(e: &Expr) -> Option<(u32, u32)> {
    let Expr::Builtin(super::code::Builtin::RemoveItem, args, _) = e else { return None };
    match args.as_slice() {
        [Arg::Change(Place::Local(l)), Arg::Value(Expr::Local(n))] if l != n => Some((*l, *n)),
        _ => None,
    }
}

/// `name = []` and `r.field = []` as `Ins::Do` has them (`Builtin::Empty`), for a list of
/// values: the place, and which field if it's a field of the record there. Machine code
/// empties such a list where it is (`empty_here`) when it's held only here, hasn't much
/// room and holds nothing to let go of; anything else is Rust's (`help`).
pub fn emptied(e: &Expr) -> Option<(u32, Option<u32>)> {
    let Expr::Builtin(super::code::Builtin::Empty, args, _) = e else { return None };
    let [Arg::Change(p), Arg::Value(Expr::List(none))] = args.as_slice() else { return None };
    if !none.is_empty() {
        return None;
    }
    match p {
        Place::Local(l) => Some((*l, None)),
        Place::Field(r, k) => match **r {
            Place::Local(l) => Some((l, Some(*k))),
            _ => None,
        },
        _ => None,
    }
}

/// Is this one of the trees done for what they do that machine code does itself when
/// things are as they usually are, and has Rust do from where it is when they aren't
/// (`removed_at`, `emptied`)?
pub fn mostly_here(e: &Expr) -> bool {
    removed_at(e).is_some() || emptied(e).is_some()
}

/// `add(change r.f, v)` as `Ins::Do` has it, where machine code can do it (`add_to_field`): the
/// record's place, the field, and the place of what's added and whether it's taken from it
/// (a working place's) or held once more (one of the function's names').
pub fn added_to_field(e: &Expr) -> Option<(u32, u32, u32, bool)> {
    let Expr::Builtin(super::code::Builtin::Add, args, _) = e else { return None };
    let [Arg::Change(Place::Field(record, k)), Arg::Value(v)] = args.as_slice() else { return None };
    let Place::Local(r) = **record else { return None };
    match *v {
        Expr::Local(s) => Some((r, *k, s, false)),
        Expr::Take(s) => Some((r, *k, s, true)),
        _ => None,
    }
}

/// What machine code asks of the things in a frame's places without the interpreter:
/// called straight, by the address the `Ctx` keeps (`Ctx::straight`), with the frame, the
/// places (`places`: the first's number in its lowest sixteen bits, the second's in the
/// next, a third's after) and which question it is.
///
/// 0 to 5: the first place's thing compared with the second's: are they the same, or not
/// (`Op::Eq`, `Op::Ne`: of anything); does the first text come before the second, before or
/// the same, after, after or the same. 6 to 11: the same six with one of the program's
/// constants as the second (its number where the second place's would be): a text written
/// out. The answer: 1 for yes, 0 for no, and 2 where it can't be asked of those two (a
/// comparison of texts handed something that isn't one). Nothing is made, counted or let
/// go of.
///
/// 12: the first place's thing and the second's joined into the third place (`a & b`: two
/// texts, two lists), onto the first where it lies if that's the third and nothing else
/// holds it (`run::join_onto`). 1: done; 2: not done, and nothing touched (they aren't two
/// that join, or it's more than the program may make without whoever runs it being asked).
///
/// 13: the first place, which holds nothing, given an empty list of values (`name = []`
/// where there's no list yet to empty: the top of nearly every function that gives a list
/// back), counted as the interpreter counts one it makes. 1: done; 2: not done, and nothing
/// touched (something's there after all, or it's more than the program may make without
/// whoever runs it being asked).
///
/// 14 to 17: a whole number read out of the list of bytes in the first place, at the place
/// the second holds, as many bytes as the place after the second holds (1 to 8), written
/// into the third place (`unsigned`, 14; `unsigned_big`, 15; `signed`, 16; `signed_big`,
/// 17: with how many bytes not written out, so that machine code has no instruction of its
/// own for it). 1: done; 2: not done, and nothing touched (it isn't a list of bytes, or the
/// bytes aren't there, or it isn't from 1 to 8 of them).
///
/// 18: a text made of the bytes of the list in the first place, from the place the second
/// holds, as many as the place after the second holds (`text_at`), written into the third
/// place and counted by what's made. 1: done; 2: not done, and nothing touched (it isn't a
/// list of bytes, or the bytes aren't there, or it's more than the program may make
/// without whoever runs it being asked).
///
/// On 2, machine code goes back to the interpreter for the instruction, which does it or
/// says what's wrong.
///
/// # Safety
/// `frame` is the frame of the function whose machine code asks (the places are among its
/// own), and `ctx` the `Ctx` machine code was gone into with.
pub unsafe extern "C" fn straight(frame: *mut Value, places: u64, what: u64, ctx: *mut Ctx) -> u64 {
    let (first, second, third) = ((places & 0xFFFF) as usize, (places >> 16 & 0xFFFF) as usize, (places >> 32 & 0xFFFF) as usize);
    // SAFETY: as the caller promises.
    let ctx = unsafe { &mut *ctx };
    match what {
        0..=5 => {
            // SAFETY: places of the frame.
            let (a, b) = unsafe { (&*frame.add(first), &*frame.add(second)) };
            super::run::compare(STRAIGHT[what as usize], a, b).map_or(2, |so| so as u64)
        }
        6..=11 => {
            // SAFETY: a place of the frame; and the program's constants, as the `Ctx` has them.
            let (a, constants) = unsafe { (&*frame.add(first), core::slice::from_raw_parts(ctx.constants, ctx.constants_len as usize)) };
            let Some(b) = constants.get(second) else { return 2 };
            super::run::compare(STRAIGHT[what as usize - 6], a, b).map_or(2, |so| so as u64)
        }
        STRAIGHT_JOIN => {
            let room = |bytes: usize| {
                if ctx.bytes + bytes as u64 > ctx.budget {
                    return Err(());
                }
                ctx.bytes += bytes as u64;
                Ok(())
            };
            // SAFETY: places of the frame. What's joined on is held once more while it's
            // read, so that the first can be changed where it lies.
            let more = unsafe { (*frame.add(second)).clone() };
            if third == first && first != second {
                // SAFETY: as above.
                match super::run::join_onto(unsafe { &mut *frame.add(first) }, &more, room) {
                    Ok(true) => 1,
                    _ => 2,
                }
            } else {
                // SAFETY: as above.
                let mut made = unsafe { (*frame.add(first)).clone() };
                match super::run::join_onto(&mut made, &more, room) {
                    Ok(true) => {
                        // SAFETY: as above; what was there is let go of as it's written over.
                        unsafe { *frame.add(third) = made };
                        1
                    }
                    _ => 2,
                }
            }
        }
        STRAIGHT_EMPTY => {
            let bytes = super::run::HEAD as u64;
            // SAFETY: a place of the frame.
            let place = unsafe { &mut *frame.add(first) };
            if !matches!(place, Value::Nothing) || ctx.bytes + bytes > ctx.budget {
                return 2;
            }
            ctx.bytes += bytes;
            *place = Value::List(Counted::new(Items(Vec::new())));
            1
        }
        STRAIGHT_READ..=STRAIGHT_READ_LAST => {
            // SAFETY: places of the frame (the place after the second is one too: the
            // instruction names the first of two working places in a row).
            let (list, place, many) = unsafe { (&*frame.add(first), &*frame.add(second), &*frame.add(second + 1)) };
            let (Value::Bytes(bytes), Value::Whole(place), Value::Whole(many)) = (list, place, many) else { return 2 };
            let (place, many) = (*place, *many);
            if !(1..=8).contains(&many) || place < 1 || place as u64 + many as u64 - 1 > bytes.0.len() as u64 {
                return 2;
            }
            let how = what - STRAIGHT_READ;
            let read = super::kit::number_of(&bytes.0[place as usize - 1..(place + many) as usize - 1], how & 1 != 0, how & 2 != 0);
            // SAFETY: a place of the frame; what was there is let go of as it's written over.
            unsafe { *frame.add(third) = Value::Whole(read) };
            1
        }
        STRAIGHT_TEXT => {
            // SAFETY: places of the frame (the place after the second is one too).
            let (list, place, many) = unsafe { (&*frame.add(first), &*frame.add(second), &*frame.add(second + 1)) };
            let (Value::Bytes(bytes), Value::Whole(place), Value::Whole(many)) = (list, place, many) else { return 2 };
            let (place, many) = (*place, *many);
            if !(1..=1 << 24).contains(&many) || place < 1 || place as u64 + many as u64 - 1 > bytes.0.len() as u64 {
                return 2;
            }
            // (Counted by what's made: the text's bytes and its head.)
            let room = many as u64 + super::run::HEAD as u64;
            if ctx.bytes + room > ctx.budget {
                return 2;
            }
            ctx.bytes += room;
            let made = Value::Text(Counted::new(alloc::string::String::from_utf8_lossy(&bytes.0[place as usize - 1..(place + many) as usize - 1]).into_owned()));
            // SAFETY: a place of the frame; what was there is let go of as it's written over.
            unsafe { *frame.add(third) = made };
            1
        }
        _ => 2,
    }
}

/// The comparisons `straight` is asked for, by their numbers (and six on, with a constant).
const STRAIGHT: [Op; 6] = [Op::Eq, Op::Ne, Op::LtT, Op::LeT, Op::GtT, Op::GeT];
const STRAIGHT_JOIN: u64 = 12;
const STRAIGHT_EMPTY: u64 = 13;
/// A number read out of bytes: 14, and one more for the highest byte first, and two more
/// for a number with a sign.
const STRAIGHT_READ: u64 = 14;
const STRAIGHT_READ_LAST: u64 = 17;
/// A text made of some of a list's bytes.
const STRAIGHT_TEXT: u64 = 18;

/// A build that counts (`counted`, the host tools' only: `tools/bravotest`'s Cargo.toml):
/// how many times each instruction was asked of Rust, and what it is, so that a person can
/// see what machine code leaves for most. Nothing of it is in Theos.
#[cfg(feature = "counted")]
pub mod asked {
    use alloc::collections::BTreeMap;
    use alloc::format;
    use alloc::string::String;
    use alloc::vec::Vec;
    use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};

    use super::{Code, Ins};

    type Seen = BTreeMap<(usize, u64, usize, usize), (u64, String)>;
    static BUSY: AtomicBool = AtomicBool::new(false);
    static mut SEEN: Option<Seen> = None;
    static LET_GO: AtomicU64 = AtomicU64::new(0);

    fn with<T>(f: impl FnOnce(&mut Seen) -> T) -> T {
        while BUSY.swap(true, Acquire) {
            core::hint::spin_loop();
        }
        // SAFETY: one at a time (`BUSY`).
        let seen = unsafe { (*core::ptr::addr_of_mut!(SEEN)).get_or_insert_with(BTreeMap::new) };
        let out = f(seen);
        BUSY.store(false, Release);
        out
    }

    pub fn let_go() {
        LET_GO.fetch_add(1, Relaxed);
    }

    /// An instruction the interpreter carried out in a function that has machine code (its
    /// machine code had none for it, or was left just before it): counted with the askings.
    pub fn walked(code: &Code, k: usize, pc: usize) {
        note(code, WALKED, k, pc);
    }

    const WALKED: u64 = 100;

    /// One asking: of whose program, what for, and which instruction of which chunk.
    pub fn note(code: &Code, what: u64, k: usize, pc: usize) {
        with(|seen| seen.entry((code as *const Code as usize, what, k, pc)).or_insert_with(|| (0, said(code, what, k, pc))).0 += 1);
    }

    fn said(code: &Code, what: u64, k: usize, pc: usize) -> String {
        let chunk = code.chunks.get(k);
        let ins = chunk.and_then(|c| c.ops.get(pc));
        let tree = match ins {
            Some(Ins::Eval(t, _)) | Some(Ins::Do(t)) => chunk.and_then(|c| c.exprs.get(*t as usize)),
            _ => None,
        };
        let line = chunk.and_then(|c| c.lines.get(pc)).map_or(0, |l| super::super::line_of(*l));
        let kind = match what {
            0 => "made",
            super::HELP_GROW => "room",
            super::HELP_TREE => "tree",
            super::HELP_TRY => "try",
            super::HELP_TRIED => "tried",
            super::HELP_INS => "plain",
            WALKED => "walked",
            _ => "other",
        };
        let mut text = format!("{} {}.{} line {}: {:?}", kind, code.functions.get(k).map_or("", |f| f.name.as_str()), pc, line, ins);
        if let Some(t) = tree {
            text.push_str(&format!(" = {:?}", t));
        }
        text
    }

    /// Everything asked since this was last called, the most asked first: how many times,
    /// and what; and how many times a place's value was let go of by Rust.
    pub fn taken() -> (Vec<(u64, String)>, u64) {
        let mut all: Vec<(u64, String)> = with(|seen| core::mem::take(seen).into_values().collect());
        all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        (all, LET_GO.swap(0, Relaxed))
    }
}

/// What machine code calls for an instruction that makes a value `helps` says can be made
/// (`Ins::Eval`): instruction `which & 0xFFFF_FFFF` of chunk `which >> 32`, in this frame.
/// It makes the value, puts it in its place (letting go of what was there), and gives back
/// 0; or, with nothing changed, 1, for the interpreter to do it (it's past what the
/// program may take without asking, or isn't what it seemed).
///
/// # Safety
/// `frame` is the frame of a call of that chunk (as many places as it has), and `ctx` the
/// `Ctx` machine code was gone into with, filled in by `run.rs`.
pub unsafe extern "C" fn help(frame: *mut Value, which: u64, ctx: *mut Ctx) -> u64 {
    // SAFETY: as the caller promises.
    if which == HELP_LET_GO << 56 {
        // A place's value let go of, whoever else counts it (`Shared::let_go`): `frame` is
        // the place itself.
        #[cfg(feature = "counted")]
        asked::let_go();
        // SAFETY: a place of a frame, as the caller promises.
        unsafe { *frame = Value::Nothing };
        return 0;
    }
    let ctx = unsafe { &mut *ctx };
    let code = unsafe { &*ctx.code };
    let constants = unsafe { core::slice::from_raw_parts(ctx.constants, ctx.constants_len as usize) };
    // (Asked by way of a shared piece, `SHORT`: the chunk and the instruction in sixteen bits
    // each.)
    let what = which >> 56;
    let (k, pc) = if which & SHORT != 0 { ((which >> 16 & 0xFFFF) as usize, (which & 0xFFFF) as usize) } else { ((which >> 32 & 0x7F_FFFF) as usize, (which & 0xFFFF_FFFF) as usize) };
    let Some(chunk) = code.chunks.get(k) else { return 1 };
    #[cfg(feature = "counted")]
    asked::note(code, what, k, pc);
    match what {
        // A list about to get an item, with no room for it, held only here: room for
        // twice as many (counted as the interpreter counts it, `grows`).
        HELP_GROW => {
            // (A list of the frame's own, or one that's a field of a record in it: `add_to_field`.)
            let place: &mut Value = match chunk.ops.get(pc).copied() {
                Some(Ins::Push(list, _)) if list < chunk.slots => {
                    // SAFETY: a place of the frame.
                    unsafe { &mut *frame.add(list as usize) }
                }
                Some(Ins::Do(tree)) => {
                    let Some((r, k, _, _)) = chunk.exprs.get(tree as usize).and_then(added_to_field) else { return 1 };
                    if r >= chunk.slots {
                        return 1;
                    }
                    // SAFETY: a place of the frame.
                    let Value::Record(_, fields) = (unsafe { &mut *frame.add(r as usize) }) else { return 1 };
                    if !Row::alone(fields) {
                        return 1;
                    }
                    let Some(field) = Row::make_mut(fields).get_mut(k as usize) else { return 1 };
                    field
                }
                _ => return 1,
            };
            // (A list of numbers of a size, held only here and full: room for twice as many,
            // counted as the interpreter counts it, `grows_bytes`.)
            // (A list of numbers of a size: counted as the interpreter counts it, `grows_bytes`
            // and `own_bytes`, and the room the item's own arrival would have made.)
            macro_rules! packed {
                ($b:expr, $size:expr) => {{
                    let b = $b;
                    let (shared, full) = (!Counted::alone(b), b.0.len() == b.0.capacity());
                    if !shared && !full {
                        return 1;
                    }
                    let mut bytes = 0u64;
                    if full {
                        bytes += (b.0.len().max(16) * 2 * $size) as u64;
                    }
                    if shared {
                        bytes += (b.0.len() * $size + super::run::HEAD) as u64;
                    }
                    if ctx.bytes + bytes > ctx.budget {
                        return 1;
                    }
                    ctx.bytes += bytes;
                    let own = Counted::make_mut(b);
                    if own.0.capacity() == 0 {
                        // (As many as were just counted for an empty one: a name put together a
                        // letter at a time is then asked for once or twice, not four times.)
                        own.0.reserve_exact(32);
                    } else if own.0.len() == own.0.capacity() {
                        own.0.reserve(1);
                    }
                    return 0;
                }};
            }
            match place {
                Value::Bytes(b) => packed!(b, 1),
                Value::Int16s(b) => packed!(b, 2),
                Value::Int32s(b) => packed!(b, 4),
                _ => {}
            }
            // A list of values: shared (its own copy first) or full, counted as the interpreter
            // counts it (`grows`, then `own`), with the room the item's own arrival would have
            // made (`push_own`: an empty list's first room is `run::FIRST_ROOM`).
            let Value::List(items) = place else { return 1 };
            let (shared, full) = (!Counted::alone(items), items.0.len() == items.0.capacity());
            if !shared && !full {
                return 1;
            }
            let mut bytes = 0u64;
            if full {
                bytes += (items.0.len().max(4) * 2 * super::run::VALUE) as u64;
            }
            if shared {
                bytes += (items.0.len() * super::run::VALUE + super::run::HEAD) as u64;
            }
            if ctx.bytes + bytes > ctx.budget {
                return 1;
            }
            ctx.bytes += bytes;
            let own = Counted::make_mut(items);
            if own.0.capacity() == 0 {
                own.0.reserve_exact(super::run::FIRST_ROOM);
            } else if own.0.len() == own.0.capacity() {
                own.0.reserve(1);
            }
            return 0;
        }
        // A tree worked out, and a `try` begun or ended, by the interpreter's own code,
        // with this frame as its frame.
        HELP_TREE | HELP_TRY | HELP_TRIED | HELP_INS => {
            if ctx.machine == 0 {
                return 1;
            }
            // SAFETY: `machine` is the `run::Machine` that went into this machine code (it
            // does nothing else until machine code is back), and `frame` a frame of its
            // stack, as the caller promises.
            return unsafe { super::run::helped(ctx.machine, frame, what, k, pc, ctx) };
        }
        _ => {}
    }
    let Some(Ins::Eval(tree, d)) = chunk.ops.get(pc).copied() else { return 1 };
    let Some(e) = chunk.exprs.get(tree as usize) else { return 1 };
    let slots = chunk.slots as usize;
    // (Every part is a value written out, a place of the frame's or a constant there is,
    // before anything is done: what `helps` said of the tree when its machine code was
    // made, looked at once more here as the parts are read.)
    let there = |x: &Expr| match x {
        Expr::Local(s) | Expr::Take(s) => (*s as usize) < slots,
        Expr::Constant(c) => (*c as usize) < constants.len(),
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing => true,
        _ => false,
    };
    let one = |x: &Expr| -> Value {
        match x {
            Expr::Whole(w) => Value::Whole(*w),
            Expr::Number(n) => Value::Number(*n),
            Expr::Truth(t) => Value::Truth(*t),
            Expr::Text(t) => Value::Text(t.clone()),
            // SAFETY: the place is one of the frame's (`there`).
            Expr::Local(s) => unsafe { (*frame.add(*s as usize)).clone() },
            Expr::Take(s) => unsafe { core::mem::replace(&mut *frame.add(*s as usize), Value::Nothing) },
            Expr::Constant(c) => constants[*c as usize].clone(),
            _ => Value::Nothing,
        }
    };
    // (Whether it may be made: every part there, and no more than may be taken without
    // whoever runs the program being asked; counted if so.)
    let may = |of: &[Expr], ctx: &mut Ctx| -> bool {
        let bytes = (of.len() * super::run::VALUE + super::run::HEAD) as u64;
        if of.len() > 4096 || !of.iter().all(there) || ctx.bytes + bytes > ctx.budget {
            return false;
        }
        ctx.bytes += bytes;
        true
    };
    let v = match e {
        Expr::Record(..) | Expr::List(_) | Expr::Case(..) => {
            let (Expr::Record(_, of) | Expr::List(of) | Expr::Case(_, _, of)) = e else { return 1 };
            if matches!(e, Expr::Case(..)) && of.is_empty() || !may(of, ctx) {
                return 1;
            }
            match e {
                Expr::Record(r, _) => Value::Record(*r, Row::of(of.len(), |k| one(&of[k]))),
                Expr::Case(c, case, _) => Value::Case(*c as u16, *case as u16, Some(Row::of(of.len(), |k| one(&of[k])))),
                _ => Value::List(Counted::new(Items(of.iter().map(one).collect()))),
            }
        }
        // `join(texts, between)`, as the interpreter joins them (each a text, or it's the
        // interpreter's): looked at first, made, and only then a working place emptied.
        Expr::Builtin(super::code::Builtin::Join, args, _) => {
            let [Arg::Value(list), Arg::Value(between)] = args.as_slice() else { return 1 };
            if !there(list) || !there(between) {
                return 1;
            }
            let look = |x: &Expr| -> Value {
                match x {
                    // SAFETY: the place is one of the frame's (`there`).
                    Expr::Local(s) | Expr::Take(s) => unsafe { (*frame.add(*s as usize)).clone() },
                    x => one(x),
                }
            };
            let (l, b) = (look(list), look(between));
            let (Value::List(items), Value::Text(between_text)) = (&l, &b) else { return 1 };
            let mut long = between_text.len().saturating_mul(items.len());
            for i in items.iter() {
                let Value::Text(t) = i else { return 1 };
                long = long.saturating_add(t.len());
            }
            let bytes = long.saturating_add(super::run::HEAD) as u64;
            if ctx.bytes + bytes > ctx.budget {
                return 1;
            }
            ctx.bytes += bytes;
            let mut out = alloc::string::String::with_capacity(long);
            for (k, i) in items.iter().enumerate() {
                if k > 0 {
                    out.push_str(between_text);
                }
                if let Value::Text(t) = i {
                    out.push_str(t);
                }
            }
            for x in [list, between] {
                if let Expr::Take(s) = x {
                    // SAFETY: as above.
                    unsafe { *frame.add(*s as usize) = Value::Nothing };
                }
            }
            Value::Text(Counted::new(out))
        }
        x @ (Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Constant(_)) if there(x) => one(x),
        _ => return 1,
    };
    if d as usize >= slots {
        return 1;
    }
    // SAFETY: a place of the frame; what was there is let go of as it's written over.
    unsafe { *frame.add(d as usize) = v };
    0
}

/// What machine code asks `help` for besides an instruction's value (the top byte of what
/// it says): room for a list to grow, and a place's value let go of (its address where the
/// frame's would be, and nothing else said).
const HELP_GROW: u64 = 1;
const HELP_LET_GO: u64 = 2;
/// Said short: the chunk in bits 16 to 31, the instruction in the sixteen below.
pub(super) const SHORT: u64 = 1 << 55;
/// And what it has the interpreter's own code do, so that machine code needn't be left for
/// it: a tree worked out (`Ins::Eval`, `Ins::Do`: any tree `treed` says may be, which is
/// nearly every one: a table's entry read, texts joined and compared, a sub-language's word
/// that doesn't wait, whoever answers it), a `try` begun (`Ins::Try`) and one ended
/// (`Ins::Tried`).
pub(super) const HELP_TREE: u64 = 3;
pub(super) const HELP_TRY: u64 = 4;
pub(super) const HELP_TRIED: u64 = 5;
/// And one of the plain instructions there's no machine code for as it stands here (what's
/// in a place isn't known to be something machine code deals with), done as the interpreter
/// does it (`run::Machine::plain`): `plain_one` says which.
pub(super) const HELP_INS: u64 = 6;

/// Is this an instruction the interpreter's own code can do for machine code (`HELP_INS`)?
/// One that reads and writes the frame's places and nothing else: no call, no way on to
/// another instruction, nothing that waits.
pub fn plain_one(ins: &Ins) -> bool {
    matches!(ins, Ins::Clear(_) | Ins::Take(..) | Ins::Move(..) | Ins::Field(..) | Ins::Item(..) | Ins::Put(..) | Ins::SetField(..) | Ins::SetItem(..) | Ins::Count(..) | Ins::Push(..))
}

/// May the interpreter's own code work this tree out for machine code (`HELP_TREE`)? Any
/// tree there is: none calls one of the program's functions, tries or asks, and none has a
/// word that waits (those are instructions, `lower.rs`), so working one out reads and
/// writes this frame's places and nothing else of the program's.
pub fn treed(e: &Expr) -> bool {
    let arg = |a: &Arg| match a {
        Arg::Value(x) => treed(x),
        Arg::Change(p) => placed(p),
    };
    match e {
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Local(_) | Expr::Take(_) | Expr::Constant(_) | Expr::Colour(_) => true,
        Expr::Field(x, _) | Expr::Neg(x, ..) | Expr::Not(x) | Expr::Kept(x, ..) => treed(x),
        Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::Binary(_, a, b, _) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) => treed(a) && treed(b),
        Expr::Builtin(_, args, _) => args.iter().all(arg),
        Expr::Kit(_, _, args, _) | Expr::Record(_, args) | Expr::Case(_, _, args) | Expr::List(args) => args.iter().all(treed),
        Expr::Table(pairs) => pairs.iter().all(|(k, v)| treed(k) && treed(v)),
        Expr::Pieces(pieces) => pieces.iter().all(|p| match p {
            TextPiece::Lit(_) => true,
            TextPiece::Code(x) => treed(x),
        }),
        // (A question asked of a list, where it's a tree: worked out an item at a time in
        // this frame. One that's shared out over the cores is instructions.)
        Expr::From(q) => treed(&q.over) && q.filter.as_ref().is_none_or(treed) && q.sort.as_ref().is_none_or(treed) && q.select.as_ref().is_none_or(treed),
        Expr::Call(..) | Expr::Try(..) => false,
    }
}

/// (The same of a place a tree changes something at.)
fn placed(p: &Place) -> bool {
    match p {
        Place::Local(_) => true,
        Place::Field(inner, _) => placed(inner),
        Place::Item(inner, index, _) => placed(inner) && treed(index),
        Place::Entry(inner, key) => placed(inner) && treed(key),
    }
}

/// How big a `Called` is (machine code counts in sixteens: twice).
const CALLED_BACK: u32 = 0;
const CALLED_FRAME: u32 = 8;
const CALLED_CHUNK: u32 = 16;
const CALLED_DST: u32 = 24;

/// Machine code gone into: the frame, where to begin, and the `Ctx`. It gives back the
/// number of the instruction the interpreter is to carry on from (carrying that one out
/// itself).
pub type Enter = unsafe extern "C" fn(*mut Value, usize, *mut Ctx) -> u64;

/// How values are laid out in memory: the byte that says a value is a whole number, a
/// number or a truth; and, in what a list or record points at, which word is where its
/// items are and which is how many there are (the count of holders is the first).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub whole: u8,
    pub number: u8,
    pub truth: u8,
    /// (The byte that says a place holds nothing, and the one that says it holds a list.)
    pub nothing: u8,
    pub list: u8,
    /// Where, in what a list's place points to, the items are, how many there are, and how
    /// many there's room for.
    pub items: u32,
    pub len: u32,
    pub room: u32,
    /// The byte that says a place holds a list of bytes, and where its bytes, how many, and
    /// how many there's room for are.
    pub bytes: u8,
    pub b_items: u32,
    pub b_len: u32,
    pub b_room: u32,
    /// The bytes that say a place holds a list of 16-bit numbers, or of 32-bit numbers
    /// (laid out as a list of bytes is, two and four bytes an item).
    pub int16: u8,
    pub int32: u8,
    /// Where a record's fields begin in what its place points to, and where it says how many
    /// there are (`share::Row`: one piece of memory, the fields in it).
    pub fields: u32,
    pub fields_len: u32,
    /// The byte that says a place holds a case of a choice, and where in the place the
    /// case's number is (two bytes). What it holds, if anything, is held as a record's
    /// fields are; a case that holds nothing has nought where they'd be.
    pub case: u8,
    pub case_at: u32,
    /// And where its choice's number is (two bytes).
    pub choice_at: u8,
}

/// How many bytes a layout takes, kept with machine code (`image.rs`).
pub const LAYOUT_BYTES: usize = 40;

impl Layout {
    /// As bytes, to be kept with machine code made for it (`image.rs`), and back.
    pub fn to_bytes(&self) -> [u8; LAYOUT_BYTES] {
        let mut b = [0u8; LAYOUT_BYTES];
        b[..7].copy_from_slice(&[self.whole, self.number, self.truth, self.nothing, self.list, self.bytes, self.int16]);
        b[7] = self.int32;
        for (k, w) in [self.items, self.len, self.room, self.b_items, self.b_len, self.b_room, self.case_at].into_iter().enumerate() {
            b[8 + 4 * k..12 + 4 * k].copy_from_slice(&w.to_le_bytes());
        }
        b[36] = self.case;
        b[37] = self.choice_at;
        b[38] = self.fields as u8;
        b[39] = self.fields_len as u8;
        b
    }
    pub fn from_bytes(b: &[u8; LAYOUT_BYTES]) -> Layout {
        let w = |k: usize| u32::from_le_bytes([b[8 + 4 * k], b[9 + 4 * k], b[10 + 4 * k], b[11 + 4 * k]]);
        Layout {
            whole: b[0],
            number: b[1],
            truth: b[2],
            nothing: b[3],
            list: b[4],
            bytes: b[5],
            int16: b[6],
            int32: b[7],
            items: w(0),
            len: w(1),
            room: w(2),
            b_items: w(3),
            b_len: w(4),
            b_room: w(5),
            case_at: w(6),
            case: b[36],
            choice_at: b[37],
            fields: b[38] as u32,
            fields_len: b[39] as u32,
        }
    }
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
    // (A text and a table are held as a list is: where the count is, at the same place.)
    let text = Counted::new(alloc::string::String::from("x"));
    let table = Counted::new(super::run::Entries::default());
    if word(&Value::Text(text.clone())) != Counted::address(&text) as u64 || word(&Value::Table(table.clone())) != Counted::address(&table) as u64 {
        return None;
    }
    let nothing = byte(&Value::Nothing, 0);
    if nothing == tags.0 || nothing == tags.1 || nothing == tags.2 || core::mem::size_of::<Called>() != 32 {
        return None;
    }
    // A list of three with room for seven, held twice: the words after its count. And a
    // record of three: its count, how many, and the fields themselves.
    let mut items = Vec::with_capacity(7);
    items.extend([Value::Whole(1), Value::Whole(2), Value::Whole(3)]);
    let (at, room) = (items.as_ptr() as usize, items.capacity());
    if room == 3 {
        return None;
    }
    let held = Counted::new(Items(items));
    let list = Value::List(held.clone());
    let place = Counted::address(&held);
    if word(&list) != place as u64 {
        return None;
    }
    let row = Row::of(3, |k| Value::Whole(k as i64));
    let record = Value::Record(0, row.clone());
    let row_place = Row::address(&row);
    if word(&record) != row_place as u64 || row.as_ptr() as usize != row_place + ROW_ITEMS {
        return None;
    }
    // SAFETY: a row's memory begins with its count and how many things it has (`share::Head`
    // is laid out as written).
    let row_words: [usize; 2] = unsafe { (row_place as *const [usize; 2]).read() };
    if row_words != [2, 3] || ROW_LEN != 8 {
        return None;
    }
    // SAFETY: the place holds the count and then the list's three words (`share::Inner`
    // is laid out as written, and `Items` is its `Vec` and nothing else).
    let words: [usize; 4] = unsafe { (place as *const [usize; 4]).read() };
    if words[0] != 2 {
        return None;
    }
    let find = |want: usize| (1..4).find(|k| words[*k] == want).filter(|k| (1..4).filter(|j| words[*j] == want).count() == 1 && *k > 0);
    let (items, len, room) = (find(at)?, find(3)?, find(room)?);
    // (A list's kind is none of the others; a text's and a table's aren't a list's.)
    let kind = byte(&list, 0);
    if kind == nothing || kind == tags.0 || kind == tags.1 || kind == tags.2 || byte(&Value::Text(text), 0) == kind || byte(&Value::Table(table), 0) == kind {
        return None;
    }
    // A list of bytes, three with room for nineteen, held twice, likewise.
    let mut raw: Vec<u8> = Vec::with_capacity(19);
    raw.extend([1u8, 2, 3]);
    let (b_at, b_room) = (raw.as_ptr() as usize, raw.capacity());
    if b_room == 3 {
        return None;
    }
    let b_held = Counted::new(super::run::Packed(raw));
    let bytes = Value::Bytes(b_held.clone());
    let b_place = Counted::address(&b_held);
    if word(&bytes) != b_place as u64 {
        return None;
    }
    // SAFETY: as for the list above (`Bytes` is its `Vec` and nothing else).
    let b_words: [usize; 4] = unsafe { (b_place as *const [usize; 4]).read() };
    if b_words[0] != 2 {
        return None;
    }
    let b_find = |want: usize| (1..4).find(|k| b_words[*k] == want).filter(|_| (1..4).filter(|j| b_words[*j] == want).count() == 1);
    let (b_items, b_len, b_room) = (b_find(b_at)?, b_find(3)?, b_find(b_room)?);
    let b_kind = byte(&bytes, 0);
    if [nothing, tags.0, tags.1, tags.2, kind].contains(&b_kind) {
        return None;
    }
    // Lists of 16- and 32-bit numbers: their bytes, how many and the room where a list of
    // bytes has them, or no machine code.
    fn sized<T: Copy + From<u8>>(wrap: fn(Counted<super::run::Packed<T>>) -> Value) -> Option<(Value, Counted<super::run::Packed<T>>, [usize; 4], usize, usize)> {
        let mut raw: Vec<T> = Vec::with_capacity(19);
        raw.extend([T::from(1), T::from(2), T::from(3)]);
        let (at, room) = (raw.as_ptr() as usize, raw.capacity());
        let held = Counted::new(super::run::Packed(raw));
        let v = wrap(held.clone());
        // SAFETY: as for the list of bytes (`Packed` is its `Vec` and nothing else).
        let words: [usize; 4] = unsafe { (Counted::address(&held) as *const [usize; 4]).read() };
        Some((v, held, words, at, room)).filter(|_| room != 3)
    }
    let (i16s, i32s) = (sized::<i16>(Value::Int16s)?, sized::<i32>(Value::Int32s)?);
    let mut more = [0u8; 2];
    for (k, (v, place, w, at, room)) in [(&i16s.0, Counted::address(&i16s.1), i16s.2, i16s.3, i16s.4), (&i32s.0, Counted::address(&i32s.1), i32s.2, i32s.3, i32s.4)].into_iter().enumerate() {
        let tag = byte(v, 0);
        if word(v) != place as u64 || w[0] != 2 || w[b_items] != at || w[b_len] != 3 || w[b_room] != room || [nothing, tags.0, tags.1, tags.2, kind, b_kind].contains(&tag) || more.contains(&tag) {
            return None;
        }
        more[k] = tag;
    }
    // A case: what it holds where a record's fields are (or nought: nothing), and its
    // number two bytes somewhere in its first eight, found by two cases told apart.
    let holding = Value::Case(0x1234, 0x5678, Some(row.clone()));
    let bare = Value::Case(0x0102, 0x0304, None);
    let case = byte(&holding, 0);
    if word(&holding) != row_place as u64 || word(&bare) != 0 || byte(&bare, 0) != case || [nothing, tags.0, tags.1, tags.2, kind, b_kind, more[0], more[1]].contains(&case) {
        return None;
    }
    let pair = |v: &Value, at: usize| -> u16 {
        // SAFETY: a case's first eight bytes: its kind, then its two numbers, written when it
        // was made (and `at` is one of the even places among them, read only where both
        // numbers are found in the same places of two cases).
        unsafe { ((v as *const Value as *const u8).add(at) as *const u16).read_unaligned() }
    };
    let case_at = [2usize, 4, 6].into_iter().find(|at| pair(&holding, *at) == 0x5678 && pair(&bare, *at) == 0x0304)?;
    let choice_at = [2usize, 4, 6].into_iter().find(|at| pair(&holding, *at) == 0x1234 && pair(&bare, *at) == 0x0102)?;
    if [2usize, 4, 6].into_iter().filter(|at| pair(&holding, *at) == 0x5678).count() != 1 || choice_at == case_at {
        return None;
    }
    Some(Layout {
        whole: tags.0,
        number: tags.1,
        truth: tags.2,
        nothing,
        list: kind,
        items: items as u32 * 8,
        len: len as u32 * 8,
        room: room as u32 * 8,
        bytes: b_kind,
        b_items: b_items as u32 * 8,
        b_len: b_len as u32 * 8,
        b_room: b_room as u32 * 8,
        int16: more[0],
        int32: more[1],
        case,
        case_at: case_at as u32,
        choice_at: choice_at as u8,
        fields: ROW_ITEMS as u32,
        fields_len: ROW_LEN as u32,
    })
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
    /// One more round of a loop: to `out` if no more may be done.
    fn round(&mut self, out: Label);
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
    !matches!(ins, Ins::Call(..) | Ins::Return(_) | Ins::ReturnNothing | Ins::ChangeNextIn(..) | Ins::ChangeBackIn(..))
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
            // A value Rust makes for machine code (`help`): a record, a list or a case of
            // values in places, a constant. (Nothing is kept in registers across it: `keeps`.)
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
                    self.ask_room(out);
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
                self.a.round(out);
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
            Ins::IfOp(op, x, y, to) => return self.branch(op, x, Some(y), 0, 0.0, true, to),
            Ins::UnlessOp(op, x, y, to) => return self.branch(op, x, Some(y), 0, 0.0, false, to),
            Ins::IfOpK(op, x, v, to) if self.kind(x) == Whole || op.of_constant().is_some() => return self.branch(op, x, None, v as i64, 0.0, true, to),
            Ins::UnlessOpK(op, x, v, to) if self.kind(x) == Whole || op.of_constant().is_some() => return self.branch(op, x, None, v as i64, 0.0, false, to),
            Ins::IfOpF(op, x, v, to) if cond_of(op).is_some() => return self.branch(op, x, None, 0, v as f64, true, to),
            Ins::UnlessOpF(op, x, v, to) if cond_of(op).is_some() => return self.branch(op, x, None, 0, v as f64, false, to),
            Ins::Round => {
                let out = self.out(pc);
                self.a.round(out);
            }
            Ins::RepeatNext(left, to) if self.kind(left) == Whole => {
                let out = self.out(pc);
                let a = self.src(left, 0);
                let to = self.to(to);
                self.a.if_cmp_k(Cond::Le, a, 0, to);
                self.a.round(out);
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
                self.a.round(out);
                self.put_whole(slot, now);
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
                self.a.round(out);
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
                self.a.round(out);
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
            // The same with something counted (or nothing) out of a working place: what was in
            // the field is let go of, and it's moved in.
            Ins::SetField(record, field, src) if self.held(src) == Holds::Counted && src >= self.chunk.locals && field < FIELDS => {
                let out = self.out(pc);
                let base = self.fields_at(record, Some(out));
                self.a.plus(3, base, self.field(field));
                self.a.call(self.shared.let_go);
                let base = self.fields_at(record, None);
                self.copy_to(At::On(base, self.field(field)), src);
                self.st_kind(src, self.lay.nothing);
            }
            Ins::SetItem(list, index, src) if self.on_bytes(pc) == 0 && self.held(src) == Holds::Counted && src >= self.chunk.locals && self.kind(index) == Whole => {
                let out = self.out(pc);
                self.a_list(list, out);
                let at = self.src(index, 1);
                self.a.less_one(1, at);
                self.items(list, true, Some(out));
                self.a.if_below(1, 2, false, out);
                self.a.step_on(0, 1);
                self.a.plus(3, 0, 0);
                self.a.call(self.shared.let_go);
                let at = self.src(index, 1);
                self.a.less_one(1, at);
                self.items(list, false, None);
                self.a.step_on(0, 1);
                self.copy_to(At::On(0, 0), src);
                self.st_kind(src, self.lay.nothing);
            }
            // A changing loop over a list that's one of the function's own names: the
            // next item out of the list into its place (the list's own place holds
            // nothing meanwhile), and the item back again. The loop's end, and anything
            // out of the ordinary, are the interpreter's.
            Ins::ChangeNextIn(list, both, _) if self.kind(both >> 16) == Whole && self.kind((both >> 16) + 1) == Truth && self.kind((both >> 16) + 2) == Whole => {
                let (slot, state) = (both & 0xFFFF, both >> 16);
                let out = self.out(pc);
                // (Something still out, or the list done: not this code's to see to.)
                self.a_list(list, out);
                self.ld_byte(0, state + 1, TRUTH);
                self.a.if_zero(0, false, out);
                self.ld(1, state, HELD);
                self.ld(2, state + 2, HELD);
                self.a.if_cmp(Cond::Ge, 1, 2, out);
                // (The list must be this holder's alone, and still have that item.)
                self.items(list, true, Some(out));
                self.a.if_below(1, 2, false, out);
                self.a.round(out);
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
            // Something counted (or nothing) added to the end of a list held only here
            // that has room: moved in from a working place, or one more holder of it from
            // one of the function's names.
            Ins::Push(list, src) if self.held(src) == Holds::Counted && src != list => {
                let out = self.out(pc);
                self.ld_byte(0, list, 0);
                self.a.if_cmp_k(Cond::Ne, 0, self.lay.list as i64, out);
                self.ld(0, list, HELD);
                self.own_room(list, false, out);
                if src < self.chunk.locals {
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
            Ins::Put(p, src) if self.kind(src) != Other => return self.put_item(pc, p, src),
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
            Kind::Whole => self.lay.whole,
            Kind::Number => self.lay.number,
            Kind::Truth => self.lay.truth,
            _ => return false,
        };
        if self.kind(i) != Kind::Whole || k >= FIELDS {
            return false;
        }
        let out = self.out(pc);
        let size = self.on_bytes(pc);
        if size != 0 {
            // (A list of numbers of a size: the number has to fit.)
            if tag != self.lay.whole {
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
        self.a.load_byte_at(2, 0, 0);
        self.a.number(3, tag as i64);
        self.a.if_cmp(Cond::Ne, 2, 3, out);
        self.ld(3, src, 0);
        self.a.store_at(0, 0, 3);
        let v = self.src(src, 3);
        self.a.store_at(0, HELD, v);
        true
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
    /// each place is one of this function's names, opened one after another just before
    /// the call, and nothing comes to the instructions between from elsewhere. What's
    /// handed over is moved into the new frame and moved back when the function is done in
    /// machine code; where it's done by the interpreter instead (a failure, or something
    /// machine code doesn't do), the interpreter puts it back, from the call's note
    /// (`run.rs`). Back to the interpreter at the first `Open` if anything's missing: it
    /// opens them and makes the call itself.
    fn handing(&mut self, first: usize) -> bool {
        let ops = &self.chunk.ops;
        let mut slots: Vec<u32> = Vec::new();
        let mut at = first;
        while let Some(Ins::Open(p)) = ops.get(at).copied() {
            if at > first && self.aimed.get(at) != Some(&false) {
                return false;
            }
            match self.chunk.places.get(p as usize) {
                Some(Place::Local(s)) if *s < self.chunk.locals && !slots.contains(s) => slots.push(*s),
                _ => return false,
            }
            at += 1;
        }
        let Some(Ins::Call(f, args, d)) = ops.get(at).copied() else { return false };
        let Some(callee) = self.code.chunks.get(f as usize) else { return false };
        let params: Vec<u32> = callee.changes.iter().enumerate().filter(|(_, c)| **c).map(|(k, _)| k as u32).collect();
        if self.aimed.get(at) != Some(&false) || params.is_empty() || params.len() != slots.len() || slots.contains(&d) {
            return false;
        }
        let handed: Vec<(u32, u32)> = slots.into_iter().zip(params).collect();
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
    fn call_handing(&mut self, first: usize, pc: usize, f: u32, args: u32, d: u32, handed: &[(u32, u32)]) -> bool {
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
        // is. Its other places hold nothing already: the room past a frame is kept so
        // (`run.rs`: `Stack`), by the interpreter and by every function that gives back
        // here (`give_back`), so a frame is made by saying where it is.
        for k in 0..callee.params {
            let from = handed.iter().find(|(_, p)| *p == k).map_or(args + k, |(slot, _)| *slot);
            self.a.copy16(At::On(2, k * VALUE), At::Place(from));
            self.st_kind(from, self.lay.nothing);
        }
        self.a.set_frame(2);
        self.a.jump(self.entries[f as usize]);
        self.a.bind(back);
        // Given back in machine code: what was handed over to change, back from the
        // function's frame (just past this one, as it left it) to the names it came from,
        // and its places there left holding nothing, as the function left the rest.
        if !handed.is_empty() {
            self.a.frame_plus(2, self.chunk.slots * VALUE);
            for &(slot, k) in handed {
                self.copy_from(slot, At::On(2, k * VALUE));
                self.a.store_kind_at(2, k * VALUE, self.lay.nothing);
            }
        }
        true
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
        self.fields_of = self.fields_of.map(|(s, _)| (s, false));
        match from {
            At::Place(slot) => self.a.frame_plus(3, slot * VALUE),
            At::On(r, bytes) => self.a.plus(3, r, bytes),
        }
        self.a.call(self.shared.fetch);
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
        if k >= FIELDS || v == r || !(plain || counted) || take && v < self.chunk.locals {
            return false;
        }
        let out = self.out(pc);
        // The record (there, held only here), then its field's list (likewise), into
        // register 0; its count into 1.
        self.ld_byte(2, r, 0);
        self.a.if_cmp_k(Cond::Eq, 2, self.lay.nothing as i64, out);
        self.row(r, Some(out));
        self.a.load_byte_at(2, 0, self.field(k));
        self.a.if_cmp_k(Cond::Ne, 2, self.lay.list as i64, out);
        self.a.load_at(0, 0, self.field(k) + HELD);
        self.a.load_at(2, 0, 0);
        self.a.if_cmp_k(Cond::Ne, 2, 1, out);
        self.a.load_at(1, 0, self.lay.len);
        self.a.load_at(2, 0, self.lay.room);
        let fits = self.a.label();
        self.a.if_below(1, 2, true, fits);
        self.ask_room(out);
        self.fields_of = None;
        // (The list again: it may be another one now.)
        self.row(r, None);
        self.a.load_at(0, 0, self.field(k) + HELD);
        self.a.load_at(1, 0, self.lay.len);
        self.a.bind(fits);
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

    /// `name = []` and `r.field = []` (`emptied`): a list of whole numbers, numbers or
    /// truths, held only here and without much room, emptied where it is: it has no items
    /// now, and keeps its room. And one of the function's names that holds nothing yet
    /// (the first `var out: list of whole = []` of a call) is given an empty list by
    /// Rust's maker, called straight (`straight`, 13: since 29 December 2026; until then
    /// the interpreter was asked for the whole instruction). Anything else (a list held
    /// elsewhere too, one with much room, a record held elsewhere too, or nothing there
    /// and no more to be made without asking) is Rust's, with nothing done, as the
    /// interpreter does it (`run.rs`: `Builtin::Empty`, which goes by the same).
    fn empty_here(&mut self, pc: usize, slot: u32, field: Option<u32>) -> bool {
        if !self.reads().plain() || slot >= self.chunk.locals || field.is_some_and(|k| k >= FIELDS) {
            return false;
        }
        let out = self.out(pc);
        let mut made = None;
        match field {
            None => {
                let (there, done) = (self.a.label(), self.a.label());
                self.ld_byte(0, slot, 0);
                self.a.if_cmp_k(Cond::Ne, 0, self.lay.nothing as i64, there);
                // (Nothing there: the empty list made by Rust, where the place is.)
                self.a.frame_plus(0, 0);
                self.a.number(1, slot as i64);
                self.a.number(2, STRAIGHT_EMPTY as i64);
                self.a.straight();
                self.a.if_cmp_k(Cond::Ne, 0, 1, out);
                self.a.jump(done);
                self.a.bind(there);
                // (What the place holds is read again: the working registers aren't kept
                // across the way round the call.)
                self.ld_byte(0, slot, 0);
                self.a.if_cmp_k(Cond::Ne, 0, self.lay.list as i64, out);
                self.ld(0, slot, HELD);
                made = Some(done);
            }
            Some(k) => {
                // (The record, there and held only here; then its field's list.)
                self.ld_byte(2, slot, 0);
                self.a.if_cmp_k(Cond::Eq, 2, self.lay.nothing as i64, out);
                self.row(slot, Some(out));
                self.a.load_byte_at(2, 0, self.field(k));
                self.a.if_cmp_k(Cond::Ne, 2, self.lay.list as i64, out);
                self.a.load_at(0, 0, self.field(k) + HELD);
            }
        }
        self.a.load_at(2, 0, 0);
        self.a.if_cmp_k(Cond::Ne, 2, 1, out);
        self.a.load_at(2, 0, self.lay.room);
        self.a.if_cmp_k(Cond::Gt, 2, (super::run::ROOM_KEPT / super::run::VALUE) as i64, out);
        self.a.number(1, 0);
        self.a.store_at(0, self.lay.len, 1);
        if let Some(done) = made {
            self.a.bind(done);
            // (The place may hold another list than it did: where one was held isn't
            // kept in a register past here.)
            if let Some(k) = self.kept_of(LIST | slot) {
                self.kept[k] = None;
            }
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
        self.ask_room(out);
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

    /// Rust asked for room for one more in the list this instruction adds to; to `out` if it
    /// says no. Every kept register is as it was.
    fn ask_room(&mut self, out: Label) {
        let (k, pc) = (self.index, self.pc);
        if k < 1 << 16 && pc < 1 << 16 {
            let piece = self.shared.grow;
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
    /// A call about to be made: its note written, if there's room for one and for the new
    /// frame, whose address is in register 2, and a round left; else back to the interpreter
    /// at the instruction in the first kept register. The next four have how many bytes the
    /// frame takes, the chunk called with the instruction to go on from after it, the place for
    /// the answer, and where to come back to. (Nothing's kept in registers as a call's made.)
    calling: Label,
    /// Rust asked to do an instruction, by what it's asked (`HELP_TREE`, `HELP_TRY`,
    /// `HELP_TRIED`, `HELP_INS`; 0: to make a value), with everything in memory: back to the
    /// interpreter there if it says no.
    ask: [Label; 7],
    /// Rust asked for room in a list (`HELP_GROW`), every kept register kept: its answer in 0.
    grow: Label,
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

/// Those pieces written.
fn shared<A: Asm>(a: &mut A, lay: Layout) -> Shared {
    let mut l = || a.label();
    let s = Shared { let_go: l(), let_go_any: l(), hold: l(), fetch: l(), calling: l(), ask: [l(), l(), l(), l(), l(), l(), l()], grow: l(), begun: l(), begun_moved: l(), given: l(), given_nothing: l() };
    // ---- letting go
    let (done, last, bare) = (a.label(), a.label(), a.label());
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
    a.bind(last);
    a.help_place(HELP_LET_GO);
    a.back();
    let done = a.label();
    a.bind(s.let_go_any);
    a.load_byte_at(0, 3, 0);
    for kind in [lay.nothing, lay.whole, lay.number, lay.truth] {
        a.if_cmp_k(Cond::Eq, 0, kind as i64, done);
    }
    a.help_place(HELP_LET_GO);
    a.bind(done);
    a.back();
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
    a.round(no);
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
    // ---- asking Rust
    a.help_piece(false, true, &[0, HELP_TREE, HELP_TRY, HELP_TRIED, HELP_INS].map(|what| (what, s.ask[what as usize])));
    a.help_piece(true, false, &[(HELP_GROW, s.grow)]);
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

/// The instruction an instruction may go to (besides the one after it).
pub(super) fn goes_to(ins: &Ins) -> Option<u32> {
    match *ins {
        Ins::Jump(t) | Ins::If(_, t) | Ins::Unless(_, t) | Ins::IfNothing(_, t) | Ins::IfSome(_, t) | Ins::ChangeNext(t) | Ins::ChangeNextIn(_, _, t) | Ins::EntryNext(_, t) | Ins::RepeatNext(_, t) | Ins::RangeStep(_, t) | Ins::Try(t, _) => Some(t),
        Ins::IfOp(_, _, _, t) | Ins::UnlessOp(_, _, _, t) | Ins::IfOpK(_, _, _, t) | Ins::UnlessOpK(_, _, _, t) | Ins::IfOpF(_, _, _, t) | Ins::UnlessOpF(_, _, _, t) | Ins::EachNext(_, _, t) | Ins::RangeNext(_, _, t) | Ins::UnlessCase(_, _, t) => Some(t),
        _ => None,
    }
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
fn chunk_code<A: Asm>(a: &mut A, shared: Shared, lay: Layout, code: &Code, k: usize, holds: Vec<Vec<Holds>>, entries: &[Label], callable: &[bool], covered: &mut Vec<bool>, laid: &mut Vec<u32>) -> Option<(usize, Vec<Ins>)> {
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
    let mut m = Maker { a, lay, code, chunk, index: k, entries, callable, holds, pc: 0, at, out: vec![None; n], kept: [None; KEPT], keeping: true, snap: Vec::new(), stubs: vec![Vec::new(); n], fields_of: None, live_out, live_in, assigned: assigned(chunk, &kept_by_loops), aimed: aimed.clone(), skip: 0, expect, home, tramps: Vec::new(), busy: Vec::new(), gave: Vec::new(), shared, sizes, own_list: None };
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
        m.keeping = keeps(ins) && !matches!(ins, Ins::Eval(tree, d) if chunk.exprs.get(*tree as usize).is_some_and(helps) && !m.plain_tree(*tree, *d));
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
            // a field or an item set in something held twice, something added to a list,
            // a text's letters counted, a place emptied. For the rest, coming here means
            // the program is about to stop, or something rare: not worth the code.)
            // (And a tree done for what it does that machine code does itself only when things
            // are as they usually are, `mostly_here`: Rust works the tree out from here.)
            let tree = matches!(chunk.ops[pc], Ins::Do(tree) if chunk.exprs.get(tree as usize).is_some_and(|e| mostly_here(e) && treed(e)));
            let often = tree || matches!(chunk.ops[pc], Ins::SetField(..) | Ins::SetItem(..) | Ins::Push(..) | Ins::Count(..) | Ins::Clear(_));
            if let (true, false, true, Some((kept, fields))) = (made[pc], asked[pc], often, entry[pc + 1]) {
                for &(slot, j) in &stores {
                    m.a.store_whole(At::Place(slot), m.lay.whole, FIRST_KEPT + j as u8);
                }
                m.ask(if tree { HELP_TREE } else { HELP_INS }, pc);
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
                let next = m.at[pc + 1];
                m.a.jump(next);
                if let Some(shared) = past {
                    m.a.bind(shared);
                    m.a.leave(pc as u32 + 1);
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
        let worth = alone || stretch(pc) >= 3;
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
        for k in 0..code.chunks.len() {
            let Some(holds) = held[k].take() else { continue };
            if let Some((begins, fast)) = chunk_code(a, pieces, lay, code, k, holds, &entries, &callable, &mut seen[k], &mut laid[k]) {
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
            code.chunks[k].native = at + begins;
        }
        code.enter = at;
        bytes.len()
    }
}
