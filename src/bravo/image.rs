//! A program made ready to run, as bytes, and back: so that it can be kept, and run again
//! without being read, checked and turned into instructions and machine code again
//! (ahead-of-time compilation and caching, `docs/language.md`).
//!
//! What's kept is everything running a program needs: its records and choices, its
//! functions' names and types, its constants, what an app is, its instructions with what
//! they name, and its machine code, if it has some. What only checking and lowering used
//! (the functions' and an app's statements) is left out: they're empty when it comes back.
//!
//! Machine code goes into memory where it may be run wherever that is (it holds no
//! addresses of its own: its jumps go so far from where they are, and where it finds itself
//! it works out as it runs), so it's kept as bytes with each part's place in them, and the
//! places are set again when it's put somewhere. It's for the processor it was made for,
//! with values laid out as they were where it was made (`native::Layout`): where either
//! isn't so, the program runs without it. (So machine code made ahead of time when Theos
//! is built, for the kernel's parts written in Bravo, is used only by a kernel whose values
//! are laid out the same.)
//!
//! ```text
//! "BRAVO-MADE" (10), the format (2), the processor (1), whether it has machine code (1: 0
//! none, 1 here at the end, 2 kept apart, with its length and a sum of its bytes at the end
//! instead), the layout it was made for (32: noughts if it has none), then the program: numbers as few bytes as they take (seven bits a byte, the top bit
//! saying another follows; whole numbers that may be below nought with their sign in the
//! lowest bit), real numbers as their eight or four bytes, texts as their length and
//! their UTF-8, lists as their length and their items, a choice of kind as its number.
//! ```
//!
//! The bytes are trusted to be what this file wrote (a program's machine code runs as it
//! is): they're kept where only Theos can put them (`vaultjob`'s rule: nothing kept on a
//! drive can be run unless it's sealed with a key the drive doesn't hold).

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use super::code::*;
use super::share::Counted;

const MAGIC: &[u8; 10] = b"BRAVO-MADE";
/// Changed whenever what's written here changes, or how the machine code kept here goes with
/// the interpreter that runs it (6: a call writes none of a new frame's places but what it
/// hands over, and a function giving back leaves its places holding nothing: machine code
/// kept from before would do neither; 9: what machine code asks Rust is said shorter; 10:
/// `machine` has four more words, and those after them are counted from further on; 12:
/// `single` is a sum that machine code does, where it was a word asked of Rust; 13: a list
/// set to `[]` is emptied where it is, by a step the instructions didn't have, and
/// `maths`'s words of numbers are sums that machine code calls Rust's function for; 14:
/// `finite` is a sum too, and a whole number divided by a power of two written out, or what's
/// left over of it, is its bits moved down, or its low bits; 15: a text written out is one
/// of the program's constants, something compared with one is a sum of its own, and machine
/// code asks Rust's comparison of two things straight, by an address the `Ctx` has; 16:
/// `abs` of a number and a minus sign before one are sums; 17: `signed` and `signed_big` of
/// 1, 2 or 4 bytes written out are sums that machine code does, as `unsigned` is; 18 and
/// 19: a number read out of bytes with how many in a place of its own, and `text_at`, are
/// sums of their own; 20: a record's fields and what a case holds are in one piece of
/// memory with their count; 21: machine code hands over a record's field to be changed, which
/// the interpreter has to know how to put back).
const FORMAT: u16 = 22;
/// The processor machine code is made for.
const PROCESSOR: u8 = if cfg!(target_arch = "aarch64") { 1 } else if cfg!(target_arch = "x86_64") { 2 } else { 0 };
/// Where the program begins, after the header.
const HEADER: usize = 14 + super::native::LAYOUT_BYTES;

/// A processor's number here, by its name (`native::make_named`'s).
fn processor_named(name: &str) -> u8 {
    match name {
        "aarch64" => 1,
        "x86_64" => 2,
        _ => 0,
    }
}

/// Bytes being written.
pub struct Out(Vec<u8>);

impl Out {
    fn byte(&mut self, b: u8) {
        self.0.push(b);
    }
    fn number(&mut self, mut n: u64) {
        while n >= 0x80 {
            self.0.push(n as u8 | 0x80);
            n >>= 7;
        }
        self.0.push(n as u8);
    }
}

/// Bytes being read.
pub struct In<'a> {
    b: &'a [u8],
    at: usize,
}

impl In<'_> {
    fn byte(&mut self) -> Option<u8> {
        let b = *self.b.get(self.at)?;
        self.at += 1;
        Some(b)
    }
    fn number(&mut self) -> Option<u64> {
        let mut n = 0u64;
        for k in 0..10 {
            let b = self.byte()?;
            n |= ((b & 0x7f) as u64) << (7 * k);
            if b & 0x80 == 0 {
                return Some(n);
            }
        }
        None
    }
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }
    /// A length, no longer than what's left could hold (so damaged bytes can't ask for
    /// all the memory there is).
    fn length(&mut self) -> Option<usize> {
        let n = self.number()? as usize;
        (n <= self.b.len() - self.at).then_some(n)
    }
}

/// Something that can be written as bytes and read back.
pub trait Pack: Sized {
    fn put(&self, w: &mut Out);
    fn get(r: &mut In) -> Option<Self>;
}

macro_rules! unsigned {
    ($($t:ty),*) => {$(
        impl Pack for $t {
            fn put(&self, w: &mut Out) {
                w.number(*self as u64);
            }
            fn get(r: &mut In) -> Option<Self> {
                <$t>::try_from(r.number()?).ok()
            }
        }
    )*};
}
unsigned!(u8, u16, u32, u64, usize);

macro_rules! signed {
    ($($t:ty),*) => {$(
        impl Pack for $t {
            fn put(&self, w: &mut Out) {
                let n = *self as i64;
                w.number(((n << 1) ^ (n >> 63)) as u64);
            }
            fn get(r: &mut In) -> Option<Self> {
                let z = r.number()?;
                <$t>::try_from(((z >> 1) as i64) ^ -((z & 1) as i64)).ok()
            }
        }
    )*};
}
signed!(i32, i64);

impl Pack for bool {
    fn put(&self, w: &mut Out) {
        w.byte(*self as u8);
    }
    fn get(r: &mut In) -> Option<Self> {
        match r.byte()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

impl Pack for f64 {
    fn put(&self, w: &mut Out) {
        w.0.extend_from_slice(&self.to_bits().to_le_bytes());
    }
    fn get(r: &mut In) -> Option<Self> {
        Some(f64::from_bits(u64::from_le_bytes(r.take(8)?.try_into().ok()?)))
    }
}

impl Pack for f32 {
    fn put(&self, w: &mut Out) {
        w.0.extend_from_slice(&self.to_bits().to_le_bytes());
    }
    fn get(r: &mut In) -> Option<Self> {
        Some(f32::from_bits(u32::from_le_bytes(r.take(4)?.try_into().ok()?)))
    }
}

impl Pack for String {
    fn put(&self, w: &mut Out) {
        w.number(self.len() as u64);
        w.0.extend_from_slice(self.as_bytes());
    }
    fn get(r: &mut In) -> Option<Self> {
        let n = r.length()?;
        Some(String::from(core::str::from_utf8(r.take(n)?).ok()?))
    }
}

impl Pack for Box<str> {
    fn put(&self, w: &mut Out) {
        w.number(self.len() as u64);
        w.0.extend_from_slice(self.as_bytes());
    }
    fn get(r: &mut In) -> Option<Self> {
        String::get(r).map(String::into_boxed_str)
    }
}

impl<T: Pack> Pack for Vec<T> {
    fn put(&self, w: &mut Out) {
        w.number(self.len() as u64);
        self.iter().for_each(|x| x.put(w));
    }
    fn get(r: &mut In) -> Option<Self> {
        let n = r.length()?;
        let mut v = Vec::with_capacity(n);
        for _ in 0..n {
            v.push(T::get(r)?);
        }
        Some(v)
    }
}

impl<T: Pack> Pack for Option<T> {
    fn put(&self, w: &mut Out) {
        match self {
            Some(x) => {
                w.byte(1);
                x.put(w);
            }
            None => w.byte(0),
        }
    }
    fn get(r: &mut In) -> Option<Self> {
        match r.byte()? {
            0 => Some(None),
            1 => Some(Some(T::get(r)?)),
            _ => None,
        }
    }
}

impl<T: Pack> Pack for Box<T> {
    fn put(&self, w: &mut Out) {
        (**self).put(w);
    }
    fn get(r: &mut In) -> Option<Self> {
        T::get(r).map(Box::new)
    }
}

impl<T: Pack> Pack for Counted<T> {
    fn put(&self, w: &mut Out) {
        (**self).put(w);
    }
    fn get(r: &mut In) -> Option<Self> {
        T::get(r).map(Counted::new)
    }
}

impl<A: Pack, B: Pack> Pack for (A, B) {
    fn put(&self, w: &mut Out) {
        self.0.put(w);
        self.1.put(w);
    }
    fn get(r: &mut In) -> Option<Self> {
        Some((A::get(r)?, B::get(r)?))
    }
}

/// A choice of kind: its number, then what it holds. (Every kind is written here, so one
/// that's added to `code.rs` and not here stops the build.)
macro_rules! choice {
    ($t:ident { $($n:literal => $v:ident $( ( $($f:ident),* ) )? ),* $(,)? }) => {
        impl Pack for $t {
            #[allow(unused_variables)]
            fn put(&self, w: &mut Out) {
                match self {
                    $( $t::$v $( ( $($f),* ) )? => {
                        w.byte($n);
                        $( $( $f.put(w); )* )?
                    } )*
                }
            }
            fn get(r: &mut In) -> Option<Self> {
                Some(match r.byte()? {
                    $( $n => $t::$v $( ( $( { let _ = stringify!($f); Pack::get(r)? } ),* ) )?, )*
                    _ => return None,
                })
            }
        }
    };
}

macro_rules! record {
    ($t:ident { $($f:ident),* $(,)? }) => {
        impl Pack for $t {
            fn put(&self, w: &mut Out) {
                $( self.$f.put(w); )*
            }
            fn get(r: &mut In) -> Option<Self> {
                Some($t { $( $f: Pack::get(r)? ),* })
            }
        }
    };
}

choice!(Type {
    0 => Whole,
    1 => Number,
    2 => Truth,
    3 => Text,
    4 => List(a),
    5 => Table(a, b),
    6 => Maybe(a),
    7 => Record(a),
    8 => Choice(a),
    9 => Colour,
    10 => Byte,
    11 => Int16,
    12 => Int32,
    13 => Thing,
    14 => Var(a),
    15 => Unit,
    16 => NothingYet,
    17 => EmptyList,
    18 => EmptyTable,
    19 => Wrong,
});

choice!(Op {
    0 => AddW,
    1 => SubW,
    2 => MulW,
    3 => DivW,
    4 => ModW,
    5 => DivWN,
    6 => AddN,
    7 => SubN,
    8 => MulN,
    9 => DivN,
    10 => Join,
    11 => Eq,
    12 => Ne,
    13 => LtW,
    14 => LeW,
    15 => GtW,
    16 => GeW,
    17 => LtN,
    18 => LeN,
    19 => GtN,
    20 => GeN,
    21 => LtT,
    22 => LeT,
    23 => GtT,
    24 => GeT,
    25 => AndW,
    26 => OrW,
    27 => XorW,
    28 => ShlW,
    29 => ShrW,
    30 => LowW,
    31 => AddU,
    32 => SubU,
    33 => MulU,
    34 => LtU,
    35 => ShrU,
    36 => OnesW,
    37 => FirstW,
    38 => LastW,
    39 => Un1,
    40 => Un2,
    41 => Un4,
    42 => Un8,
    43 => Big2,
    44 => Big4,
    45 => Big8,
    46 => SingleN,
    47 => Maths(which),
    48 => FiniteN,
    49 => EqC,
    50 => NeC,
    51 => LtC,
    52 => LeC,
    53 => GtC,
    54 => GeC,
    55 => AbsN,
    56 => NegN,
    57 => Si1,
    58 => Si2,
    59 => Si4,
    60 => SiBig2,
    61 => SiBig4,
    62 => UnN,
    63 => BigN,
    64 => SiN,
    65 => SiBigN,
    66 => TextN,
    67 => WordAt,
    68 => WordTo,
});

choice!(Builtin {
    0 => Count,
    1 => Add,
    2 => Insert,
    3 => RemoveItem,
    4 => RemoveKey,
    5 => Clear,
    6 => Contains,
    7 => Find,
    8 => Sort,
    9 => Reverse,
    10 => First,
    11 => Last,
    12 => Keys,
    13 => Values,
    14 => Has,
    15 => Join,
    16 => Split,
    17 => Upper,
    18 => Lower,
    19 => Trim,
    20 => Part,
    21 => StartsWith,
    22 => EndsWith,
    23 => Replace,
    24 => WholeToNumber,
    25 => ToBytes,
    26 => FromBytes,
    27 => ToInt16,
    28 => ToInt32,
    29 => TextToNumber,
    30 => TextToWhole,
    31 => ToText,
    32 => Round,
    33 => Floor,
    34 => Ceiling,
    35 => AbsW,
    36 => AbsN,
    37 => MinW,
    38 => MinN,
    39 => MaxW,
    40 => MaxN,
    41 => Random,
    42 => Ask,
    43 => Copy,
    44 => Copied,
    45 => Sqrt,
    46 => Sin,
    47 => Cos,
    48 => Tan,
    49 => Atan2,
    50 => Power,
    51 => Asin,
    52 => Acos,
    53 => Empty,
});

choice!(Kind {
    0 => Other,
    1 => Whole,
    2 => Number,
    3 => Truth,
    4 => Counted,
    5 => Nothing,
});

choice!(TextPiece {
    0 => Lit(a),
    1 => Code(a),
});

choice!(Expr {
    0 => Whole(a),
    1 => Number(a),
    2 => Truth(a),
    3 => Text(a),
    4 => Nothing,
    5 => Local(a),
    6 => Take(a),
    7 => Constant(a),
    8 => Field(a, b),
    9 => Item(a, b, c),
    10 => Entry(a, b),
    11 => Call(a, b, c),
    12 => Builtin(a, b, c),
    13 => Kit(a, b, c, d),
    14 => Kept(a, b, c),
    15 => From(a),
    16 => Colour(a),
    17 => Record(a, b),
    18 => Case(a, b, c),
    19 => List(a),
    20 => Table(a),
    21 => Neg(a, b, c),
    22 => Not(a),
    23 => Binary(a, b, c, d),
    24 => And(a, b),
    25 => Or(a, b),
    26 => Pieces(a),
    27 => OrElse(a, b),
    28 => Try(a, b, c),
});

choice!(Place {
    0 => Local(a),
    1 => Field(a, b),
    2 => Item(a, b, c),
    3 => Entry(a, b),
});

choice!(Arg {
    0 => Value(a),
    1 => Change(a),
});

choice!(Ins {
    0 => Eval(a, b),
    1 => Do(a),
    2 => Move(a, b),
    3 => Take(a, b),
    4 => Clear(a),
    5 => Small(a, b),
    6 => Number(a, b),
    7 => Truth(a, b),
    8 => Binary(a, b, c, d),
    9 => BinaryK(a, b, c, d),
    10 => BinaryF(a, b, c, d),
    11 => Not(a, b),
    12 => Field(a, b, c),
    13 => Item(a, b, c),
    14 => Put(a, b),
    15 => SetField(a, b, c),
    16 => SetItem(a, b, c),
    17 => Count(a, b),
    18 => Push(a, b),
    19 => Sorted(a, b, c),
    20 => Shared(a, b, c),
    21 => Jump(a),
    22 => If(a, b),
    23 => Unless(a, b),
    24 => IfOp(a, b, c, d),
    25 => UnlessOp(a, b, c, d),
    26 => IfOpK(a, b, c, d),
    27 => UnlessOpK(a, b, c, d),
    28 => IfOpF(a, b, c, d),
    29 => UnlessOpF(a, b, c, d),
    30 => IfNothing(a, b),
    31 => IfSome(a, b),
    32 => Round,
    33 => EachNext(a, b, c),
    34 => EntryNext(a, b),
    35 => RangeStart(a),
    36 => RangeNext(a, b, c),
    37 => RangeStep(a, b),
    38 => RepeatNext(a, b),
    39 => ChangeOpen(a, b, c),
    40 => ChangeNext(a),
    41 => ChangeBack,
    42 => ChangeClose,
    43 => ChangeNextIn(a, b, c),
    44 => ChangeBackIn(a, b),
    45 => UnlessCase(a, b, c),
    46 => Held(a, b, c),
    47 => Open(a),
    48 => Call(a, b, c),
    49 => Return(a),
    50 => ReturnNothing,
    51 => Fail(a),
    52 => Try(a, b),
    53 => Tried,
    54 => Kit(a, b, c, d, e),
    55 => Ask(a, b),
    56 => Show(a),
    57 => Start(a, b, c),
    58 => Join,
    59 => Native(a),
    60 => Line,
    61 => ColumnOpen,
    62 => ColumnClose(a),
    63 => Label(a),
    64 => Button(a, b, c),
    65 => TypeOn(a, b, c),
    66 => Tick(a, b),
    67 => Slider(a, b, c),
    68 => Space,
    69 => Every(a, b, c),
    70 => Pick(a, b),
    71 => CanvasOpen(a, b),
    72 => CanvasClose(a, b, c),
    73 => Typed(a, b, c),
    74 => CanvasHeld(a, b, c),
    75 => WindowClose(a, b, c),
    76 => DialogClose(a),
    77 => MenuClose(a),
});

record!(RecordInfo { name, fields, defaults });
record!(CaseInfo { name, fields });
record!(ChoiceInfo { name, cases });
record!(Name { name, slot, from, to });
record!(Query { slot, over, filter, sort, select, line });
record!(Share { chunk, slot, reads, sorted, weight, to });

/// (Without its statements: only checking and lowering use them.)
impl Pack for Function {
    fn put(&self, w: &mut Out) {
        self.name.put(w);
        self.params.put(w);
        self.slots.put(w);
        self.line.put(w);
        self.types.put(w);
        self.names.put(w);
        self.returns.put(w);
    }
    fn get(r: &mut In) -> Option<Self> {
        Some(Function { name: Pack::get(r)?, params: Pack::get(r)?, slots: Pack::get(r)?, line: Pack::get(r)?, types: Pack::get(r)?, names: Pack::get(r)?, returns: Pack::get(r)?, body: Vec::new() })
    }
}

impl Pack for App {
    fn put(&self, w: &mut Out) {
        self.name.put(w);
        self.state.put(w);
        self.title.put(w);
        self.size.put(w);
        self.slots.put(w);
        self.line.put(w);
        self.start.put(w);
        self.draw.put(w);
        self.does_at.put(w);
        self.frame.put(w);
        self.remembers.put(w);
        self.fresh.put(w);
        self.types.put(w);
        self.names.put(w);
    }
    fn get(r: &mut In) -> Option<Self> {
        Some(App {
            name: Pack::get(r)?,
            state: Pack::get(r)?,
            title: Pack::get(r)?,
            size: Pack::get(r)?,
            slots: Pack::get(r)?,
            line: Pack::get(r)?,
            start: Pack::get(r)?,
            draw: Pack::get(r)?,
            does_at: Pack::get(r)?,
            frame: Pack::get(r)?,
            remembers: Pack::get(r)?,
            fresh: Pack::get(r)?,
            types: Pack::get(r)?,
            names: Pack::get(r)?,
            body: Vec::new(),
            does: Vec::new(),
        })
    }
}

/// A chunk, with where its machine code begins counted from the program's machine code's
/// beginning (`enter`), plus one (nought: none).
fn put_chunk(c: &Chunk, enter: usize, w: &mut Out) {
    c.ops.put(w);
    c.lines.put(w);
    c.exprs.put(w);
    c.places.put(w);
    c.slots.put(w);
    c.locals.put(w);
    c.params.put(w);
    c.changes.put(w);
    c.part.put(w);
    c.shares.put(w);
    c.kinds.put(w);
    c.reads.put(w);
    c.bytes.put(w);
    c.fast.put(w);
    let at = if enter != 0 && c.native >= enter { c.native - enter + 1 } else { 0 };
    at.put(w);
    c.gives.put(w);
    c.name.put(w);
    c.names.put(w);
}

fn get_chunk(r: &mut In) -> Option<(Chunk, usize)> {
    let mut c = Chunk {
        ops: Pack::get(r)?,
        lines: Pack::get(r)?,
        exprs: Pack::get(r)?,
        places: Pack::get(r)?,
        slots: Pack::get(r)?,
        locals: Pack::get(r)?,
        params: Pack::get(r)?,
        changes: Pack::get(r)?,
        part: Pack::get(r)?,
        shares: Pack::get(r)?,
        kinds: Pack::get(r)?,
        reads: Pack::get(r)?,
        bytes: Pack::get(r)?,
        fast: Pack::get(r)?,
        ..Chunk::default()
    };
    let at: usize = Pack::get(r)?;
    c.gives = Pack::get(r)?;
    c.name = Pack::get(r)?;
    c.names = Pack::get(r)?;
    // (Every instruction has its line, and its kinds where they're kept.)
    if c.lines.len() != c.ops.len() || (!c.fast.is_empty() && c.fast.len() != c.ops.len()) {
        return None;
    }
    if !c.fast.is_empty() {
        c.note_loops();
    }
    Some((c, at))
}

/// A program made ready, as bytes: `machine`, the bytes of its machine code (as
/// `native::make` handed them to be placed, which begin where `code.enter` is), if it has
/// any.
pub fn to_bytes(code: &Code, machine: Option<&[u8]>) -> Vec<u8> {
    let lay = super::native::layout();
    with_header(code, machine.filter(|_| lay.is_some()), PROCESSOR, lay.map_or([0; super::native::LAYOUT_BYTES], |l| l.to_bytes()), false)
}

/// The same for machine code made for another processor, or for values laid out as `lay`
/// says (`native::make_named`: ahead of time, when Theos is built); `apart`: the machine
/// code isn't written here, only its length and a sum of its bytes, for whoever keeps it
/// elsewhere (the kernel, among its own code) and hands it to `from_bytes_apart`.
pub fn to_bytes_for(code: &Code, machine: Option<&[u8]>, processor: &str, lay: super::native::Layout, apart: bool) -> Vec<u8> {
    with_header(code, machine, processor_named(processor), lay.to_bytes(), apart)
}

/// A sum of machine code's bytes (FNV-1a), to tell that what's handed over apart is what
/// the program was made with.
fn sum_of(b: &[u8]) -> u64 {
    b.iter().fold(0xCBF2_9CE4_8422_2325, |h, x| (h ^ *x as u64).wrapping_mul(0x0000_0100_0000_01B3))
}

fn with_header(code: &Code, machine: Option<&[u8]>, processor: u8, lay: [u8; super::native::LAYOUT_BYTES], apart: bool) -> Vec<u8> {
    let mut w = Out(Vec::new());
    w.0.extend_from_slice(MAGIC);
    w.0.extend_from_slice(&FORMAT.to_le_bytes());
    let machine = machine.filter(|_| code.enter != 0);
    w.byte(processor);
    w.byte(match machine {
        None => 0,
        Some(_) if apart => 2,
        Some(_) => 1,
    });
    w.0.extend_from_slice(if machine.is_some() { &lay } else { &[0; super::native::LAYOUT_BYTES] });
    code.records.put(&mut w);
    code.choices.put(&mut w);
    code.functions.put(&mut w);
    code.constants.put(&mut w);
    code.main.put(&mut w);
    code.app.put(&mut w);
    code.files.put(&mut w);
    let enter = if machine.is_some() { code.enter } else { 0 };
    code.chunks.len().put(&mut w);
    for c in &code.chunks {
        put_chunk(c, enter, &mut w);
    }
    code.pure.put(&mut w);
    code.stepping.put(&mut w);
    match machine {
        Some(m) if apart => {
            m.len().put(&mut w);
            w.0.extend_from_slice(&sum_of(m).to_le_bytes());
        }
        Some(m) => {
            m.len().put(&mut w);
            w.0.extend_from_slice(m);
        }
        None => 0usize.put(&mut w),
    }
    w.0
}

/// Whether a program's bytes with its machine code among them (`inside`: as the compiler in
/// Bravo gives them) are the same program, byte for byte, as `made` with its machine code kept
/// apart (`to_bytes_for`'s `apart`).
#[allow(dead_code)]
pub fn same_apart(inside: &[u8], made: &[u8], machine: &[u8]) -> bool {
    if machine.is_empty() {
        return inside == made;
    }
    let mut len = Out(Vec::new());
    machine.len().put(&mut len);
    let Some(head) = made.len().checked_sub(len.0.len() + 8).filter(|head| *head >= HEADER && inside.len() == *head + len.0.len() + machine.len()) else { return false };
    let (one, other) = (&inside[..head], &made[..head]);
    one[..13] == other[..13] && one[13] == 1 && other[13] == 2 && one[14..] == other[14..] && inside[head..head + len.0.len()] == len.0[..] && made[head..head + len.0.len()] == len.0[..] && inside[head + len.0.len()..] == *machine
}

/// The same where the machine code kept apart isn't at hand: by its length and its sum, which
/// `made` ends with.
#[allow(dead_code)]
pub fn same_summed(inside: &[u8], made: &[u8]) -> bool {
    if made.len() < HEADER + 9 || made[13] == 0 {
        return inside == made;
    }
    let head = made.len() - 8;
    made[13] == 2 && inside.len() > head && inside[13] == 1 && inside[..13] == made[..13] && inside[14..head] == made[14..head] && sum_of(&inside[head..]).to_le_bytes() == made[head..]
}

/// A program made ready, from its bytes: its machine code (if it has some, and it's for
/// this processor and the way values are laid out here) handed to `place`, which puts it
/// where it may be run and says where; `None` there, and the program runs without it.
/// `None`: these aren't such bytes, or not from this format, or damaged.
pub fn from_bytes(b: &[u8], place: &mut dyn FnMut(&[u8]) -> Option<usize>) -> Option<Code> {
    read_back(b, None, place)
}

/// The same for a program whose machine code was kept apart (`to_bytes_for`'s `apart`):
/// `machine` is it, used only if it's the length and has the sum the program says.
pub fn from_bytes_apart(b: &[u8], machine: &[u8], place: &mut dyn FnMut(&[u8]) -> Option<usize>) -> Option<Code> {
    read_back(b, Some(machine), place)
}

fn read_back(b: &[u8], apart: Option<&[u8]>, place: &mut dyn FnMut(&[u8]) -> Option<usize>) -> Option<Code> {
    if b.len() < HEADER || &b[..10] != MAGIC || u16::from_le_bytes([b[10], b[11]]) != FORMAT {
        return None;
    }
    let mut r = In { b, at: HEADER };
    let mut lay = [0u8; super::native::LAYOUT_BYTES];
    lay.copy_from_slice(&b[14..HEADER]);
    let ours = b[12] == PROCESSOR && matches!(b[13], 1 | 2) && super::native::layout().is_some_and(|l| l == super::native::Layout::from_bytes(&lay));
    let mut code = Code {
        records: Pack::get(&mut r)?,
        choices: Pack::get(&mut r)?,
        functions: Pack::get(&mut r)?,
        constants: Pack::get(&mut r)?,
        constant_types: Vec::new(),
        main: Pack::get(&mut r)?,
        app: Pack::get(&mut r)?,
        files: Pack::get(&mut r)?,
        chunks: Vec::new(),
        pure: Vec::new(),
        enter: 0,
        texts: Default::default(),
        stepping: false,
        alone: false,
    };
    let n = r.length()?;
    let mut at = Vec::with_capacity(n);
    for _ in 0..n {
        let (c, a) = get_chunk(&mut r)?;
        code.chunks.push(c);
        at.push(a);
    }
    code.pure = Pack::get(&mut r)?;
    code.stepping = Pack::get(&mut r)?;
    let machine = if b[13] == 2 {
        // (Kept apart: what's handed over, if it's what the program was made with.)
        let len = r.number()? as usize;
        let sum = u64::from_le_bytes(r.take(8)?.try_into().ok()?);
        apart.filter(|m| m.len() == len && sum_of(m) == sum).unwrap_or(&[])
    } else {
        let len = r.length()?;
        let from = r.at;
        r.take(len)?;
        &b[from..from + len]
    };
    if r.at != b.len() {
        return None;
    }
    // Machine code put where it may be run, and every part's place in it set; or, without
    // it, the instructions alone.
    let placed = if ours && !machine.is_empty() { place(machine) } else { None };
    match placed {
        Some(base) => {
            code.enter = base;
            code.texts = super::native::texts_of(&code);
            for (c, a) in code.chunks.iter_mut().zip(at) {
                c.native = if a == 0 { 0 } else { base + a - 1 };
            }
        }
        None => code.chunks.iter_mut().for_each(|c| {
            c.fast.clear();
            c.native = 0;
        }),
    }
    Some(code)
}
