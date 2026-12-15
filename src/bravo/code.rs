//! A Bravo program after checking: every name looked up (a local is a place in its
//! function's frame, a field a number), every operation settled by its types (adding two
//! whole numbers isn't the same instruction as adding two numbers), nothing left that can
//! be wrong about types. `run` carries this out; a compiler would start from it too.

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// A type, settled.
#[derive(Clone, Debug, PartialEq)]
pub enum Type {
    Whole,
    Number,
    Truth,
    Text,
    List(Rc<Type>),
    Table(Rc<Type>, Rc<Type>),
    Maybe(Rc<Type>),
    /// A record or a choice: its place in `Code::records` or `Code::choices`.
    Record(usize),
    Choice(usize),
    /// A colour (the `graphics` sub-language's).
    Colour,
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
}

#[derive(Clone, Debug)]
pub struct Code {
    pub records: Vec<RecordInfo>,
    pub choices: Vec<ChoiceInfo>,
    pub functions: Vec<Function>,
    /// The `let`s outside functions, in the order written, each with its line.
    pub constants: Vec<(u32, Expr)>,
    /// `main`, if the program has one, and whether it can fail.
    pub main: Option<(usize, bool)>,
    /// What the program is, if it's an app.
    pub app: Option<App>,
    /// The program's files by name, without `.bravo` (the first is the program itself):
    /// which one a line is in is in the line's number (`super::file_of`).
    pub files: Vec<String>,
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
    Sqrt,
    Sin,
    Cos,
    Tan,
    Atan2,
    Power,
}

#[derive(Clone, Debug)]
pub enum TextPiece {
    Lit(Rc<str>),
    Code(Expr),
}

#[derive(Clone, Debug)]
pub enum Expr {
    Whole(i64),
    Number(f64),
    Truth(bool),
    Text(Rc<String>),
    Nothing,
    Local(u32),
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
    Text(Rc<str>),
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
    /// that follows it.
    Field(Expr, u32),
    Tick(Expr, u32),
    Space,
}
