//! A checked program turned into instructions: each function a list of simple steps for a
//! loop to carry out (`run.rs`), in place of a tree to be walked.
//!
//! Why: a tree is followed with the interpreter's own calls, so where a running program has
//! got to is spread up the interpreter's stack and can't be put down. As instructions it's a
//! list of frames and a number in each, which can: that is what a task is (`together`), and
//! it's why a program can now call as deep as its memory allows. The same instructions are
//! what machine code is to be made from.
//!
//! What moves here is everything that decides which step is next (blocks, loops, calls,
//! `try`), and the sums and comparisons loops are made of. A value that's only worked out,
//! without calling the program's own functions or waiting for anything, stays a tree
//! (`Ins::Eval`): the interpreter already works those out, and nothing is gained by
//! spelling them out one step at a time until there's machine code to make from them. A
//! call inside such a tree is taken out first, into a place of the frame, so the tree that's
//! left has none.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::code::{App, Arg, Block, Builtin, Chunk, Code, Cond, Expr, Ins, Kind, Op, Pattern, Place, Query, Share, Stmt, TextPiece, Type, NOWHERE};
use super::kit;
use super::pure;

/// Every function of a program (and an app's parts) as instructions. The trees they were
/// made from are used up.
pub fn lower(code: &mut Code) {
    // Which functions only work values out (read off the trees, before they're used up),
    // and where the questions' own instructions will go: after everything else's.
    let first = code.functions.len() + code.app.as_ref().map_or(0, |a| 2 + a.does.len());
    // (And what kind of value each field of each record holds, for the places fields are
    // read into.)
    let fields = code.records.iter().map(|r| r.fields.iter().map(|f| kind_of(&f.1)).collect()).collect();
    let mut all = All { pure: pure::functions(code), first: first as u32, extra: Vec::new(), fields, stepping: code.stepping };
    let all = &mut all;
    let mut chunks = Vec::with_capacity(first);
    for f in &mut code.functions {
        let mut l = Lower::new(f.slots, false, all);
        l.types = core::mem::take(&mut f.types);
        l.line = f.line;
        l.block(core::mem::take(&mut f.body));
        l.line = f.line;
        l.emit(Ins::ReturnNothing);
        let mut chunk = l.done();
        chunk.name = f.name.clone();
        chunk.names = core::mem::take(&mut f.names);
        chunk.gives = if f.returns == Type::Unit { None } else { Some(kind_of(&f.returns)) };
        chunk.params = f.params.len() as u32;
        if f.params.iter().any(|c| *c) {
            chunk.changes = f.params.clone();
        }
        chunks.push(chunk);
    }
    if let Some(app) = &mut code.app {
        lower_app(app, &mut chunks, all);
    }
    chunks.append(&mut all.extra);
    code.chunks = chunks;
    code.pure = core::mem::take(&mut all.pure);
}

/// What turning every function into instructions shares: which functions only work values
/// out, and the instructions made for questions that can be shared out over the cores
/// (they go after everything else's: the first's place, and the ones made so far).
struct All {
    pure: Vec<bool>,
    first: u32,
    extra: Vec<Chunk>,
    fields: Vec<Vec<Kind>>,
    /// The program is to be stepped through: each line begins with `Ins::Line`.
    stepping: bool,
}

/// The kind of value a type's values are, where machine code works on it directly.
fn kind_of(t: &Type) -> Kind {
    match t {
        // (A thing in a game's world is its number.)
        Type::Whole | Type::Thing => Kind::Whole,
        Type::Number => Kind::Number,
        Type::Truth => Kind::Truth,
        Type::Text | Type::List(_) | Type::Table(..) | Type::Record(_) => Kind::Counted,
        // (One of those, or nothing.)
        Type::Maybe(of) if kind_of(of) == Kind::Counted => Kind::Counted,
        _ => Kind::Other,
    }
}

/// The kind of what a sum or a comparison gives.
fn op_kind(op: Op) -> Kind {
    match op {
        Op::AddW | Op::SubW | Op::MulW | Op::DivW | Op::ModW | Op::AndW | Op::OrW | Op::XorW | Op::ShlW | Op::ShrW | Op::LowW => Kind::Whole,
        Op::DivWN | Op::AddN | Op::SubN | Op::MulN | Op::DivN => Kind::Number,
        Op::Join => Kind::Other,
        Op::Eq | Op::Ne | Op::LtW | Op::LeW | Op::GtW | Op::GeW | Op::LtN | Op::LeN | Op::GtN | Op::GeN | Op::LtT | Op::LeT | Op::GtT | Op::GeT => Kind::Truth,
    }
}

/// What kind of value each of a function's named places holds, by its type; and, for each
/// instruction that reads a record's field or a list's item, the kind of what it reads
/// (which nothing but the types can say). Machine code is made by these (`native.rs`).
/// The kind of value a tree works out, where its shape says (a number written out, a
/// comparison, a sum, a name, a record's field, a minus sign before one of those). `Other`
/// wherever it isn't plain: that's always safe to say.
fn tree_kind(e: &Expr, locals: u32, types: &[Type], fields: &[Vec<Kind>]) -> Kind {
    match e {
        Expr::Whole(_) => Kind::Whole,
        Expr::Number(_) => Kind::Number,
        Expr::Truth(_) | Expr::Not(_) | Expr::And(..) | Expr::Or(..) => Kind::Truth,
        Expr::Binary(op, ..) => op_kind(*op),
        Expr::Local(slot) if *slot < locals => types.get(*slot as usize).map_or(Kind::Other, kind_of),
        Expr::Field(inner, k) => match &**inner {
            Expr::Local(slot) if *slot < locals => match types.get(*slot as usize) {
                Some(Type::Record(r)) => fields.get(*r).and_then(|f| f.get(*k as usize)).copied().unwrap_or(Kind::Other),
                _ => Kind::Other,
            },
            _ => Kind::Other,
        },
        // (A minus sign gives what it was given: a whole number or a number.)
        Expr::Neg(inner, ..) => match tree_kind(inner, locals, types, fields) {
            kind @ (Kind::Whole | Kind::Number) => kind,
            _ => Kind::Other,
        },
        Expr::Builtin(Builtin::WholeToNumber, ..) => Kind::Number,
        _ => Kind::Other,
    }
}

fn kinds(ops: &[Ins], exprs: &[Expr], locals: u32, slots: u32, types: &[Type], fields: &[Vec<Kind>]) -> (Vec<Kind>, Vec<Kind>) {
    let named = |s: u32| if s < locals { types.get(s as usize).map_or(Kind::Other, kind_of) } else { Kind::Other };
    let reads = ops
        .iter()
        .map(|ins| match *ins {
            Ins::Field(_, record, k) if record < locals => match types.get(record as usize) {
                Some(Type::Record(r)) => fields.get(*r).and_then(|f| f.get(k as usize)).copied().unwrap_or(Kind::Other),
                _ => Kind::Other,
            },
            Ins::Item(_, list, _) | Ins::EachNext(list, ..) if list < locals => match types.get(list as usize) {
                Some(Type::List(of)) => kind_of(of),
                _ => Kind::Other,
            },
            // (A loop's list is in a working place: the kind of the place its items go to
            // says what they are.)
            Ins::EachNext(_, slot, _) => named(slot),
            Ins::Binary(op, ..) | Ins::BinaryK(op, ..) | Ins::BinaryF(op, ..) => op_kind(op),
            // (A tree worked out into a place: what kind of value that is, where the
            // tree's shape says.)
            Ins::Eval(tree, _) => exprs.get(tree as usize).map_or(Kind::Other, |e| tree_kind(e, locals, types, fields)),
            _ => Kind::Other,
        })
        .collect();
    ((0..slots).map(named).collect(), reads)
}

/// An app's parts: what makes its state, what describes its window (which ends by giving
/// the window's title), and what each button does. They share one frame.
fn lower_app(app: &mut App, chunks: &mut Vec<Chunk>, all: &mut All) {
    let mut parts = Vec::new();
    // The state: each thing worked out into its own place.
    let types = core::mem::take(&mut app.types);
    let mut l = Lower::new(app.slots, true, all);
    l.types = types.clone();
    app.remembers = app.state.len() as u32;
    for (k, (line, start)) in core::mem::take(&mut app.state).into_iter().enumerate() {
        l.line = line;
        l.round_line(line);
        let mark = l.temp;
        // (Into a working place first: none of them can use another, and a failure part
        // way mustn't leave one half made.)
        let t = l.temp();
        l.value(start, t);
        l.emit(Ins::Take(k as u32, t));
        l.temp = mark;
    }
    l.line = app.line;
    l.emit(Ins::ReturnNothing);
    parts.push(l.done());
    // The window, and its title.
    let mut l = Lower::new(app.slots, true, all);
    l.types = types.clone();
    l.window = true;
    l.line = app.line;
    l.block(core::mem::take(&mut app.body));
    l.line = app.line;
    let here = l.here();
    for at in core::mem::take(&mut l.returns) {
        l.patch(at, here);
    }
    let t = l.temp();
    l.value(core::mem::replace(&mut app.title, Expr::Nothing), t);
    l.emit(Ins::Return(t));
    parts.push(l.done());
    for does in core::mem::take(&mut app.does) {
        let mut l = Lower::new(app.slots, true, all);
        l.types = types.clone();
        l.line = app.line;
        l.block(does);
        l.line = app.line;
        l.emit(Ins::ReturnNothing);
        parts.push(l.done());
    }
    // (One frame for them all: each is told the whole of it.)
    app.frame = parts.iter().map(|c| c.slots).max().unwrap_or(app.slots);
    for (k, p) in parts.iter_mut().enumerate() {
        p.slots = app.frame;
        p.name = String::from(match k {
            0 => "what the app starts with",
            1 => "the window",
            _ => "a `does` in the window",
        });
        p.names = app.names.clone();
    }
    app.start = chunks.len() as u32;
    app.draw = app.start + 1;
    app.does_at = app.start + 2;
    chunks.append(&mut parts);
}

/// What a `leave`, a `skip` or a `return` has to get out of on its way.
enum Scope {
    /// A loop: the jumps still to be pointed at where `leave` goes and where `skip` goes,
    /// and whether it's a `for each change` (whose item has to go back in first).
    Loop { leaves: Vec<usize>, skips: Vec<usize>, change: bool },
    /// Something of a window that's been opened, and the instruction that closes it (a
    /// column, a row, a canvas, a dialog, a menu).
    Open(Ins),
}

struct Lower<'a> {
    all: &'a mut All,
    /// The type of each of the function's named places.
    types: Vec<Type>,
    /// These are a question's own instructions (a question inside it isn't shared out in
    /// its turn).
    inner: bool,
    shares: Vec<Share>,
    ops: Vec<Ins>,
    lines: Vec<u32>,
    exprs: Vec<Expr>,
    places: Vec<Place>,
    /// How many of the frame's places are the function's own names.
    locals: u32,
    /// The next working place that's free, and the most there have been.
    temp: u32,
    most: u32,
    /// The line of the statement being turned into instructions.
    line: u32,
    scopes: Vec<Scope>,
    /// One of an app's parts; and the window's description itself, where `return` goes to
    /// the end (the title's still to be worked out).
    part: bool,
    window: bool,
    returns: Vec<usize>,
}

/// Does working this out need instructions of its own: does it call one of the program's
/// functions, wait for something, or catch a failure? (If not it can stay a tree.)
fn busy(e: &Expr) -> bool {
    let args = |a: &[Arg]| {
        a.iter().any(|a| match a {
            Arg::Value(e) => busy(e),
            Arg::Change(p) => busy_place(p),
        })
    };
    match e {
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Local(_) | Expr::Take(_) | Expr::Constant(_) | Expr::Colour(_) => false,
        Expr::Call(..) | Expr::Try(..) => true,
        Expr::Builtin(b, a, _) => *b == Builtin::Ask || args(a),
        Expr::Kit(k, f, a, _) => kit::KITS[*k as usize].functions[*f as usize].waits != kit::Waits::Never || a.iter().any(busy),
        Expr::Kept(name, ..) => busy(name),
        Expr::From(q) => busy_query(q),
        Expr::Field(inner, _) | Expr::Not(inner) | Expr::Neg(inner, ..) => busy(inner),
        Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) | Expr::Binary(_, a, b, _) => busy(a) || busy(b),
        Expr::Record(_, v) | Expr::Case(_, _, v) | Expr::List(v) => v.iter().any(busy),
        Expr::Table(pairs) => pairs.iter().any(|(k, v)| busy(k) || busy(v)),
        Expr::Pieces(pieces) => pieces.iter().any(|p| matches!(p, TextPiece::Code(e) if busy(e))),
    }
}

fn busy_query(q: &Query) -> bool {
    busy(&q.over) || [&q.filter, &q.sort, &q.select].into_iter().flatten().any(busy)
}

/// Is it written out in full where it stands (so when it's read makes no difference)?
fn simple(e: &Expr) -> bool {
    matches!(e, Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Constant(_) | Expr::Colour(_) | Expr::Take(_))
}

fn busy_place(p: &Place) -> bool {
    match p {
        Place::Local(_) => false,
        Place::Field(inner, _) => busy_place(inner),
        Place::Item(inner, e, _) | Place::Entry(inner, e) => busy_place(inner) || busy(e),
    }
}

/// Does working this out hand something over to be changed? (Then whatever's read before
/// it has to be read before it, not after.)
fn changes(e: &Expr) -> bool {
    let args = |a: &[Arg]| {
        a.iter().any(|a| match a {
            Arg::Value(e) => changes(e),
            Arg::Change(_) => true,
        })
    };
    match e {
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Local(_) | Expr::Take(_) | Expr::Constant(_) | Expr::Colour(_) => false,
        Expr::Call(_, a, _) | Expr::Builtin(_, a, _) => args(a),
        Expr::Kit(_, _, a, _) => a.iter().any(changes),
        Expr::Kept(name, ..) => changes(name),
        Expr::From(q) => changes(&q.over) || [&q.filter, &q.sort, &q.select].into_iter().flatten().any(changes),
        Expr::Field(inner, _) | Expr::Not(inner) | Expr::Neg(inner, ..) => changes(inner),
        Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) | Expr::Binary(_, a, b, _) | Expr::Try(a, b, _) => changes(a) || changes(b),
        Expr::Record(_, v) | Expr::Case(_, _, v) | Expr::List(v) => v.iter().any(changes),
        Expr::Table(pairs) => pairs.iter().any(|(k, v)| changes(k) || changes(v)),
        Expr::Pieces(pieces) => pieces.iter().any(|p| matches!(p, TextPiece::Code(e) if changes(e))),
    }
}

/// Is its value sure to be a whole number, a number or a truth: something that takes no
/// room of its own? (Such a value can be left lying in a working place.)
fn plain(e: &Expr) -> bool {
    match e {
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Not(_) | Expr::And(..) | Expr::Or(..) | Expr::Neg(..) => true,
        Expr::Binary(op, ..) => *op != Op::Join,
        _ => false,
    }
}

/// Sums and comparisons of whole numbers and of numbers: the ones with an instruction of
/// their own.
fn sums(op: Op) -> bool {
    !matches!(op, Op::Join | Op::Eq | Op::Ne | Op::LtT | Op::LeT | Op::GtT | Op::GeT)
}

/// A comparison (its answer is a truth).
fn compares(op: Op) -> bool {
    matches!(op, Op::Eq | Op::Ne | Op::LtW | Op::LeW | Op::GtW | Op::GeW | Op::LtN | Op::LeN | Op::GtN | Op::GeN | Op::LtT | Op::LeT | Op::GtT | Op::GeT)
}

/// Is it worked on whole numbers (so its right-hand side can be written in the
/// instruction)?
fn of_wholes(op: Op) -> bool {
    matches!(op, Op::AddW | Op::SubW | Op::MulW | Op::DivW | Op::ModW | Op::DivWN | Op::LtW | Op::LeW | Op::GtW | Op::GeW | Op::AndW | Op::OrW | Op::XorW | Op::ShlW | Op::ShrW | Op::LowW)
}

/// A `machine` word that works bits out, as the operation it is (and whether it takes one
/// value: `bits_not`, done as `bits_xor` with every bit).
fn bit_op(k: u16, f: u16) -> Option<(Op, bool)> {
    let kit = kit::KITS.get(k as usize)?;
    if kit.name != "machine" {
        return None;
    }
    Some(match kit.functions.get(f as usize)?.name {
        "bits_and" => (Op::AndW, false),
        "bits_or" => (Op::OrW, false),
        "bits_xor" => (Op::XorW, false),
        "bits_not" => (Op::XorW, true),
        "shift_left" => (Op::ShlW, false),
        "shift_right" => (Op::ShrW, false),
        "low_bits" => (Op::LowW, false),
        _ => return None,
    })
}

/// A field of a field ... of one of the function's names: what an instruction can reach
/// by working the outer parts out into working places first.
fn reachable(e: &Expr) -> bool {
    match e {
        Expr::Local(_) => true,
        Expr::Field(inner, _) => reachable(inner),
        _ => false,
    }
}

fn small(e: &Expr) -> Option<i32> {
    match e {
        Expr::Whole(w) => i32::try_from(*w).ok(),
        _ => None,
    }
}

/// A number written out, if thirty-two bits hold it exactly (0.5 and 200 are; 0.1 isn't).
fn short(e: &Expr) -> Option<f32> {
    match e {
        Expr::Number(n) if (*n as f32) as f64 == *n && n.is_finite() => Some(*n as f32),
        _ => None,
    }
}

/// Is it worked on numbers?
fn of_numbers(op: Op) -> bool {
    matches!(op, Op::AddN | Op::SubN | Op::MulN | Op::DivN | Op::LtN | Op::LeN | Op::GtN | Op::GeN)
}

impl<'a> Lower<'a> {
    fn new(locals: u32, part: bool, all: &'a mut All) -> Lower<'a> {
        Lower { all, types: Vec::new(), inner: false, shares: Vec::new(), ops: Vec::new(), lines: Vec::new(), exprs: Vec::new(), places: Vec::new(), locals, temp: locals, most: locals, line: 0, scopes: Vec::new(), part, window: false, returns: Vec::new() }
    }

    fn done(self) -> Chunk {
        let (kinds, reads) = kinds(&self.ops, &self.exprs, self.locals, self.most, &self.types, &self.all.fields);
        Chunk { ops: self.ops, lines: self.lines, exprs: self.exprs, places: self.places, slots: self.most, locals: self.locals, params: 0, changes: Vec::new(), part: self.part, shares: self.shares, kinds, reads, fast: Vec::new(), native: 0, gives: Some(Kind::Other), name: String::new(), names: Vec::new() }
    }

    // ---- the small things ---------------------------------------------------------------------

    fn emit(&mut self, i: Ins) -> usize {
        self.ops.push(i);
        self.lines.push(self.line);
        self.ops.len() - 1
    }

    /// An instruction that came from something with a line of its own (what goes wrong
    /// there is said to be on that line).
    fn emit_at(&mut self, i: Ins, line: u32) -> usize {
        self.ops.push(i);
        self.lines.push(if line == 0 { self.line } else { line });
        self.ops.len() - 1
    }

    fn here(&self) -> u32 {
        self.ops.len() as u32
    }

    /// Point a jump at where it goes.
    fn patch(&mut self, at: usize, to: u32) {
        match &mut self.ops[at] {
            Ins::Jump(t) | Ins::If(_, t) | Ins::Unless(_, t) | Ins::IfNothing(_, t) | Ins::IfSome(_, t) | Ins::ChangeNext(t) | Ins::ChangeNextIn(_, _, t) | Ins::EntryNext(_, t) | Ins::RepeatNext(_, t) | Ins::RangeStep(_, t) | Ins::Try(t, _) => *t = to,
            Ins::IfOp(_, _, _, t) | Ins::UnlessOp(_, _, _, t) | Ins::IfOpK(_, _, _, t) | Ins::UnlessOpK(_, _, _, t) | Ins::IfOpF(_, _, _, t) | Ins::UnlessOpF(_, _, _, t) | Ins::EachNext(_, _, t) | Ins::RangeNext(_, _, t) | Ins::UnlessCase(_, _, t) => *t = to,
            _ => {}
        }
    }

    fn patch_all(&mut self, jumps: Vec<usize>, to: u32) {
        for at in jumps {
            self.patch(at, to);
        }
    }

    /// A working place.
    fn temp(&mut self) -> u32 {
        self.temps(1)
    }

    /// Working places in a row: the first.
    fn temps(&mut self, n: u32) -> u32 {
        let t = self.temp;
        self.temp += n;
        self.most = self.most.max(self.temp);
        t
    }

    fn tree(&mut self, e: Expr) -> u32 {
        self.exprs.push(e);
        self.exprs.len() as u32 - 1
    }

    fn is_temp(&self, place: u32) -> bool {
        place >= self.locals
    }

    // ---- values -------------------------------------------------------------------------------

    /// A value where an instruction can use it: the place it's already in, if it's one of
    /// the function's names (unless something later could change it first), or a working
    /// place it's worked out into.
    fn operand(&mut self, e: Expr, changed_later: bool) -> u32 {
        match e {
            Expr::Local(s) if !changed_later => s,
            Expr::Take(s) => s,
            e => {
                let t = self.temp();
                self.value(e, t);
                t
            }
        }
    }

    /// The same as a tree for a tree to hold. `early`: it has to be read now, before what
    /// comes after it is worked out (something after it calls a function, or waits); then
    /// anything that isn't written out in full is worked out into a working place, which
    /// the tree reads. Otherwise it stays as it is, unless it needs instructions itself.
    fn leaf(&mut self, e: Expr, early: bool, changed_later: bool) -> Expr {
        if simple(&e) {
            return e;
        }
        if let Expr::Local(_) = e {
            if !changed_later {
                return e;
            }
        } else if !early && !busy(&e) {
            return e;
        }
        let t = self.temp();
        self.value(e, t);
        Expr::Take(t)
    }

    /// For each of several things in the order they're worked out: does something after it
    /// need instructions, and does something after it hand a thing over to be changed?
    fn after(busy_each: &[bool], changes_each: &[bool]) -> Vec<(bool, bool)> {
        let mut out = vec![(false, false); busy_each.len()];
        let (mut b, mut c) = (false, false);
        for k in (0..busy_each.len()).rev() {
            out[k] = (b, c);
            b = b || busy_each[k];
            c = c || changes_each[k];
        }
        out
    }

    /// Several in the order they're worked out, each read before whatever comes after it.
    fn leaves(&mut self, all: Vec<Expr>) -> Vec<Expr> {
        let b: Vec<bool> = all.iter().map(busy).collect();
        let c: Vec<bool> = all.iter().map(changes).collect();
        let after = Self::after(&b, &c);
        all.into_iter().zip(after).map(|(e, (early, changed))| self.leaf(e, early, changed)).collect()
    }

    /// A place to put something, with whatever in it needs instructions worked out first
    /// (`early`: everything in it that's worked out at all).
    fn place(&mut self, p: Place, early: bool) -> Place {
        // (Once anything in it is worked out early, everything in it is, in order.)
        if !early && !busy_place(&p) {
            return p;
        }
        match p {
            Place::Local(s) => Place::Local(s),
            Place::Field(inner, k) => Place::Field(Box::new(self.place(*inner, true)), k),
            Place::Item(inner, index, line) => {
                let inner = self.place(*inner, true);
                Place::Item(Box::new(inner), Box::new(self.leaf(*index, true, true)), line)
            }
            Place::Entry(inner, key) => {
                let inner = self.place(*inner, true);
                Place::Entry(Box::new(inner), Box::new(self.leaf(*key, true, true)))
            }
        }
    }

    fn a_place(&mut self, p: Place) -> u32 {
        let p = self.place(p, false);
        self.places.push(p);
        self.places.len() as u32 - 1
    }

    /// What's handed to a function of Theos's own, in order.
    fn args(&mut self, args: Vec<Arg>) -> Vec<Arg> {
        let b: Vec<bool> = args
            .iter()
            .map(|a| match a {
                Arg::Value(e) => busy(e),
                Arg::Change(p) => busy_place(p),
            })
            .collect();
        let c: Vec<bool> = args
            .iter()
            .map(|a| match a {
                Arg::Value(e) => changes(e),
                Arg::Change(_) => true,
            })
            .collect();
        let after = Self::after(&b, &c);
        let mut out = Vec::with_capacity(args.len());
        for (a, (early, changed)) in args.into_iter().zip(after) {
            out.push(match a {
                Arg::Value(e) => Arg::Value(self.leaf(e, early, changed)),
                Arg::Change(p) => Arg::Change(self.place(p, early)),
            });
        }
        out
    }

    /// A value worked out into a place. (Only what begins with `and`, `or`, `or else`,
    /// `try` or `from` writes to the place before it's done: see `settled`.)
    fn value(&mut self, e: Expr, dst: u32) {
        // Nothing in it that needs instructions: the simple shapes have their own, and the
        // rest stays a tree.
        match e {
            // (`machine`'s words for bits are sums, and done as sums: by instructions, and
            // machine code. A word handed back to the interpreter each time stopped machine
            // code at every one, which an engine's loops are full of.)
            Expr::Kit(k, f, args, line) if bit_op(k, f).is_some() => {
                let Some((op, one)) = bit_op(k, f) else { return };
                let mut given = args.into_iter();
                let a = given.next().unwrap_or(Expr::Whole(0));
                let b = if one { Expr::Whole(-1) } else { given.next().unwrap_or(Expr::Whole(0)) };
                self.value(Expr::Binary(op, Box::new(a), Box::new(b), line), dst);
            }
            Expr::Local(s) => {
                if s != dst {
                    self.emit(Ins::Move(dst, s));
                }
            }
            Expr::Take(s) => {
                if s != dst {
                    self.emit(Ins::Take(dst, s));
                }
            }
            Expr::Whole(w) if i32::try_from(w).is_ok() => {
                self.emit(Ins::Small(dst, w as i32));
            }
            Expr::Truth(t) => {
                self.emit(Ins::Truth(dst, t));
            }
            Expr::Number(n) => {
                self.emit(Ins::Number(dst, n));
            }
            Expr::Binary(op, l, r, line) if sums(op) || (matches!(op, Op::Eq | Op::Ne) && self.comparable(&l) && self.comparable(&r)) => {
                if let (true, Some(k)) = (of_wholes(op), small(&r)) {
                    let a = self.operand(*l, false);
                    self.emit_at(Ins::BinaryK(op, dst, a, k), line);
                } else if let (true, Some(k)) = (of_numbers(op), short(&r)) {
                    let a = self.operand(*l, false);
                    self.emit_at(Ins::BinaryF(op, dst, a, k), line);
                } else {
                    let later = changes(&r);
                    let a = self.operand(*l, later);
                    let b = self.operand(*r, false);
                    self.emit_at(Ins::Binary(op, dst, a, b), line);
                }
            }
            Expr::Not(inner) => {
                let a = self.operand(*inner, false);
                self.emit(Ins::Not(dst, a));
            }
            Expr::And(l, r) => {
                self.value(*l, dst);
                let over = self.emit(Ins::Unless(dst, 0));
                self.value(*r, dst);
                let here = self.here();
                self.patch(over, here);
            }
            Expr::Or(l, r) => {
                self.value(*l, dst);
                let over = self.emit(Ins::If(dst, 0));
                self.value(*r, dst);
                let here = self.here();
                self.patch(over, here);
            }
            Expr::OrElse(l, r) => {
                self.value(*l, dst);
                let over = self.emit(Ins::IfSome(dst, 0));
                self.value(*r, dst);
                let here = self.here();
                self.patch(over, here);
            }
            Expr::Field(inner, k) if matches!(*inner, Expr::Local(_)) => {
                let Expr::Local(s) = *inner else { return };
                self.emit(Ins::Field(dst, s, k));
            }
            // (A field of a field: the outer one into a working place first, which is
            // emptied again at once, so that nothing holds the record a moment longer than
            // the instruction needs it: something still holding it would have it copied the
            // next time it's changed.)
            Expr::Field(inner, k) if reachable(&inner) => {
                let s = self.operand(*inner, false);
                self.emit(Ins::Field(dst, s, k));
                self.emit(Ins::Clear(s));
            }
            Expr::Item(list, index, line) if matches!(*list, Expr::Local(_)) && plain_index(&index) => {
                let Expr::Local(s) = *list else { return };
                let i = self.operand(*index, false);
                self.emit_at(Ins::Item(dst, s, i), line);
            }
            Expr::Item(list, index, line) if reachable(&list) && (plain_index(&index) || reachable(&index)) => {
                let i = self.operand(*index, false);
                let s = self.operand(*list, false);
                self.emit_at(Ins::Item(dst, s, i), line);
                self.emit(Ins::Clear(s));
            }
            Expr::Builtin(Builtin::Count, args, _) if matches!(args.first(), Some(Arg::Value(Expr::Local(_)))) && args.len() == 1 => {
                let Some(Arg::Value(Expr::Local(s))) = args.first() else { return };
                self.emit(Ins::Count(dst, *s));
            }
            Expr::Builtin(Builtin::Count, args, _) if matches!(args.first(), Some(Arg::Value(e)) if reachable(e)) && args.len() == 1 => {
                let Some(Arg::Value(e)) = args.into_iter().next() else { return };
                let s = self.operand(e, false);
                self.emit(Ins::Count(dst, s));
                self.emit(Ins::Clear(s));
            }
            Expr::Call(f, args, line) => self.call(f, args, line, dst),
            Expr::Builtin(Builtin::Ask, args, line) => {
                let question = match args.into_iter().next() {
                    Some(Arg::Value(e)) => self.operand(e, false),
                    _ => return,
                };
                self.emit_at(Ins::Ask(dst, question), line);
            }
            Expr::Kit(k, f, args, line) if kit::KITS[k as usize].functions[f as usize].waits != kit::Waits::Never => {
                let n = args.len().min(8);
                let at = self.temps(n as u32);
                for (j, a) in args.into_iter().take(n).enumerate() {
                    self.value(a, at + j as u32);
                }
                self.emit_at(Ins::Kit(k, f, n as u8, at, dst), line);
            }
            Expr::Try(inner, fallback, slot) => {
                let handler = self.emit(Ins::Try(0, slot));
                self.value(*inner, dst);
                self.emit(Ins::Tried);
                let over = self.emit(Ins::Jump(0));
                let caught = self.here();
                self.patch(handler, caught);
                self.value(*fallback, dst);
                let here = self.here();
                self.patch(over, here);
            }
            Expr::From(q) if !self.inner && pure::question(&q, &self.all.pure) => self.shared(*q, dst),
            Expr::From(q) if busy_query(&q) => self.query(*q, dst),
            e if !busy(&e) => {
                let tree = self.tree(e);
                self.emit(Ins::Eval(tree, dst));
            }
            // What's left has something in it that needs instructions: that's worked out
            // first, into working places, and the tree made over to read those.
            e => {
                let made = match e {
                    Expr::Binary(op, l, r, line) => {
                        let mut both = self.leaves(vec![*l, *r]);
                        let r = both.pop().unwrap_or(Expr::Nothing);
                        let l = both.pop().unwrap_or(Expr::Nothing);
                        Expr::Binary(op, Box::new(l), Box::new(r), line)
                    }
                    Expr::Neg(inner, n, line) => Expr::Neg(Box::new(self.leaf(*inner, false, false)), n, line),
                    Expr::Field(inner, k) => Expr::Field(Box::new(self.leaf(*inner, false, false)), k),
                    // (The item's number and the key are worked out before the list and
                    // the table, as the tree does it.)
                    Expr::Item(list, index, line) => {
                        let mut both = self.leaves(vec![*index, *list]);
                        let list = both.pop().unwrap_or(Expr::Nothing);
                        let index = both.pop().unwrap_or(Expr::Nothing);
                        Expr::Item(Box::new(list), Box::new(index), line)
                    }
                    Expr::Entry(table, key) => {
                        let mut both = self.leaves(vec![*key, *table]);
                        let table = both.pop().unwrap_or(Expr::Nothing);
                        let key = both.pop().unwrap_or(Expr::Nothing);
                        Expr::Entry(Box::new(table), Box::new(key))
                    }
                    Expr::Builtin(b, args, line) => Expr::Builtin(b, self.args(args), line),
                    Expr::Kit(k, f, args, line) => Expr::Kit(k, f, self.leaves(args), line),
                    Expr::Kept(name, ty, line) => Expr::Kept(Box::new(self.leaf(*name, false, false)), ty, line),
                    Expr::Record(r, fields) => Expr::Record(r, self.leaves(fields)),
                    Expr::Case(c, k, held) => Expr::Case(c, k, self.leaves(held)),
                    Expr::List(items) => Expr::List(self.leaves(items)),
                    Expr::Table(pairs) => {
                        let mut flat = Vec::with_capacity(pairs.len() * 2);
                        for (k, v) in pairs {
                            flat.push(k);
                            flat.push(v);
                        }
                        let mut flat = self.leaves(flat).into_iter();
                        let mut pairs = Vec::new();
                        while let (Some(k), Some(v)) = (flat.next(), flat.next()) {
                            pairs.push((k, v));
                        }
                        Expr::Table(pairs)
                    }
                    Expr::Pieces(pieces) => {
                        let b: Vec<bool> = pieces.iter().map(|p| matches!(p, TextPiece::Code(e) if busy(e))).collect();
                        let c: Vec<bool> = pieces.iter().map(|p| matches!(p, TextPiece::Code(e) if changes(e))).collect();
                        let after = Self::after(&b, &c);
                        let mut out = Vec::with_capacity(pieces.len());
                        for (p, (early, changed)) in pieces.into_iter().zip(after) {
                            out.push(match p {
                                TextPiece::Code(e) => TextPiece::Code(self.leaf(e, early, changed)),
                                lit => lit,
                            });
                        }
                        Expr::Pieces(out)
                    }
                    other => other,
                };
                let tree = self.tree(made);
                self.emit(Ins::Eval(tree, dst));
            }
        }
    }

    /// Can it be compared by an instruction: one of the function's names, or something
    /// that takes no room of its own?
    fn comparable(&self, e: &Expr) -> bool {
        matches!(e, Expr::Local(_)) || plain(e)
    }

    /// A value worked out into one of the function's own names, which what's worked out
    /// may read: nothing is written there until the value's whole.
    fn settled(&mut self, e: Expr, dst: u32) {
        if matches!(e, Expr::And(..) | Expr::Or(..) | Expr::OrElse(..) | Expr::Try(..) | Expr::From(_)) {
            let t = self.temp();
            self.value(e, t);
            self.emit(Ins::Take(dst, t));
        } else {
            self.value(e, dst);
        }
    }

    /// A call of one of the program's functions: its arguments into a row of working
    /// places (what's handed over to be changed is found, and taken when the call is
    /// made), then the call.
    fn call(&mut self, f: u32, args: Vec<Arg>, line: u32, dst: u32) {
        let at = self.temps(args.len() as u32);
        for (k, a) in args.into_iter().enumerate() {
            match a {
                Arg::Value(e) => self.value(e, at + k as u32),
                Arg::Change(p) => {
                    let p = self.a_place(p);
                    self.emit_at(Ins::Open(p), line);
                }
            }
        }
        self.emit_at(Ins::Call(f, at, dst), line);
    }

    /// A question whose parts only work values out: the cores may answer it between them.
    /// Its own instructions are made (for a core to run an item at a time), and here, the
    /// list worked out, an instruction that hands it to the cores if there's enough of it,
    /// followed by the question asked the ordinary way for when there isn't.
    fn shared(&mut self, q: Query, dst: u32) {
        let line = core::mem::replace(&mut self.line, q.line);
        let list = self.temp();
        let Query { slot, over, filter, sort, select, line: at } = q;
        self.value(over, list);
        let q = Query { slot, over: Expr::Take(list), filter, sort, select, line: at };
        // The question's own instructions, in a frame laid out as this function's is (so
        // what it reads of the function is where it always is): the two places after the
        // function's names are for what an item is sorted by and what's made of it.
        let (key, made) = (self.locals, self.locals + 1);
        let mut inner = Lower::new(self.locals, true, &mut *self.all);
        inner.types = self.types.clone();
        inner.inner = true;
        inner.line = at;
        inner.temps(2);
        let mut no = Vec::new();
        if let Some(filter) = q.filter.clone() {
            no = inner.jump_if(filter, false);
        }
        if let Some(sort) = q.sort.clone() {
            inner.value(sort, key);
        }
        match q.select.clone() {
            Some(select) => inner.value(select, made),
            None => {
                inner.emit(Ins::Move(made, slot));
            }
        }
        let yes = inner.temp();
        inner.value(Expr::Truth(true), yes);
        inner.emit(Ins::Return(yes));
        let here = inner.here();
        inner.patch_all(no, here);
        inner.emit(Ins::ReturnNothing);
        let chunk = inner.done();
        let share = Share { chunk: self.all.first + self.all.extra.len() as u32, slot, reads: pure::reads(&q), sorted: q.sort.is_some(), weight: pure::weight(&q), to: 0 };
        self.all.extra.push(chunk);
        self.shares.push(share);
        let which = self.shares.len() - 1;
        self.emit(Ins::Shared(which as u32, list, dst));
        if busy_query(&q) {
            self.query(q, dst);
        } else {
            let tree = self.tree(Expr::From(Box::new(q)));
            self.emit(Ins::Eval(tree, dst));
        }
        self.shares[which].to = self.here();
        self.line = line;
    }

    /// A question asked of a list, whose parts call the program's functions: a loop.
    fn query(&mut self, q: Query, dst: u32) {
        let line = core::mem::replace(&mut self.line, q.line);
        // The list and where the loop is in it; what each was sorted by; what was found.
        let list = self.temps(4);
        let (keys, found) = (list + 2, list + 3);
        self.value(q.over, list);
        self.emit(Ins::Small(list + 1, 0));
        let sorted = q.sort.is_some();
        let empty = self.tree(Expr::List(Vec::new()));
        if sorted {
            self.emit(Ins::Eval(empty, keys));
        }
        let empty = self.tree(Expr::List(Vec::new()));
        self.emit(Ins::Eval(empty, found));
        let top = self.here();
        let out = self.emit(Ins::EachNext(list, q.slot, 0));
        let mark = self.temp;
        if let Some(filter) = q.filter {
            let no = self.jump_if(filter, false);
            self.patch_all(no, top);
        }
        if let Some(sort) = q.sort {
            let t = self.temp();
            self.value(sort, t);
            self.emit(Ins::Push(keys, t));
        }
        match q.select {
            Some(select) => {
                let t = self.temp();
                self.value(select, t);
                self.emit(Ins::Push(found, t));
            }
            None => {
                self.emit(Ins::Push(found, q.slot));
            }
        }
        self.temp = mark;
        self.emit(Ins::Jump(top));
        let here = self.here();
        self.patch(out, here);
        self.emit(Ins::Clear(q.slot));
        self.emit(Ins::Clear(list));
        if sorted {
            self.emit(Ins::Sorted(dst, keys, found));
        } else {
            self.emit(Ins::Take(dst, found));
        }
        self.line = line;
    }

    // ---- which way to go ------------------------------------------------------------------------

    /// Instructions that go somewhere if a truth comes out as `sense`, and carry on if it
    /// doesn't: the jumps, to be pointed at where.
    fn jump_if(&mut self, e: Expr, sense: bool) -> Vec<usize> {
        match e {
            Expr::Truth(t) => {
                if t == sense {
                    vec![self.emit(Ins::Jump(0))]
                } else {
                    Vec::new()
                }
            }
            Expr::Not(inner) => self.jump_if(*inner, !sense),
            Expr::And(l, r) => {
                if sense {
                    let no = self.jump_if(*l, false);
                    let yes = self.jump_if(*r, true);
                    let here = self.here();
                    self.patch_all(no, here);
                    yes
                } else {
                    let mut no = self.jump_if(*l, false);
                    no.append(&mut self.jump_if(*r, false));
                    no
                }
            }
            Expr::Or(l, r) => {
                if sense {
                    let mut yes = self.jump_if(*l, true);
                    yes.append(&mut self.jump_if(*r, true));
                    yes
                } else {
                    let yes = self.jump_if(*l, true);
                    let no = self.jump_if(*r, false);
                    let here = self.here();
                    self.patch_all(yes, here);
                    no
                }
            }
            Expr::Binary(op, l, r, line) if compares(op) && (sums(op) || (self.comparable(&l) && self.comparable(&r))) => {
                let mark = self.temp;
                let at = if let (true, Some(k)) = (of_wholes(op), small(&r)) {
                    let a = self.operand(*l, false);
                    self.emit_at(if sense { Ins::IfOpK(op, a, k, 0) } else { Ins::UnlessOpK(op, a, k, 0) }, line)
                } else if let (Op::Eq | Op::Ne, Some(k)) = (op, small(&r)) {
                    let a = self.operand(*l, false);
                    self.emit_at(if sense { Ins::IfOpK(op, a, k, 0) } else { Ins::UnlessOpK(op, a, k, 0) }, line)
                } else if let (true, Some(k)) = (of_numbers(op), short(&r)) {
                    let a = self.operand(*l, false);
                    self.emit_at(if sense { Ins::IfOpF(op, a, k, 0) } else { Ins::UnlessOpF(op, a, k, 0) }, line)
                } else {
                    let later = changes(&r);
                    let a = self.operand(*l, later);
                    let b = self.operand(*r, false);
                    self.emit_at(if sense { Ins::IfOp(op, a, b, 0) } else { Ins::UnlessOp(op, a, b, 0) }, line)
                };
                self.temp = mark;
                vec![at]
            }
            e => {
                let mark = self.temp;
                let a = self.operand(e, false);
                self.temp = mark;
                vec![self.emit(if sense { Ins::If(a, 0) } else { Ins::Unless(a, 0) })]
            }
        }
    }

    // ---- statements ---------------------------------------------------------------------------

    fn block(&mut self, b: Block) {
        for (line, s) in b {
            let mark = self.temp;
            self.line = line;
            // (Stepped through: a line begins. A loop's own line begins at each round.)
            if self.all.stepping && !matches!(s, Stmt::While(..) | Stmt::Repeat(..) | Stmt::ForEach(..) | Stmt::ForEachEntry(..) | Stmt::ForEachChange(..) | Stmt::ForRange(..)) {
                self.emit(Ins::Line);
            }
            self.stmt(s, line);
            self.temp = mark;
        }
    }

    /// In a program that's stepped through: a loop's line, begun again at each round.
    fn round_line(&mut self, line: u32) {
        if self.all.stepping {
            self.emit_at(Ins::Line, line);
        }
    }

    /// What has to be closed on the way out of everything down to (and with) the innermost
    /// loop, or, for a `return`, out of everything.
    fn close(&mut self, all: bool) {
        let mut closes = Vec::new();
        for s in self.scopes.iter().rev() {
            match s {
                Scope::Open(close) => closes.push(*close),
                Scope::Loop { change, .. } => {
                    if !all {
                        break;
                    }
                    if *change {
                        closes.push(Ins::ChangeBack);
                        closes.push(Ins::ChangeClose);
                    }
                }
            }
        }
        for c in closes {
            self.emit(c);
        }
    }

    /// What's in something that's been opened, and its closing (which a `return` on the
    /// way does too).
    fn opened(&mut self, body: Block, close: Ins, line: u32) {
        self.scopes.push(Scope::Open(close));
        self.block(body);
        self.scopes.pop();
        self.line = line;
        self.emit(close);
    }

    /// A column or a row of a window, with what's in it.
    fn column(&mut self, body: Block, row: bool, line: u32) {
        self.emit(Ins::ColumnOpen);
        self.opened(body, Ins::ColumnClose(row), line);
    }

    /// A loop's body, and where its `leave`s and `skip`s are to go: the jumps.
    fn body(&mut self, body: Block, change: bool) -> (Vec<usize>, Vec<usize>) {
        self.scopes.push(Scope::Loop { leaves: Vec::new(), skips: Vec::new(), change });
        self.block(body);
        match self.scopes.pop() {
            Some(Scope::Loop { leaves, skips, .. }) => (leaves, skips),
            _ => (Vec::new(), Vec::new()),
        }
    }

    fn stmt(&mut self, s: Stmt, line: u32) {
        match s {
            Stmt::Let(slot, e) => self.value(e, slot),
            Stmt::Assign(p, e) => match p {
                Place::Local(slot) => self.settled(e, slot),
                // A variable's own field or item, straight there.
                Place::Field(inner, k) if matches!(*inner, Place::Local(_)) => {
                    let Place::Local(slot) = *inner else { return };
                    let v = self.operand(e, false);
                    self.emit(Ins::SetField(slot, k, v));
                }
                Place::Item(inner, index, at) if matches!(*inner, Place::Local(_)) && !changes(&index) => {
                    let Place::Local(slot) = *inner else { return };
                    // (The value first, then the item's number, as the tree does it.)
                    let later = busy(&index);
                    let v = self.operand(e, later);
                    let i = self.operand(*index, false);
                    self.emit_at(Ins::SetItem(slot, i, v), at);
                }
                p => {
                    let v = self.temp();
                    self.value(e, v);
                    let p = self.a_place(p);
                    self.emit(Ins::Put(p, v));
                }
            },
            Stmt::If(branches, otherwise) => {
                let mut ends = Vec::new();
                let last = branches.len();
                for (k, (cond, body)) in branches.into_iter().enumerate() {
                    let no = match cond {
                        Cond::Expr(e) => self.jump_if(e, false),
                        Cond::Have(slot, e) => {
                            let t = self.temp();
                            self.value(e, t);
                            let no = self.emit(Ins::IfNothing(t, 0));
                            self.emit(Ins::Take(slot, t));
                            vec![no]
                        }
                    };
                    self.block(body);
                    self.line = line;
                    // (Over the branches after it, if there are any.)
                    if k + 1 < last || otherwise.is_some() {
                        ends.push(self.emit(Ins::Jump(0)));
                    }
                    let here = self.here();
                    self.patch_all(no, here);
                }
                if let Some(body) = otherwise {
                    self.block(body);
                }
                let here = self.here();
                self.patch_all(ends, here);
            }
            Stmt::While(cond, body) => {
                let top = self.here();
                self.round_line(line);
                let mut out = self.jump_if(cond, false);
                self.emit(Ins::Round);
                let (mut leaves, skips) = self.body(body, false);
                self.line = line;
                self.emit(Ins::Jump(top));
                out.append(&mut leaves);
                let here = self.here();
                self.patch_all(out, here);
                self.patch_all(skips, top);
            }
            Stmt::Repeat(count, body, _) => {
                let left = self.temp();
                self.value(count, left);
                let top = self.here();
                self.round_line(line);
                let out = self.emit(Ins::RepeatNext(left, 0));
                let (mut leaves, skips) = self.body(body, false);
                self.line = line;
                self.emit(Ins::Jump(top));
                leaves.push(out);
                let here = self.here();
                self.patch_all(leaves, here);
                self.patch_all(skips, top);
            }
            Stmt::ForEach(slot, list, body) => {
                let at = self.temps(2);
                self.value(list, at);
                self.emit(Ins::Small(at + 1, 0));
                let top = self.here();
                self.round_line(line);
                let out = self.emit(Ins::EachNext(at, slot, 0));
                let (mut leaves, skips) = self.body(body, false);
                self.line = line;
                self.emit(Ins::Jump(top));
                leaves.push(out);
                let here = self.here();
                self.patch_all(leaves, here);
                self.patch_all(skips, top);
                self.emit(Ins::Clear(at));
            }
            Stmt::ForEachEntry(key, value, table, body) => {
                let at = self.temps(4);
                self.value(table, at);
                self.emit(Ins::Clear(at + 1));
                let top = self.here();
                self.round_line(line);
                let out = self.emit(Ins::EntryNext(at, 0));
                self.emit(Ins::Take(key, at + 2));
                self.emit(Ins::Take(value, at + 3));
                let (mut leaves, skips) = self.body(body, false);
                self.line = line;
                self.emit(Ins::Jump(top));
                leaves.push(out);
                let here = self.here();
                self.patch_all(leaves, here);
                self.patch_all(skips, top);
                self.emit(Ins::Clear(at));
                self.emit(Ins::Clear(at + 1));
            }
            Stmt::ForEachChange(slot, p, body) => {
                // (Where the list is one of the function's own names, the instructions
                // say so: machine code can go round such a loop.)
                let list = match &p {
                    Place::Local(list) => Some(*list),
                    _ => None,
                };
                let p = self.a_place(p);
                // (Three working places for how the loop stands, kept for as long as it
                // goes round.)
                let state = self.temps(3);
                self.emit(Ins::ChangeOpen(p, slot, state));
                let top = self.here();
                self.round_line(line);
                let named = list.filter(|_| slot < 1 << 16 && state < 1 << 16);
                let out = self.emit(match named {
                    Some(list) => Ins::ChangeNextIn(list, slot | state << 16, 0),
                    None => Ins::ChangeNext(0),
                });
                let (leaves, skips) = self.body(body, true);
                self.line = line;
                // A round's end (and where `skip` goes): the item back in, and round again.
                let back = self.here();
                self.emit(match named {
                    Some(list) => Ins::ChangeBackIn(list, slot | state << 16),
                    None => Ins::ChangeBack,
                });
                self.emit(Ins::Jump(top));
                // Where `leave` goes: the item back in, and the loop over.
                let left = self.here();
                if !leaves.is_empty() {
                    self.emit(Ins::ChangeBack);
                    self.emit(Ins::ChangeClose);
                }
                let here = self.here();
                self.patch(out, here);
                self.patch_all(leaves, left);
                self.patch_all(skips, back);
            }
            Stmt::ForRange(slot, from, to, step, body, _) => {
                let at = self.temps(3);
                self.value(from, at);
                self.value(to, at + 1);
                match step {
                    Some(e) => {
                        self.value(e, at + 2);
                        self.emit(Ins::RangeStart(at));
                    }
                    None => {
                        self.emit(Ins::Small(at + 2, 1));
                    }
                }
                let top = self.here();
                self.round_line(line);
                let out = self.emit(Ins::RangeNext(at, slot, 0));
                let (mut leaves, skips) = self.body(body, false);
                self.line = line;
                let on = self.here();
                self.emit(Ins::RangeStep(at, top));
                leaves.push(out);
                let here = self.here();
                self.patch_all(leaves, here);
                self.patch_all(skips, on);
            }
            Stmt::When(subject, arms, otherwise) => {
                let subject = self.operand(subject, false);
                let mut ends = Vec::new();
                for (patterns, body) in arms {
                    // Each pattern: on to the next unless it's this one; then to the body.
                    let mut hits = Vec::new();
                    for p in patterns {
                        let mark = self.temp;
                        match p {
                            Pattern::Case(k, slots) => {
                                let next = self.emit(Ins::UnlessCase(subject, k, 0));
                                for (i, slot) in slots.into_iter().enumerate() {
                                    self.emit(Ins::Held(slot, subject, i as u32));
                                }
                                hits.push(self.emit(Ins::Jump(0)));
                                let here = self.here();
                                self.patch(next, here);
                            }
                            Pattern::Whole(w) => match i32::try_from(w) {
                                Ok(k) => hits.push(self.emit(Ins::IfOpK(Op::Eq, subject, k, 0))),
                                Err(_) => {
                                    let t = self.temp();
                                    self.value(Expr::Whole(w), t);
                                    hits.push(self.emit(Ins::IfOp(Op::Eq, subject, t, 0)));
                                }
                            },
                            Pattern::Text(words) => {
                                let t = self.temp();
                                self.value(Expr::Text(super::share::Counted::new(alloc::string::String::from(&*words))), t);
                                hits.push(self.emit(Ins::IfOp(Op::Eq, subject, t, 0)));
                                self.emit(Ins::Clear(t));
                            }
                            Pattern::Truth(true) => hits.push(self.emit(Ins::If(subject, 0))),
                            Pattern::Truth(false) => hits.push(self.emit(Ins::Unless(subject, 0))),
                        }
                        self.temp = mark;
                    }
                    let next = self.emit(Ins::Jump(0));
                    let here = self.here();
                    self.patch_all(hits, here);
                    self.block(body);
                    self.line = line;
                    ends.push(self.emit(Ins::Jump(0)));
                    let here = self.here();
                    self.patch(next, here);
                }
                if let Some(body) = otherwise {
                    self.block(body);
                    self.line = line;
                }
                let here = self.here();
                self.patch_all(ends, here);
                if self.is_temp(subject) {
                    self.emit(Ins::Clear(subject));
                }
            }
            Stmt::Return(value) => {
                let leaving = self.scopes.iter().any(|s| matches!(s, Scope::Open(_) | Scope::Loop { change: true, .. }));
                let at = value.map(|e| {
                    // (What's given back is worked out before anything is closed.)
                    if leaving || self.window {
                        let t = self.temp();
                        self.value(e, t);
                        t
                    } else {
                        self.operand(e, false)
                    }
                });
                self.close(true);
                if self.window {
                    let out = self.emit(Ins::Jump(0));
                    self.returns.push(out);
                } else {
                    self.emit(match at {
                        Some(at) => Ins::Return(at),
                        None => Ins::ReturnNothing,
                    });
                }
            }
            Stmt::Leave | Stmt::Skip => {
                self.close(false);
                let at = self.emit(Ins::Jump(0));
                let leave = matches!(s, Stmt::Leave);
                for scope in self.scopes.iter_mut().rev() {
                    if let Scope::Loop { leaves, skips, .. } = scope {
                        if leave {
                            leaves.push(at);
                        } else {
                            skips.push(at);
                        }
                        break;
                    }
                }
            }
            Stmt::Show(e) => {
                let v = self.operand(e, false);
                self.emit(Ins::Show(v));
            }
            Stmt::Fail(e) => {
                let v = self.operand(e, false);
                self.emit(Ins::Fail(v));
            }
            Stmt::Expr(e) => match e {
                Expr::Call(f, args, at) => self.call(f, args, at, NOWHERE),
                // (Something added to the end of one of the function's own lists: an
                // instruction of its own, the value worked out first.)
                Expr::Builtin(Builtin::Add, args, _) if matches!(args.as_slice(), [Arg::Change(Place::Local(_)), Arg::Value(_)]) => {
                    let mut given = args.into_iter();
                    let (Some(Arg::Change(Place::Local(list))), Some(Arg::Value(x))) = (given.next(), given.next()) else { return };
                    let v = self.operand(x, false);
                    self.emit(Ins::Push(list, v));
                }
                e if !busy(&e) => {
                    let tree = self.tree(e);
                    self.emit(Ins::Do(tree));
                }
                e => {
                    let t = self.temp();
                    self.value(e, t);
                    self.emit(Ins::Clear(t));
                }
            },
            Stmt::Try(call, slot, body) => {
                let handler = self.emit(Ins::Try(0, slot));
                let t = self.temp();
                self.value(call, t);
                self.emit(Ins::Clear(t));
                self.emit(Ins::Tried);
                let over = self.emit(Ins::Jump(0));
                let caught = self.here();
                self.patch(handler, caught);
                self.block(body);
                let here = self.here();
                self.patch(over, here);
            }
            Stmt::Column(body) => self.column(body, false, line),
            Stmt::Row(body) => self.column(body, true, line),
            Stmt::Label(words) => {
                let w = self.operand(words, false);
                self.emit(Ins::Label(w));
            }
            Stmt::Button(words, does, floor) => {
                let w = self.operand(words, false);
                self.emit(Ins::Button(w, does, floor));
            }
            Stmt::Field(words, slot, lines) => {
                let w = self.operand(words, false);
                self.emit(Ins::TypeOn(w, slot, lines));
            }
            Stmt::Slider(words, least, most, slot, whole) => {
                let w = self.operand(words, false);
                // (The least and the most in two places side by side.)
                let at = self.temps(2);
                self.value(least, at);
                self.value(most, at + 1);
                self.emit(Ins::Slider(w, at, slot | if whole { 1 << 31 } else { 0 }));
            }
            Stmt::Tick(words, slot) => {
                let w = self.operand(words, false);
                self.emit(Ins::Tick(w, slot));
            }
            Stmt::Space => {
                self.emit(Ins::Space);
            }
            Stmt::Every(seconds, does, floor) => {
                let every = self.operand(seconds, false);
                self.emit(Ins::Every(every, does, floor));
            }
            Stmt::Pick(words, slot) => {
                let w = self.operand(words, false);
                self.emit(Ins::Pick(w, slot));
            }
            Stmt::Typed(does, floor, at) => {
                self.emit(Ins::Typed(does, floor, at));
            }
            Stmt::Canvas(wide, tall, draws, held) => {
                self.emit(Ins::CanvasOpen(wide, tall));
                let (does, floor, at) = held[0].unwrap_or((NOWHERE, 0, 0));
                // (What the pointer held down and let go do is said just before the end.)
                self.scopes.push(Scope::Open(Ins::CanvasClose(does, floor, at)));
                self.block(draws);
                self.scopes.pop();
                self.line = line;
                for (k, h) in held.iter().enumerate().skip(1) {
                    if let Some((does, floor, at)) = h {
                        self.emit(Ins::CanvasHeld(*does, *floor, *at | if k == 2 { 1 << 31 } else { 0 }));
                    }
                }
                self.emit(Ins::CanvasClose(does, floor, at));
            }
            Stmt::Window(title, wide, tall, inside, slot, which) => {
                // (The title into a place of its own, which stays until the window's end.)
                let words = self.temp();
                self.value(title, words);
                self.emit(Ins::ColumnOpen);
                self.opened(inside, Ins::WindowClose(words, wide << 20 | tall << 8 | which, slot), line);
            }
            Stmt::Dialog(title, inside) => {
                // (The title into a place of its own, which stays until the dialog is closed.)
                let words = self.temp();
                self.value(title, words);
                self.emit(Ins::ColumnOpen);
                self.opened(inside, Ins::DialogClose(words), line);
            }
            Stmt::Menu(name, items) => {
                let words = self.temp();
                self.value(name, words);
                self.emit(Ins::ColumnOpen);
                for (at, label, does, floor) in items {
                    let mark = self.temp;
                    self.line = at;
                    let w = self.operand(label, false);
                    self.emit(Ins::Button(w, does, floor));
                    self.temp = mark;
                }
                self.line = line;
                self.emit(Ins::MenuClose(words));
            }
            Stmt::Together(started) => {
                // What each is handed is worked out first, in the order written; then
                // they're all started, and this waits for them.
                let mut rows = Vec::with_capacity(started.len());
                for s in started {
                    self.line = s.line;
                    let at = self.temps(s.args.len() as u32);
                    for (k, a) in s.args.into_iter().enumerate() {
                        self.value(a, at + k as u32);
                    }
                    rows.push((s.function, at, s.into.unwrap_or(NOWHERE), s.line));
                }
                for (f, at, into, at_line) in rows {
                    self.emit_at(Ins::Start(f, at, into), at_line);
                }
                self.line = line;
                self.emit(Ins::Join);
            }
        }
    }
}

/// An item's number that an instruction can read where it is.
fn plain_index(e: &Expr) -> bool {
    matches!(e, Expr::Local(_)) || plain(e)
}
