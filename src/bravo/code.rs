//! A Bravo program after checking: every name looked up (a local is a place in its
//! function's frame, a field a number), every operation settled by its types (adding two
//! whole numbers isn't the same instruction as adding two numbers), nothing left that can
//! be wrong about types. `run` carries this out; a compiler would start from it too.

use alloc::boxed::Box;
use super::share::Counted;
use alloc::string::String;
use alloc::vec::Vec;

/// A type, settled.
#[derive(Clone, Debug, PartialEq)]
pub enum Type {
    Whole,
    Number,
    Truth,
    Text,
    List(Counted<Type>),
    Table(Counted<Type>, Counted<Type>),
    Maybe(Counted<Type>),
    /// A record or a choice: its place in `Code::records` or `Code::choices`.
    Record(usize),
    Choice(usize),
    /// A colour (the `graphics` sub-language's).
    Colour,
    /// A byte: only as a list's items (`list of byte`, held a byte each), and read from
    /// there as a whole number. And likewise a 16-bit and a 32-bit whole number below
    /// nought or not (`list of int16`, two bytes each; `list of int32`, four).
    Byte,
    Int16,
    Int32,
    /// A thing in a game's world (the `game` sub-languages'): which one, as a number the
    /// program can't do sums with.
    Thing,
    /// Inside a function that takes `any T`: that type, whatever it is in a call (which
    /// of the function's such types).
    Var(u8),
    /// A function that gives nothing back.
    Unit,
    /// `nothing`, `[]` and `[:]` before what's round them says what they're of.
    NothingYet,
    EmptyList,
    EmptyTable,
    /// Something already reported: fits anywhere, so one mistake is said once.
    Wrong,
}

#[derive(Clone, Debug)]
pub struct RecordInfo {
    pub name: String,
    pub fields: Vec<(String, Type)>,
    /// What each field starts as, where the record says (for a kept record that was kept
    /// before the field was thought of).
    pub defaults: Vec<Option<Expr>>,
}

#[derive(Clone, Debug)]
pub struct CaseInfo {
    pub name: String,
    pub fields: Vec<(String, Type)>,
}

#[derive(Clone, Debug)]
pub struct ChoiceInfo {
    pub name: String,
    pub cases: Vec<CaseInfo>,
}

/// Statements one after another, each with the line it's written on (so whatever stops a
/// program can say where).
pub type Block = Vec<(u32, Stmt)>;

#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    /// The parameters are the frame's first places; `true`: a `change` one, written back to
    /// the caller's variable when the function is done.
    pub params: Vec<bool>,
    /// How many places its frame has (parameters, then everything named inside).
    pub slots: u32,
    pub body: Block,
    pub line: u32,
    /// The type of what each of those places holds.
    pub types: Vec<Type>,
    /// Its names, for looking at a program that's stopped at one of its lines.
    pub names: Vec<Name>,
    /// The type of what it gives back (`Type::Unit`: nothing).
    pub returns: Type,
}

/// A name the lines of a function (or of an app) can see: its place in the frame, and the
/// lines it's there for, from the one it's made on to the last line of the block it's made
/// in (a parameter, and what an app remembers: every line).
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub name: String,
    pub slot: u32,
    pub from: u32,
    pub to: u32,
}

/// Texts as values, one after another in memory, for machine code to take.
#[derive(Clone, Default)]
pub struct Texts(pub Vec<super::run::Value>);

impl core::fmt::Debug for Texts {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} texts", self.0.len())
    }
}

#[derive(Clone, Debug)]
pub struct Code {
    pub records: Vec<RecordInfo>,
    pub choices: Vec<ChoiceInfo>,
    pub functions: Vec<Function>,
    /// The `let`s outside functions, in the order written, each with its line.
    pub constants: Vec<(u32, Expr)>,
    /// What type each is, for the instructions made from the functions that use them (and
    /// not kept with the program after that).
    pub constant_types: Vec<Type>,
    /// `main`, if the program has one, and whether it can fail.
    pub main: Option<(usize, bool)>,
    /// What the program is, if it's an app.
    pub app: Option<App>,
    /// The program's files by name, without `.bravo` (the first is the program itself):
    /// which one a line is in is in the line's number (`super::file_of`).
    pub files: Vec<String>,
    /// The program as instructions (`lower.rs`): each function's, in the functions' order,
    /// then an app's (`App::start`, `App::draw` and what its buttons do), then those of
    /// the questions that can be shared out over the cores (`Share::chunk`).
    pub chunks: Vec<Chunk>,
    /// For each function: it only works values out (`pure.rs`).
    pub pure: Vec<bool>,
    /// Where the program's machine code is gone into, if it has any (`native.rs`).
    pub enter: usize,
    /// The texts written out in it that its machine code puts somewhere (`native::texts_of`),
    /// if it has any.
    pub texts: Texts,
    /// It was made to be stepped through: every line begins with `Ins::Line`.
    pub stepping: bool,
    /// It's one of Theos's own parts that stand alone: nothing but whole numbers, the words
    /// of `memory` and its own functions, all of it machine code that asks nobody anything
    /// (`compile_alone`; docs/language.md, "Parts that stand alone").
    pub alone: bool,
}

/// An app: what it remembers, and its window.
///
/// The window's description is run like a function's body, each time something has
/// changed, and makes what's on the screen (`ui.rs`). The state lives in the first places
/// of its frame, so everything that works on a variable works on the state; what a button
/// does is run in the same frame, with what the description had named when it came to the
/// button put back first.
#[derive(Clone, Debug)]
pub struct App {
    pub name: String,
    /// What each thing in the state starts as, with its line.
    pub state: Vec<(u32, Expr)>,
    pub title: Expr,
    /// How wide and how tall the window asks to be, in dots.
    pub size: (u32, u32),
    /// How many places the frame has (the state, then everything named in the description
    /// and in what the buttons do).
    pub slots: u32,
    pub body: Block,
    /// What each button does (a `Stmt::Button` says which of these is its own).
    pub does: Vec<Block>,
    pub line: u32,
    /// Its instructions, as places in `Code::chunks`: what makes the state, what describes
    /// the window (and gives its title), and the first of what the buttons do (the others
    /// follow it). They all run in the one frame, which has this many places.
    pub start: u32,
    pub draw: u32,
    pub does_at: u32,
    pub frame: u32,
    /// How many things the state has (the frame's first places).
    pub remembers: u32,
    /// Which of the state's things are `fresh`: made anew each time the app is opened, and
    /// not kept with the rest (one for each of `remembers`).
    pub fresh: Vec<bool>,
    /// The type of what each of the frame's named places holds.
    pub types: Vec<Type>,
    /// The state's names and the description's, for looking at an app that's stopped.
    pub names: Vec<Name>,
}

/// Somewhere a value can be put: a local, or a field or item inside one.
#[derive(Clone, Debug)]
pub enum Place {
    Local(u32),
    Field(Box<Place>, u32),
    /// An item of a list (counted from 1).
    Item(Box<Place>, Box<Expr>, u32),
    /// A table's entry for a key (only where something is put in).
    Entry(Box<Place>, Box<Expr>),
}

/// A question asked of a list (`from x in list where ... sort by ... select ...`): the
/// frame's place each item has in turn, and the parts.
#[derive(Clone, Debug)]
pub struct Query {
    pub slot: u32,
    pub over: Expr,
    pub filter: Option<Expr>,
    pub sort: Option<Expr>,
    pub select: Option<Expr>,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub enum Arg {
    Value(Expr),
    Change(Place),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    AddW,
    SubW,
    MulW,
    /// Whole by whole, giving a whole (`div`), and what's left over (`mod`).
    DivW,
    ModW,
    /// Whole by whole, giving a number (`/`).
    DivWN,
    AddN,
    SubN,
    MulN,
    DivN,
    Join,
    Eq,
    Ne,
    LtW,
    LeW,
    GtW,
    GeW,
    LtN,
    LeN,
    GtN,
    GeN,
    LtT,
    LeT,
    GtT,
    GeT,
    /// `machine`'s words for bits, as the sums they are (the lowering makes them so, so
    /// that instructions and machine code do them): `bits_and`, `bits_or`, `bits_xor`
    /// (`bits_not` is a `bits_xor` with every bit), `shift_left`, `shift_right` and
    /// `low_bits`.
    AndW,
    OrW,
    XorW,
    ShlW,
    ShrW,
    LowW,
    /// `machine`'s words for numbers as the hardware has them (64 bits, no sign): `add64`,
    /// `sub64` and `mul64`, which wrap round rather than stop; `below64`, a comparison with
    /// no sign; and `shift_down`, which moves bits down with noughts coming in.
    AddU,
    SubU,
    MulU,
    LtU,
    ShrU,
    /// `machine`'s words that a processor has an instruction of its own for, each of one
    /// whole number (the other side of the sum is written out as nought and means
    /// nothing): `count_ones` (how many of its 64 bits are 1), `first_one` (the place of
    /// the lowest bit that's 1, counted from 0; 64 when none is) and `last_one` (the place
    /// of the highest; -1 when none is).
    OnesW,
    FirstW,
    LastW,
    /// `machine`'s `unsigned` and `unsigned_big` where how many bytes is written out as 1,
    /// 2, 4 or 8: a whole number read out of a list of bytes (the first side of the sum) at
    /// a place (the second), the lowest byte first or (`Big`) the highest, which a processor
    /// does in one instruction. Whatever goes wrong goes wrong as the word's own Rust says.
    Un1,
    Un2,
    Un4,
    Un8,
    Big2,
    Big4,
    Big8,
    /// `signed` and `signed_big` likewise, of 1, 2 or 4 bytes: the top bit of what's read
    /// is the sign of the whole. (Of 8 bytes they're `Un8` and `Big8`: every bit is read.)
    Si1,
    Si2,
    Si4,
    SiBig2,
    SiBig4,
    /// The same four words where how many bytes isn't written out as one of those (a
    /// name, a sum, or 3, 5, 6 or 7): the list of bytes on the first side, and on the
    /// second the first of two working places in a row, which hold the place and how
    /// many. Machine code has the word's own Rust called straight for them
    /// (`native::straight`), where until 30 December 2026 it left the whole instruction
    /// to the interpreter. Whatever goes wrong goes wrong as the word's own Rust says.
    UnN,
    BigN,
    SiN,
    SiBigN,
    /// `machine`'s `text_at`: a text made of some of a list's bytes, laid out as those
    /// four are (the list on the first side; on the second the first of two working
    /// places in a row, which hold the place and how many). The interpreter has the
    /// word's own Rust do it, as it does for the word called any other way; machine code
    /// has it called straight (`native::straight`), where until 30 December 2026 it left
    /// the instruction to the interpreter, the dearest thing a program reading text byte
    /// by byte did.
    TextN,
    /// `machine`'s `single`: a number as the nearest that four bytes can keep (the other
    /// side of the sum is written out as nought and means nothing). A processor rounds so
    /// in two instructions; sums that must come out the bits a 32-bit sum gives (a PDF's
    /// colours, a font's outlines) are full of it.
    SingleN,
    /// One of `maths`'s words that makes a number of one number or of two (which of them,
    /// by its place among the sub-language's words; for a word of one the other side of
    /// the sum is written out as nought and means nothing): `sin32`, `power32`, `rounded`,
    /// `divided` and the rest. Rust's own function for the word (`kit::maths_number`) does
    /// it, called straight from machine code with the numbers as they are, where it was a
    /// tree for the interpreter to walk.
    Maths(u8),
    /// `maths`'s `finite`: whether a number is one that can be counted with (not infinity,
    /// and not "not a number"), as a truth; the other side of the sum is written out as
    /// nought and means nothing. Machine code takes the number from itself, which leaves
    /// nought unless it's one of those, and asks whether that's under one.
    FiniteN,
    /// Something compared with a text written out (`if key is "enter"`, `c >= "a"`): the
    /// second side of the sum is the text's number among the program's constants, where
    /// the lowering puts each such text once (`lower.rs`: `Lower::text_constant`). The same
    /// answers as `Eq`, `Ne` and the four comparisons of texts give with the text itself
    /// there; what's different is that nothing is made, counted or let go of to get them,
    /// and machine code asks Rust's own comparison straight (`native::straight`).
    EqC,
    NeC,
    LtC,
    LeC,
    GtC,
    GeC,
    /// A number without its sign (`abs`), and a number with its sign turned over (a minus
    /// sign before it): of the one number (the other side of the sum is written out as
    /// nought and means nothing). One instruction of a processor's each, where they were
    /// expressions handed to the interpreter.
    AbsN,
    NegN,
    /// `memory`'s two words, in a part of Theos's own that stands alone (`Code::alone`): the
    /// whole number in the eight bytes at an address (the other side of the sum is written
    /// out as nought and means nothing), and a whole number written there (the address, and
    /// the number; nothing is given back). One instruction of a processor's each. In any other
    /// program they're words its host is asked, like `firmware`'s.
    WordAt,
    WordTo,
}

impl Op {
    /// For a comparison with a text written out (`EqC` and the rest): the comparison it is
    /// of two values (`Eq`, `Ne`, `LtT`, `LeT`, `GtT`, `GeT`).
    pub fn of_constant(self) -> Option<Op> {
        Some(match self {
            Op::EqC => Op::Eq,
            Op::NeC => Op::Ne,
            Op::LtC => Op::LtT,
            Op::LeC => Op::LeT,
            Op::GtC => Op::GtT,
            Op::GeC => Op::GeT,
            _ => return None,
        })
    }

    /// The comparison with a text written out that one of two values is, if it has one.
    pub fn with_constant(self) -> Option<Op> {
        Some(match self {
            Op::Eq => Op::EqC,
            Op::Ne => Op::NeC,
            Op::LtT => Op::LtC,
            Op::LeT => Op::LeC,
            Op::GtT => Op::GtC,
            Op::GeT => Op::GeC,
            _ => return None,
        })
    }

    /// A comparison of texts with its sides changed over (`a < b` is `b > a`); `Eq` and
    /// `Ne` are themselves.
    pub fn turned(self) -> Option<Op> {
        Some(match self {
            Op::Eq => Op::Eq,
            Op::Ne => Op::Ne,
            Op::LtT => Op::GtT,
            Op::LeT => Op::GeT,
            Op::GtT => Op::LtT,
            Op::GeT => Op::LeT,
            _ => return None,
        })
    }

    /// For the operations that read a number out of bytes: how many bytes, and whether the
    /// highest comes first.
    pub fn read(self) -> Option<(u8, bool)> {
        Some(match self {
            Op::Un1 => (1, false),
            Op::Un2 => (2, false),
            Op::Un4 => (4, false),
            Op::Un8 => (8, false),
            Op::Big2 => (2, true),
            Op::Big4 => (4, true),
            Op::Big8 => (8, true),
            Op::Si1 => (1, false),
            Op::Si2 => (2, false),
            Op::Si4 => (4, false),
            Op::SiBig2 => (2, true),
            Op::SiBig4 => (4, true),
            _ => return None,
        })
    }

    /// Of those, the ones that read a number with a sign.
    pub fn read_signed(self) -> bool {
        matches!(self, Op::Si1 | Op::Si2 | Op::Si4 | Op::SiBig2 | Op::SiBig4)
    }

    /// For the operations that read a number out of bytes with how many in a place of its
    /// own (`Op::UnN` and the rest): whether the highest byte comes first, and whether the
    /// number has a sign.
    pub fn read_many(self) -> Option<(bool, bool)> {
        Some(match self {
            Op::UnN => (false, false),
            Op::BigN => (true, false),
            Op::SiN => (false, true),
            Op::SiBigN => (true, true),
            _ => return None,
        })
    }
}

/// Theos's own functions, the ones every program has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Builtin {
    Count,
    Add,
    Insert,
    RemoveItem,
    RemoveKey,
    Clear,
    Contains,
    Find,
    Sort,
    Reverse,
    First,
    Last,
    Keys,
    Values,
    Has,
    Join,
    Split,
    Upper,
    Lower,
    Trim,
    Part,
    StartsWith,
    EndsWith,
    Replace,
    WholeToNumber,
    /// A list of whole numbers made a list of bytes (`bytes(...)`, and `[...]` where a list
    /// of bytes is wanted: each has to be from 0 to 255), and a list of bytes made a list
    /// of whole numbers (where one is wanted).
    ToBytes,
    FromBytes,
    /// The same for lists of 16- and 32-bit numbers (`int16s(...)`, `int32s(...)`, and
    /// `[...]` where one is wanted); `FromBytes` makes any of the three a list of whole
    /// numbers.
    ToInt16,
    ToInt32,
    TextToNumber,
    TextToWhole,
    ToText,
    Round,
    Floor,
    Ceiling,
    AbsW,
    AbsN,
    MinW,
    MinN,
    MaxW,
    MaxN,
    Random,
    Ask,
    /// A text put where Copy puts things, and the text that's there (`copy`, `copied`).
    Copy,
    Copied,
    Sqrt,
    Sin,
    Cos,
    Tan,
    Atan2,
    Power,
    /// The angles whose sine and cosine are so much (radians).
    Asin,
    Acos,
    /// `name = []` and `r.field = []` as `lower.rs` writes them (no program does): the
    /// place, and the empty list that was written. A list that's there, held nowhere else
    /// and without much room, is emptied where it is and keeps its room; anything else is
    /// replaced by the empty list worked out, as it always was.
    Empty,
}

#[derive(Clone, Debug)]
pub enum TextPiece {
    Lit(Box<str>),
    Code(Expr),
}

#[derive(Clone, Debug)]
pub enum Expr {
    Whole(i64),
    Number(f64),
    Truth(bool),
    Text(Counted<String>),
    Nothing,
    Local(u32),
    /// A place the instructions use to work in, emptied as it's read (`lower.rs` writes
    /// these; no program does).
    Take(u32),
    Constant(u32),
    Field(Box<Expr>, u32),
    /// A list's item (counted from 1); the line, for when there's no such item.
    Item(Box<Expr>, Box<Expr>, u32),
    /// A table's entry for a key: the value, or nothing.
    Entry(Box<Expr>, Box<Expr>),
    Call(u32, Vec<Arg>, u32),
    Builtin(Builtin, Vec<Arg>, u32),
    /// One of a sub-language's functions: which sub-language and which of its functions
    /// (their places in `kit::KITS` and in its list), what it's given, and the line.
    Kit(u16, u16, Vec<Expr>, u32),
    /// `kept(name)`: what was kept under a name, read as a value of this type.
    Kept(Box<Expr>, Type, u32),
    /// A question asked of a list.
    From(Box<Query>),
    Colour(u32),
    Record(u32, Vec<Expr>),
    Case(u32, u32, Vec<Expr>),
    List(Vec<Expr>),
    Table(Vec<(Expr, Expr)>),
    Neg(Box<Expr>, bool, u32),
    Not(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>, u32),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    /// A text with worked-out parts in it.
    Pieces(Vec<TextPiece>),
    OrElse(Box<Expr>, Box<Expr>),
    /// `try call else fallback`: the fallback, and the place its `problem` goes.
    Try(Box<Expr>, Box<Expr>, u32),
}

#[derive(Clone, Debug)]
pub enum Pattern {
    /// A case (its number in its choice), and where what it holds goes.
    Case(u32, Vec<u32>),
    Whole(i64),
    Text(Box<str>),
    Truth(bool),
}

#[derive(Clone, Debug)]
pub enum Cond {
    Expr(Expr),
    /// A `maybe`'s value, if it has one, into a place.
    Have(u32, Expr),
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Let(u32, Expr),
    Assign(Place, Expr),
    If(Vec<(Cond, Block)>, Option<Block>),
    While(Expr, Block),
    Repeat(Expr, Block, u32),
    /// Each item of a list as it was when the loop started.
    ForEach(u32, Expr, Block),
    /// Each key and value of a table.
    ForEachEntry(u32, u32, Expr, Block),
    /// Each item of a list in its place, to be changed there.
    ForEachChange(u32, Place, Block),
    /// From, to, step (and the line, for a step of 0).
    ForRange(u32, Expr, Expr, Option<Expr>, Block, u32),
    When(Expr, Vec<(Vec<Pattern>, Block)>, Option<Block>),
    Return(Option<Expr>),
    Leave,
    Skip,
    Show(Expr),
    Fail(Expr),
    Expr(Expr),
    /// A call that can fail, and what's done if it does (what it said goes in a place).
    Try(Expr, u32, Block),
    /// In a window's description: what's in it under one another, or beside.
    Column(Block),
    Row(Block),
    Label(Expr),
    /// A button: its words, what it does (which of `App::does`), and how many of the
    /// frame's places were in use when the description came to it (they're put back as
    /// they were before it's done).
    Button(Expr, u32, u32),
    /// A line to type on and a box to tick: the words beside it, and the state's place
    /// that follows it. (A field: and how many lines tall it is.)
    Field(Expr, u32, u32),
    Tick(Expr, u32),
    /// A slider: the words beside it, the least and the most, the state's place that
    /// follows it, and whether that's a whole number.
    Slider(Expr, Expr, Expr, u32, bool),
    Space,
    /// Something done by the clock: every how many seconds, which of `App::does`, and how
    /// many of the frame's places were in use (as a button has).
    Every(Expr, u32, u32),
    /// A list to pick from: its words, and the state's place that says which is picked.
    Pick(Expr, u32),
    /// A canvas: how wide and tall, what draws it, and what a press does, the pointer
    /// moving on with the button down, the button let go, and the wheel turned (each:
    /// which of `App::does`, how many places were in use, and the first of the places for
    /// where, two, and the wheel's steps after them).
    /// (Nothing wide and nothing tall: one that fills the room its window has.)
    Canvas(u32, u32, Block, [Option<(u32, u32, u32)>; 4]),
    /// What a key pressed in the window does: which of `App::does`, how many places were
    /// in use, and the place the key's name goes.
    Typed(u32, u32, u32),
    /// What opening the app at one of its things does: the same, with the place its place
    /// in the app's list goes.
    Opened(u32, u32, u32),
    /// What closing the app's window does: which of `App::does`, and how many places were
    /// in use.
    Closing(u32, u32),
    /// Another window of the app's: its title, how wide and tall, what's in it, the
    /// state's truth it's shown by (closing it makes that false), and which of the app's
    /// other windows it is (from 1).
    Window(Expr, u32, u32, Block, u32, u32),
    /// A dialog: its title, and what's in it.
    Dialog(Expr, Block),
    /// A menu: its name, and each item's words with what it does (as a button).
    Menu(Expr, Vec<(u32, Expr, u32, u32)>),
    /// `together`: the calls started side by side (each a function, what it's handed, the
    /// place its answer goes if it's named, and its line); over when they all are.
    Together(Vec<Started>),
}

/// One of the calls under `together`.
#[derive(Clone, Debug)]
pub struct Started {
    pub function: u32,
    pub args: Vec<Expr>,
    pub into: Option<u32>,
    pub line: u32,
}

/// No place: where an instruction says where an answer goes, it's thrown away.
pub const NOWHERE: u32 = u32::MAX;

/// One instruction. A number is a place in the running function's frame unless it's said to
/// be something else; `to` is the instruction gone to next (its place in the chunk).
///
/// The places a function's own names have come first in its frame, and the ones the
/// instructions work in after them. Reading one of the second kind empties it (nothing else
/// will read it), so a list that's passing through doesn't stay shared behind the program's
/// back.
#[derive(Clone, Copy, Debug)]
pub enum Ins {
    // ---- values ----
    /// One of the chunk's trees worked out (`Chunk::exprs`), and where its value goes.
    Eval(u32, u32),
    /// The same, for what it does: its value is thrown away.
    Do(u32),
    /// A place's value into another (the first is where it goes).
    Move(u32, u32),
    /// The same, leaving nothing behind.
    Take(u32, u32),
    Clear(u32),
    /// A whole number, written in the instruction; a number; a truth.
    Small(u32, i32),
    Number(u32, f64),
    Truth(u32, bool),
    /// Where the answer goes, and the two places worked on.
    Binary(Op, u32, u32, u32),
    /// The same with a whole number for the right-hand side; and with a number (one that
    /// thirty-two bits hold exactly).
    BinaryK(Op, u32, u32, i32),
    BinaryF(Op, u32, u32, f32),
    Not(u32, u32),
    /// A field of the record in a place: where it goes, the record's place, which field.
    Field(u32, u32, u32),
    /// An item of the list in a place: where it goes, the list's place, the place of the
    /// item's number.
    Item(u32, u32, u32),
    /// A value put in one of the chunk's places-to-put (`Chunk::places`): which, and the
    /// value's place.
    Put(u32, u32),
    /// A value put in a field of the record in a place: the record's place, which field,
    /// the value's place.
    SetField(u32, u32, u32),
    /// A value put in an item of the list in a place: the list's place, the place of the
    /// item's number, the value's place.
    SetItem(u32, u32, u32),
    /// How many items the list in a place has: where it goes, the list's place.
    Count(u32, u32),
    /// A value added to the end of the list in a place: the list's place, the value's.
    Push(u32, u32),
    /// What a question found, put in order: where the list goes, the place of the list of
    /// what each was sorted by, the place of the list of what was found.
    Sorted(u32, u32, u32),
    /// A question whose parts only work values out, with its list in a place: if there's
    /// enough of it, it's shared out over the cores (which of `Chunk::shares` says how),
    /// the answer goes where it's wanted, and the instructions that would have asked it
    /// here are passed over. Which share, the list's place, where the answer goes.
    Shared(u32, u32, u32),

    // ---- which instruction is next ----
    Jump(u32),
    /// If the truth in a place is true (or isn't), go to.
    If(u32, u32),
    Unless(u32, u32),
    /// If two places compare so (or don't), go to.
    IfOp(Op, u32, u32, u32),
    UnlessOp(Op, u32, u32, u32),
    /// The same against a whole number, and against a number.
    IfOpK(Op, u32, i32, u32),
    UnlessOpK(Op, u32, i32, u32),
    IfOpF(Op, u32, f32, u32),
    UnlessOpF(Op, u32, f32, u32),
    IfNothing(u32, u32),
    IfSome(u32, u32),
    /// One more round of a loop (every so often, whoever runs the program is asked whether
    /// to carry on).
    Round,

    // ---- loops ----
    /// `for each`: the list's place (the place after it counts), where the item goes, and
    /// where to go when there are no more.
    EachNext(u32, u32, u32),
    /// `for each key, value`: the table's place (the next holds the key last given, and
    /// the two after that are given the key and the value), and where to go when done.
    EntryNext(u32, u32),
    /// `for ... from ... to ... step`: three places in a row hold where it is, where it
    /// ends, and the step. The step isn't 0; the next round's number into a place, or out;
    /// and a step on, back to the top.
    RangeStart(u32),
    RangeNext(u32, u32, u32),
    RangeStep(u32, u32),
    /// `repeat`: the place of how many rounds are left, and where to go when none are.
    RepeatNext(u32, u32),
    /// `for each change`: the list is found (one of `Chunk::places`), and the place its
    /// items come out to; the next item out, or go to; the item back in; the loop over.
    /// (And the first of three working places that say how the loop stands: how many
    /// items it has taken out so far, whether one is out now, and how many the list had
    /// when it began. They're places of the frame so that machine code can go round the
    /// loop by itself.)
    ChangeOpen(u32, u32, u32),
    ChangeNext(u32),
    ChangeBack,
    ChangeClose,
    /// `ChangeNext` and `ChangeBack` where the list is one of the function's own names
    /// (and not a part of something): the list's place, the item's place with the three
    /// working places' first (the low and the high half), and, for the first, where to go
    /// when the list is done. The interpreter carries them out as it does the plain ones;
    /// machine code can do them, since it can find the list.
    ChangeNextIn(u32, u32, u32),
    ChangeBackIn(u32, u32),

    // ---- `when` ----
    /// Unless the place holds this case of its choice, go to.
    UnlessCase(u32, u32, u32),
    /// One of the things the case in a place holds: where it goes, the case's place, which.
    Held(u32, u32, u32),

    // ---- calls ----
    /// A place to be handed over for changing (one of `Chunk::places`) is found now; the
    /// call that follows takes what's there.
    Open(u32),
    /// A function called: which, the first of the places its arguments are in (a row of
    /// them), and where its answer goes.
    Call(u32, u32, u32),
    Return(u32),
    ReturnNothing,
    Fail(u32),
    /// From here to `Tried`, a failure goes to the instruction named, with what it said
    /// put in a place.
    Try(u32, u32),
    Tried,
    /// One of a sub-language's words that may have to wait: the sub-language, the word, how
    /// many things it's given, the first of their places, where its answer goes.
    Kit(u16, u16, u8, u32, u32),
    /// `ask`: where the answer goes, the question's place.
    Ask(u32, u32),
    Show(u32),

    // ---- several things at once ----
    /// A function started as a task: which, the first of its arguments' places, where its
    /// answer goes when it's done.
    Start(u32, u32, u32),
    /// Wait here until every task started from this one is done.
    Join,

    // ---- machine code ----
    /// Here the instructions that follow have been made into machine code: where it begins
    /// (counted from the chunk's own beginning in the program's machine code). It runs
    /// until it comes to something it has none for, and says which instruction that is.
    Native(u32),

    // ---- stepping ----
    /// A new line of the program begins here (only in a program made to be stepped
    /// through: `Code::stepping`): whoever runs it is told, and may stop it here.
    Line,

    // ---- a window's description ----
    ColumnOpen,
    /// (True: it was a row.)
    ColumnClose(bool),
    Label(u32),
    /// The words' place, which of the app's `does`, and how many of the frame's places
    /// were in use.
    Button(u32, u32, u32),
    /// The words' place, the state's place that follows it, and how many lines tall.
    TypeOn(u32, u32, u32),
    Tick(u32, u32),
    /// A slider: the words' place, the first of two places holding the least and the
    /// most, and the state's place that follows it (its top bit: a whole number's).
    Slider(u32, u32, u32),
    Space,
    /// Something done by the clock: the seconds' place, which of the app's `does`, and how
    /// many of the frame's places were in use.
    Every(u32, u32, u32),
    /// A list to pick from: its words' place, and the state's place that follows it.
    Pick(u32, u32),
    /// A canvas begun (how wide, how tall: what's drawn from here goes on it), and ended:
    /// which of the app's `does` a press does (`NOWHERE`: none), how many places were in
    /// use, and the first of the two places where it was pressed goes.
    /// (Nothing wide and nothing tall: as big as the room whoever runs the program says
    /// there is.)
    CanvasOpen(u32, u32),
    CanvasClose(u32, u32, u32),
    /// What a key pressed in the window does: which of the app's `does`, how many places
    /// were in use, and the place the key's name goes. Its top two bits say what else it
    /// may be: 2, what opening the app at one of its things does (the thing's place going
    /// there); 1, what closing its window does (nothing going anywhere).
    Typed(u32, u32, u32),
    /// Before a canvas's end: what the pointer moving on with the button down does, the
    /// button let go, or the wheel turned (as a press: which of the app's `does`, how many
    /// places were in use, and the first of the places for where, its top two bits 0 for
    /// the pointer moving, 2 for the button let go, 1 for the wheel).
    CanvasHeld(u32, u32, u32),
    /// Another window's end (what's between `ColumnOpen` and here is what's in it): the
    /// place of its title; how wide (the top 12 bits) and tall (the next 12) it asks to
    /// be, and which of the app's other windows it is (the last 8); and the state's place
    /// it's shown by.
    WindowClose(u32, u32, u32),
    /// A dialog's end, and a menu's (what's between `ColumnOpen` and here is what's in
    /// it): the place of its title, or of its name.
    DialogClose(u32),
    MenuClose(u32),
}

const _: () = assert!(core::mem::size_of::<Ins>() <= 16);

/// A function (or one of an app's parts) as instructions.
#[derive(Clone, Debug, Default)]
pub struct Chunk {
    pub ops: Vec<Ins>,
    /// The line each instruction came from.
    pub lines: Vec<u32>,
    /// The trees and the places-to-put its instructions name.
    pub exprs: Vec<Expr>,
    pub places: Vec<Place>,
    /// How many places its frame has; how many of them are the function's own names (the
    /// rest are the instructions' to work in); how many of the first are its parameters.
    pub slots: u32,
    pub locals: u32,
    pub params: u32,
    /// Which parameters are handed over to be changed (empty if none is).
    pub changes: Vec<bool>,
    /// It's one of an app's parts: it runs in the app's frame, which stays when it's done.
    /// (And a question's own instructions, which a core runs an item at a time: `shares`.)
    pub part: bool,
    /// The questions in it that can be shared out over the cores.
    pub shares: Vec<Share>,
    /// What each of the function's named places holds, by its type (`Kind`; the working
    /// places hold different things at different times: `maker.rs` follows them); and for
    /// each instruction, the kind of value it reads or works out, where the types say.
    pub kinds: Vec<Kind>,
    pub reads: Vec<Kind>,
    /// For each instruction, how many bytes each item of the list it reads or changes
    /// takes, where it's a list of numbers of a size, by its type (1, 2 or 4: a byte, a
    /// 16-bit or a 32-bit number, which machine code reads as such; 0: a list of values).
    pub bytes: Vec<u8>,
    /// With machine code made (`maker.rs`): the instructions again, with `Ins::Native`
    /// where machine code can be gone into (empty: there's none); and where this chunk's
    /// machine code is in memory.
    pub fast: Vec<Ins>,
    pub native: usize,
    /// With machine code made, of a chunk with `for each change` loops: each of them, and for
    /// every instruction the innermost that's going on as it's come to (from 1; 0: none).
    /// Machine code goes round such a loop without telling the interpreter, which finds out
    /// by these when it's gone back to (`Chunk::note_loops`, `run.rs`: `opened`).
    pub changing: Vec<Changing>,
    pub inside: Vec<u16>,
    /// A function's: the kind of what it gives back, by its type (`None`: nothing).
    /// Machine code that calls it knows by this what's in the answer's place afterwards.
    pub gives: Option<Kind>,
    /// What it's called (a function's name; "the window" and "what's done" for an app's
    /// parts) and its names, for whoever looks at the program stopped at one of its lines.
    pub name: String,
    pub names: Vec<Name>,
}

/// One `for each change` loop.
#[derive(Clone, Copy, Debug, Default)]
pub struct Changing {
    /// The one it's in (from 1; 0: none), the place its items come out to, and the first of
    /// the three that say how it stands.
    pub outer: u16,
    pub slot: u32,
    pub state: u32,
    /// The list's place, where it's one of the function's own names: `None` for any other,
    /// which machine code neither begins nor goes round.
    pub list: Option<u32>,
}

impl Ins {
    /// The instruction an instruction may go to (besides the one after it).
    pub fn goes_to(&self) -> Option<u32> {
        match *self {
            Ins::Jump(t) | Ins::If(_, t) | Ins::Unless(_, t) | Ins::IfNothing(_, t) | Ins::IfSome(_, t) | Ins::ChangeNext(t) | Ins::ChangeNextIn(_, _, t) | Ins::EntryNext(_, t) | Ins::RepeatNext(_, t) | Ins::RangeStep(_, t) | Ins::Try(t, _) => Some(t),
            Ins::IfOp(_, _, _, t) | Ins::UnlessOp(_, _, _, t) | Ins::IfOpK(_, _, _, t) | Ins::UnlessOpK(_, _, _, t) | Ins::IfOpF(_, _, _, t) | Ins::UnlessOpF(_, _, _, t) | Ins::EachNext(_, _, t) | Ins::RangeNext(_, _, t) | Ins::UnlessCase(_, _, t) => Some(t),
            _ => None,
        }
    }
}

impl Chunk {
    /// Notes `changing` and `inside`, by every way the instructions can be gone through.
    pub fn note_loops(&mut self) {
        self.changing.clear();
        self.inside.clear();
        if !self.ops.iter().any(|i| matches!(i, Ins::ChangeOpen(..))) {
            return;
        }
        let n = self.ops.len();
        let mut inside = alloc::vec![u16::MAX; n + 1];
        // (Which loop each `ChangeOpen` begins: noted as it's come to.)
        let mut ways = alloc::vec![(0usize, 0u16)];
        while let Some((mut pc, mut within)) = ways.pop() {
            while pc < n && inside[pc] == u16::MAX {
                inside[pc] = within;
                let outer = |within: u16| self.changing.get((within as usize).wrapping_sub(1)).map_or(0, |l: &Changing| l.outer);
                let ins = self.ops[pc];
                pc += 1;
                match ins {
                    Ins::ChangeOpen(place, slot, state) => {
                        let list = match self.places.get(place as usize) {
                            Some(Place::Local(list)) => Some(*list),
                            _ => None,
                        };
                        self.changing.push(Changing { outer: within, slot, state, list });
                        within = self.changing.len() as u16;
                    }
                    Ins::ChangeNext(to) | Ins::ChangeNextIn(_, _, to) => ways.push((to as usize, outer(within))),
                    Ins::ChangeClose => within = outer(within),
                    Ins::Jump(to) => pc = to as usize,
                    Ins::Return(_) | Ins::ReturnNothing | Ins::Fail(_) => break,
                    _ => {
                        if let Some(to) = ins.goes_to() {
                            ways.push((to as usize, within));
                        }
                    }
                }
            }
        }
        // (What's never come to is in none.)
        for k in inside.iter_mut() {
            if *k == u16::MAX {
                *k = 0;
            }
        }
        self.inside = inside;
    }

    /// The `for each change` loops going on as an instruction is come to, the innermost first.
    pub fn open_at(&self, pc: usize) -> impl Iterator<Item = &Changing> {
        let mut next = self.inside.get(pc).copied().unwrap_or(0);
        core::iter::from_fn(move || {
            let l = self.changing.get((next as usize).checked_sub(1)?)?;
            next = l.outer;
            Some(l)
        })
    }
}

/// What a place of a frame holds, where it's known to be one of the kinds machine code
/// works on directly.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Kind {
    /// Anything, or not always the same.
    #[default]
    Other,
    Whole,
    Number,
    Truth,
    /// A text, a list, a table or a record: something counted, held the same way
    /// whichever it is. Or nothing, where there isn't one (yet).
    Counted,
    /// Nothing, always: a place no instruction writes (one kept for a function written in
    /// that its copy didn't need, its parameter read where it was).
    Nothing,
}

impl Kind {
    /// One of the three that take no room of their own, and are never counted.
    pub fn plain(self) -> bool {
        matches!(self, Kind::Whole | Kind::Number | Kind::Truth)
    }
}

/// A question that can be shared out over the cores: its parts only work values out, so
/// each item can be worked on by itself, anywhere.
#[derive(Clone, Debug, Default)]
pub struct Share {
    /// The question's own instructions (one of `Code::chunks`): run with an item in its
    /// place, they say whether it's kept (true), and leave what it's sorted by and what's
    /// made of it in the two places after the function's own names. They use the same
    /// frame the function has, so what they read of it is where it always is.
    pub chunk: u32,
    /// The place each item has in turn, and the function's places the question reads.
    pub slot: u32,
    pub reads: Vec<u32>,
    pub sorted: bool,
    /// How much there is to work out for an item, by how much is written.
    pub weight: u32,
    /// The instruction to go on from when the cores have answered.
    pub to: u32,
}
