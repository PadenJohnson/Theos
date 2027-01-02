//! Bravo's checker: a program's tree made sure of, and turned into `code`.
//!
//! What it makes sure of: every name is known and used for what it is; every value is of
//! the type its place needs (nothing turns into another type by itself, except a whole
//! number written out where a number is needed, and a value where a `maybe` is); something
//! that might be nothing is looked at before it's used; a `when` covers every case; only
//! what was made with `var` (or handed over with `change`) is changed, and nothing is
//! handed over to be changed and used a second time in the same call; a function that says
//! it gives something back does so whichever way it runs; what can fail is tried.
//! Everything wrong is reported (up to a limit), each in a sentence with its line.

use alloc::boxed::Box;
use alloc::format;
use super::share::Counted;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::ast::{self, BinOp, ExprKind, ItemKind, StmtKind, UnOp};
use super::code::{self, Arg, Builtin, CaseInfo, ChoiceInfo, Code, Op, Place, RecordInfo, Type};
use super::kit::{self, Kit, T};
use super::Problem;

/// How many records, choices, or cases in a choice a program can have.
const MOST_TYPES: usize = 60_000;

/// No more problems than this are reported at once (the first few are what gets read).
pub const MOST: usize = 25;

/// Theos's own functions' names (a program can't have functions or cases of these names).
pub const BUILTINS: [&str; 48] = [
    "count", "bytes", "int16s", "int32s", "add", "insert", "remove", "clear", "contains", "find", "sort", "reverse", "first", "last", "keys", "values", "has", "join", "split", "upper", "lower", "trim", "part",
    "starts_with", "ends_with", "replace", "number", "whole", "text", "round", "floor", "ceiling", "abs", "min", "max", "sqrt", "sin", "cos", "tan", "asin", "acos", "atan2", "power", "truth", "random", "ask",
    "copy", "copied",
];

struct Sig {
    name: String,
    params: Vec<(String, Type, bool)>,
    returns: Type,
    can_fail: bool,
    /// The names of its `any` types (`Type::Var(k)` is the k-th).
    vars: Vec<String>,
}

/// Does a type have one of a function's `any` types in it?
fn has_var(t: &Type) -> bool {
    match t {
        Type::Var(_) => true,
        Type::List(t) | Type::Maybe(t) => has_var(t),
        Type::Table(k, v) => has_var(k) || has_var(v),
        _ => false,
    }
}

/// What a call's `any` types are, learnt from what's handed over: a parameter's type (with
/// the function's `any` types in it) set against the type of what's given for it.
fn learn(param: &Type, given: &Type, bound: &mut [Option<Type>]) {
    match (param, given) {
        (Type::Var(k), g) => {
            let slot = &mut bound[*k as usize];
            match (&slot, g) {
                (_, Type::Wrong | Type::NothingYet | Type::EmptyList | Type::EmptyTable | Type::Unit) => {}
                // (The first thing that says what it is settles it; the rest must fit.)
                (None, _) => *slot = Some(g.clone()),
                _ => {}
            }
        }
        (Type::List(p), Type::List(g)) => learn(p, g, bound),
        (Type::Table(pk, pv), Type::Table(gk, gv)) => {
            learn(pk, gk, bound);
            learn(pv, gv, bound);
        }
        (Type::Maybe(p), Type::Maybe(g)) => learn(p, g, bound),
        (Type::Maybe(p), g) => learn(p, g, bound),
        _ => {}
    }
}

/// A function's type with what its `any` types are in this call put in (`Wrong` for one
/// nothing said anything about).
fn put_in(t: &Type, bound: &[Option<Type>]) -> Type {
    match t {
        Type::Var(k) => bound[*k as usize].clone().unwrap_or(Type::Wrong),
        Type::List(t) => Type::List(Counted::new(put_in(t, bound))),
        Type::Table(k, v) => Type::Table(Counted::new(put_in(k, bound)), Counted::new(put_in(v, bound))),
        // (A maybe of what's already a maybe says no more than the one.)
        Type::Maybe(t) => match put_in(t, bound) {
            inner @ Type::Maybe(_) => inner,
            inner => Type::Maybe(Counted::new(inner)),
        },
        other => other.clone(),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Let,
    Var,
    Param,
    ChangeParam,
    /// A `for each` loop's item: a copy, not to be changed.
    Item,
    /// What a counting loop counts with.
    Count,
    /// What an `if have`, a `when` or a `try ... else` named: a copy of what was found.
    Held,
    /// `for each change x`: changed in its place.
    ChangeItem,
    /// Something an app remembers (`state`): changed by what a button does, only shown by
    /// the window's description.
    State,
}

/// Where in an app the checker is.
#[derive(Clone, Copy, PartialEq)]
enum In {
    /// Not in an app's parts at all.
    Code,
    /// What something in the state starts as.
    Start,
    /// The window's description.
    Window,
    /// What a button does.
    Button,
}

struct Local {
    name: String,
    slot: u32,
    ty: Type,
    kind: Kind,
    /// A `for each change` loop is going through it: not to be touched meanwhile.
    locked: bool,
    /// The line it's made on.
    line: u32,
}

struct Checker {
    /// No more problems than this are reported.
    most: usize,
    /// A part of Theos's own that stands alone (`Code::alone`).
    alone: bool,
    records: Vec<RecordInfo>,
    defaults: Vec<Vec<Option<code::Expr>>>,
    choices: Vec<ChoiceInfo>,
    sigs: Vec<Sig>,
    /// (And its value, where that's a whole number, a number or a truth plain to see: used
    /// as if it had been written out where the name is.)
    constants: Vec<(String, Type, Option<code::Expr>)>,
    /// How many of the constants can be used yet (one being worked out can't use itself or
    /// a later one).
    ready: usize,
    problems: Vec<Problem>,
    // The function being checked.
    locals: Vec<Local>,
    scopes: Vec<usize>,
    slots: u32,
    /// The type of each of the frame's places so far.
    slot_types: Vec<Type>,
    /// In a function (not an app, whose parts share a frame): the places of names gone out of
    /// sight, each with its type, for a later name of the same type to have. Names that are
    /// never in sight together (in the branches of a long `if`, say) share places, so a big
    /// function's frame stays small enough for machine code.
    free_places: Vec<(Type, u32)>,
    share_places: bool,
    /// The names that have gone out of sight in the function being checked, with the
    /// lines each was in sight for; and the furthest line checked so far.
    names: Vec<code::Name>,
    at_line: u32,
    /// The first of the two places a canvas's press puts where it was; and whether a
    /// dialog is being described.
    pressed_at: u32,
    in_dialog: bool,
    /// In the window being checked: it's one of the app's other windows; a canvas that
    /// fills it has been seen; what a key does has been said.
    in_other: bool,
    fills_seen: bool,
    typed_seen: bool,
    /// The first window says what opening the app at one of its things does (`opened`).
    opened_seen: bool,
    /// And what closing it does (`closing`).
    closing_seen: bool,
    loops: u32,
    returns: Type,
    can_fail: bool,
    in_function: bool,
    /// The call about to be checked stands right after `try`.
    tried: bool,
    /// Under a `together`: what its earlier lines name (none of it is there until they're
    /// all done).
    starting: Vec<String>,
    /// The sub-languages the file being looked at has said it uses (their places in
    /// `kit::KITS`), and each of the program's files' (a `use` line is its own file's: a
    /// file that draws doesn't make `circle` mean drawing in the others).
    uses: Vec<usize>,
    file_uses: Vec<Vec<usize>>,
    /// Which part of an app is being checked; and, in what a button does, how many of the
    /// frame's places the description had named when it came to the button.
    within: In,
    floor: u32,
    /// What the buttons checked so far do.
    does: Vec<code::Block>,
    /// The names in the app's state (for telling a function that reaches for one why it
    /// can't).
    state_names: Vec<String>,
    /// The `any` types of the function being looked at, by name; and whether it's its
    /// parameters that are being read (the one place `any` may be said).
    type_vars: Vec<String>,
    in_params: bool,
}

pub fn check(p: &ast::Program) -> Result<Code, Vec<Problem>> {
    check_up_to(p, MOST)
}

/// The same for one of Theos's own parts that stand alone (`compile_alone`).
pub fn check_alone(p: &ast::Program) -> Result<Code, Vec<Problem>> {
    check_as(p, MOST, true)
}

/// The same, reporting as many problems as asked for.
pub fn check_up_to(p: &ast::Program, most: usize) -> Result<Code, Vec<Problem>> {
    check_as(p, most, false)
}

fn check_as(p: &ast::Program, most: usize, alone: bool) -> Result<Code, Vec<Problem>> {
    let mut c = Checker {
        most,
        alone,
        records: Vec::new(),
        defaults: Vec::new(),
        choices: Vec::new(),
        sigs: Vec::new(),
        constants: Vec::new(),
        ready: 0,
        problems: Vec::new(),
        locals: Vec::new(),
        scopes: Vec::new(),
        slots: 0,
        slot_types: Vec::new(),
        free_places: Vec::new(),
        share_places: false,
        names: Vec::new(),
        at_line: 0,
        pressed_at: 0,
        in_dialog: false,
        in_other: false,
        fills_seen: false,
        typed_seen: false,
        opened_seen: false,
        closing_seen: false,
        loops: 0,
        returns: Type::Unit,
        can_fail: false,
        in_function: false,
        tried: false,
        starting: Vec::new(),
        uses: Vec::new(),
        file_uses: Vec::new(),
        within: In::Code,
        floor: 0,
        does: Vec::new(),
        state_names: Vec::new(),
        type_vars: Vec::new(),
        in_params: false,
    };
    let code = c.program(p);
    if c.problems.is_empty() {
        Ok(code)
    } else {
        c.problems.sort_by_key(|p| (p.line, p.col));
        Err(c.problems)
    }
}

/// Is this a whole number written out (perhaps with a minus, perhaps in brackets)?
/// "nothing", "1 thing", "3 things".
fn things(n: usize) -> String {
    match n {
        0 => String::from("nothing"),
        1 => String::from("1 thing"),
        n => format!("{} things", n),
    }
}

/// "none is given", "1 name is given", "3 are given".
fn given(n: usize, what: &str) -> String {
    let (gap, s) = if what.is_empty() { ("", "") } else { (" ", "s") };
    match n {
        0 => String::from("none is given"),
        1 => format!("1{}{} is given", gap, what),
        n => format!("{}{}{}{} are given", n, gap, what, s),
    }
}

/// A list's item as it's read: a byte, or a 16- or 32-bit number, as a whole number,
/// anything else as it is.
fn read_as(item: &Type) -> Type {
    match item {
        Type::Byte | Type::Int16 | Type::Int32 => Type::Whole,
        t => t.clone(),
    }
}

/// The numbers of a size a list's items can be: the type, the word that makes a list of
/// whole numbers one of them (and its instruction), what one is in words, and the least
/// and most it can be.
const SIZED: [(Type, &str, Builtin, &str, i64, i64); 3] = [
    (Type::Byte, "bytes", Builtin::ToBytes, "a byte is a whole number from 0 to 255", 0, 255),
    (Type::Int16, "int16s", Builtin::ToInt16, "an int16 is a whole number from -32768 to 32767", -32768, 32767),
    (Type::Int32, "int32s", Builtin::ToInt32, "an int32 is a whole number from -2147483648 to 2147483647", i32::MIN as i64, i32::MAX as i64),
];

fn sized(t: &Type) -> Option<&'static (Type, &'static str, Builtin, &'static str, i64, i64)> {
    SIZED.iter().find(|s| s.0 == *t)
}

/// A whole number where a number is wanted, as a number.
fn widen(c: code::Expr, line: u32) -> code::Expr {
    match c {
        code::Expr::Whole(v) => code::Expr::Number(v as f64),
        c => code::Expr::Builtin(Builtin::WholeToNumber, vec![Arg::Value(c)], line),
    }
}

/// The way from a variable to a place inside it, as far as it's known before the program
/// runs: a field's name, or (for an item, whose number isn't known yet) nothing.
fn way(e: &ast::Expr) -> Option<(&str, Vec<Option<&str>>)> {
    let mut steps = Vec::new();
    let mut at = e;
    loop {
        match &at.kind {
            ExprKind::Paren(inner) | ExprKind::Noted { value: inner, .. } => at = inner,
            ExprKind::Field(inner, name) => {
                steps.push(Some(name.as_str()));
                at = inner;
            }
            ExprKind::Index(inner, _) => {
                steps.push(None);
                at = inner;
            }
            ExprKind::Name(root) => {
                steps.reverse();
                return Some((root.as_str(), steps));
            }
            _ => return None,
        }
    }
}

/// Does every way through the block end in `return` or `fail`?
fn always_returns(b: &ast::Block) -> bool {
    b.stmts.iter().any(|s| match &s.kind {
        StmtKind::Return(_) | StmtKind::Fail(_) => true,
        StmtKind::If { branches, otherwise: Some(o) } => branches.iter().all(|(_, b)| always_returns(b)) && always_returns(o),
        StmtKind::When { arms, otherwise, .. } => arms.iter().all(|a| always_returns(&a.body)) && otherwise.as_ref().is_none_or(always_returns),
        _ => false,
    })
}

impl Checker {
    fn problem(&mut self, line: u32, col: u32, message: String) {
        // (The same thing about the same line is said once.)
        if self.problems.len() < self.most && !self.problems.iter().any(|p| p.line == line && p.message == message) {
            self.problems.push(Problem::new(line, col, message));
        }
    }
    fn at(&mut self, e: &ast::Expr, message: String) {
        self.problem(e.line, e.col, message);
    }
    fn wrong(&mut self, e: &ast::Expr, message: String) -> (code::Expr, Type) {
        self.at(e, message);
        (code::Expr::Nothing, Type::Wrong)
    }

    /// A type in Bravo's own words.
    fn say(&self, t: &Type) -> String {
        match t {
            Type::Whole => String::from("whole"),
            Type::Number => String::from("number"),
            Type::Truth => String::from("truth"),
            Type::Text => String::from("text"),
            Type::List(t) => format!("list of {}", self.say(t)),
            Type::Table(k, v) => format!("table of {} to {}", self.say(k), self.say(v)),
            Type::Maybe(t) => format!("maybe {}", self.say(t)),
            Type::Record(r) => self.records[*r].name.clone(),
            Type::Choice(c) => self.choices[*c].name.clone(),
            Type::Colour => String::from("Colour"),
            Type::Thing => String::from("Thing"),
            Type::Byte => String::from("byte"),
            Type::Int16 => String::from("int16"),
            Type::Int32 => String::from("int32"),
            Type::Var(k) => self.type_vars.get(*k as usize).cloned().unwrap_or_else(|| String::from("?")),
            Type::Unit => String::from("nothing at all"),
            Type::NothingYet => String::from("nothing"),
            Type::EmptyList => String::from("an empty list"),
            Type::EmptyTable => String::from("an empty table"),
            Type::Wrong => String::from("?"),
        }
    }

    /// Can a value of type `have` go where `want` is needed?
    fn fits(have: &Type, want: &Type) -> bool {
        if have == want || *have == Type::Wrong || *want == Type::Wrong {
            return true;
        }
        match (have, want) {
            // (A whole number can go where a byte is wanted: whether it's one is seen when
            // it's put in a list of bytes. Likewise a 16- or 32-bit number.)
            (Type::Whole, Type::Byte | Type::Int16 | Type::Int32) | (Type::Byte | Type::Int16 | Type::Int32, Type::Whole) => true,
            (Type::NothingYet, Type::Maybe(_)) => true,
            (Type::EmptyList, Type::List(_)) => true,
            (Type::EmptyTable, Type::Table(..)) => true,
            (h, Type::Maybe(inner)) => Self::fits(h, inner),
            _ => false,
        }
    }

    fn ty(&mut self, t: &ast::TypeExpr) -> Type {
        match t {
            ast::TypeExpr::Name(n, line) => match n.as_str() {
                "whole" => Type::Whole,
                "number" => Type::Number,
                "truth" => Type::Truth,
                "text" => Type::Text,
                "byte" => {
                    self.problem(*line, 1, String::from("`byte` is for a list's items, `list of byte` (a byte each); a byte by itself is a whole number, `whole`"));
                    Type::Wrong
                }
                "int16" | "int32" => {
                    let each = if n == "int16" { "two bytes each" } else { "four bytes each" };
                    self.problem(*line, 1, format!("`{}` is for a list's items, `list of {}` ({}); one by itself is a whole number, `whole`", n, n, each));
                    Type::Wrong
                }
                "Colour" if self.uses_kit("graphics") => Type::Colour,
                "Colour" => {
                    self.problem(*line, 1, String::from("`Colour` is the `graphics` sub-language's: put `use graphics` at the top of the program"));
                    Type::Wrong
                }
                "Thing" if self.uses_kit("game") || self.uses_kit("game3d") => Type::Thing,
                "Thing" if !self.records.iter().any(|r| r.name == "Thing") && !self.choices.iter().any(|c| c.name == "Thing") => {
                    self.problem(*line, 1, String::from("`Thing` is the `game` sub-languages': put `use game` (or `use game3d`) at the top of the program"));
                    Type::Wrong
                }
                _ => {
                    if let Some(k) = self.type_vars.iter().position(|v| v == n) {
                        Type::Var(k as u8)
                    } else if let Some(r) = self.records.iter().position(|r| r.name == *n) {
                        Type::Record(r)
                    } else if let Some(c) = self.choices.iter().position(|c| c.name == *n) {
                        Type::Choice(c)
                    } else {
                        self.problem(*line, 1, format!("there's no type called `{}` (the built-in ones are `whole`, `number`, `text` and `truth`)", n));
                        Type::Wrong
                    }
                }
            },
            ast::TypeExpr::Any(n, line) => {
                if !self.in_params {
                    self.problem(*line, 1, format!("`any {}` goes in a function's parameters: what the function is handed says what `{}` is", n, n));
                    Type::Wrong
                } else if self.records.iter().any(|r| r.name == *n) || self.choices.iter().any(|c| c.name == *n) {
                    self.problem(*line, 1, format!("`{}` is a type already: `any` wants a name of its own (`any T`)", n));
                    Type::Wrong
                } else if let Some(k) = self.type_vars.iter().position(|v| v == n) {
                    self.problem(*line, 1, format!("`any {}` is said once, where `{}` first comes; after that it's `{}`", n, n, n));
                    Type::Var(k as u8)
                } else if self.type_vars.len() >= 16 {
                    self.problem(*line, 1, String::from("a function can have sixteen `any` types at the most"));
                    Type::Wrong
                } else {
                    self.type_vars.push(n.clone());
                    Type::Var(self.type_vars.len() as u8 - 1)
                }
            }
            ast::TypeExpr::List(t) if matches!(&**t, ast::TypeExpr::Name(n, _) if n == "byte") => Type::List(Counted::new(Type::Byte)),
            ast::TypeExpr::List(t) if matches!(&**t, ast::TypeExpr::Name(n, _) if n == "int16") => Type::List(Counted::new(Type::Int16)),
            ast::TypeExpr::List(t) if matches!(&**t, ast::TypeExpr::Name(n, _) if n == "int32") => Type::List(Counted::new(Type::Int32)),
            ast::TypeExpr::List(t) => Type::List(Counted::new(self.ty(t))),
            ast::TypeExpr::Table(k, v) => {
                let (line, key) = (first_line(k), self.ty(k));
                if !matches!(key, Type::Whole | Type::Text | Type::Wrong) {
                    self.problem(line, 1, format!("a table's keys are `whole` or `text`, not `{}`", self.say(&key)));
                }
                Type::Table(Counted::new(key), Counted::new(self.ty(v)))
            }
            ast::TypeExpr::Maybe(t) => {
                let inner = self.ty(t);
                if matches!(inner, Type::Maybe(_)) {
                    self.problem(first_line(t), 1, String::from("`maybe maybe` says no more than `maybe`: write it once"));
                    return inner;
                }
                Type::Maybe(Counted::new(inner))
            }
        }
    }

    // ---- the whole program ------------------------------------------------------------------

    /// The file a line is in is the one being looked at now: its `use` lines count.
    fn enter(&mut self, line: u32) {
        self.uses = self.file_uses.get(super::file_of(line)).cloned().unwrap_or_default();
    }

    fn uses_kit(&self, name: &str) -> bool {
        self.uses.iter().any(|k| kit::KITS[*k].name == name)
    }

    /// The sub-language in use that has this word (a function's name, or a value's).
    fn kit_word(&self, word: &str, functions: bool, values: bool) -> Option<&'static Kit> {
        self.uses.iter().map(|k| kit::KITS[*k]).find(|k| (functions && k.functions.iter().any(|f| f.name == word)) || (values && k.values.iter().any(|v| v.0 == word)))
    }

    fn program(&mut self, p: &ast::Program) -> Code {
        for item in &p.items {
            if let ItemKind::State { fields, .. } = &item.kind {
                self.state_names.extend(fields.iter().map(|f| f.name.clone()));
            }
        }
        // The sub-languages asked for, file by file.
        for item in &p.items {
            let ItemKind::Use { name } = &item.kind else { continue };
            let file = super::file_of(item.line);
            if self.file_uses.len() <= file {
                self.file_uses.resize(file + 1, Vec::new());
            }
            match kit::named(name) {
                Some(k) if self.file_uses[file].contains(&k) => self.problem(item.line, 1, format!("`use {}` is said twice", name)),
                // (The two have the same words, with and without depth.)
                Some(k) if (name == "game" || name == "game3d") && self.file_uses[file].iter().any(|&u| u != k && matches!(kit::KITS[u].name, "game" | "game3d")) => {
                    self.problem(item.line, 1, String::from("a game's world is flat (`use game`) or in space (`use game3d`), not both"));
                }
                Some(k) => self.file_uses[file].push(k),
                None if kit::PLANNED.contains(&name.as_str()) => self.problem(item.line, 1, format!("the `{}` sub-language is planned, and isn't made yet", name)),
                None => {
                    let there: Vec<String> = kit::KITS.iter().map(|k| format!("`{}`", k.name)).collect();
                    self.problem(item.line, 1, format!("there's no sub-language called `{}` (there are {})", name, there.join(" and ")));
                }
            }
        }
        // The types' names first, so they can hold each other.
        for item in &p.items {
            let (name, record) = match &item.kind {
                ItemKind::Record(r) => (&r.name, true),
                ItemKind::Choice(c) => (&c.name, false),
                _ => continue,
            };
            if self.records.iter().any(|r| r.name == *name) || self.choices.iter().any(|c| c.name == *name) {
                self.problem(item.line, 1, format!("there's already a type called `{}`", name));
                continue;
            }
            if record {
                self.records.push(RecordInfo { name: name.clone(), fields: Vec::new(), defaults: Vec::new() });
                self.defaults.push(Vec::new());
            } else {
                self.choices.push(ChoiceInfo { name: name.clone(), cases: Vec::new() });
            }
        }
        // What they hold.
        for item in &p.items {
            self.enter(item.line);
            match &item.kind {
                ItemKind::Record(r) => {
                    let Some(at) = self.records.iter().position(|x| x.name == r.name) else { continue };
                    if !self.records[at].fields.is_empty() {
                        continue;
                    }
                    let mut fields: Vec<(String, Type)> = Vec::new();
                    for f in &r.fields {
                        if fields.iter().any(|x| x.0 == f.name) {
                            self.problem(f.line, 1, format!("`{}` already has a field called `{}`", r.name, f.name));
                            continue;
                        }
                        let t = self.ty(&f.ty);
                        fields.push((f.name.clone(), t));
                    }
                    if fields.is_empty() {
                        self.problem(item.line, 1, format!("the record `{}` has no fields", r.name));
                    }
                    self.records[at].fields = fields;
                }
                ItemKind::Choice(c) => {
                    let Some(at) = self.choices.iter().position(|x| x.name == c.name) else { continue };
                    if !self.choices[at].cases.is_empty() {
                        continue;
                    }
                    let mut cases: Vec<CaseInfo> = Vec::new();
                    for case in &c.cases {
                        if BUILTINS.contains(&case.name.as_str()) {
                            self.problem(case.line, 1, format!("`{}` is one of Theos's own functions: choose another name for the case", case.name));
                        } else if let Some(k) = self.kit_word(&case.name, true, true) {
                            self.problem(case.line, 1, format!("`{}` is one of the `{}` sub-language's words: choose another name for the case", case.name, k.name));
                        }
                        let taken = cases.iter().any(|x| x.name == case.name) || self.choices.iter().any(|ch| ch.cases.iter().any(|x| x.name == case.name));
                        if taken {
                            self.problem(case.line, 1, format!("there's already a case called `{}`", case.name));
                            continue;
                        }
                        let mut fields: Vec<(String, Type)> = Vec::new();
                        for (n, t) in &case.fields {
                            let t = self.ty(t);
                            fields.push((n.clone(), t));
                        }
                        cases.push(CaseInfo { name: case.name.clone(), fields });
                    }
                    if cases.is_empty() {
                        self.problem(item.line, 1, format!("the choice `{}` has no cases", c.name));
                    }
                    self.choices[at].cases = cases;
                }
                _ => {}
            }
        }
        self.no_holding_itself(p);
        // (A value says which choice and which case it is in sixteen bits each.)
        if self.records.len() > MOST_TYPES || self.choices.len() > MOST_TYPES || self.choices.iter().any(|c| c.cases.len() > MOST_TYPES) {
            self.problem(1, 1, format!("a program can have {} records, {} choices and {} cases in a choice at the most", MOST_TYPES, MOST_TYPES, MOST_TYPES));
        }
        // The functions' first lines.
        for item in &p.items {
            self.enter(item.line);
            let ItemKind::Function(f) = &item.kind else { continue };
            if BUILTINS.contains(&f.name.as_str()) {
                self.problem(item.line, 1, format!("`{}` is one of Theos's own functions: choose another name", f.name));
            } else if let Some(k) = self.kit_word(&f.name, true, false) {
                self.problem(item.line, 1, format!("`{}` is one of the `{}` sub-language's words: choose another name", f.name, k.name));
            } else if self.sigs.iter().any(|s| s.name == f.name) {
                self.problem(item.line, 1, format!("there's already a function called `{}`", f.name));
            } else if self.case(&f.name).is_some() {
                self.problem(item.line, 1, format!("`{}` is already a case of a choice: choose another name", f.name));
            }
            let mut params: Vec<(String, Type, bool)> = Vec::new();
            self.type_vars.clear();
            self.in_params = true;
            for p in &f.params {
                if params.iter().any(|x| x.0 == p.name) {
                    self.problem(p.line, 1, format!("`{}` has two parameters called `{}`", f.name, p.name));
                }
                let t = self.ty(&p.ty);
                params.push((p.name.clone(), t, p.change));
            }
            self.in_params = false;
            let returns = f.returns.as_ref().map_or(Type::Unit, |t| self.ty(t));
            self.sigs.push(Sig { name: f.name.clone(), params, returns, can_fail: f.can_fail, vars: core::mem::take(&mut self.type_vars) });
        }
        // The `let`s outside functions, in order, and the records' own first values.
        let mut constants = Vec::new();
        for item in &p.items {
            self.enter(item.line);
            let ItemKind::Constant { name, ty, value } = &item.kind else { continue };
            if self.constants.iter().any(|c| c.0 == *name) {
                self.problem(item.line, 1, format!("there's already a `{}`", name));
            } else if let Some(k) = self.kit_word(name, false, true) {
                self.problem(item.line, 1, format!("`{}` is one of the `{}` sub-language's words: choose another name", name, k.name));
            } else if self.case(name).is_some() {
                self.problem(item.line, 1, format!("`{}` is already a case of a choice: choose another name", name));
            }
            let want = ty.as_ref().map(|t| self.ty(t));
            let (e, t) = self.value(value, want.as_ref(), "this");
            self.constants.push((name.clone(), want.unwrap_or(t), plain_value(&e)));
            constants.push((item.line, e));
            self.ready = self.constants.len();
        }
        for item in &p.items {
            self.enter(item.line);
            let ItemKind::Record(r) = &item.kind else { continue };
            let Some(at) = self.records.iter().position(|x| x.name == r.name) else { continue };
            if !self.defaults[at].is_empty() {
                continue;
            }
            let mut defaults = Vec::new();
            for (name, t) in self.records[at].fields.clone() {
                let d = r.fields.iter().find(|f| f.name == name).and_then(|f| f.default.as_ref());
                defaults.push(d.map(|d| self.value(d, Some(&t), "this field").0));
            }
            self.defaults[at] = defaults;
        }
        // The functions themselves.
        let mut functions = Vec::new();
        let mut k = 0;
        for item in &p.items {
            self.enter(item.line);
            let ItemKind::Function(f) = &item.kind else { continue };
            functions.push(self.function(f, k, item.line));
            k += 1;
        }
        let main = self.sigs.iter().position(|s| s.name == "main").map(|m| {
            if !self.sigs[m].params.is_empty() || self.sigs[m].returns != Type::Unit {
                let line = functions[m].line;
                self.problem(line, 1, String::from("`main` is where a program starts: it takes nothing and gives nothing back"));
            }
            (m, self.sigs[m].can_fail)
        });
        let app = self.app(p);
        if let (Some(_), Some((m, _))) = (&app, main) {
            let line = functions[m].line;
            self.problem(line, 1, String::from("an app starts with its window, and has no `main`"));
        }
        // (Each record with what its fields start as, for reading kept ones.)
        let mut records = self.records.clone();
        for (r, defaults) in records.iter_mut().zip(&self.defaults) {
            r.defaults = defaults.clone();
        }
        let constant_types = self.constants.iter().map(|c| c.1.clone()).collect();
        Code { records, choices: self.choices.clone(), functions, constants, constant_types, main, app, files: Vec::new(), chunks: Vec::new(), pure: Vec::new(), enter: 0, texts: Default::default(), stepping: false, alone: self.alone }
    }

    /// An app's parts: `app "Name"`, what it remembers (`state`), and its window.
    fn app(&mut self, p: &ast::Program) -> Option<code::App> {
        let of = |want: fn(&ItemKind) -> bool| -> Vec<&ast::Item> { p.items.iter().filter(|i| want(&i.kind)).collect() };
        let apps = of(|k| matches!(k, ItemKind::App { .. }));
        let states = of(|k| matches!(k, ItemKind::State { .. }));
        let windows = of(|k| matches!(k, ItemKind::Window { .. }));
        for extra in apps.iter().skip(1) {
            self.problem(extra.line, 1, String::from("a program is one app: `app` is said twice"));
        }
        for extra in states.iter().skip(1) {
            self.problem(extra.line, 1, String::from("an app has one `state`: everything it remembers goes in it"));
        }
        if windows.len() > 8 {
            self.problem(windows[8].line, 1, String::from("an app can have eight windows at the most"));
        }
        let Some(first) = apps.first() else {
            for part in states.iter().chain(&windows) {
                self.problem(part.line, 1, String::from("a program with a `state` or a `window` is an app: its first line says so, `app \"Its name\"`"));
            }
            return None;
        };
        let ItemKind::App { name } = &first.kind else { return None };
        self.enter(first.line);
        if name.trim().is_empty() {
            self.problem(first.line, 1, String::from("an app's name has letters in it"));
        }
        let Some(window) = windows.first() else {
            self.problem(first.line, 1, String::from("an app needs its window: `window \"Title\"`, what's in it, and `end`"));
            return None;
        };
        let ItemKind::Window { title, size, when, body } = &window.kind else { return None };
        if let Some(when) = when {
            self.at(when, String::from("an app's first window is there for as long as the app is: only its other windows say `when`"));
        }
        // A frame of its own, as a function has.
        self.locals.clear();
        self.names.clear();
        self.at_line = first.line;
        self.scopes.clear();
        self.slots = 0;
        self.slot_types.clear();
        self.loops = 0;
        self.returns = Type::Unit;
        self.can_fail = false;
        self.in_function = true;
        // What the state starts as: each worked out by itself (none can use another).
        let mut state = Vec::new();
        let mut fresh = Vec::new();
        let mut made: Vec<(String, Type, u32)> = Vec::new();
        self.within = In::Start;
        if let Some(ItemKind::State { fields, .. }) = states.first().map(|s| &s.kind) {
            for f in fields {
                fresh.push(f.fresh);
                let t = self.ty(&f.ty);
                let start = match &f.default {
                    Some(d) => self.need(d, &t, &format!("`{}`", f.name)),
                    None => {
                        self.problem(f.line, 1, format!("`{}` needs something to start as: `{}: {} = ...`", f.name, f.name, self.say(&t)));
                        code::Expr::Nothing
                    }
                };
                state.push((f.line, start));
                made.push((f.name.clone(), t, f.line));
            }
        }
        for (name, t, line) in made {
            self.declare(&name, t, Kind::State, line);
        }
        // The window.
        self.within = In::Window;
        let title = self.need(title, &Type::Text, "a window's title");
        let size = match size {
            Some(((w, _), (h, _))) => {
                if !(120..=2000).contains(w) || !(80..=2000).contains(h) {
                    self.problem(window.line, 1, format!("a window {} by {} is asked for (it can be from 120 by 80 to 2,000 by 2,000 dots)", w, h));
                }
                ((*w).clamp(120, 2000) as u32, (*h).clamp(80, 2000) as u32)
            }
            None => (480, 360),
        };
        (self.in_other, self.fills_seen, self.typed_seen) = (false, false, false);
        self.opened_seen = false;
        self.closing_seen = false;
        let mut body = self.block(body);
        // Its other windows: each described after the first, and only while the truth of
        // the state it names is true.
        for (which, other) in windows.iter().skip(1).take(7).enumerate() {
            let ItemKind::Window { title, size, when, body: inside } = &other.kind else { continue };
            self.enter(other.line);
            let shown = match when {
                None => {
                    self.problem(other.line, 1, String::from("an app's other windows say when they're shown, by one of the state's truths: `window \"Help\" when showing_help` (closing the window makes it false)"));
                    None
                }
                Some(when) => match &when.kind {
                    ExprKind::Name(n) => match self.locals.iter().find(|l| l.name == *n && l.kind == Kind::State).map(|l| (l.slot, l.ty.clone())) {
                        Some((slot, Type::Truth)) => Some(slot),
                        Some((_, t)) => {
                            self.at(when, format!("a window is shown by a `truth`, and `{}` is `{}`", n, self.say(&t)));
                            None
                        }
                        None => {
                            self.at(when, format!("`{}` isn't one of the names in the app's `state` (there, `{}: truth = false`)", n, n));
                            None
                        }
                    },
                    _ => {
                        self.at(when, String::from("a window is shown by one of the state's truths by itself (`when showing_help`), which closing it can make false"));
                        None
                    }
                },
            };
            let words = self.need(title, &Type::Text, "a window's title");
            let (w, h) = match size {
                Some(((w, _), (h, _))) => {
                    if !(120..=2000).contains(w) || !(80..=2000).contains(h) {
                        self.problem(other.line, 1, format!("a window {} by {} is asked for (it can be from 120 by 80 to 2,000 by 2,000 dots)", w, h));
                    }
                    ((*w).clamp(120, 2000) as u32, (*h).clamp(80, 2000) as u32)
                }
                None => (360, 260),
            };
            let was = core::mem::replace(&mut self.in_dialog, false);
            (self.in_other, self.fills_seen, self.typed_seen) = (true, false, false);
            let inside = self.block(inside);
            self.in_other = false;
            self.in_dialog = was;
            if let Some(slot) = shown {
                let made = code::Stmt::Window(words, w, h, inside, slot, which as u32 + 1);
                body.push((other.line, code::Stmt::If(vec![(code::Cond::Expr(code::Expr::Local(slot)), vec![(other.line, made)])], None)));
            }
        }
        self.within = In::Code;
        self.in_function = false;
        let names = self.take_names();
        Some(code::App { name: name.clone(), state, title, size, slots: self.slots, body, does: core::mem::take(&mut self.does), line: window.line, start: 0, draw: 0, does_at: 0, frame: 0, remembers: 0, fresh, types: core::mem::take(&mut self.slot_types), names })
    }

    /// What something on the screen does when it's used (a clock's time coming round, a
    /// menu's item, a press on a canvas): ordinary code, which may change the state, and
    /// can look at what the description has named so far. Which of `App::does` it is, and
    /// how many of the frame's places were in use. `names`: a press's two names for where
    /// (their first place is left in `pressed_at`).
    fn does(&mut self, does: &ast::Block, names: &[(&str, Type)], line: u32) -> (u32, u32) {
        let (was, floor, loops) = (self.within, self.floor, self.loops);
        self.within = In::Button;
        self.floor = self.slots;
        self.loops = 0;
        self.open();
        // (A key's name, a text; where a canvas was pressed, two numbers, and how far the
        // wheel turned, a whole number; which thing an app is opened at, a whole number:
        // in places one after another, from `pressed_at`.)
        for (k, (name, kind)) in names.iter().enumerate() {
            let at = self.declare(name, kind.clone(), Kind::Let, line);
            if k == 0 {
                self.pressed_at = at;
            }
        }
        let body = self.stmts(does);
        self.close();
        self.does.push(body);
        let made = (self.does.len() as u32 - 1, self.floor);
        self.within = was;
        self.floor = floor;
        self.loops = loops;
        made
    }

    /// A number where one is wanted (a whole number will do).
    fn as_number(&mut self, e: &ast::Expr, what: &str) -> code::Expr {
        let (made, t) = self.expr(e, None);
        match t {
            Type::Number | Type::Wrong => made,
            Type::Whole => code::Expr::Builtin(code::Builtin::WholeToNumber, vec![code::Arg::Value(made)], e.line),
            other => {
                self.at(e, format!("{} is a number, and this is `{}`", what, self.say(&other)));
                made
            }
        }
    }

    /// The name after `into`: one of the state's, of the type the thing on the screen keeps.
    fn into(&mut self, into: &ast::Expr, want: Type, word: &str) -> Option<u32> {
        let example = match want {
            Type::Text => "name: text = \"\"",
            Type::Whole => "chosen: whole = 0",
            _ => "done: truth = false",
        };
        let found = match &into.kind {
            ExprKind::Name(n) => self.locals.iter().find(|l| l.name == *n && l.kind == Kind::State).map(|l| (l.slot, l.ty.clone())),
            _ => None,
        };
        match found {
            Some((slot, t)) if t == want => Some(slot),
            Some((_, t)) => {
                self.at(into, format!("a `{}` keeps `{}`, and this is `{}`", word, self.say(&want), self.say(&t)));
                None
            }
            None if !matches!(into.kind, ExprKind::Name(_)) => {
                self.at(into, format!("a `{}` goes into one of the state's names by itself (`into name`), not into a part of one", word));
                None
            }
            None => {
                self.at(into, format!("what a `{}` is given goes into one of the names in the app's `state` (there, `{}`)", word, example));
                None
            }
        }
    }

    /// A record or choice that held itself directly would have no end: it may only do so
    /// inside a list or a table.
    fn no_holding_itself(&mut self, p: &ast::Program) {
        // Each type's number: records first, then choices.
        let nr = self.records.len();
        let total = nr + self.choices.len();
        let mut holds: Vec<Vec<usize>> = vec![Vec::new(); total];
        fn direct(t: &Type, nr: usize, out: &mut Vec<usize>) {
            match t {
                Type::Record(r) => out.push(*r),
                Type::Choice(c) => out.push(nr + *c),
                Type::Maybe(inner) => direct(inner, nr, out),
                _ => {}
            }
        }
        for (r, info) in self.records.iter().enumerate() {
            info.fields.iter().for_each(|f| direct(&f.1, nr, &mut holds[r]));
        }
        for (c, info) in self.choices.iter().enumerate() {
            info.cases.iter().for_each(|case| case.fields.iter().for_each(|f| direct(&f.1, nr, &mut holds[nr + c])));
        }
        for start in 0..total {
            // Can `start` be reached from what it holds?
            let mut seen = vec![false; total];
            let mut todo = holds[start].clone();
            let mut found = false;
            while let Some(t) = todo.pop() {
                if t == start {
                    found = true;
                    break;
                }
                if !core::mem::replace(&mut seen[t], true) {
                    todo.extend(holds[t].iter().copied());
                }
            }
            if found {
                let name = if start < nr { self.records[start].name.clone() } else { self.choices[start - nr].name.clone() };
                let line = p.items.iter().find(|i| matches!(&i.kind, ItemKind::Record(r) if r.name == name) || matches!(&i.kind, ItemKind::Choice(c) if c.name == name)).map_or(1, |i| i.line);
                self.problem(line, 1, format!("`{}` holds itself (directly, or through what it holds), which would never end: hold it in a list (`list of {}`) instead", name, name));
            }
        }
    }

    fn case(&self, name: &str) -> Option<(usize, usize)> {
        self.choices.iter().enumerate().find_map(|(c, info)| info.cases.iter().position(|x| x.name == name).map(|k| (c, k)))
    }

    // ---- functions and statements -----------------------------------------------------------

    fn function(&mut self, f: &ast::FunctionDecl, k: usize, line: u32) -> code::Function {
        // (A function with more names than machine code can reach in its frame is checked
        // again with names never in sight together sharing places (`place_for`); only then,
        // as a shared place is one machine code keeps less well.)
        let problems = self.problems.len();
        let made = self.function_sharing(f, k, line, false);
        if made.slots <= SHARE_ABOVE {
            return made;
        }
        self.problems.truncate(problems);
        self.function_sharing(f, k, line, true)
    }

    fn function_sharing(&mut self, f: &ast::FunctionDecl, k: usize, line: u32, share: bool) -> code::Function {
        self.locals.clear();
        self.names.clear();
        self.at_line = line;
        self.scopes.clear();
        self.slots = 0;
        self.slot_types.clear();
        self.free_places.clear();
        self.share_places = share;
        self.loops = 0;
        self.in_function = true;
        let (params, returns, can_fail) = {
            let s = &self.sigs[k.min(self.sigs.len() - 1)];
            (s.params.clone(), s.returns.clone(), s.can_fail)
        };
        self.type_vars = self.sigs[k.min(self.sigs.len() - 1)].vars.clone();
        self.returns = returns;
        self.can_fail = can_fail;
        for (name, t, change) in &params {
            // (Two parameters of one name have been reported already.)
            if !self.locals.iter().any(|l| l.name == *name) {
                self.declare(name, t.clone(), if *change { Kind::ChangeParam } else { Kind::Param }, line);
            } else {
                self.slots += 1;
                self.slot_types.push(Type::Wrong);
            }
        }
        let body = self.block(&f.body);
        if self.returns != Type::Unit && !always_returns(&f.body) {
            self.problem(line, 1, format!("`{}` says it returns `{}`, but can reach its `end` without returning anything", f.name, self.say(&self.returns)));
        }
        self.in_function = false;
        self.share_places = false;
        self.free_places.clear();
        self.type_vars.clear();
        let names = self.take_names();
        code::Function { name: f.name.clone(), params: params.iter().map(|p| p.2).collect(), slots: self.slots, body, line, types: core::mem::take(&mut self.slot_types), names, returns: self.returns.clone() }
    }

    fn declare(&mut self, name: &str, ty: Type, kind: Kind, line: u32) -> u32 {
        if self.locals.iter().any(|l| l.name == name) {
            self.problem(line, 1, format!("there's already something called `{}` here: choose another name", name));
        } else if self.constants.iter().any(|c| c.0 == name) {
            self.problem(line, 1, format!("`{}` is already the name of a `let` outside the functions: choose another name", name));
        } else if self.case(name).is_some() {
            self.problem(line, 1, format!("`{}` is already a case of a choice: choose another name", name));
        } else if let Some(k) = self.kit_word(name, false, true) {
            self.problem(line, 1, format!("`{}` is one of the `{}` sub-language's words: choose another name", name, k.name));
        }
        let slot = self.place_for(&ty);
        self.locals.push(Local { name: String::from(name), slot, ty, kind, locked: false, line });
        slot
    }

    /// A place for a new name of a type: one a name of the same type had until it went out of
    /// sight, or a new one.
    fn place_for(&mut self, ty: &Type) -> u32 {
        if self.share_places && shareable(ty) {
            if let Some(k) = self.free_places.iter().rposition(|(t, _)| t == ty) {
                return self.free_places.remove(k).1;
            }
        }
        let slot = self.slots;
        self.slots += 1;
        self.slot_types.push(ty.clone());
        slot
    }

    /// `problem`, for what answers a failure: the one name that may hide an earlier one of
    /// the same name (a failure answered inside the answer to another).
    fn declare_problem(&mut self) -> u32 {
        let slot = self.place_for(&Type::Text);
        self.locals.push(Local { name: String::from("problem"), slot, ty: Type::Text, kind: Kind::Held, locked: false, line: self.at_line });
        slot
    }

    fn open(&mut self) {
        self.scopes.push(self.locals.len());
    }
    fn close(&mut self) {
        let n = self.scopes.pop().unwrap_or(0);
        // (Each name going out of sight is noted with the lines it was in sight for.)
        let to = self.at_line;
        for l in self.locals.drain(n.min(self.locals.len())..) {
            if self.share_places && shareable(&l.ty) {
                self.free_places.push((l.ty.clone(), l.slot));
            }
            self.names.push(code::Name { name: l.name, slot: l.slot, from: l.line, to: to.max(l.line) });
        }
    }

    /// The names noted for the function (or app) just checked: those still in sight are
    /// in sight on every line of it.
    fn take_names(&mut self) -> Vec<code::Name> {
        for l in self.locals.drain(..) {
            self.names.push(code::Name { name: l.name, slot: l.slot, from: l.line, to: u32::MAX });
        }
        let mut names = core::mem::take(&mut self.names);
        names.sort_by_key(|n| n.slot);
        names
    }

    fn block(&mut self, b: &ast::Block) -> code::Block {
        self.open();
        let out = self.stmts(b);
        self.close();
        out
    }

    /// `together`: each line under it a call of one of the program's functions, started;
    /// what a line names (`let a = f()`) is there once they're all done.
    fn together(&mut self, body: &ast::Block, line: u32) -> code::Stmt {
        if matches!(self.within, In::Start | In::Window) {
            self.problem(line, 1, String::from("a window's description only says what's on the screen: things are started `together` in what a button does, or in a function"));
        }
        if body.stmts.is_empty() {
            self.problem(line, 1, String::from("nothing is started under this `together`: each line under it is a call, `name(...)`"));
        }
        let mut started: Vec<code::Started> = Vec::new();
        // What the lines name: each with its type, its line, and which of the started it is
        // (if its call was one).
        let mut named: Vec<(String, Type, u32, Option<usize>)> = Vec::new();
        for s in &body.stmts {
            let (call, name, ty) = match &s.kind {
                StmtKind::Call(e) => (e, None, None),
                StmtKind::Let { var: false, name, ty, value } => (value, Some(name), ty.as_ref()),
                StmtKind::Let { var: true, name, .. } => {
                    self.problem(s.line, 1, format!("what a call under `together` gives back is named with `let`: `let {} = ...`", name));
                    continue;
                }
                _ => {
                    self.problem(s.line, 1, String::from("each line under `together` starts one of the program's functions: `name(...)`, or `let answer = name(...)` to keep what it gives back"));
                    continue;
                }
            };
            let mut inner = call;
            while let ExprKind::Paren(i) | ExprKind::Noted { value: i, .. } = &inner.kind {
                inner = i;
            }
            let sig = match &inner.kind {
                ExprKind::Call { name, .. } => self.sigs.iter().position(|s| s.name == *name),
                _ => None,
            };
            if sig.is_none() {
                self.at(call, String::from("each line under `together` starts one of the program's own functions: `name(...)`, or `let answer = name(...)` to keep what it gives back"));
            }
            if let Some(f) = sig {
                if self.sigs[f].can_fail {
                    self.at(call, format!("`{}` can fail, and a function that can fail can't be started under `together` yet: start one that deals with the failure itself", self.sigs[f].name));
                    // (Said once.)
                    self.tried = true;
                }
            }
            let e = match name {
                Some(name) => {
                    let want = ty.map(|t| self.ty(t));
                    let (e, t) = self.value(call, want.as_ref(), &format!("`{}`", name));
                    named.push((name.clone(), want.unwrap_or(t), s.line, None));
                    self.starting.push(name.clone());
                    e
                }
                None => self.expr(call, None).0,
            };
            self.tried = false;
            let (Some(_), code::Expr::Call(function, args, at)) = (sig, e) else { continue };
            let mut values = Vec::with_capacity(args.len());
            let mut changes = false;
            for a in args {
                match a {
                    code::Arg::Value(e) => values.push(e),
                    code::Arg::Change(_) => changes = true,
                }
            }
            if changes {
                self.at(call, String::from("what's started under `together` can't be handed something to change yet (two of them might want the same thing): hand it values, and name what it gives back"));
                continue;
            }
            if name.is_some() {
                if let Some(last) = named.last_mut() {
                    last.3 = Some(started.len());
                }
            }
            started.push(code::Started { function, args: values, into: None, line: at });
        }
        // What the lines named is there from here on (no line could use another's).
        self.starting.clear();
        for (name, t, at, which) in named {
            let slot = self.declare(&name, t, Kind::Let, at);
            if let Some(st) = which.and_then(|k| started.get_mut(k)) {
                st.into = Some(slot);
            }
        }
        code::Stmt::Together(started)
    }

    fn stmts(&mut self, b: &ast::Block) -> code::Block {
        b.stmts.iter().filter_map(|s| self.stmt(s).map(|made| (s.line, made))).collect()
    }

    fn stmt(&mut self, s: &ast::Stmt) -> Option<code::Stmt> {
        let line = s.line;
        self.at_line = self.at_line.max(line);
        Some(match &s.kind {
            StmtKind::Let { var, name, ty, value } => {
                let want = ty.as_ref().map(|t| self.ty(t));
                let (e, t) = self.value(value, want.as_ref(), &format!("`{}`", name));
                let slot = self.declare(name, want.unwrap_or(t), if *var { Kind::Var } else { Kind::Let }, line);
                code::Stmt::Let(slot, e)
            }
            StmtKind::Assign { place, value } => {
                let (p, t, _) = self.place(place, true)?;
                let e = self.need(value, &t, "what's put here");
                code::Stmt::Assign(p, e)
            }
            StmtKind::If { branches, otherwise } => {
                let mut out = Vec::new();
                for (cond, body) in branches {
                    match cond {
                        ast::Cond::Expr(e) => {
                            let c = self.need(e, &Type::Truth, "`if`");
                            out.push((code::Cond::Expr(c), self.block(body)));
                        }
                        ast::Cond::Have { name, value } => {
                            let (v, t) = self.expr(value, None);
                            let inner = match t {
                                Type::Maybe(inner) => (*inner).clone(),
                                Type::Wrong => Type::Wrong,
                                Type::NothingYet => {
                                    self.at(value, String::from("this is always nothing"));
                                    Type::Wrong
                                }
                                other => {
                                    self.at(value, format!("`if have` is for something that might be nothing, but this always has a value (`{}`)", self.say(&other)));
                                    other
                                }
                            };
                            self.open();
                            let slot = self.declare(name, inner, Kind::Held, line);
                            let body = self.stmts(body);
                            self.close();
                            out.push((code::Cond::Have(slot, v), body));
                        }
                    }
                }
                code::Stmt::If(out, otherwise.as_ref().map(|b| self.block(b)))
            }
            StmtKind::While { cond, body } => {
                let c = self.need(cond, &Type::Truth, "`while`");
                self.loops += 1;
                let body = self.block(body);
                self.loops -= 1;
                code::Stmt::While(c, body)
            }
            StmtKind::Repeat { count, body } => {
                let c = self.need(count, &Type::Whole, "`repeat`");
                self.loops += 1;
                let body = self.block(body);
                self.loops -= 1;
                code::Stmt::Repeat(c, body, line)
            }
            StmtKind::ForEach { change: false, name, second, over, body } => {
                let (o, t) = self.expr(over, None);
                self.open();
                self.loops += 1;
                let out = match (&t, second) {
                    (Type::List(item), None) => {
                        let slot = self.declare(name, read_as(item), Kind::Item, line);
                        code::Stmt::ForEach(slot, o, self.stmts(body))
                    }
                    (Type::Table(k, v), Some(second)) => {
                        let ks = self.declare(name, (**k).clone(), Kind::Item, line);
                        let vs = self.declare(second, (**v).clone(), Kind::Item, line);
                        code::Stmt::ForEachEntry(ks, vs, o, self.stmts(body))
                    }
                    _ => {
                        match &t {
                            Type::Wrong => {}
                            Type::List(_) => self.at(over, String::from("a list gives one thing at a time: `for each item in ...`")),
                            Type::Table(..) => self.at(over, String::from("a table gives a key and a value at a time: `for each key, value in ...`")),
                            Type::EmptyList | Type::EmptyTable => self.at(over, String::from("there's nothing in this to go through")),
                            other => self.at(over, format!("`for each` goes through a list or a table, but this is `{}`", self.say(other))),
                        }
                        self.declare(name, Type::Wrong, Kind::Item, line);
                        if let Some(second) = second {
                            self.declare(second, Type::Wrong, Kind::Item, line);
                        }
                        self.stmts(body);
                        code::Stmt::Skip
                    }
                };
                self.loops -= 1;
                self.close();
                out
            }
            StmtKind::ForEach { change: true, name, second, over, body } => {
                if second.is_some() {
                    self.at(over, String::from("`for each change` goes through a list, one item at a time"));
                }
                let (p, t, root) = self.place(over, false)?;
                let item = match &t {
                    Type::List(item) => read_as(item),
                    Type::Wrong => Type::Wrong,
                    other => {
                        self.at(over, format!("`for each change` goes through a list, but this is `{}`", self.say(other)));
                        Type::Wrong
                    }
                };
                // While its items are being changed the list itself isn't to be touched.
                let was = self.lock(&root, true);
                self.open();
                self.loops += 1;
                let slot = self.declare(name, item, Kind::ChangeItem, line);
                let body = self.stmts(body);
                self.loops -= 1;
                self.close();
                self.lock(&root, was);
                code::Stmt::ForEachChange(slot, p, body)
            }
            StmtKind::ForRange { name, from, to, step, body } => {
                let f = self.need(from, &Type::Whole, "where the count starts");
                let t = self.need(to, &Type::Whole, "where the count ends");
                let st = step.as_ref().map(|s| self.need(s, &Type::Whole, "the step"));
                self.open();
                self.loops += 1;
                let slot = self.declare(name, Type::Whole, Kind::Count, line);
                let body = self.stmts(body);
                self.loops -= 1;
                self.close();
                code::Stmt::ForRange(slot, f, t, st, body, line)
            }
            StmtKind::When { subject, arms, otherwise } => self.when(subject, arms, otherwise, line),
            StmtKind::Return(value) => {
                if !self.in_function {
                    return None;
                }
                match (value, self.returns.clone()) {
                    (None, Type::Unit) => code::Stmt::Return(None),
                    (None, want) => {
                        self.problem(line, 1, format!("this function returns `{}`: say what after `return`", self.say(&want)));
                        code::Stmt::Return(None)
                    }
                    (Some(v), Type::Unit) => {
                        self.at(v, String::from("this function doesn't say it returns anything (`returns ...` on its first line)"));
                        code::Stmt::Return(None)
                    }
                    (Some(v), want) => code::Stmt::Return(Some(self.need(v, &want, "what's returned"))),
                }
            }
            StmtKind::Leave | StmtKind::Skip => {
                if self.loops == 0 {
                    self.problem(line, 1, String::from("`leave` and `skip` only mean something inside a loop"));
                }
                if matches!(s.kind, StmtKind::Leave) { code::Stmt::Leave } else { code::Stmt::Skip }
            }
            StmtKind::Show(e) => {
                let (c, t) = self.expr(e, None);
                self.settled(e, &t);
                if t == Type::Unit {
                    self.at(e, String::from("this gives nothing back, so there's nothing to show"));
                }
                code::Stmt::Show(c)
            }
            StmtKind::Fail(e) => {
                if !self.can_fail {
                    self.problem(line, 1, String::from("only a function that says `can fail` on its first line may `fail`"));
                }
                code::Stmt::Fail(self.need(e, &Type::Text, "`fail` (the reason, in words)"))
            }
            StmtKind::Call(e) => code::Stmt::Expr(self.expr(e, None).0),
            StmtKind::Try { call, body } => {
                let mut inner = call;
                while let ExprKind::Paren(i) | ExprKind::Noted { value: i, .. } = &inner.kind {
                    inner = i;
                }
                let fails = matches!(&inner.kind, ExprKind::Call { name, .. } if self.sigs.iter().any(|s| s.name == *name && s.can_fail));
                if !fails {
                    self.at(call, String::from("`try` goes before a call of a function that says `can fail`; nothing here can fail"));
                }
                self.tried = fails;
                let (c, _) = self.expr(call, None);
                self.tried = false;
                // What's under it can use `problem`: the reason, in words.
                self.open();
                let slot = self.declare_problem();
                let body = self.stmts(body);
                self.close();
                code::Stmt::Try(c, slot, body)
            }
            StmtKind::Together(body) => self.together(body, line),
            // What's on the screen (the reader only finds these in a window's description).
            StmtKind::Column(body) => code::Stmt::Column(self.block(body)),
            StmtKind::Row(body) => code::Stmt::Row(self.block(body)),
            StmtKind::Label(words) => code::Stmt::Label(self.need(words, &Type::Text, "a label")),
            StmtKind::Button { label, does } => {
                let words = self.need(label, &Type::Text, "a button");
                // What it does is ordinary code, which may change the state; what the
                // description has named so far it can look at.
                let (was, floor, loops) = (self.within, self.floor, self.loops);
                self.within = In::Button;
                self.floor = self.slots;
                self.loops = 0;
                let body = self.block(does);
                self.does.push(body);
                let made = code::Stmt::Button(words, self.does.len() as u32 - 1, self.floor);
                self.within = was;
                self.floor = floor;
                self.loops = loops;
                made
            }
            StmtKind::Field { label, into, lines } => {
                let words = self.need(label, &Type::Text, "a field");
                let tall = match lines {
                    Some((n, _)) if !(2..=40).contains(n) => {
                        self.problem(line, 1, format!("a field of {} lines is asked for (it can have from 2 to 40; without `lines` it has one)", n));
                        2
                    }
                    Some((n, _)) => *n as u32,
                    None => 1,
                };
                code::Stmt::Field(words, self.into(into, Type::Text, "field")?, tall)
            }
            StmtKind::Slider { label, low, high, into } => {
                let words = self.need(label, &Type::Text, "a slider");
                let (least, most) = (self.as_number(low, "the least a slider can be"), self.as_number(high, "the most a slider can be"));
                // What follows it: one of the state's numbers, or whole numbers (where it
                // then stops only at whole numbers).
                let found = match &into.kind {
                    ExprKind::Name(n) => self.locals.iter().find(|l| l.name == *n && l.kind == Kind::State).map(|l| (l.slot, l.ty.clone())),
                    _ => None,
                };
                let (slot, whole) = match found {
                    Some((slot, Type::Number)) => (slot, false),
                    Some((slot, Type::Whole)) => (slot, true),
                    Some((_, t)) => {
                        self.at(into, format!("a `slider` keeps a `number` or a `whole`, and this is `{}`", self.say(&t)));
                        return None;
                    }
                    None => {
                        self.at(into, String::from("where a `slider` is put goes into one of the names in the app's `state` (there, `speed: number = 5`)"));
                        return None;
                    }
                };
                code::Stmt::Slider(words, least, most, slot, whole)
            }
            StmtKind::Tick { label, into } => {
                let words = self.need(label, &Type::Text, "a tick");
                code::Stmt::Tick(words, self.into(into, Type::Truth, "tick")?)
            }
            StmtKind::Space => code::Stmt::Space,
            StmtKind::Every { seconds, does } => {
                // (Every so many seconds: a whole number will do.)
                let (e, t) = self.expr(seconds, None);
                let every = match t {
                    Type::Number | Type::Wrong => e,
                    Type::Whole => code::Expr::Builtin(code::Builtin::WholeToNumber, vec![code::Arg::Value(e)], line),
                    other => {
                        self.at(seconds, format!("`every` wants how many seconds (a number), and this is `{}`", self.say(&other)));
                        e
                    }
                };
                let (does, floor) = self.does(does, &[], line);
                code::Stmt::Every(every, does, floor)
            }
            StmtKind::Pick { items, into } => {
                let words = self.need(items, &Type::List(Counted::new(Type::Text)), "what's picked from");
                code::Stmt::Pick(words, self.into(into, Type::Whole, "pick")?)
            }
            StmtKind::Typed { key, does } => {
                if core::mem::replace(&mut self.typed_seen, true) {
                    self.problem(line, 1, String::from("a window says what a key does once (`typed key does`, with a `when key` inside for the keys it listens for)"));
                }
                let (does, floor) = self.does(does, &[(key.as_str(), Type::Text)], line);
                code::Stmt::Typed(does, floor, self.pressed_at)
            }
            StmtKind::Closing { does } => {
                if self.in_other || self.in_dialog {
                    self.problem(line, 1, String::from("what closing the app's window does belongs in its first window, and not in a dialog"));
                } else if core::mem::replace(&mut self.closing_seen, true) {
                    self.problem(line, 1, String::from("a window says what closing it does once (`closing does`)"));
                }
                let (does, floor) = self.does(does, &[], line);
                code::Stmt::Closing(does, floor)
            }
            StmtKind::Opened { place, does } => {
                if self.in_other || self.in_dialog {
                    self.problem(line, 1, String::from("what opening the app at one of its things does belongs in its first window, and not in a dialog"));
                } else if core::mem::replace(&mut self.opened_seen, true) {
                    self.problem(line, 1, String::from("a window says what opening the app at one of its things does once (`opened place does`)"));
                }
                let (does, floor) = self.does(does, &[(place.as_str(), Type::Whole)], line);
                code::Stmt::Opened(does, floor, self.pressed_at)
            }
            StmtKind::Canvas { wide, tall, fills, draws, pressed, dragged, released, scrolled } => {
                if *fills {
                    if self.in_other || self.in_dialog {
                        self.problem(line, 1, String::from("a canvas that fills its window belongs in an app's first window, and not in a dialog (elsewhere a canvas says how big it is: `canvas 300 by 200`)"));
                    } else if core::mem::replace(&mut self.fills_seen, true) {
                        self.problem(line, 1, String::from("a window has room for one canvas that fills it (the others say how big they are: `canvas 300 by 200`)"));
                    }
                } else if !(16..=2000).contains(&wide.0) || !(16..=2000).contains(&tall.0) {
                    self.problem(line, 1, format!("a canvas {} by {} is asked for (it can be from 16 by 16 to 2,000 by 2,000 dots)", wide.0, tall.0));
                }
                if !self.uses_kit("graphics") {
                    self.problem(line, 1, String::from("a canvas is drawn with the `graphics` sub-language's words: `use graphics` at the top of the program brings them in"));
                }
                // What draws it is part of describing the window: it changes nothing.
                let loops = core::mem::replace(&mut self.loops, 0);
                let drawn = self.block(draws);
                self.loops = loops;
                let mut held = [None, None, None, None];
                for (k, p) in [pressed, dragged, released, scrolled].into_iter().enumerate() {
                    held[k] = p.as_ref().map(|p| {
                        let mut names = alloc::vec![(p.x.as_str(), Type::Number), (p.y.as_str(), Type::Number)];
                        if let Some(steps) = &p.steps {
                            names.push((steps.as_str(), Type::Whole));
                        }
                        let (does, floor) = self.does(&p.does, &names, p.line);
                        (does, floor, self.pressed_at)
                    });
                }
                // (Nothing by nothing: one that fills.)
                let (wide, tall) = if *fills { (0, 0) } else { (wide.0.clamp(16, 2000) as u32, tall.0.clamp(16, 2000) as u32) };
                code::Stmt::Canvas(wide, tall, drawn, held)
            }
            StmtKind::Dialog { title, body } => {
                let words = self.need(title, &Type::Text, "a dialog's title");
                if core::mem::replace(&mut self.in_dialog, true) {
                    self.problem(line, 1, String::from("a dialog can't have another dialog in it"));
                }
                let inside = self.block(body);
                self.in_dialog = false;
                code::Stmt::Dialog(words, inside)
            }
            StmtKind::Menu { title, body } => {
                let name = self.need(title, &Type::Text, "a menu's name");
                let mut items = Vec::new();
                for s in &body.stmts {
                    match &s.kind {
                        StmtKind::Item { label, does } => {
                            let words = self.need(label, &Type::Text, "a menu's item");
                            let (does, floor) = self.does(does, &[], line);
                            items.push((s.line, words, does, floor));
                        }
                        _ => self.problem(s.line, 1, String::from("a menu holds items and nothing else: `item \"Words\" does`, the lines of what it does, `end`")),
                    }
                }
                if items.is_empty() {
                    self.problem(line, 1, String::from("a menu needs at least one item: `item \"Words\" does`, the lines of what it does, `end`"));
                }
                code::Stmt::Menu(name, items)
            }
            StmtKind::Item { .. } => {
                self.problem(line, 1, String::from("an `item` belongs in a menu: `menu \"Name\"`, its items, `end`"));
                return None;
            }
        })
    }

    fn lock(&mut self, root: &str, on: bool) -> bool {
        match self.locals.iter_mut().find(|l| l.name == root) {
            Some(l) => core::mem::replace(&mut l.locked, on),
            None => false,
        }
    }

    fn when(&mut self, subject: &ast::Expr, arms: &[ast::Arm], otherwise: &Option<ast::Block>, line: u32) -> code::Stmt {
        let (s, t) = self.expr(subject, None);
        let mut out = Vec::new();
        // Which cases (or true and false) are dealt with.
        let mut covered: Vec<u32> = Vec::new();
        let mut wholes: Vec<i64> = Vec::new();
        let mut texts: Vec<&str> = Vec::new();
        for arm in arms {
            let mut patterns = Vec::new();
            self.open();
            for p in &arm.patterns {
                let pattern = match (p, &t) {
                    (ast::Pattern::Case { name, bindings, line }, Type::Choice(c)) => {
                        let Some(k) = self.choices[*c].cases.iter().position(|x| x.name == *name) else {
                            self.problem(*line, 1, format!("`{}` isn't one of `{}`'s cases", name, self.choices[*c].name));
                            continue;
                        };
                        if covered.contains(&(k as u32)) {
                            self.problem(*line, 1, format!("`{}` is already dealt with above", name));
                        }
                        covered.push(k as u32);
                        let fields = self.choices[*c].cases[k].fields.clone();
                        let mut slots = Vec::new();
                        if !bindings.is_empty() {
                            if arm.patterns.len() > 1 {
                                self.problem(*line, 1, String::from("several cases on one line can't name what they hold: give each its own `is`"));
                            }
                            if bindings.len() != fields.len() {
                                self.problem(*line, 1, format!("`{}` holds {}, but {}", name, things(fields.len()), given(bindings.len(), "name")));
                            }
                            for (b, f) in bindings.iter().zip(&fields) {
                                slots.push(self.declare(b, f.1.clone(), Kind::Held, *line));
                            }
                        }
                        code::Pattern::Case(k as u32, slots)
                    }
                    (ast::Pattern::Whole(v, _), Type::Whole) => {
                        if wholes.contains(v) {
                            self.problem(arm.line, 1, format!("`{}` is already dealt with above", v));
                        }
                        wholes.push(*v);
                        code::Pattern::Whole(*v)
                    }
                    (ast::Pattern::Text(v), Type::Text) => {
                        if texts.contains(&v.as_str()) {
                            self.problem(arm.line, 1, format!("\"{}\" is already dealt with above", v));
                        }
                        texts.push(v.as_str());
                        code::Pattern::Text(Box::from(v.as_str()))
                    }
                    (ast::Pattern::Truth(v), Type::Truth) => {
                        if covered.contains(&(*v as u32)) {
                            self.problem(arm.line, 1, format!("`{}` is already dealt with above", v));
                        }
                        covered.push(*v as u32);
                        code::Pattern::Truth(*v)
                    }
                    (_, Type::Wrong) => continue,
                    _ => {
                        self.problem(arm.line, 1, format!("this can't match a `{}`", self.say(&t)));
                        continue;
                    }
                };
                patterns.push(pattern);
            }
            let body = self.stmts(&arm.body);
            self.close();
            out.push((patterns, body));
        }
        let otherwise = otherwise.as_ref().map(|b| self.block(b));
        if otherwise.is_none() {
            match &t {
                Type::Choice(c) => {
                    let missing: Vec<String> = self.choices[*c].cases.iter().enumerate().filter(|(k, _)| !covered.contains(&(*k as u32))).map(|(_, x)| format!("`{}`", x.name)).collect();
                    if !missing.is_empty() {
                        self.problem(line, 1, format!("this `when` doesn't deal with {} (add {}, or an `else`)", missing.join(", "), if missing.len() == 1 { "it" } else { "them" }));
                    }
                }
                Type::Truth if covered.contains(&0) && covered.contains(&1) => {}
                Type::Whole | Type::Text | Type::Truth => self.problem(line, 1, String::from("this `when` needs an `else` for everything not listed")),
                Type::Wrong => {}
                other => self.problem(line, 1, format!("`when` looks at a choice, a whole number, a text or a truth, not at `{}`", self.say(other))),
            }
        }
        code::Stmt::When(s, out, otherwise)
    }

    // ---- places -----------------------------------------------------------------------------

    /// Something that can be changed: where it is, its type, and the variable it's in.
    /// `entry`: a table's entry may be the last step (to put something in).
    fn place(&mut self, e: &ast::Expr, entry: bool) -> Option<(Place, Type, String)> {
        match &e.kind {
            ExprKind::Paren(inner) | ExprKind::Noted { value: inner, .. } => self.place(inner, entry),
            ExprKind::Name(n) => {
                let Some(l) = self.locals.iter().rev().find(|l| l.name == *n) else {
                    let what = if self.constants.iter().any(|c| c.0 == *n) {
                        format!("`{}` was made with `let` and stays as it is", n)
                    } else if self.within == In::Code && self.state_names.iter().any(|s| s == n) {
                        format!("`{}` is part of the app's state, which a function doesn't see: have it handed over to be changed (a `change` parameter)", n)
                    } else {
                        format!("there's no `{}` here to change", n)
                    };
                    self.at(e, what);
                    return None;
                };
                let (slot, ty, kind, locked) = (l.slot, l.ty.clone(), l.kind, l.locked);
                if locked {
                    self.at(e, format!("`{}` is being gone through by a `for each change` loop, and can't be touched inside it", n));
                }
                // (In what a button does: what the window's description named is there to
                // look at, as it was when the button was put on the screen.)
                if self.within == In::Button && kind != Kind::State && slot < self.floor {
                    self.at(e, format!("`{}` belongs to the window's description, and a button can't change it (it can change what's in the `state`)", n));
                    return Some((Place::Local(slot), ty, n.clone()));
                }
                match kind {
                    Kind::State if self.within == In::Button => {}
                    Kind::State => self.at(e, format!("the window's description only shows `{}`: what changes it goes in a button's `does`", n)),
                    Kind::Var | Kind::ChangeParam | Kind::ChangeItem => {}
                    Kind::Let => self.at(e, format!("`{}` was made with `let` and stays as it is (make it with `var` to change it)", n)),
                    Kind::Param => self.at(e, format!("`{}` was handed to this function to look at; to change the caller's, mark the parameter `change`", n)),
                    Kind::Item => self.at(e, format!("`{}` is a copy of the item it stands for, and changing it would change nothing (`for each change {} in ...` changes the items in place)", n, n)),
                    Kind::Count => self.at(e, format!("`{}` counts the loop's rounds and can't be set (a `while` loop can step as it likes)", n)),
                    Kind::Held => self.at(e, format!("`{}` is a copy of what was found, and changing it would change nothing: change the thing itself", n)),
                }
                Some((Place::Local(slot), ty, n.clone()))
            }
            ExprKind::Field(inner, field) => {
                let (p, t, root) = self.place(inner, false)?;
                match &t {
                    Type::Record(r) => match self.records[*r].fields.iter().position(|f| f.0 == *field) {
                        Some(k) => Some((Place::Field(Box::new(p), k as u32), self.records[*r].fields[k].1.clone(), root)),
                        None => {
                            self.at(e, format!("`{}` has no field called `{}`", self.records[*r].name, field));
                            None
                        }
                    },
                    Type::Wrong => None,
                    Type::Maybe(_) => {
                        self.at(e, String::from("this might be nothing: take it out with `if have`, change it, and put it back"));
                        None
                    }
                    other => {
                        self.at(e, format!("only a record has fields, and this is `{}`", self.say(other)));
                        None
                    }
                }
            }
            ExprKind::Index(inner, index) => {
                let (p, t, root) = self.place(inner, false)?;
                match &t {
                    Type::List(item) => {
                        let i = self.need(index, &Type::Whole, "an item's number");
                        Some((Place::Item(Box::new(p), Box::new(i), e.line), read_as(item), root))
                    }
                    Type::Table(k, v) if entry => {
                        let key = self.need(index, k, "the key");
                        Some((Place::Entry(Box::new(p), Box::new(key)), (**v).clone(), root))
                    }
                    Type::Table(..) => {
                        self.at(e, String::from("a table's entry can't be changed in place: take it out, change it, and put it back"));
                        None
                    }
                    Type::Wrong => None,
                    other => {
                        self.at(e, format!("only lists and tables have `[...]`, and this is `{}`", self.say(other)));
                        None
                    }
                }
            }
            _ => {
                self.at(e, String::from("this isn't something that can be changed"));
                None
            }
        }
    }

    // ---- expressions ------------------------------------------------------------------------

    /// `e`, which must fit `want`; `what` names the place, for the message.
    fn need(&mut self, e: &ast::Expr, want: &Type, what: &str) -> code::Expr {
        let (c, t) = self.expr(e, Some(want));
        self.fit(e, c, t, want, what)
    }

    /// `e`, already checked (it came to `c`, of type `t`), made to fit `want`, or reported.
    fn fit(&mut self, e: &ast::Expr, mut c: code::Expr, mut t: Type, want: &Type, what: &str) -> code::Expr {
        // A whole number where a number is wanted becomes one (never the other way round).
        let number_wanted = match want {
            Type::Number => true,
            Type::Maybe(inner) => **inner == Type::Number,
            _ => false,
        };
        if t == Type::Whole && number_wanted {
            (c, t) = (widen(c, e.line), Type::Number);
        }
        // `[]` where a list of bytes is wanted is made one; a list of bytes where a list of
        // whole numbers is wanted becomes one (copied); never the other way round.
        let list_of = |w: &Type, of: &Type| match w {
            Type::List(i) => **i == *of,
            Type::Maybe(m) => matches!(&**m, Type::List(i) if **i == *of),
            _ => false,
        };
        // (And the same for lists of 16- and 32-bit numbers.)
        for (sz, _, make, ..) in &SIZED {
            if t == Type::EmptyList && list_of(want, sz) {
                (c, t) = (code::Expr::Builtin(*make, vec![Arg::Value(c)], e.line), Type::List(Counted::new(sz.clone())));
            }
            if list_of(&t, sz) && list_of(want, &Type::Whole) {
                (c, t) = (code::Expr::Builtin(Builtin::FromBytes, vec![Arg::Value(c)], e.line), Type::List(Counted::new(Type::Whole)));
            }
        }
        if !Self::fits(&t, want) {
            let made = match (&t, want) {
                (Type::List(a), Type::List(b)) if **a == Type::Whole => sized(b).map(|s| format!(" (`{}(...)` makes a list of whole numbers a list of {}s, each from {} to {})", s.1, self.say(b), s.4, s.5)),
                _ => None,
            };
            let hint = match (&t, want) {
                _ if made.is_some() => made.as_deref().unwrap_or(""),
                (Type::Number, Type::Whole) => " (`round(...)`, `floor(...)` or `ceiling(...)` turn a number into a whole number)",
                (Type::Maybe(inner), w) if **inner == *w => " (it might be nothing: look with `if have`, or give a fallback with `or else`)",
                (_, Type::Text) => " (`text(...)` turns it into text, or put it in a text as `{...}`)",
                _ => "",
            };
            self.at(e, format!("{} needs `{}`, but this is `{}`{}", what, self.say(want), self.say(&t), hint));
        }
        c
    }

    /// `e` for a new name: with the type asked for, or one that's plain from `e` itself.
    fn value(&mut self, e: &ast::Expr, want: Option<&Type>, what: &str) -> (code::Expr, Type) {
        match want {
            Some(w) => (self.need(e, w, what), w.clone()),
            None => {
                let (c, t) = self.expr(e, None);
                self.settled(e, &t);
                if t == Type::Unit {
                    self.at(e, String::from("this gives nothing back, so there's nothing to name"));
                    return (c, Type::Wrong);
                }
                (c, t)
            }
        }
    }

    /// A type that isn't plain yet (`nothing`, `[]`) needs saying.
    fn settled(&mut self, e: &ast::Expr, t: &Type) {
        match t {
            Type::NothingYet => self.at(e, String::from("say what this might be: for instance `var x: maybe whole = nothing`")),
            Type::EmptyList => self.at(e, String::from("say what this is a list of: for instance `var x: list of whole = []`")),
            Type::EmptyTable => self.at(e, String::from("say what this is a table of: for instance `var x: table of text to whole = [:]`")),
            _ => {}
        }
    }

    /// Two sides of a sign: a whole number on one side becomes a number if the other side
    /// is one.
    fn pair(&mut self, l: &ast::Expr, r: &ast::Expr, hint: Option<&Type>) -> (code::Expr, Type, code::Expr, Type) {
        let (mut cl, mut tl) = self.expr(l, hint);
        let (mut cr, mut tr) = self.expr(r, Some(&tl));
        match (&tl, &tr) {
            (Type::Whole, Type::Number) => (cl, tl) = (widen(cl, l.line), Type::Number),
            (Type::Number, Type::Whole) => (cr, tr) = (widen(cr, r.line), Type::Number),
            _ => {}
        }
        (cl, tl, cr, tr)
    }

    fn expr(&mut self, e: &ast::Expr, want: Option<&Type>) -> (code::Expr, Type) {
        let got = self.expr_of(e, want);
        // (A part that stands alone has no heap under it, for anything else to be kept in.)
        if self.alone && !matches!(got.1, Type::Whole | Type::Truth | Type::Unit | Type::Wrong) {
            let said = self.say(&got.1);
            return self.wrong(e, format!("a part that stands alone has nothing but whole numbers and truths, and this is {}", said));
        }
        got
    }

    fn expr_of(&mut self, e: &ast::Expr, want: Option<&Type>) -> (code::Expr, Type) {
        // What's wanted, looked through a `maybe` (a value fits where a maybe is wanted).
        let inner_want = match want {
            Some(Type::Maybe(inner)) => Some(&**inner),
            other => other,
        };
        match &e.kind {
            ExprKind::Whole(v, _) => match inner_want {
                Some(Type::Number) => (code::Expr::Number(*v as f64), Type::Number),
                _ => (code::Expr::Whole(*v), Type::Whole),
            },
            ExprKind::Number(v, _) => (code::Expr::Number(*v), Type::Number),
            ExprKind::Truth(b) => (code::Expr::Truth(*b), Type::Truth),
            ExprKind::Nothing => match want {
                Some(t @ Type::Maybe(_)) => (code::Expr::Nothing, t.clone()),
                _ => (code::Expr::Nothing, Type::NothingYet),
            },
            ExprKind::Text(pieces) => {
                let mut out = Vec::new();
                for p in pieces {
                    match p {
                        ast::TextPiece::Lit(s) => out.push(code::TextPiece::Lit(Box::from(s.as_str()))),
                        ast::TextPiece::Code(inner) => {
                            let (c, t) = self.expr(inner, None);
                            if t == Type::Unit {
                                self.at(inner, String::from("this gives nothing back, so there's nothing to put in the text"));
                            }
                            out.push(code::TextPiece::Code(c));
                        }
                    }
                }
                match out.as_slice() {
                    [code::TextPiece::Lit(s)] => (code::Expr::Text(Counted::new(String::from(&**s))), Type::Text),
                    _ => (code::Expr::Pieces(out), Type::Text),
                }
            }
            ExprKind::Paren(inner) | ExprKind::Noted { value: inner, .. } => self.expr(inner, want),
            ExprKind::Name(n) => self.name(e, n),
            ExprKind::Call { name, args } => self.call(e, name, args, want),
            ExprKind::Construct { ty, fields } => self.construct(e, ty, fields),
            ExprKind::Field(inner, field) => {
                let (c, t) = self.expr(inner, None);
                match &t {
                    Type::Record(r) => match self.records[*r].fields.iter().position(|f| f.0 == *field) {
                        Some(k) => (code::Expr::Field(Box::new(c), k as u32), self.records[*r].fields[k].1.clone()),
                        None => self.wrong(e, format!("`{}` has no field called `{}`", self.records[*r].name, field)),
                    },
                    Type::Wrong => (code::Expr::Nothing, Type::Wrong),
                    Type::Maybe(_) => self.wrong(e, format!("this might be nothing: look with `if have` before asking for its `{}`", field)),
                    other => self.wrong(e, format!("only a record has fields, and this is `{}`", self.say(other))),
                }
            }
            ExprKind::Index(inner, index) => {
                let (c, t) = self.expr(inner, None);
                match &t {
                    Type::List(item) => {
                        let i = self.need(index, &Type::Whole, "an item's number");
                        (code::Expr::Item(Box::new(c), Box::new(i), e.line), read_as(item))
                    }
                    Type::Table(k, v) => {
                        let key = self.need(index, k, "the key");
                        (code::Expr::Entry(Box::new(c), Box::new(key)), Type::Maybe(v.clone()))
                    }
                    Type::Wrong => (code::Expr::Nothing, Type::Wrong),
                    Type::Text => self.wrong(e, String::from("to take letters out of a text use `part(text, from, to)`")),
                    Type::Maybe(_) => self.wrong(e, String::from("this might be nothing: look with `if have` first")),
                    other => self.wrong(e, format!("only lists and tables have `[...]`, and this is `{}`", self.say(other))),
                }
            }
            ExprKind::List(items) => {
                let item_want = match inner_want {
                    Some(Type::List(t)) => Some((**t).clone()),
                    _ => None,
                };
                if items.is_empty() {
                    return match item_want {
                        Some(t) if sized(&t).is_some() => (code::Expr::Builtin(sized(&t).unwrap().2, vec![Arg::Value(code::Expr::List(Vec::new()))], e.line), Type::List(Counted::new(t))),
                        Some(t) => (code::Expr::List(Vec::new()), Type::List(Counted::new(t))),
                        None => (code::Expr::List(Vec::new()), Type::EmptyList),
                    };
                }
                // Each item with the type asked for; or, if none was, with the first item's
                // (whole numbers among numbers are numbers).
                let mut found: Vec<(code::Expr, Type)> = Vec::new();
                for i in items {
                    let hint = item_want.clone().or_else(|| found.first().map(|f| f.1.clone()));
                    found.push(self.expr(i, hint.as_ref()));
                }
                let item_ty = item_want.unwrap_or_else(|| {
                    self.settled(&items[0], &found[0].1);
                    let numbers = found.iter().all(|f| matches!(f.1, Type::Whole | Type::Number)) && found.iter().any(|f| f.1 == Type::Number);
                    if numbers { Type::Number } else { found[0].1.clone() }
                });
                let out: Vec<code::Expr> = items.iter().zip(found).map(|(i, (c, t))| self.fit(i, c, t, &item_ty, "an item of this list")).collect();
                // (A list of bytes: made as whole numbers, then as bytes, each checked; one
                // written out that isn't a byte is said now. Likewise 16- and 32-bit numbers.)
                if let Some(&(_, _, make, said, least, most)) = sized(&item_ty) {
                    for (i, c) in items.iter().zip(&out) {
                        let written = match c {
                            code::Expr::Whole(v) => Some(*v),
                            code::Expr::Neg(inner, ..) => match &**inner {
                                code::Expr::Whole(v) => Some(v.wrapping_neg()),
                                _ => None,
                            },
                            _ => None,
                        };
                        if let Some(v) = written.filter(|v| !(least..=most).contains(v)) {
                            self.at(i, format!("{}, and this is {}", said, v));
                        }
                    }
                    return (code::Expr::Builtin(make, vec![Arg::Value(code::Expr::List(out))], e.line), Type::List(Counted::new(item_ty)));
                }
                (code::Expr::List(out), Type::List(Counted::new(item_ty)))
            }
            ExprKind::Table(pairs) => {
                let (mut kt, mut vt) = match inner_want {
                    Some(Type::Table(k, v)) => (Some((**k).clone()), Some((**v).clone())),
                    _ => (None, None),
                };
                if pairs.is_empty() {
                    return match (kt, vt) {
                        (Some(k), Some(v)) => (code::Expr::Table(Vec::new()), Type::Table(Counted::new(k), Counted::new(v))),
                        _ => (code::Expr::Table(Vec::new()), Type::EmptyTable),
                    };
                }
                let mut out = Vec::new();
                for (k, v) in pairs {
                    let ck = match &kt {
                        Some(t) => self.need(k, &t.clone(), "a key of this table"),
                        None => {
                            let (c, t) = self.expr(k, None);
                            if !matches!(t, Type::Whole | Type::Text | Type::Wrong) {
                                self.at(k, format!("a table's keys are `whole` or `text`, not `{}`", self.say(&t)));
                            }
                            kt = Some(t);
                            c
                        }
                    };
                    let cv = match &vt {
                        Some(t) => self.need(v, &t.clone(), "a value of this table"),
                        None => {
                            let (c, t) = self.expr(v, None);
                            self.settled(v, &t);
                            vt = Some(t);
                            c
                        }
                    };
                    out.push((ck, cv));
                }
                (code::Expr::Table(out), Type::Table(Counted::new(kt.unwrap_or(Type::Wrong)), Counted::new(vt.unwrap_or(Type::Wrong))))
            }
            ExprKind::Unary(UnOp::Neg, inner) => {
                let (c, t) = self.expr(inner, inner_want);
                match t {
                    Type::Whole => (code::Expr::Neg(Box::new(c), false, e.line), Type::Whole),
                    Type::Number => (code::Expr::Neg(Box::new(c), true, e.line), Type::Number),
                    Type::Wrong => (c, Type::Wrong),
                    other => self.wrong(e, format!("`-` needs a whole number or a number, but this is `{}`", self.say(&other))),
                }
            }
            ExprKind::Unary(UnOp::Not, inner) => {
                let c = self.need(inner, &Type::Truth, "`not`");
                (code::Expr::Not(Box::new(c)), Type::Truth)
            }
            ExprKind::Binary(op, l, r) => self.binary(e, *op, l, r, inner_want),
            ExprKind::OrElse(l, r) => {
                // (What's wanted of the whole is wanted of the left side, as a maybe: it's
                // what tells `kept(...)` what it's to give.)
                let hint = match (want, &l.kind) {
                    (_, ExprKind::Nothing) | (None, _) => None,
                    (Some(w @ Type::Maybe(_)), _) => Some(w.clone()),
                    (Some(w), _) => Some(Type::Maybe(Counted::new(w.clone()))),
                };
                let (cl, tl) = self.expr(l, hint.as_ref());
                match tl {
                    Type::Maybe(inner) => {
                        let cr = self.need(r, &inner, "the fallback");
                        (code::Expr::OrElse(Box::new(cl), Box::new(cr)), (*inner).clone())
                    }
                    Type::Wrong => {
                        self.expr(r, None);
                        (code::Expr::Nothing, Type::Wrong)
                    }
                    other => {
                        self.expr(r, None);
                        if other == Type::NothingYet {
                            self.wrong(l, String::from("this is always nothing, so `or else` would always give the fallback: write the fallback alone"))
                        } else {
                            self.wrong(l, format!("`or else` gives a fallback for something that might be nothing, but this always has a value (`{}`)", self.say(&other)))
                        }
                    }
                }
            }
            ExprKind::Try(inner, fallback) => self.try_(e, inner, fallback, want),
            ExprKind::From { name, over, filter, sort, select } => self.query(e, name, over, filter.as_deref(), sort.as_deref(), select.as_deref()),
        }
    }

    /// A question asked of a list: `from x in list where ... sort by ... select ...`.
    fn query(&mut self, e: &ast::Expr, name: &str, over: &ast::Expr, filter: Option<&ast::Expr>, sort: Option<&ast::Expr>, select: Option<&ast::Expr>) -> (code::Expr, Type) {
        let (o, t) = self.expr(over, None);
        let item = match &t {
            Type::List(item) => read_as(item),
            Type::Wrong => Type::Wrong,
            Type::EmptyList => {
                self.at(over, String::from("this list is always empty, so there's nothing to ask of it"));
                Type::Wrong
            }
            Type::Table(..) => {
                self.at(over, String::from("`from` goes through a list, and this is a table: `keys(...)` and `values(...)` are lists of what's in it"));
                Type::Wrong
            }
            other => {
                self.at(over, format!("`from` goes through a list, and this is `{}`", self.say(other)));
                Type::Wrong
            }
        };
        // (Each item needs a place while it's looked at: a function's frame has them.)
        if !self.in_function {
            return self.wrong(e, String::from("a `let` outside the functions can't ask a question of a list: that's done inside a function"));
        }
        self.open();
        let slot = self.declare(name, item.clone(), Kind::Item, e.line);
        let filter = filter.map(|f| self.need(f, &Type::Truth, "`where`"));
        let sort = sort.map(|s| {
            let (c, t) = self.expr(s, None);
            if !matches!(t, Type::Whole | Type::Number | Type::Text | Type::Wrong) {
                self.at(s, format!("things are put in order by a whole number, a number or a text, and this is `{}`", self.say(&t)));
            }
            c
        });
        let mut gives = item;
        let select = select.map(|s| {
            let (c, t) = self.expr(s, None);
            self.settled(s, &t);
            if t == Type::Unit {
                self.at(s, String::from("this gives nothing back, so there's nothing to select"));
            }
            gives = t;
            c
        });
        self.close();
        let made = code::Expr::From(Box::new(code::Query { slot, over: o, filter, sort, select, line: e.line }));
        (made, if gives == Type::Wrong { Type::Wrong } else { Type::List(Counted::new(gives)) })
    }

    fn name(&mut self, e: &ast::Expr, n: &str) -> (code::Expr, Type) {
        if let Some(l) = self.locals.iter().rev().find(|l| l.name == n) {
            let (slot, ty, locked) = (l.slot, l.ty.clone(), l.locked);
            if locked {
                self.at(e, format!("`{}` is being gone through by a `for each change` loop, and can't be used inside it", n));
            }
            return (code::Expr::Local(slot), ty);
        }
        if let Some(k) = self.constants.iter().position(|c| c.0 == n) {
            if k >= self.ready && !self.in_function {
                return self.wrong(e, format!("`{}` isn't worked out yet here: it comes further down", n));
            }
            let (_, ty, value) = &self.constants[k];
            return (value.clone().unwrap_or(code::Expr::Constant(k as u32)), ty.clone());
        }
        if let Some((c, k)) = self.case(n) {
            if !self.choices[c].cases[k].fields.is_empty() {
                return self.wrong(e, format!("the case `{}` holds something: write `{}(...)`", n, n));
            }
            return (code::Expr::Case(c as u32, k as u32, Vec::new()), Type::Choice(c));
        }
        // (One of the state's names, in a function: only the window and its buttons see those.)
        if self.within == In::Code && self.state_names.iter().any(|s| s == n) {
            return self.wrong(e, format!("`{}` is part of the app's state, which a function doesn't see: hand it over when the function is called (`change` it, to have it changed)", n));
        }
        if n == "pi" {
            return (code::Expr::Number(core::f64::consts::PI), Type::Number);
        }
        // A sub-language's value (a colour's name).
        if let Some(v) = self.kit_word(n, false, true).and_then(|k| k.values.iter().find(|v| v.0 == n)) {
            return (code::Expr::Colour(v.1), Type::Colour);
        }
        if self.sigs.iter().any(|s| s.name == n) || BUILTINS.contains(&n) || self.kit_word(n, true, false).is_some() {
            return self.wrong(e, format!("`{}` is a function: to use it write `{}(...)`", n, n));
        }
        // (One of a sub-language's words, without its `use` line.)
        if let Some(k) = kit::owner(n) {
            return self.wrong(e, format!("there's no `{}` here (it's one of the `{}` sub-language's words: `use {}` at the top of the program brings them in)", n, k.name, k.name));
        }
        if self.starting.iter().any(|s| s == n) {
            return self.wrong(e, format!("`{}` is what another line under this `together` gives back: it's there once they're all done, after the `end`", n));
        }
        self.wrong(e, format!("there's no `{}` here", n))
    }

    fn construct(&mut self, e: &ast::Expr, ty: &str, fields: &[(String, ast::Expr)]) -> (code::Expr, Type) {
        let Some(r) = self.records.iter().position(|x| x.name == ty) else {
            let what = if self.choices.iter().any(|c| c.name == ty) { format!("`{}` is a choice: make one by writing one of its cases", ty) } else { format!("there's no record called `{}`", ty) };
            for f in fields {
                self.expr(&f.1, None);
            }
            return self.wrong(e, what);
        };
        let info = self.records[r].fields.clone();
        let mut out: Vec<Option<code::Expr>> = vec![None; info.len()];
        for (name, value) in fields {
            match info.iter().position(|f| f.0 == *name) {
                Some(k) if out[k].is_some() => self.at(value, format!("`{}` is given twice", name)),
                Some(k) => out[k] = Some(self.need(value, &info[k].1, &format!("`{}`", name))),
                None => {
                    self.expr(value, None);
                    self.at(value, format!("`{}` has no field called `{}`", ty, name));
                }
            }
        }
        let mut values = Vec::new();
        for (k, v) in out.into_iter().enumerate() {
            match v.or_else(|| self.defaults[r].get(k).cloned().flatten()) {
                Some(v) => values.push(v),
                None => {
                    // (A record's own first values are worked out after the `let`s: one
                    // made inside a `let` can't lean on them.)
                    self.at(e, format!("a `{}` needs its `{}`", ty, info[k].0));
                    values.push(code::Expr::Nothing);
                }
            }
        }
        (code::Expr::Record(r as u32, values), Type::Record(r))
    }

    fn binary(&mut self, e: &ast::Expr, op: BinOp, l: &ast::Expr, r: &ast::Expr, want: Option<&Type>) -> (code::Expr, Type) {
        let line = e.line;
        let both = |op: Op, cl: code::Expr, cr: code::Expr| code::Expr::Binary(op, Box::new(cl), Box::new(cr), line);
        match op {
            BinOp::And | BinOp::Or => {
                let cl = self.need(l, &Type::Truth, &format!("`{}`", op.text()));
                let cr = self.need(r, &Type::Truth, &format!("`{}`", op.text()));
                let c = if op == BinOp::And { code::Expr::And(Box::new(cl), Box::new(cr)) } else { code::Expr::Or(Box::new(cl), Box::new(cr)) };
                (c, Type::Truth)
            }
            BinOp::Join => {
                // Two texts made one; or two lists of the same kind of thing, the
                // second's items after the first's.
                let hint = want.filter(|w| matches!(w, Type::List(_)));
                let (cl, tl) = self.expr(l, hint.or(Some(&Type::Text)));
                if let Type::List(_) = &tl {
                    let cr = self.need(r, &tl, "`&` (which here joins two lists)");
                    return (both(Op::Join, cl, cr), tl);
                }
                let cl = self.fit(l, cl, tl, &Type::Text, "`&` (which joins two texts, or two lists)");
                let cr = self.need(r, &Type::Text, "`&` (which joins two texts, or two lists)");
                (both(Op::Join, cl, cr), Type::Text)
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::WholeDiv | BinOp::Mod => {
                let hint = match want {
                    Some(Type::Number) if !matches!(op, BinOp::WholeDiv | BinOp::Mod) => Some(&Type::Number),
                    _ => None,
                };
                let (cl, tl, cr, tr) = self.pair(l, r, hint);
                let found = match (op, &tl, &tr) {
                    (_, Type::Wrong, _) | (_, _, Type::Wrong) => return (code::Expr::Nothing, Type::Wrong),
                    (BinOp::Add, Type::Whole, Type::Whole) => Some((Op::AddW, Type::Whole)),
                    (BinOp::Sub, Type::Whole, Type::Whole) => Some((Op::SubW, Type::Whole)),
                    (BinOp::Mul, Type::Whole, Type::Whole) => Some((Op::MulW, Type::Whole)),
                    (BinOp::Div, Type::Whole, Type::Whole) => Some((Op::DivWN, Type::Number)),
                    (BinOp::WholeDiv, Type::Whole, Type::Whole) => Some((Op::DivW, Type::Whole)),
                    (BinOp::Mod, Type::Whole, Type::Whole) => Some((Op::ModW, Type::Whole)),
                    (BinOp::Add, Type::Number, Type::Number) => Some((Op::AddN, Type::Number)),
                    (BinOp::Sub, Type::Number, Type::Number) => Some((Op::SubN, Type::Number)),
                    (BinOp::Mul, Type::Number, Type::Number) => Some((Op::MulN, Type::Number)),
                    (BinOp::Div, Type::Number, Type::Number) => Some((Op::DivN, Type::Number)),
                    _ => None,
                };
                match found {
                    Some((op, t)) => (both(op, cl, cr), t),
                    None => {
                        let hint = match (&tl, &tr) {
                            (Type::Maybe(_), _) | (_, Type::Maybe(_)) => ": what might be nothing is looked at first with `if have`, or given a fallback with `or else`",
                            (Type::Text, _) | (_, Type::Text) if op == BinOp::Add => ": texts are joined with `&`, or put together as \"{a}{b}\"",
                            (Type::Number, _) | (_, Type::Number) => ": `div` and `mod` are for whole numbers",
                            _ => "",
                        };
                        self.wrong(e, format!("`{}` can't work on `{}` and `{}`{}", op.text(), self.say(&tl), self.say(&tr), hint))
                    }
                }
            }
            BinOp::Is | BinOp::IsNot => {
                let (cl, tl, cr, tr) = self.pair(l, r, None);
                if !Self::fits(&tr, &tl) && !Self::fits(&tl, &tr) {
                    self.at(e, format!("these can't be compared: one is `{}`, the other `{}`", self.say(&tl), self.say(&tr)));
                }
                (both(if op == BinOp::Is { Op::Eq } else { Op::Ne }, cl, cr), Type::Truth)
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let (cl, tl, cr, tr) = self.pair(l, r, None);
                let k = match op {
                    BinOp::Lt => 0,
                    BinOp::Le => 1,
                    BinOp::Gt => 2,
                    _ => 3,
                };
                let ops = match (&tl, &tr) {
                    (Type::Wrong, _) | (_, Type::Wrong) => return (code::Expr::Nothing, Type::Truth),
                    (Type::Whole, Type::Whole) => [Op::LtW, Op::LeW, Op::GtW, Op::GeW],
                    (Type::Number, Type::Number) => [Op::LtN, Op::LeN, Op::GtN, Op::GeN],
                    (Type::Text, Type::Text) => [Op::LtT, Op::LeT, Op::GtT, Op::GeT],
                    _ => {
                        let hint = if matches!(tl, Type::Maybe(_)) || matches!(tr, Type::Maybe(_)) { ": what might be nothing is looked at first with `if have`, or given a fallback with `or else`" } else { "" };
                        self.at(e, format!("`{}` compares two whole numbers, two numbers or two texts, not `{}` and `{}`{}", op.text(), self.say(&tl), self.say(&tr), hint));
                        return (code::Expr::Nothing, Type::Truth);
                    }
                };
                (both(ops[k], cl, cr), Type::Truth)
            }
        }
    }

    fn try_(&mut self, e: &ast::Expr, inner: &ast::Expr, fallback: &Option<Box<ast::Expr>>, want: Option<&Type>) -> (code::Expr, Type) {
        // What's tried is a call of a function that can fail.
        let mut call = inner;
        while let ExprKind::Paren(i) | ExprKind::Noted { value: i, .. } = &call.kind {
            call = i;
        }
        let fails = matches!(&call.kind, ExprKind::Call { name, .. } if self.sigs.iter().any(|s| s.name == *name && s.can_fail));
        if !fails {
            self.at(e, String::from("`try` goes before a call of a function that says `can fail`; nothing here can fail"));
        }
        self.tried = fails;
        let (c, t) = self.expr(inner, want);
        self.tried = false;
        match fallback {
            None => {
                if fails && (!self.can_fail || !self.in_function) {
                    self.at(e, String::from("`try` alone passes a failure on to whoever called this function, so the function must say `can fail`; or give a fallback: `try ... else ...`"));
                }
                (c, t)
            }
            Some(f) => {
                // The fallback can use `problem`: the reason, in words.
                self.open();
                let slot = self.declare_problem();
                let cf = if t == Type::Unit {
                    let (cf, tf) = self.expr(f, None);
                    if !matches!(tf, Type::Unit | Type::NothingYet | Type::Wrong) {
                        self.at(f, String::from("what's tried gives nothing back, so the fallback is `nothing` or a call that gives nothing back"));
                    }
                    cf
                } else {
                    self.need(f, &t, "the fallback")
                };
                self.close();
                (code::Expr::Try(Box::new(c), Box::new(cf), slot), t)
            }
        }
    }

    // ---- calls ------------------------------------------------------------------------------

    fn call(&mut self, e: &ast::Expr, name: &str, args: &[ast::Arg], want: Option<&Type>) -> (code::Expr, Type) {
        let tried = core::mem::take(&mut self.tried);
        // Two things handed over to be changed in one call mustn't be the same thing, or one
        // inside the other. Fields are told apart here; item numbers only once the program
        // runs, where the same check is made on the numbers themselves.
        let ways: Vec<(usize, &str, Vec<Option<&str>>)> = args.iter().enumerate().filter(|a| a.1.change).filter_map(|(k, a)| way(&a.value).map(|(root, steps)| (k, root, steps))).collect();
        for (n, (_, root, steps)) in ways.iter().enumerate() {
            for (k, other_root, other) in ways.iter().skip(n + 1) {
                if root != other_root {
                    continue;
                }
                let apart = steps.iter().zip(other.iter()).any(|(a, b)| match (a, b) {
                    (Some(x), Some(y)) => x != y,
                    _ => true,
                });
                if !apart {
                    self.at(&args[*k].value, format!("`{}` is handed over twice in the same call to be changed (or one of the two is inside the other)", root));
                }
            }
        }
        if let Some(f) = self.sigs.iter().position(|s| s.name == name) {
            // (Only across files: in one file the checker lets no function have such a name.)
            if let Some(k) = self.kit_word(name, true, false) {
                self.at(e, format!("`{}` is one of the `{}` sub-language's words in this file, and a function in another of the program's files: one of the two needs another name", name, k.name));
            }
            let (params, returns, can_fail) = (self.sigs[f].params.clone(), self.sigs[f].returns.clone(), self.sigs[f].can_fail);
            if can_fail && !tried {
                self.at(e, format!("`{}` can fail: write `try {}(...)` (with `else ...` to give a fallback)", name, name));
            }
            if !self.in_function {
                self.at(e, String::from("a `let` outside the functions can't call the program's own functions"));
            }
            if args.len() != params.len() {
                self.at(e, format!("`{}` takes {}, but {}", name, things(params.len()), given(args.len(), "")));
            }
            let vars = self.sigs[f].vars.clone();
            if !vars.is_empty() {
                return self.call_any(e, f, args, &params, &returns, &vars);
            }
            let mut out = Vec::new();
            for (a, (pname, pt, change)) in args.iter().zip(&params) {
                out.push(self.arg(a, pt, *change, &format!("`{}`", pname)));
            }
            for a in args.iter().skip(params.len()) {
                self.expr(&a.value, None);
            }
            return (code::Expr::Call(f as u32, out, e.line), returns);
        }
        if let Some((c, k)) = self.case(name) {
            let fields = self.choices[c].cases[k].fields.clone();
            if args.len() != fields.len() {
                self.at(e, format!("the case `{}` holds {}, but {}", name, things(fields.len()), given(args.len(), "")));
            }
            let mut out = Vec::new();
            for (a, (fname, ft)) in args.iter().zip(&fields) {
                if a.change {
                    self.at(&a.value, String::from("a case holds values: leave out `change`"));
                }
                out.push(self.need(&a.value, ft, &format!("`{}`", fname)));
            }
            return (code::Expr::Case(c as u32, k as u32, out), Type::Choice(c));
        }
        if let Some(found) = self.builtin(e, name, args, want) {
            return found;
        }
        if let Some(found) = self.kit_call(e, name, args, want) {
            return found;
        }
        for a in args {
            self.expr(&a.value, None);
        }
        // (One of a sub-language's words, without its `use` line.)
        if let Some(k) = kit::owner(name).filter(|k| k.functions.iter().any(|f| f.name == name)) {
            return self.wrong(e, format!("there's no function called `{}` (it's one of the `{}` sub-language's words: `use {}` at the top of the program brings them in)", name, k.name, k.name));
        }
        self.wrong(e, format!("there's no function called `{}`", name))
    }

    /// A call of one of a sub-language's functions, if `name` is one (of a sub-language the
    /// program uses).
    fn kit_call(&mut self, e: &ast::Expr, name: &str, args: &[ast::Arg], want: Option<&Type>) -> Option<(code::Expr, Type)> {
        let (k, f) = self.uses.iter().find_map(|k| kit::KITS[*k].functions.iter().position(|f| f.name == name).map(|f| (*k, f)))?;
        let function = &kit::KITS[k].functions[f];
        if !self.in_function && !function.pure {
            self.at(e, format!("a `let` outside the functions can't call `{}` (only what just works a value out, as `colour` does, can be called there)", name));
        }
        if args.len() != function.takes.len() {
            self.at(e, format!("`{}` takes {}, but {}", name, things(function.takes.len()), given(args.len(), "")));
        }
        let of = |t: T| match t {
            T::Whole => Type::Whole,
            T::Number => Type::Number,
            T::Truth => Type::Truth,
            T::Text => Type::Text,
            T::Colour => Type::Colour,
            T::Numbers => Type::List(Counted::new(Type::Number)),
            T::Texts => Type::List(Counted::new(Type::Text)),
            T::Tally => Type::Table(Counted::new(Type::Text), Counted::new(Type::Whole)),
            T::MaybeText => Type::Maybe(Counted::new(Type::Text)),
            T::Wholes => Type::List(Counted::new(Type::Whole)),
            T::MaybeWholes => Type::Maybe(Counted::new(Type::List(Counted::new(Type::Whole)))),
            T::Bytes => Type::List(Counted::new(Type::Byte)),
            T::MaybeBytes => Type::Maybe(Counted::new(Type::List(Counted::new(Type::Byte)))),
            T::MaybeWhole => Type::Maybe(Counted::new(Type::Whole)),
            T::Thing => Type::Thing,
            T::Things => Type::List(Counted::new(Type::Thing)),
            T::MaybeThing => Type::Maybe(Counted::new(Type::Thing)),
            // (Settled below: what's taken is whatever it is, what's given is what's wanted.)
            T::Anything | T::FromContext => Type::Wrong,
            T::Nothing => Type::Unit,
        };
        let mut out = Vec::new();
        for (a, (pname, pt)) in args.iter().zip(function.takes) {
            if a.change {
                self.at(&a.value, format!("`{}` doesn't change this: leave out `change`", name));
            }
            let want = of(*pt);
            if *pt == T::Anything {
                let (c, t) = self.expr(&a.value, None);
                self.settled(&a.value, &t);
                if t == Type::Unit {
                    self.at(&a.value, String::from("this gives nothing back, so there's nothing to keep"));
                }
                let of_things = |t: &Type| matches!(t, Type::List(i) | Type::Maybe(i) if **i == Type::Thing);
                if t == Type::Thing || of_things(&t) {
                    self.at(&a.value, String::from("a thing is in the world of one run, and can't be kept for the next: keep the scene (`scene()`), or where things are"));
                }
                out.push(c);
            } else if *pt == T::Bytes {
                // (Whole numbers will do: each has to be a byte, which is seen as it's read.)
                let (c, t) = self.expr(&a.value, Some(&want));
                let whole = matches!(&t, Type::List(item) if **item == Type::Whole);
                if !whole && !Self::fits(&t, &want) {
                    self.at(&a.value, format!("`{}` needs a list of bytes, but this is `{}`", pname, self.say(&t)));
                }
                out.push(c);
            } else if *pt == T::Numbers {
                // (Whole numbers will do: they're taken as numbers.)
                let (c, t) = self.expr(&a.value, Some(&want));
                let whole = matches!(&t, Type::List(item) if **item == Type::Whole);
                if !whole && !Self::fits(&t, &want) {
                    self.at(&a.value, format!("`{}` needs a list of numbers, but this is `{}`", pname, self.say(&t)));
                }
                out.push(c);
            } else {
                out.push(self.need(&a.value, &want, &format!("`{}`", pname)));
            }
        }
        for a in args.iter().skip(function.takes.len()) {
            self.expr(&a.value, None);
        }
        if function.gives == T::FromContext {
            // What it gives is a maybe of what's wanted where it stands.
            let gives = match want {
                Some(Type::Maybe(inner)) => (**inner).clone(),
                Some(Type::Wrong) => Type::Wrong,
                Some(t) if !matches!(t, Type::Unit | Type::NothingYet | Type::EmptyList | Type::EmptyTable) => t.clone(),
                _ => {
                    self.at(e, format!("say what `{}` is to give, since it could be anything: `let x: list of whole = {}(...) or else []`", name, name));
                    Type::Wrong
                }
            };
            let gives = if gives == Type::Thing || gives == Type::List(Counted::new(Type::Thing)) {
                self.at(e, String::from("a thing is in the world of one run, and can't be kept for the next: keep the scene (`scene()`), or where things are"));
                return Some((code::Expr::Nothing, Type::Wrong));
            } else if has_var(&gives) {
                self.at(e, format!("what's kept can't be read back as `{}`, which is another type each time the function is called: read it where the type is known, and hand it over", self.say(&gives)));
                Type::Wrong
            } else {
                gives
            };
            let Some(first) = out.into_iter().next() else { return Some((code::Expr::Nothing, Type::Wrong)) };
            let whole = Type::Maybe(Counted::new(gives.clone()));
            return Some((code::Expr::Kept(Box::new(first), gives, e.line), whole));
        }
        // (`memory`'s words in a part that stands alone are the processor's own instructions.)
        if self.alone && kit::KITS[k].name == "memory" {
            let mut given = out.into_iter();
            let (Some(address), value) = (given.next(), given.next()) else { return Some((code::Expr::Nothing, Type::Wrong)) };
            let (op, other) = match value {
                Some(value) => (code::Op::WordTo, value),
                None => (code::Op::WordAt, code::Expr::Whole(0)),
            };
            return Some((code::Expr::Binary(op, Box::new(address), Box::new(other), e.line), of(function.gives)));
        }
        Some((code::Expr::Kit(k as u16, f as u16, out, e.line), of(function.gives)))
    }

    /// One thing handed to a function: a value, or (for a `change` parameter) a place.
    /// A call of a function with `any` types: what each of them is in this call is learnt
    /// from what's handed over, and then everything handed over must fit.
    fn call_any(&mut self, e: &ast::Expr, f: usize, args: &[ast::Arg], params: &[(String, Type, bool)], returns: &Type, vars: &[String]) -> (code::Expr, Type) {
        enum Given {
            Value(code::Expr, Type),
            Place(Option<(Place, Type)>),
        }
        let mut bound: Vec<Option<Type>> = alloc::vec![None; vars.len()];
        let mut given = Vec::new();
        for (a, (pname, pt, change)) in args.iter().zip(params) {
            let what = format!("`{}`", pname);
            if *change {
                if !a.change {
                    self.at(&a.value, format!("{} is changed by this function: write `change` before it, so that's plain here too", what));
                }
                let place = self.place(&a.value, false).map(|(p, t, _)| (p, t));
                if let Some((_, t)) = &place {
                    learn(pt, t, &mut bound);
                }
                given.push(Given::Place(place));
            } else {
                if a.change {
                    self.at(&a.value, format!("{} isn't changed by this function: leave out `change`", what));
                }
                // (A parameter with no `any` in it says what it wants, as in any call.)
                let (c, t) = self.expr(&a.value, if has_var(pt) { None } else { Some(pt) });
                learn(pt, &t, &mut bound);
                given.push(Given::Value(c, t));
            }
        }
        for a in args.iter().skip(params.len()) {
            self.expr(&a.value, None);
        }
        // (One that nothing handed over says anything about: an empty list for `list of any
        // T`, and no other `T` in sight.)
        if args.len() >= params.len() {
            for (k, name) in vars.iter().enumerate() {
                if bound[k].is_none() {
                    self.at(e, format!("nothing handed over here says what `{}` is (an empty list or `nothing` doesn't): name what's handed over first, with its type", name));
                }
            }
        }
        let mut out = Vec::new();
        for ((a, (pname, pt, _)), g) in args.iter().zip(params).zip(given) {
            let (want, what) = (put_in(pt, &bound), format!("`{}`", pname));
            match g {
                Given::Value(c, t) => out.push(Arg::Value(self.fit(&a.value, c, t, &want, &what))),
                Given::Place(Some((p, t))) => {
                    if t != want && t != Type::Wrong && want != Type::Wrong {
                        self.at(&a.value, format!("{} needs `{}` to change, but this is `{}`", what, self.say(&want), self.say(&t)));
                    }
                    out.push(Arg::Change(p));
                }
                Given::Place(None) => out.push(Arg::Value(code::Expr::Nothing)),
            }
        }
        (code::Expr::Call(f as u32, out, e.line), put_in(returns, &bound))
    }

    fn arg(&mut self, a: &ast::Arg, want: &Type, change: bool, what: &str) -> Arg {
        if change {
            if !a.change {
                self.at(&a.value, format!("{} is changed by this function: write `change` before it, so that's plain here too", what));
            }
            match self.place(&a.value, false) {
                Some((p, t, _)) => {
                    if t != *want && t != Type::Wrong && *want != Type::Wrong {
                        self.at(&a.value, format!("{} needs `{}` to change, but this is `{}`", what, self.say(want), self.say(&t)));
                    }
                    Arg::Change(p)
                }
                None => Arg::Value(code::Expr::Nothing),
            }
        } else {
            if a.change {
                self.at(&a.value, format!("{} isn't changed by this function: leave out `change`", what));
            }
            Arg::Value(self.need(&a.value, want, what))
        }
    }

    /// One of Theos's own functions, if `name` is one.
    fn builtin(&mut self, e: &ast::Expr, name: &str, args: &[ast::Arg], want: Option<&Type>) -> Option<(code::Expr, Type)> {
        if !BUILTINS.contains(&name) {
            return None;
        }
        let line = e.line;
        let n = args.len();
        let takes = |c: &mut Checker, k: usize| -> bool {
            if n != k {
                c.at(e, format!("`{}` takes {}, but {}", name, things(k), given(n, "")));
                for a in args {
                    c.expr(&a.value, None);
                }
            }
            n == k
        };
        let wrong = Some((code::Expr::Nothing, Type::Wrong));
        let made = |b: Builtin, args: Vec<Arg>, t: Type| Some((code::Expr::Builtin(b, args, line), t));
        // A plain value, of any type.
        let any = |c: &mut Checker, k: usize| -> (code::Expr, Type) {
            if args[k].change {
                c.at(&args[k].value, format!("`{}` doesn't change this: leave out `change`", name));
            }
            c.expr(&args[k].value, None)
        };
        let of = |c: &mut Checker, k: usize, t: &Type, what: &str| -> Arg { c.arg(&args[k], t, false, what) };
        // A list or table to be changed.
        let changed = |c: &mut Checker, k: usize| -> Option<(Place, Type)> {
            if !args[k].change {
                c.at(&args[k].value, format!("`{}` changes this: write `change` before it, so that's plain here too", name));
            }
            c.place(&args[k].value, false).map(|(p, t, _)| (p, t))
        };
        let number_fn = |c: &mut Checker, b: Builtin| {
            if !takes(c, 1) {
                return wrong.clone();
            }
            let a = of(c, 0, &Type::Number, &format!("`{}`", name));
            made(b, vec![a], Type::Number)
        };
        match name {
            "count" => {
                if !takes(self, 1) {
                    return wrong;
                }
                let (c, t) = any(self, 0);
                if !matches!(t, Type::List(_) | Type::Table(..) | Type::Text | Type::EmptyList | Type::EmptyTable | Type::Wrong) {
                    self.at(&args[0].value, format!("`count` counts a list's items, a table's entries or a text's letters, not `{}`", self.say(&t)));
                }
                made(Builtin::Count, vec![Arg::Value(c)], Type::Whole)
            }
            "bytes" | "int16s" | "int32s" => {
                if !takes(self, 1) {
                    return wrong;
                }
                let (sz, _, make, ..) = SIZED.iter().find(|s| s.1 == name).unwrap();
                let (c, t) = any(self, 0);
                match &t {
                    Type::List(item) if **item == Type::Whole || **item == *sz => {}
                    Type::EmptyList | Type::Wrong => {}
                    other => self.at(&args[0].value, format!("`{}` makes a list of whole numbers a list of {}s, and this is `{}`", name, self.say(sz), self.say(other))),
                }
                made(*make, vec![Arg::Value(c)], Type::List(Counted::new(sz.clone())))
            }
            "add" | "insert" => {
                let k = if name == "add" { 2 } else { 3 };
                if !takes(self, k) {
                    return wrong;
                }
                let Some((p, t)) = changed(self, 0) else { return wrong };
                let Type::List(item) = &t else {
                    if t != Type::Wrong {
                        self.at(&args[0].value, format!("`{}` puts something in a list, and this is `{}`", name, self.say(&t)));
                    }
                    return wrong;
                };
                let mut out = vec![Arg::Change(p)];
                if name == "insert" {
                    out.push(of(self, 1, &Type::Whole, "where it goes"));
                }
                out.push(of(self, k - 1, item, "what's put in"));
                made(if name == "add" { Builtin::Add } else { Builtin::Insert }, out, Type::Unit)
            }
            "remove" => {
                if !takes(self, 2) {
                    return wrong;
                }
                let Some((p, t)) = changed(self, 0) else { return wrong };
                match &t {
                    Type::List(item) => {
                        let at = of(self, 1, &Type::Whole, "which item");
                        made(Builtin::RemoveItem, vec![Arg::Change(p), at], read_as(item))
                    }
                    Type::Table(k, _) => {
                        let key = of(self, 1, k, "the key");
                        made(Builtin::RemoveKey, vec![Arg::Change(p), key], Type::Unit)
                    }
                    Type::Wrong => wrong,
                    other => {
                        self.at(&args[0].value, format!("`remove` takes something out of a list or a table, and this is `{}`", self.say(other)));
                        wrong
                    }
                }
            }
            "clear" | "sort" | "reverse" => {
                if !takes(self, 1) {
                    return wrong;
                }
                let Some((p, t)) = changed(self, 0) else { return wrong };
                let ok = match (name, &t) {
                    (_, Type::Wrong) => true,
                    ("clear", Type::List(_) | Type::Table(..)) | ("reverse", Type::List(_)) => true,
                    ("sort", Type::List(item)) => matches!(**item, Type::Whole | Type::Byte | Type::Int16 | Type::Int32 | Type::Number | Type::Text | Type::Wrong),
                    _ => false,
                };
                if !ok {
                    let needs = match name {
                        "clear" => "a list or a table",
                        "sort" => "a list of whole numbers, numbers or texts",
                        _ => "a list",
                    };
                    self.at(&args[0].value, format!("`{}` works on {}, and this is `{}`", name, needs, self.say(&t)));
                }
                made(
                    match name {
                        "clear" => Builtin::Clear,
                        "sort" => Builtin::Sort,
                        _ => Builtin::Reverse,
                    },
                    vec![Arg::Change(p)],
                    Type::Unit,
                )
            }
            "contains" | "find" => {
                if !takes(self, 2) {
                    return wrong;
                }
                let (c, t) = any(self, 0);
                let second = match &t {
                    Type::List(item) => of(self, 1, item, "what's looked for"),
                    Type::Text => of(self, 1, &Type::Text, "what's looked for"),
                    Type::EmptyList | Type::Wrong => Arg::Value(self.expr(&args[1].value, None).0),
                    other => {
                        self.at(&args[0].value, format!("`{}` looks in a list or a text, and this is `{}`", name, self.say(other)));
                        Arg::Value(self.expr(&args[1].value, None).0)
                    }
                };
                if name == "contains" {
                    made(Builtin::Contains, vec![Arg::Value(c), second], Type::Truth)
                } else {
                    made(Builtin::Find, vec![Arg::Value(c), second], Type::Maybe(Counted::new(Type::Whole)))
                }
            }
            "first" | "last" => {
                if !takes(self, 1) {
                    return wrong;
                }
                let (c, t) = any(self, 0);
                let item = match &t {
                    Type::List(item) => read_as(item),
                    Type::Wrong => Type::Wrong,
                    other => {
                        self.at(&args[0].value, format!("`{}` gives a list's {} item, and this is `{}`", name, name, self.say(other)));
                        Type::Wrong
                    }
                };
                let item = if matches!(item, Type::Maybe(_)) { item } else { Type::Maybe(Counted::new(item)) };
                made(if name == "first" { Builtin::First } else { Builtin::Last }, vec![Arg::Value(c)], item)
            }
            "keys" | "values" | "has" => {
                if !takes(self, if name == "has" { 2 } else { 1 }) {
                    return wrong;
                }
                let (c, t) = any(self, 0);
                let (k, v) = match &t {
                    Type::Table(k, v) => ((**k).clone(), (**v).clone()),
                    Type::Wrong => (Type::Wrong, Type::Wrong),
                    other => {
                        self.at(&args[0].value, format!("`{}` is for a table, and this is `{}`", name, self.say(other)));
                        (Type::Wrong, Type::Wrong)
                    }
                };
                match name {
                    "keys" => made(Builtin::Keys, vec![Arg::Value(c)], Type::List(Counted::new(k))),
                    "values" => made(Builtin::Values, vec![Arg::Value(c)], Type::List(Counted::new(v))),
                    _ => {
                        let key = of(self, 1, &k, "the key");
                        made(Builtin::Has, vec![Arg::Value(c), key], Type::Truth)
                    }
                }
            }
            "join" => {
                if !takes(self, 2) {
                    return wrong;
                }
                let list = of(self, 0, &Type::List(Counted::new(Type::Text)), "what's joined");
                let between = of(self, 1, &Type::Text, "what goes between");
                made(Builtin::Join, vec![list, between], Type::Text)
            }
            "split" | "starts_with" | "ends_with" => {
                if !takes(self, 2) {
                    return wrong;
                }
                let a = of(self, 0, &Type::Text, "the text");
                let b = of(self, 1, &Type::Text, &format!("what `{}` looks for", name));
                match name {
                    "split" => made(Builtin::Split, vec![a, b], Type::List(Counted::new(Type::Text))),
                    "starts_with" => made(Builtin::StartsWith, vec![a, b], Type::Truth),
                    _ => made(Builtin::EndsWith, vec![a, b], Type::Truth),
                }
            }
            "upper" | "lower" | "trim" => {
                if !takes(self, 1) {
                    return wrong;
                }
                let a = of(self, 0, &Type::Text, "the text");
                made(
                    match name {
                        "upper" => Builtin::Upper,
                        "lower" => Builtin::Lower,
                        _ => Builtin::Trim,
                    },
                    vec![a],
                    Type::Text,
                )
            }
            "part" => {
                if !takes(self, 3) {
                    return wrong;
                }
                let a = of(self, 0, &Type::Text, "the text");
                let from = of(self, 1, &Type::Whole, "the first letter's number");
                let to = of(self, 2, &Type::Whole, "the last letter's number");
                made(Builtin::Part, vec![a, from, to], Type::Text)
            }
            "replace" => {
                if !takes(self, 3) {
                    return wrong;
                }
                let a = of(self, 0, &Type::Text, "the text");
                let from = of(self, 1, &Type::Text, "what's replaced");
                let to = of(self, 2, &Type::Text, "what replaces it");
                made(Builtin::Replace, vec![a, from, to], Type::Text)
            }
            "number" | "whole" => {
                if !takes(self, 1) {
                    return wrong;
                }
                let (c, t) = any(self, 0);
                match (name, &t) {
                    ("number", Type::Whole) => made(Builtin::WholeToNumber, vec![Arg::Value(c)], Type::Number),
                    ("number", Type::Number) | ("whole", Type::Whole) => Some((c, t)),
                    ("number", Type::Text) => made(Builtin::TextToNumber, vec![Arg::Value(c)], Type::Maybe(Counted::new(Type::Number))),
                    ("whole", Type::Text) => made(Builtin::TextToWhole, vec![Arg::Value(c)], Type::Maybe(Counted::new(Type::Whole))),
                    ("whole", Type::Number) => {
                        self.at(e, String::from("a number becomes a whole number by `round(...)`, `floor(...)` or `ceiling(...)`: say which"));
                        wrong
                    }
                    (_, Type::Wrong) => wrong,
                    (_, other) => {
                        self.at(e, format!("`{}` can't be made from `{}`", name, self.say(other)));
                        wrong
                    }
                }
            }
            "text" | "truth" => {
                if !takes(self, 1) {
                    return wrong;
                }
                let (c, t) = any(self, 0);
                if name == "truth" {
                    self.at(e, String::from("`truth` is a type; `true` and `false` come from comparing (`is`, `<`...)"));
                    return wrong;
                }
                self.settled(&args[0].value, &t);
                made(Builtin::ToText, vec![Arg::Value(c)], Type::Text)
            }
            "round" | "floor" | "ceiling" => {
                if !takes(self, 1) {
                    return wrong;
                }
                let a = of(self, 0, &Type::Number, &format!("`{}`", name));
                made(
                    match name {
                        "round" => Builtin::Round,
                        "floor" => Builtin::Floor,
                        _ => Builtin::Ceiling,
                    },
                    vec![a],
                    Type::Whole,
                )
            }
            "abs" => {
                if !takes(self, 1) {
                    return wrong;
                }
                if args[0].change {
                    self.at(&args[0].value, String::from("`abs` doesn't change this: leave out `change`"));
                }
                let hint = if matches!(want, Some(Type::Number)) { Some(&Type::Number) } else { None };
                let (c, t) = self.expr(&args[0].value, hint);
                match t {
                    Type::Whole => made(Builtin::AbsW, vec![Arg::Value(c)], Type::Whole),
                    Type::Number => made(Builtin::AbsN, vec![Arg::Value(c)], Type::Number),
                    Type::Wrong => wrong,
                    other => {
                        self.at(e, format!("`abs` needs a whole number or a number, and this is `{}`", self.say(&other)));
                        wrong
                    }
                }
            }
            "min" | "max" => {
                if !takes(self, 2) {
                    return wrong;
                }
                let hint = if matches!(want, Some(Type::Number)) { Some(&Type::Number) } else { None };
                let (cl, tl, cr, tr) = self.pair(&args[0].value, &args[1].value, hint);
                let found = match (&tl, &tr) {
                    (Type::Whole, Type::Whole) => Some((if name == "min" { Builtin::MinW } else { Builtin::MaxW }, Type::Whole)),
                    (Type::Number, Type::Number) => Some((if name == "min" { Builtin::MinN } else { Builtin::MaxN }, Type::Number)),
                    _ => None,
                };
                match found {
                    Some((b, t)) => made(b, vec![Arg::Value(cl), Arg::Value(cr)], t),
                    None => {
                        if tl != Type::Wrong && tr != Type::Wrong {
                            self.at(e, format!("`{}` needs two whole numbers or two numbers, not `{}` and `{}`", name, self.say(&tl), self.say(&tr)));
                        }
                        wrong
                    }
                }
            }
            "ask" => {
                if !takes(self, 1) {
                    return wrong;
                }
                if !self.in_function {
                    self.at(e, String::from("a `let` outside the functions can't `ask`: asking is done inside functions"));
                } else if matches!(self.within, In::Start | In::Window) {
                    self.at(e, String::from("an app asks from what a button does, not while its window is being described or its state made"));
                }
                let question = of(self, 0, &Type::Text, "the question");
                made(Builtin::Ask, vec![question], Type::Text)
            }
            // What Copy and Paste keep, for a program's own use: a text put there, and the
            // text that's there.
            "copy" => {
                if !takes(self, 1) {
                    return wrong;
                }
                let words = of(self, 0, &Type::Text, "what's copied");
                made(Builtin::Copy, vec![words], Type::Unit)
            }
            "copied" => {
                if !takes(self, 0) {
                    return wrong;
                }
                made(Builtin::Copied, vec![], Type::Text)
            }
            "random" => {
                if !takes(self, 2) {
                    return wrong;
                }
                let low = of(self, 0, &Type::Whole, "the least it may be");
                let high = of(self, 1, &Type::Whole, "the most it may be");
                made(Builtin::Random, vec![low, high], Type::Whole)
            }
            "sqrt" => number_fn(self, Builtin::Sqrt),
            "sin" => number_fn(self, Builtin::Sin),
            "cos" => number_fn(self, Builtin::Cos),
            "tan" => number_fn(self, Builtin::Tan),
            "asin" => number_fn(self, Builtin::Asin),
            "acos" => number_fn(self, Builtin::Acos),
            "atan2" | "power" => {
                if !takes(self, 2) {
                    return wrong;
                }
                let a = of(self, 0, &Type::Number, &format!("`{}`", name));
                let b = of(self, 1, &Type::Number, &format!("`{}`", name));
                made(if name == "atan2" { Builtin::Atan2 } else { Builtin::Power }, vec![a, b], Type::Number)
            }
            _ => None,
        }
    }
}

/// The line a written type starts on.
fn first_line(t: &ast::TypeExpr) -> u32 {
    match t {
        ast::TypeExpr::Name(_, line) | ast::TypeExpr::Any(_, line) => *line,
        ast::TypeExpr::List(t) | ast::TypeExpr::Maybe(t) | ast::TypeExpr::Table(t, _) => first_line(t),
    }
}

/// More of a function's own names than this, and those never in sight together share places.
const SHARE_ABOVE: u32 = 150;

/// Can names of this type share a place (`Checker::place_for`)? Those held in memory
/// whatever happens: texts, lists, tables, records and choices. Whole numbers, numbers and
/// truths keep their own, which machine code keeps in registers by place.
fn shareable(ty: &Type) -> bool {
    matches!(ty, Type::Text | Type::List(_) | Type::Table(..) | Type::Record(_) | Type::Choice(_))
}

/// A whole number, a number or a truth plain to see: written out, with a minus sign before it,
/// or whole numbers so added, taken away or multiplied (`1024 * 1024`), as far as they go.
fn plain_value(e: &code::Expr) -> Option<code::Expr> {
    use code::{Expr, Op};
    match e {
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) => Some(e.clone()),
        Expr::Neg(of, ..) => match plain_value(of)? {
            Expr::Whole(v) => v.checked_neg().map(Expr::Whole),
            Expr::Number(v) => Some(Expr::Number(-v)),
            _ => None,
        },
        Expr::Binary(op, a, b, _) => {
            let (Expr::Whole(a), Expr::Whole(b)) = (plain_value(a)?, plain_value(b)?) else { return None };
            match op {
                Op::AddW => a.checked_add(b),
                Op::SubW => a.checked_sub(b),
                Op::MulW => a.checked_mul(b),
                _ => None,
            }
            .map(Expr::Whole)
        }
        _ => None,
    }
}
