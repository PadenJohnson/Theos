//! A Bravo program as it was written: its tree, with the comments and blank lines the
//! writer put in and numbers as they were spelt, so the formatter can write it out again.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

/// What stands on the lines before something: comments, and blank lines.
#[derive(Clone, Debug, PartialEq)]
pub enum Lead {
    Comment(String),
    Blank,
}

#[derive(Clone, Debug)]
pub struct Program {
    pub items: Vec<Item>,
    /// After the last item.
    pub tail: Vec<Lead>,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub lead: Vec<Lead>,
    pub kind: ItemKind,
    pub line: u32,
    /// A comment at the end of its first line.
    pub trail: Option<String>,
}

#[derive(Clone, Debug)]
pub enum ItemKind {
    Record(RecordDecl),
    Choice(ChoiceDecl),
    Function(FunctionDecl),
    /// `let name = value` outside any function.
    Constant { name: String, ty: Option<TypeExpr>, value: Expr },
    /// `use graphics`: a sub-language's words brought in (`kit.rs`).
    Use { name: String },
    /// `use "shapes"`: another of the program's files, with its records, choices, functions
    /// and `let`s.
    UseFile { name: String },
    /// `app "Name"`: the program is an app, with a window in place of a `main`.
    App { name: String },
    /// `state ... end`: what an app remembers while it's open (each with what it starts as).
    State { fields: Vec<FieldDecl>, tail: Vec<Lead> },
    /// `window "Title" size 320 by 200 ... end`: what's on the screen, said in terms of the
    /// state. (The sizes as they were written.)
    /// `window "Title" size W by H ... end`; and an app's other windows, each shown while
    /// one of the state's truths is true: `window "Help" when showing_help ... end`.
    Window { title: Expr, size: Option<((i64, String), (i64, String))>, when: Option<Expr>, body: Block },
}

#[derive(Clone, Debug)]
pub struct RecordDecl {
    pub name: String,
    pub fields: Vec<FieldDecl>,
    pub tail: Vec<Lead>,
}

#[derive(Clone, Debug)]
pub struct FieldDecl {
    pub lead: Vec<Lead>,
    pub name: String,
    pub ty: TypeExpr,
    pub default: Option<Expr>,
    pub line: u32,
    pub trail: Option<String>,
    /// In an app's `state`: `fresh name: type = ...`, something that starts as the program
    /// says every time the app is opened, and isn't kept from one time to the next.
    pub fresh: bool,
}

#[derive(Clone, Debug)]
pub struct ChoiceDecl {
    pub name: String,
    pub cases: Vec<CaseDecl>,
    pub tail: Vec<Lead>,
}

#[derive(Clone, Debug)]
pub struct CaseDecl {
    pub lead: Vec<Lead>,
    pub name: String,
    pub fields: Vec<(String, TypeExpr)>,
    pub line: u32,
    pub trail: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub change: bool,
    pub name: String,
    pub ty: TypeExpr,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct FunctionDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub returns: Option<TypeExpr>,
    pub can_fail: bool,
    pub body: Block,
}

/// A type as written.
#[derive(Clone, Debug)]
pub enum TypeExpr {
    /// `whole`, `number`, `truth`, `text`, or a record's or choice's name.
    Name(String, u32),
    /// `any T`, in a function's parameters: whatever type the function is handed there,
    /// called `T` from then on.
    Any(String, u32),
    List(Box<TypeExpr>),
    Table(Box<TypeExpr>, Box<TypeExpr>),
    Maybe(Box<TypeExpr>),
}

#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    /// Comments after the last statement, before what closes the block.
    pub tail: Vec<Lead>,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub lead: Vec<Lead>,
    pub kind: StmtKind,
    pub line: u32,
    pub trail: Option<String>,
}

/// What an `if` asks: something true or false, or whether a `maybe` has a value (which then
/// gets a name).
#[derive(Clone, Debug)]
pub enum Cond {
    Expr(Expr),
    Have { name: String, value: Expr },
}

#[derive(Clone, Debug)]
pub struct Arm {
    pub lead: Vec<Lead>,
    pub patterns: Vec<Pattern>,
    pub body: Block,
    pub line: u32,
    pub trail: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Pattern {
    /// One of a choice's cases, with names for what it holds (none: not looked at).
    Case { name: String, bindings: Vec<String>, line: u32 },
    Whole(i64, String),
    Text(String),
    Truth(bool),
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Let { var: bool, name: String, ty: Option<TypeExpr>, value: Expr },
    Assign { place: Expr, value: Expr },
    If { branches: Vec<(Cond, Block)>, otherwise: Option<Block> },
    While { cond: Expr, body: Block },
    Repeat { count: Expr, body: Block },
    /// `for each x in list`, `for each key, value in table`, `for each change x in list`.
    ForEach { change: bool, name: String, second: Option<String>, over: Expr, body: Block },
    ForRange { name: String, from: Expr, to: Expr, step: Option<Expr>, body: Block },
    When { subject: Expr, arms: Vec<Arm>, otherwise: Option<Block> },
    Return(Option<Expr>),
    Leave,
    Skip,
    Show(Expr),
    Fail(Expr),
    /// A call on a line of its own.
    Call(Expr),
    /// `try call else`, with what's done if it fails under it.
    Try { call: Expr, body: Block },
    /// `together`: each line under it a call that's started, all of them going at once;
    /// over when they all are. (A line may name what its call gives back: `let a = f()`.)
    Together(Block),
    /// In a window's description, the things on the screen. `column` and `row`: what's in
    /// them, under or beside one another.
    Column(Block),
    Row(Block),
    /// `label "words"`.
    Label(Expr),
    /// `button "words" does ... end`.
    Button { label: Expr, does: Block },
    /// `field "words" into name`: a line to type on, which a text of the state follows;
    /// `field "words" into name lines 8`: a box of so many lines.
    Field { label: Expr, into: Expr, lines: Option<(i64, String)> },
    /// `slider "words" from 0 to 10 into name`: a knob to slide, which a number (or a
    /// whole number) of the state follows.
    Slider { label: Expr, low: Expr, high: Expr, into: Expr },
    /// `tick "words" into name`: a box to tick, which a truth of the state follows.
    Tick { label: Expr, into: Expr },
    /// `space`: a little room.
    Space,
    /// `every 2 seconds does ... end`: something done by the clock, for as long as the
    /// window's description comes to it.
    Every { seconds: Expr, does: Block },
    /// `pick names into chosen`: a list of words to pick one of, which a whole number of
    /// the state follows (which one; 0 for none).
    Pick { items: Expr, into: Expr },
    /// `canvas 300 by 200 ... end`: a picture, drawn by what's under it with the `graphics`
    /// words. And what a press on it does, with names for where it was pressed; what the
    /// pointer moving on with the button down does (`dragged x, y does`); and the button
    /// let go (`released x, y does`); and the wheel turned over it (`scrolled x, y, steps
    /// does`, with a third name for how far).
    /// (`canvas fills`: as big as the room the window has, whatever that is: `fills`.)
    Canvas { wide: (i64, String), tall: (i64, String), fills: bool, draws: Block, pressed: Option<Pressed>, dragged: Option<Pressed>, released: Option<Pressed>, scrolled: Option<Pressed> },
    /// `typed key does ... end`: what a key pressed in the window does, with a name for
    /// which key it was (a text: the letter it types, or the key's own name).
    Typed { key: String, does: Block },
    /// `opened place does ... end`: what's done when Theos opens the app at one of its
    /// things (a note or a person found by the Applications menu's search), with a name
    /// for which (a whole number: its place in the app's list, from 1).
    Opened { place: String, does: Block },
    /// `closing does ... end`: what's done as the app's window is closed, before the app
    /// ends (what it has to save, saved).
    Closing { does: Block },
    /// `dialog "Title" ... end`: a window over the window, for as long as the description
    /// comes to it.
    Dialog { title: Expr, body: Block },
    /// `menu "File" ... end`, with `item "Open" does ... end` in it.
    Menu { title: Expr, body: Block },
    Item { label: Expr, does: Block },
}

/// What a press on a canvas does: the names for where (across, and down), and the lines.
#[derive(Clone, Debug)]
pub struct Pressed {
    pub x: String,
    pub y: String,
    /// (`scrolled`'s third name: how many steps the wheel turned.)
    pub steps: Option<String>,
    pub does: Block,
    pub line: u32,
    pub trail: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    WholeDiv,
    Mod,
    Join,
    Is,
    IsNot,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    pub fn text(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::WholeDiv => "div",
            BinOp::Mod => "mod",
            BinOp::Join => "&",
            BinOp::Is => "is",
            BinOp::IsNot => "is not",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "and",
            BinOp::Or => "or",
        }
    }
    /// How tightly it holds its two sides (more: tighter).
    pub fn strength(self) -> u8 {
        match self {
            BinOp::Or => 1,
            BinOp::And => 2,
            BinOp::Is | BinOp::IsNot | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => 4,
            BinOp::Join => 5,
            BinOp::Add | BinOp::Sub => 6,
            BinOp::Mul | BinOp::Div | BinOp::WholeDiv | BinOp::Mod => 7,
        }
    }
}

#[derive(Clone, Debug)]
pub enum TextPiece {
    Lit(String),
    Code(Box<Expr>),
}

#[derive(Clone, Debug)]
pub struct Arg {
    pub change: bool,
    pub value: Expr,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Whole(i64, String),
    Number(f64, String),
    Text(Vec<TextPiece>),
    Truth(bool),
    Nothing,
    Name(String),
    /// `name(arguments)`: a function, one of Theos's own, or a choice's case.
    Call { name: String, args: Vec<Arg> },
    /// `Record(field: value, ...)`.
    Construct { ty: String, fields: Vec<(String, Expr)> },
    Field(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    List(Vec<Expr>),
    /// `[key: value, ...]`; `[:]` is the empty one.
    Table(Vec<(Expr, Expr)>),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// `maybe or else fallback`.
    OrElse(Box<Expr>, Box<Expr>),
    /// `try call`, `try call else fallback`.
    Try(Box<Expr>, Option<Box<Expr>>),
    Paren(Box<Expr>),
    /// A question asked of a list: `from x in list where ... sort by ... select ...`. Each
    /// item in turn has the name; those the `where` is true of are kept, put in the order
    /// of what `sort by` gives, and the answer is a list of what `select` makes of each
    /// (or of the items themselves).
    From { name: String, over: Box<Expr>, filter: Option<Box<Expr>>, sort: Option<Box<Expr>>, select: Option<Box<Expr>> },
    /// One of the things in brackets (a list's item, something handed to a function...)
    /// with the comments written round it: on the lines above it, at the end of its own
    /// line, and (after the last one) on the lines below it.
    Noted { before: Vec<String>, value: Box<Expr>, after: Option<String>, below: Vec<String> },
}
