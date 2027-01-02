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

use alloc::vec::Vec;

use super::code::{Arg, Code, Expr, Ins, Op, Place, TextPiece};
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
    /// How many rounds `left` was when it was last filled up, which machine code has no need
    /// to know: what's gone of them is what's been done (`run::more_rounds`).
    pub given: u64,
    /// The program's stock of memory (`Stock`), which machine code takes the records and lists
    /// it makes from and gives back to; and four words of room for the shared pieces to put
    /// something aside in while they call Rust, or have no register left for it.
    pub stock: *mut Stock,
    pub aside: [u64; 4],
    /// The texts written out in the program that machine code puts somewhere (`texts_of`), each
    /// as a value to be held once more.
    pub texts: *const Value,
}

impl Ctx {
    /// For a part that stands alone (`src/alone.rs`): there's nobody to ask, no program to look
    /// at and no end to its rounds. (It's made only of what asks for none of them: `alone.rs`.)
    #[allow(dead_code)]
    pub const fn alone() -> Ctx {
        Ctx { left: 0, made: 0, room: 0, calls: core::ptr::null_mut(), limit: core::ptr::null_mut(), help: 0, code: core::ptr::null(), constants: core::ptr::null(), constants_len: 0, bytes: 0, budget: 0, machine: 0, can: 0, nought: core::ptr::null(), maths: 0, straight: 0, given: 0, stock: core::ptr::null_mut(), aside: [0; 4], texts: core::ptr::null() }
    }

    /// (And that about to be gone into: how many calls it may make, where they're noted, and
    /// where the room for its frames ends.)
    #[allow(dead_code)]
    #[inline]
    pub fn begin(&mut self, room: u64, calls: *mut Called, limit: *mut Value) {
        (self.left, self.made, self.room, self.calls, self.limit) = (i64::MAX as u64, 0, room, calls, limit);
    }
}

/// As much more memory for something machine code has Rust make (`help`, `straight`): counted,
/// and whoever runs the program asked when it's time to, as it would be by the interpreter
/// (`run::more_room`). If not, nothing may be made, and the interpreter has the instruction
/// (and why not, if the program is to stop for it).
pub(super) fn may(ctx: &mut Ctx, bytes: u64) -> bool {
    if ctx.bytes + bytes <= ctx.budget {
        ctx.bytes += bytes;
        return true;
    }
    super::run::more_room(ctx, bytes)
}

/// What stands in for a list of bytes where a place doesn't hold one: nobody's (so nothing
/// is written to it where it is), with no items and no room. Machine code that reads an item
/// of it, or adds one, finds the item isn't there, or that there's no room, and goes the way
/// it goes for anything out of the ordinary.
pub static NOUGHT: [u64; 16] = [0; 16];

/// The sizes of memory a program keeps a stock of: every multiple of sixteen bytes up to this.
/// What a record takes, and a case, is such a number of bytes (`share::Row`: sixteen, and sixteen
/// more for each thing in it), and so is a list's head (`share::Counted`) and the room for its
/// items.
pub const STOCKED: usize = 512;

/// Memory a program has let go of and may have again, without asking anybody: a pile for each
/// size, each block's first word saying where the next one is. Machine code takes from it and
/// gives to it (`maker.rs`, `Shared`); Rust fills it when there's none of a size, and has it all
/// back when the program is done, or has made so much that it may be keeping a lot (`lend`). A
/// block is only ever memory as Rust's allocator handed it out, of exactly that size: so it
/// doesn't matter which of the two made something and which lets go of it.
#[repr(C)]
pub struct Stock {
    /// For each size (in sixteens): the first block, and how many Rust gets at once the next time
    /// there are none.
    piles: [[usize; 2]; STOCKED / 16 + 1],
    /// How many more times memory is asked about before it's all given back.
    asked: u32,
}

/// The most blocks of a size got at once.
const AT_ONCE: usize = 64;
/// How many askings for more memory (`run::ASK_ROOM`, 64 KB each) a stock is kept over: 16 MB made.
const KEPT_OVER: u32 = 256;

impl Stock {
    pub const fn new() -> Stock {
        Stock { piles: [[0; 2]; STOCKED / 16 + 1], asked: KEPT_OVER }
    }

    fn layout(size: usize) -> core::alloc::Layout {
        // SAFETY: eight is a power of two, and the sizes are small.
        unsafe { core::alloc::Layout::from_size_align_unchecked(size, 8) }
    }

    /// A block of a size (a multiple of sixteen, sixteen to `STOCKED`): from the stock, which is
    /// filled first if there are none. A program that wants one gets one; one that goes on
    /// wanting them gets twice as many each time.
    pub fn take(&mut self, size: usize) -> usize {
        self.fill(size);
        let Some(pile) = self.piles.get_mut(size / 16).filter(|pile| pile[0] != 0) else { return 0 };
        let block = pile[0];
        // SAFETY: a block in the pile has where the next is in its first word.
        pile[0] = unsafe { (block as *const usize).read() };
        block
    }

    /// Some of a size got, if it's one that's kept and there are none.
    fn fill(&mut self, size: usize) {
        let Some(pile) = self.piles.get_mut(size / 16).filter(|_| size >= 16 && size % 16 == 0) else { return };
        if pile[0] == 0 {
            let many = pile[1].max(1);
            pile[1] = (many * 2).min(AT_ONCE);
            for _ in 0..many {
                let layout = Stock::layout(size);
                // SAFETY: the layout isn't nought bytes long.
                let block = unsafe { alloc::alloc::alloc(layout) } as *mut usize;
                if block.is_null() {
                    alloc::alloc::handle_alloc_error(layout);
                }
                // SAFETY: just handed out, and at least sixteen bytes.
                unsafe { block.write(pile[0]) };
                pile[0] = block as usize;
            }
        }
    }

    /// Everything in it given back to Rust's allocator.
    fn clear(&mut self) {
        for (k, pile) in self.piles.iter_mut().enumerate() {
            while pile[0] != 0 {
                let block = pile[0] as *mut usize;
                // SAFETY: the stock's own, of this size, as the allocator handed it out.
                unsafe {
                    pile[0] = block.read();
                    alloc::alloc::dealloc(block.cast(), Stock::layout(k * 16));
                }
            }
        }
    }

    /// Memory is being asked about (`run::more_room`): every so often everything here is given
    /// back, so that a program which has let go of a great deal doesn't keep it from others.
    pub(super) fn lend(&mut self) {
        self.asked -= 1;
        if self.asked == 0 {
            self.asked = KEPT_OVER;
            self.clear();
        }
    }
}

impl Drop for Stock {
    fn drop(&mut self) {
        self.clear();
    }
}

pub(super) const CTX_MADE: u32 = 8;
pub(super) const CTX_ROOM: u32 = 16;
pub(super) const CTX_CALLS: u32 = 24;
pub(super) const CTX_LIMIT: u32 = 32;
pub(super) const CTX_CONSTANTS: u32 = 56;
pub(super) const CTX_HELP: u32 = 40;
pub(super) const CTX_CAN: u32 = 96;
pub(super) const CTX_NOUGHT: u32 = 104;
pub(super) const CTX_MATHS: u32 = 112;
pub(super) const CTX_STRAIGHT: u32 = 120;
pub(super) const CTX_BYTES: u32 = 72;
pub(super) const CTX_BUDGET: u32 = 80;
pub(super) const CTX_STOCK: u32 = 136;
/// (What a call of Rust from a shared piece answers is in the first.)
pub(super) const CTX_ASIDE: u32 = 144;
pub(super) const CTX_TEXTS: u32 = 176;
const _: () = assert!(core::mem::offset_of!(Ctx, bytes) == CTX_BYTES as usize && core::mem::offset_of!(Ctx, budget) == CTX_BUDGET as usize && core::mem::offset_of!(Ctx, stock) == CTX_STOCK as usize && core::mem::offset_of!(Ctx, aside) == CTX_ASIDE as usize && core::mem::offset_of!(Ctx, texts) == CTX_TEXTS as usize);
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

/// The texts written out in a tree that machine code makes the value of itself
/// (`maker.rs`: `make_value`): the tree, or the parts of a record, a case or a list.
pub fn texts_in(e: &Expr) -> impl Iterator<Item = &Counted<alloc::string::String>> {
    let of: &[Expr] = match e {
        Expr::Record(_, of) | Expr::Case(_, _, of) | Expr::List(of) if helps(e) => of,
        Expr::Text(_) => core::slice::from_ref(e),
        _ => &[],
    };
    of.iter().filter_map(|x| if let Expr::Text(t) = x { Some(t) } else { None })
}

/// All of a program's, in order: a chunk after another, a tree after another.
pub fn texts_of(code: &Code) -> super::code::Texts {
    super::code::Texts(code.chunks.iter().flat_map(|c| &c.exprs).flat_map(texts_in).map(|t| Value::Text(t.clone())).collect())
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
/// (`removed_last`, `removed_at`, `emptied`, `added_to_field`)?
pub fn mostly_here(e: &Expr) -> bool {
    removed_last(e).is_some() || removed_at(e).is_some() || emptied(e).is_some() || added_to_field(e).is_some()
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
                if may(ctx, bytes as u64) { Ok(()) } else { Err(()) }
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
            if !may(ctx, room) {
                return 2;
            }
            let made = Value::Text(Counted::new(alloc::string::String::from_utf8_lossy(&bytes.0[place as usize - 1..(place + many) as usize - 1]).into_owned()));
            // SAFETY: a place of the frame; what was there is let go of as it's written over.
            unsafe { *frame.add(third) = made };
            1
        }
        _ => 2,
    }
}

/// The comparisons `straight` is asked for, by their numbers (and six on, with a constant).
pub(super) const STRAIGHT: [Op; 6] = [Op::Eq, Op::Ne, Op::LtT, Op::LeT, Op::GtT, Op::GeT];
pub(super) const STRAIGHT_JOIN: u64 = 12;
/// A number read out of bytes: 14, and one more for the highest byte first, and two more
/// for a number with a sign.
pub(super) const STRAIGHT_READ: u64 = 14;
const STRAIGHT_READ_LAST: u64 = 17;
/// A text made of some of a list's bytes.
pub(super) const STRAIGHT_TEXT: u64 = 18;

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

    use super::{Code, Counted, Ins, Row};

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

    pub fn let_go(v: &super::Value) {
        LET_GO.fetch_add(1, Relaxed);
        // What it is, how big, and what's let go of with it: how many texts, lists, records and
        // other things whose last holder it is.
        let size = |bytes: usize| if bytes > 512 { 999 } else { bytes.div_ceil(16) as u32 };
        let last = |x: &super::Value| match x {
            super::Value::Text(t) => if Counted::alone(t) { 1 } else { 0 },
            super::Value::List(t) => if Counted::alone(t) { 10 } else { 0 },
            super::Value::Record(_, t) | super::Value::Case(_, _, Some(t)) => if Row::alone(t) { 100 } else { 0 },
            super::Value::Nothing | super::Value::Whole(_) | super::Value::Number(_) | super::Value::Truth(_) => 0,
            _ => 1000,
        };
        let inside = |of: &[super::Value]| of.iter().map(last).fold([0u32; 4], |mut n, x| { match x { 1 => n[0] = 1, 10 => n[1] = 1, 100 => n[2] = 1, 1000 => n[3] = 1, _ => {} } n });
        let alone = last(v) != 0;
        let (kind, size, inside) = match v {
            super::Value::Text(t) => ("text", size(t.capacity()), [0; 4]),
            super::Value::List(t) => ("list", size(t.0.capacity() * 16), inside(&t.0)),
            super::Value::Record(_, t) => ("record", size(t.len() * 16), inside(t)),
            super::Value::Case(_, _, Some(t)) => ("case", size(t.len() * 16), inside(t)),
            super::Value::Bytes(_) => ("bytes", 0, [0; 4]),
            super::Value::Int16s(_) | super::Value::Int32s(_) => ("numbers", 0, [0; 4]),
            super::Value::Table(_) => ("table", 0, [0; 4]),
            _ => ("other", 0, [0; 4]),
        };
        while BUSY.swap(true, Acquire) {
            core::hint::spin_loop();
        }
        // SAFETY: one at a time (`BUSY`).
        *unsafe { &mut *core::ptr::addr_of_mut!(WENT) }.entry((kind, alone, size, inside)).or_insert(0) += 1;
        BUSY.store(false, Release);
    }

    static mut WENT: BTreeMap<(&'static str, bool, u32, [u32; 4]), u64> = BTreeMap::new();

    /// What was let go of since this was last called, the most first: how many times, what it was
    /// (its last holder's or not), how many sixteens of bytes it had room for (999: many), and
    /// whether it was the last holder of a text, a list, a record, anything else.
    pub fn went() -> Vec<(u64, String)> {
        // SAFETY: as above.
        let mut all: Vec<(u64, String)> = core::mem::take(unsafe { &mut *core::ptr::addr_of_mut!(WENT) }).into_iter().map(|((kind, alone, size, i), n)| (n, format!("{} {} of {} with {:?}", if alone { "last" } else { "not last" }, kind, size, i))).collect();
        all.sort_by(|a, b| b.0.cmp(&a.0));
        all
    }

    /// Memory asked for (`asking`: because it was time to ask whether there may be more).
    pub fn stocked(asking: bool) {
        STOCKS[asking as usize].fetch_add(1, Relaxed);
    }

    static STOCKS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];

    /// How many times there was none of a size in stock, and how many it was time to ask, since
    /// this was last called.
    pub fn stocks() -> [u64; 2] {
        [STOCKS[0].swap(0, Relaxed), STOCKS[1].swap(0, Relaxed)]
    }

    /// More rounds asked for.
    pub fn more_rounds() {
        ROUNDS.fetch_add(1, Relaxed);
    }

    /// How many times more rounds were asked for, since this was last called.
    pub fn rounds() -> u64 {
        ROUNDS.swap(0, Relaxed)
    }

    static ROUNDS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

    /// An instruction the interpreter carried out in a function that has machine code (its
    /// machine code had none for it, or was left just before it): counted with the askings.
    /// The first since machine code was left is said apart ("left"): that's the one to teach
    /// it; those after it ("walked") are only on the way to where it's gone into again.
    pub fn walked(code: &Code, k: usize, pc: usize) {
        note(code, if IN.swap(false, Relaxed) { LEFT } else { WALKED }, k, pc);
    }

    /// Machine code is gone into.
    pub fn gone_in() {
        IN.store(true, Relaxed);
    }

    static IN: AtomicBool = AtomicBool::new(false);
    const WALKED: u64 = 100;
    const LEFT: u64 = 101;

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
            super::HELP_OWN => "own",
            WALKED => "walked",
            LEFT => "left",
            _ => "other",
        };
        let mut text = format!("{} {}.{} line {}: {:?}", kind, code.functions.get(k).map_or("", |f| f.name.as_str()), pc, line, ins);
        if let Some(t) = tree {
            text.push_str(&format!(" = {:?}", t));
        }
        if let Some(p) = ins.and_then(|i| if let Ins::Open(p) | Ins::Put(p, _) = i { chunk?.places.get(*p as usize) } else { None }) {
            text.push_str(&format!(" = {:?}", p));
        }
        text
    }

    // ---- which ways a call takes (`bravotest questions`) ----

    /// Every step from one instruction to the next that the interpreter took while this was
    /// on: which function, from where, to where.
    pub type Ways = alloc::collections::BTreeSet<(u32, u32, u32)>;
    static COVER: AtomicBool = AtomicBool::new(false);
    static mut WAYS: (Ways, u32, u32) = (Ways::new(), 0, 0);

    /// An instruction come to. (One core runs while this is on: whoever asks sees to that.)
    pub fn came(k: u32, pc: usize) {
        if COVER.load(Relaxed) {
            // SAFETY: one core, as above.
            let w = unsafe { &mut *core::ptr::addr_of_mut!(WAYS) };
            let from = if w.1 == k { w.2 } else { u32::MAX };
            w.0.insert((k, from, pc as u32));
            (w.1, w.2) = (k, pc as u32);
        }
    }

    /// The ways some work takes.
    pub fn ways<T>(work: impl FnOnce() -> T) -> (T, Ways) {
        COVER.store(true, Relaxed);
        let done = work();
        COVER.store(false, Relaxed);
        // SAFETY: as above.
        let w = unsafe { &mut *core::ptr::addr_of_mut!(WAYS) };
        (w.1, w.2) = (u32::MAX, 0);
        (done, core::mem::take(&mut w.0))
    }

    /// The calls a program makes of its own functions while `ways` is on, each with what it's
    /// given: those somebody wants (`WANTED`: a `fn(u32) -> bool`, asked with the function's
    /// number, or 0 for nobody).
    static mut INSIDE: Vec<(u32, Vec<super::Value>)> = Vec::new();
    pub static WANTED: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

    pub fn called(k: u32, given: impl Iterator<Item = super::Value>) {
        let wanted = WANTED.load(Relaxed);
        // SAFETY: only ever such a function or 0; and one core, as above.
        if wanted != 0 && COVER.load(Relaxed) && (unsafe { core::mem::transmute::<usize, fn(u32) -> bool>(wanted) })(k) {
            unsafe { &mut *core::ptr::addr_of_mut!(INSIDE) }.push((k, given.collect()));
        }
    }

    /// Those noted since this was last called.
    pub fn inside() -> Vec<(u32, Vec<super::Value>)> {
        // SAFETY: as above.
        core::mem::take(unsafe { &mut *core::ptr::addr_of_mut!(INSIDE) })
    }

    /// Who's told of each call of a program's functions from outside before it's made: an
    /// `Ear`, as a number (0: nobody); and of who's there to do what the program asks for.
    pub static EAR: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
    pub type Ear = fn(&Code, usize, &[super::Value], &mut dyn super::super::run::Host);

    pub fn heard(code: &Code, function: usize, args: &[super::Value], host: &mut dyn super::super::run::Host) {
        let ear = EAR.load(Relaxed);
        if ear != 0 {
            // SAFETY: only ever an `Ear` or 0.
            (unsafe { core::mem::transmute::<usize, Ear>(ear) })(code, function, args, host);
        }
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
        // SAFETY: as above.
        asked::let_go(unsafe { &*frame });
        // SAFETY: a place of a frame, as the caller promises.
        unsafe { *frame = Value::Nothing };
        return 0;
    }
    let ctx = unsafe { &mut *ctx };
    if which == HELP_STOCK << 56 {
        // There's none of a size in stock, or what's to be made has to be asked about first
        // (`frame` says both: the size, and in its top half how many bytes to count, or nought if
        // they've been counted). A block, or nought if there's to be none.
        let (size, counted) = (frame as u64 & 0xFFFF_FFFF, frame as u64 >> 32);
        #[cfg(feature = "counted")]
        asked::stocked(counted != 0);
        ctx.aside[0] = 0;
        if counted == 0 || may(ctx, counted) {
            // SAFETY: the stock of the program that went into this machine code, which touches
            // nothing of it until machine code is back.
            ctx.aside[0] = unsafe { (*ctx.stock).take(size as usize) } as u64;
        }
        return 0;
    }
    if which == HELP_BIG << 56 {
        // A list's room (or a record) that's too big to be kept in stock, given back: where it is,
        // and how many bytes are in the second word put aside.
        let size = ctx.aside[1] as usize;
        // SAFETY: as Rust's allocator handed it out: a list's room, sixteen bytes for each item it
        // had room for, or a record's memory; and nobody has it any more.
        unsafe { alloc::alloc::dealloc(frame.cast(), Stock::layout(size)) };
        return 0;
    }
    if which == HELP_ROUND << 56 {
        // The rounds machine code was given are done: may there be more?
        #[cfg(feature = "counted")]
        asked::more_rounds();
        super::run::more_rounds(ctx);
        return 0;
    }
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
                    if !may(ctx, bytes) {
                        return 1;
                    }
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
            if !may(ctx, bytes) {
                return 1;
            }
            let own = Counted::make_mut(items);
            if own.0.capacity() == 0 {
                own.0.reserve_exact(super::run::FIRST_ROOM);
            } else if own.0.len() == own.0.capacity() {
                own.0.reserve(1);
            }
            // (The next list to want this much room has it without asking: `Shared::grow_list`.)
            // SAFETY: as for `HELP_STOCK`.
            unsafe { (*ctx.stock).fill(own.0.len().max(4) * 2 * super::run::VALUE) };
            return 0;
        }
        // What's about to be changed made this program's own (`HELP_OWN`), counted as the
        // interpreter counts it.
        HELP_OWN => {
            let mut made = false;
            let mut takes = |things: usize| {
                let may = may(ctx, (things * super::run::VALUE + super::run::HEAD) as u64);
                made |= may;
                may
            };
            match chunk.ops.get(pc).copied() {
                Some(Ins::ChangeNextIn(list, ..)) if list < chunk.slots => {
                    // SAFETY: a place of the frame.
                    let Value::List(items) = (unsafe { &mut *frame.add(list as usize) }) else { return 1 };
                    if !Counted::alone(items) && takes(items.0.len()) {
                        Counted::make_mut(items);
                    }
                }
                Some(Ins::Open(_)) => {
                    for ins in &chunk.ops[pc..] {
                        let Ins::Open(p) = ins else { break };
                        let Some(place) = chunk.places.get(*p as usize) else { return 1 };
                        // SAFETY: the frame has as many places as the chunk says.
                        if unsafe { reached(frame, chunk.slots, place, &mut takes) }.is_none() {
                            return 1;
                        }
                    }
                }
                _ => {}
            }
            return !made as u64;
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
    let may_hold = |of: &[Expr], ctx: &mut Ctx| of.len() <= 4096 && of.iter().all(there) && may(ctx, (of.len() * super::run::VALUE + super::run::HEAD) as u64);
    let v = match e {
        Expr::Record(..) | Expr::List(_) | Expr::Case(..) => {
            let (Expr::Record(_, of) | Expr::List(of) | Expr::Case(_, _, of)) = e else { return 1 };
            if matches!(e, Expr::Case(..)) && of.is_empty() || !may_hold(of, ctx) {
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
            if !may(ctx, bytes) {
                return 1;
            }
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

/// A place that's a name of the frame's or a field of a record in one, each record on the way
/// made its own if somebody else holds it too (`takes`: may so many things be copied?).
/// `None`: there's no such place, or it may not be.
///
/// # Safety
/// `frame` is a frame of so many places.
unsafe fn reached<'a>(frame: *mut Value, slots: u32, place: &Place, takes: &mut impl FnMut(usize) -> bool) -> Option<&'a mut Value> {
    match place {
        // SAFETY: a place of the frame.
        Place::Local(slot) if *slot < slots => Some(unsafe { &mut *frame.add(*slot as usize) }),
        Place::Field(inner, k) => {
            // SAFETY: as the caller promises.
            let Value::Record(_, fields) = (unsafe { reached(frame, slots, inner, takes) })? else { return None };
            if !Row::alone(fields) && !takes(fields.len()) {
                return None;
            }
            Row::make_mut(fields).get_mut(*k as usize)
        }
        _ => None,
    }
}

/// What machine code asks `help` for besides an instruction's value (the top byte of what
/// it says): room for a list to grow, and a place's value let go of (its address where the
/// frame's would be, and nothing else said).
pub(super) const HELP_GROW: u64 = 1;
pub(super) const HELP_LET_GO: u64 = 2;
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
/// And what an instruction is about to change made its own, where somebody else holds it too:
/// the records on the way to the fields the next call is handed to change (`Ins::Open`, and
/// those after it), or the list a changing loop goes round (`Ins::ChangeNextIn`). Machine code
/// then does the instruction again from its beginning. (1, for the interpreter to do it, unless
/// something was made: so it's never gone round twice for nothing.)
pub(super) const HELP_OWN: u64 = 7;
/// And more rounds (`Ctx::left`), at the end of those there were: whoever runs the program is
/// asked whether to carry on, as the interpreter asks it (`run::more_rounds`). Nothing's
/// answered: if there are any, they're there.
pub(super) const HELP_ROUND: u64 = 8;
/// And memory: a block of a size there's none of in stock (`Stock`), and one too big for it given
/// back. What they're about is where the place's address would be, and in `Ctx::aside`.
pub(super) const HELP_STOCK: u64 = 9;
pub(super) const HELP_BIG: u64 = 10;
/// What's said of a table's next entry (`Ins::EntryNext`, asked as `HELP_INS`) when there are no
/// more.
pub(super) const NO_MORE: u64 = 2;

/// Is this an instruction the interpreter's own code can do for machine code (`HELP_INS`)?
/// One that reads and writes the frame's places and nothing else: no call, no way on to
/// another instruction, nothing that waits.
pub fn plain_one(ins: &Ins) -> bool {
    matches!(ins, Ins::Clear(_) | Ins::Take(..) | Ins::Move(..) | Ins::Field(..) | Ins::Item(..) | Ins::Put(..) | Ins::SetField(..) | Ins::SetItem(..) | Ins::Count(..) | Ins::Push(..) | Ins::Sorted(..))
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
pub(super) const CALLED_BACK: u32 = 0;
pub(super) const CALLED_FRAME: u32 = 8;
pub(super) const CALLED_CHUNK: u32 = 16;
pub(super) const CALLED_DST: u32 = 24;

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
    /// The byte that says a place holds a record, and where in the place the record's number is
    /// (four bytes); and the one for a colour, the only kind besides those above that's in the
    /// place itself: whatever isn't one of them is held somewhere else, and counted there.
    pub record: u8,
    pub record_at: u8,
    pub colour: u8,
}

/// How many bytes a layout takes, kept with machine code (`image.rs`).
pub const LAYOUT_BYTES: usize = 44;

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
        b[40] = self.record;
        b[41] = self.record_at;
        b[42] = self.colour;
        b
    }
    /// As the compiler in Bravo is told it: a row of numbers, in the order `layout_of` in
    /// `src/parts/compiler_native.bravo` takes them.
    #[allow(dead_code)]
    pub fn to_numbers(&self) -> Vec<i64> {
        let bytes = [self.whole, self.number, self.truth, self.nothing, self.list, self.bytes, self.int16, self.int32, self.case].map(i64::from);
        let places = [self.items, self.len, self.room, self.b_items, self.b_len, self.b_room, self.case_at, self.choice_at as u32, self.fields, self.fields_len, self.record as u32, self.record_at as u32, self.colour as u32].map(i64::from);
        bytes.into_iter().chain(places).collect()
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
            record: b[40],
            record_at: b[41],
            colour: b[42],
        }
    }
}

/// Where the items of a list with no room are said to be, and how big a list's head is (the count
/// of who holds it, and its `Vec`).
pub(super) const NO_ROOM: i64 = 8;
pub(super) const LIST_HEAD: u32 = 32;
const _: () = assert!(super::share::counted_size::<Items>() == LIST_HEAD as usize || core::mem::size_of::<usize>() != 8);

/// How big a value is, where what it holds is, and where a truth's is.
pub(super) const VALUE: u32 = 16;
pub(super) const HELD: u32 = 8;
pub(super) const TRUTH: u32 = 1;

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
    // A record's number: four bytes, in the place of it every record has it in, and nothing else
    // in its first eight but the byte that says it's one; and what isn't held anywhere else.
    let numbered = Value::Record(0x1234_5678, row.clone());
    let four = |v: &Value, at: usize| -> u32 {
        // SAFETY: the last four of a record's first eight bytes: its number, written when it was
        // made (the only place for four bytes in a row beside the byte of its kind).
        unsafe { ((v as *const Value as *const u8).add(at) as *const u32).read_unaligned() }
    };
    let (rec, colour) = (byte(&record, 0), byte(&Value::Colour(7), 0));
    if byte(&numbered, 0) != rec || four(&numbered, 4) != 0x1234_5678 || rec == colour {
        return None;
    }
    let others = [nothing, tags.0, tags.1, tags.2, kind, b_kind, more[0], more[1], case, byte(&Value::Text(Counted::new(alloc::string::String::new())), 0), byte(&Value::Table(Counted::new(super::run::Entries::default())), 0)];
    if others.contains(&rec) || others.contains(&colour) {
        return None;
    }
    // (An empty list: no room, no items, and for where they'd be something that isn't nought,
    // `Vec`'s word for a list with no room. Machine code makes one by writing that.)
    let none = Counted::new(Items(Vec::new()));
    // SAFETY: as for the list above.
    let w: [usize; 4] = unsafe { (Counted::address(&none) as *const [usize; 4]).read() };
    if w[items] != NO_ROOM as usize || w[len] != 0 || w[room] != 0 || core::mem::align_of::<Value>() != 8 {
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
        record: rec,
        record_at: 4,
        colour,
    })
}

// What makes the machine code is part of the compiler (`maker.rs`), and is asked for here by
// whoever has one.
#[cfg(not(theos_kernel))]
pub use super::maker::*;
