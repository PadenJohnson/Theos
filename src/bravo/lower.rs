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

use super::code::{App, Arg, Block, Builtin, Chunk, Code, Cond, Expr, Function, Ins, Kind, Op, Pattern, Place, Query, Share, Stmt, TextPiece, Type, NOWHERE};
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
    let fields = code.records.iter().map(|r| r.fields.iter().map(|f| f.1.clone()).collect()).collect();
    // (Small functions are written into the functions that call them, where nothing a
    // person looks at depends on there being a call: not when the program's to be stepped
    // through.)
    let inline: Vec<Option<Callee>> = if code.stepping { Vec::new() } else { code.functions.iter().enumerate().map(|(k, f)| inlinable(f, k as u32)).collect() };
    let returns = code.functions.iter().map(|f| kind_of(&f.returns)).collect();
    let constant_types = core::mem::take(&mut code.constant_types);
    let mut all = All { pure: pure::functions(code), first: first as u32, extra: Vec::new(), fields, stepping: code.stepping, inline, constants: code.constants.len() as u32, hoisted: Vec::new(), constant_types, returns };
    let all = &mut all;
    let mut chunks = Vec::with_capacity(first);
    for f in &mut code.functions {
        let room = inline_room(&f.body, &all.inline, 0);
        // (The places what's written in takes, as few as there can be: copies of the same
        // function one after another share them. How many that comes to is found by
        // turning the function into instructions once to see, and what that made is put
        // back; then again, with that many.)
        let room = if room == 0 {
            0
        } else {
            let (extra, hoisted) = (all.extra.len(), all.hoisted.len());
            let mut l = Lower::new(f.slots + room, false, all);
            l.types = f.types.clone();
            l.types.resize((f.slots + room) as usize, Type::Unit);
            (l.next_extra, l.extra_end, l.extra_most) = (f.slots, f.slots + room, f.slots);
            l.line = f.line;
            l.block(f.body.clone());
            let used = l.extra_most.max(f.slots) - f.slots;
            let working = l.most.saturating_sub(f.slots + room);
            all.extra.truncate(extra);
            all.hoisted.truncate(hoisted);
            all.constant_types.truncate(all.constants as usize + hoisted);
            // (Copies that would make the frame too big for machine code (`native::PLACES`)
            // are left as calls: machine code for the whole function is worth more. Room
            // for fewer copies then, and a margin for the working places they'd have used.)
            let fits = super::native::PLACES.saturating_sub(f.slots + working + 8);
            if f.slots + used.min(room) + working > super::native::PLACES {
                fits.min(used).min(room)
            } else {
                used.min(room)
            }
        };
        let mut l = Lower::new(f.slots + room, false, all);
        l.types = core::mem::take(&mut f.types);
        // (The parameters' types are kept: what an app hands one of Theos's parts is held
        // to them, `parts::ask`.)
        f.types = l.types.iter().take(f.params.len()).cloned().collect();
        l.types.resize((f.slots + room) as usize, Type::Unit);
        (l.next_extra, l.extra_end) = (f.slots, f.slots + room);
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
    // (Lists written out in full, made once as the program starts, after its own `let`s.)
    code.constants.extend(core::mem::take(&mut all.hoisted).into_iter().map(|e| (0, e)));
}

/// What turning every function into instructions shares: which functions only work values
/// out, and the instructions made for questions that can be shared out over the cores
/// (they go after everything else's: the first's place, and the ones made so far).
struct All {
    pure: Vec<bool>,
    first: u32,
    extra: Vec<Chunk>,
    fields: Vec<Vec<Type>>,
    /// The program is to be stepped through: each line begins with `Ins::Line`.
    stepping: bool,
    /// For each function, its body and what goes with it if it's small and plain enough to
    /// be written into the functions that call it (`Lower::inline`).
    inline: Vec<Option<Callee>>,
    /// Lists written out in full (every item a number, a truth or a text written out),
    /// made once as the program starts instead of each time they're come to: how many
    /// constants the program had, and those added after them. (A list that's shared is
    /// copied before it's changed, so sharing one can't be seen.)
    constants: u32,
    hoisted: Vec<Expr>,
    /// What type each of the program's own values is (those made as it starts), then each list
    /// in `hoisted`.
    constant_types: Vec<Type>,
    /// What kind of value each function gives back, by its type.
    returns: Vec<Kind>,
}

/// A function to be written into its callers: its body, which of its parameters are
/// `change` ones, how many places its frame has, their types, and which of its names it
/// changes (sets, or a part of, or hands over to be changed).
#[derive(Clone)]
pub struct Callee {
    pub body: Block,
    /// How many statements and values it has.
    pub size: usize,
    pub params: Vec<bool>,
    pub slots: u32,
    pub types: Vec<Type>,
    pub changed: Vec<u32>,
}

/// The names a block changes: set, a part set, handed over to be changed, or given a
/// value by a loop, a `have`, a `try` or a `when`.
///
/// (This and the other questions asked of a function's lines and of a value before
/// instructions are made, down to `plain_index`, can be asked from outside: the compiler
/// in Bravo answers the same ones, `src/parts/compiler_asked.bravo`, and `tools/bravotest`
/// holds its answers to these.)
pub fn changed_names(b: &Block, out: &mut Vec<u32>) {
    fn root(p: &Place) -> u32 {
        match p {
            Place::Local(s) => *s,
            Place::Field(inner, _) | Place::Item(inner, ..) | Place::Entry(inner, _) => root(inner),
        }
    }
    fn expr(x: &Expr, out: &mut Vec<u32>) {
        match x {
            Expr::Call(_, a, _) | Expr::Builtin(_, a, _) => {
                for a in a {
                    match a {
                        Arg::Value(x) => expr(x, out),
                        Arg::Change(p) => {
                            out.push(root(p));
                            place(p, out);
                        }
                    }
                }
            }
            Expr::Kit(_, _, v, _) | Expr::Record(_, v) | Expr::Case(_, _, v) | Expr::List(v) => v.iter().for_each(|x| expr(x, out)),
            Expr::Table(pairs) => pairs.iter().for_each(|(k, v)| {
                expr(k, out);
                expr(v, out);
            }),
            Expr::Pieces(pieces) => pieces.iter().for_each(|p| {
                if let TextPiece::Code(x) = p {
                    expr(x, out);
                }
            }),
            Expr::Kept(a, _, _) | Expr::Field(a, _) | Expr::Neg(a, _, _) | Expr::Not(a) => expr(a, out),
            Expr::Try(a, b, s) => {
                out.push(*s);
                expr(a, out);
                expr(b, out);
            }
            Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::Binary(_, a, b, _) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) => {
                expr(a, out);
                expr(b, out);
            }
            Expr::From(q) => {
                out.push(q.slot);
                expr(&q.over, out);
                [&q.filter, &q.sort, &q.select].into_iter().flatten().for_each(|x| expr(x, out));
            }
            _ => {}
        }
    }
    fn place(p: &Place, out: &mut Vec<u32>) {
        match p {
            Place::Local(_) => {}
            Place::Field(inner, _) => place(inner, out),
            Place::Item(inner, x, _) | Place::Entry(inner, x) => {
                place(inner, out);
                expr(x, out);
            }
        }
    }
    for (_, s) in b {
        match s {
            Stmt::Let(slot, x) => {
                out.push(*slot);
                expr(x, out);
            }
            Stmt::Assign(p, x) => {
                out.push(root(p));
                place(p, out);
                expr(x, out);
            }
            Stmt::Show(x) | Stmt::Fail(x) | Stmt::Expr(x) | Stmt::Label(x) => expr(x, out),
            Stmt::If(arms, otherwise) => {
                for (c, b) in arms {
                    match c {
                        Cond::Expr(x) => expr(x, out),
                        Cond::Have(slot, x) => {
                            out.push(*slot);
                            expr(x, out);
                        }
                    }
                    changed_names(b, out);
                }
                if let Some(b) = otherwise {
                    changed_names(b, out);
                }
            }
            Stmt::While(x, b) | Stmt::Repeat(x, b, _) => {
                expr(x, out);
                changed_names(b, out);
            }
            Stmt::ForEach(slot, x, b) | Stmt::Try(x, slot, b) => {
                out.push(*slot);
                expr(x, out);
                changed_names(b, out);
            }
            Stmt::ForEachEntry(k, v, x, b) => {
                out.extend([*k, *v]);
                expr(x, out);
                changed_names(b, out);
            }
            Stmt::ForEachChange(slot, p, b) => {
                out.extend([*slot, root(p)]);
                place(p, out);
                changed_names(b, out);
            }
            Stmt::ForRange(slot, a, z, step, b, _) => {
                out.push(*slot);
                expr(a, out);
                expr(z, out);
                if let Some(x) = step {
                    expr(x, out);
                }
                changed_names(b, out);
            }
            Stmt::When(x, arms, otherwise) => {
                expr(x, out);
                for (patterns, b) in arms {
                    for p in patterns {
                        if let Pattern::Case(_, held) = p {
                            out.extend(held.iter().copied());
                        }
                    }
                    changed_names(b, out);
                }
                if let Some(b) = otherwise {
                    changed_names(b, out);
                }
            }
            Stmt::Return(Some(x)) => expr(x, out),
            _ => {}
        }
    }
}

/// At most this many statements and values in a function written into its callers; at
/// most this many places in its frame; and written in at most this deep (a function written
/// into one that's being written in).
const INLINE_SIZE: usize = 160;
const INLINE_SLOTS: u32 = 40;
const INLINE_DEEP: usize = 2;
/// And written into one function at most this many times, outside its loops, unless it's
/// no bigger than this: a long function calling the same small one again and again (the
/// holidays' rules) would otherwise carry a copy for every call, and its machine code be
/// many times as long, for calls made once each.
const INLINE_COPIES: u32 = 3;
const INLINE_TINY: usize = 12;

/// Can this function be written into its callers? Small, and only of what can be: not a
/// `for each change` (whose items, out of the list while it goes round, a failure would
/// leave out), a question (which has places of its own in a frame laid out as its
/// function's), a window's parts, or a call of itself.
pub fn inlinable(f: &Function, me: u32) -> Option<Callee> {
    let mut size = 0usize;
    if f.slots > INLINE_SLOTS || !plain_block(&f.body, me, &mut size) || size > INLINE_SIZE {
        return None;
    }
    let mut changed = Vec::new();
    changed_names(&f.body, &mut changed);
    Some(Callee { body: f.body.clone(), size, params: f.params.clone(), slots: f.slots, types: f.types.clone(), changed })
}

fn plain_block(b: &Block, me: u32, size: &mut usize) -> bool {
    b.iter().all(|(_, s)| plain_stmt(s, me, size))
}

fn plain_stmt(s: &Stmt, me: u32, size: &mut usize) -> bool {
    *size += 1;
    let e = |x: &Expr, size: &mut usize| plain_expr(x, me, size);
    match s {
        Stmt::Let(_, x) | Stmt::Show(x) | Stmt::Fail(x) | Stmt::Expr(x) => e(x, size),
        Stmt::Assign(p, x) => plain_place(p, me, size) && e(x, size),
        Stmt::If(arms, otherwise) => {
            arms.iter().all(|(c, b)| {
                (match c {
                    Cond::Expr(x) | Cond::Have(_, x) => e(x, size),
                }) && plain_block(b, me, size)
            }) && otherwise.as_ref().is_none_or(|b| plain_block(b, me, size))
        }
        Stmt::While(x, b) | Stmt::Repeat(x, b, _) | Stmt::ForEach(_, x, b) | Stmt::ForEachEntry(_, _, x, b) | Stmt::Try(x, _, b) => e(x, size) && plain_block(b, me, size),
        Stmt::ForRange(_, a, z, step, b, _) => e(a, size) && e(z, size) && step.as_ref().is_none_or(|x| e(x, size)) && plain_block(b, me, size),
        Stmt::When(x, arms, otherwise) => e(x, size) && arms.iter().all(|(_, b)| plain_block(b, me, size)) && otherwise.as_ref().is_none_or(|b| plain_block(b, me, size)),
        Stmt::Return(x) => x.as_ref().is_none_or(|x| e(x, size)),
        Stmt::Leave | Stmt::Skip => true,
        _ => false,
    }
}

fn plain_place(p: &Place, me: u32, size: &mut usize) -> bool {
    match p {
        Place::Local(_) => true,
        Place::Field(inner, _) => plain_place(inner, me, size),
        Place::Item(inner, x, _) | Place::Entry(inner, x) => plain_place(inner, me, size) && plain_expr(x, me, size),
    }
}

fn plain_expr(x: &Expr, me: u32, size: &mut usize) -> bool {
    *size += 1;
    let args = |a: &[Arg], size: &mut usize| {
        a.iter().all(|a| match a {
            Arg::Value(x) => plain_expr(x, me, size),
            Arg::Change(p) => plain_place(p, me, size),
        })
    };
    match x {
        Expr::From(_) | Expr::Take(_) => false,
        Expr::Call(f, _, _) if *f == me => false,
        Expr::Call(_, a, _) | Expr::Builtin(_, a, _) => args(a, size),
        Expr::Kit(_, _, v, _) | Expr::Record(_, v) | Expr::Case(_, _, v) | Expr::List(v) => v.iter().all(|x| plain_expr(x, me, size)),
        Expr::Table(pairs) => pairs.iter().all(|(k, v)| plain_expr(k, me, size) && plain_expr(v, me, size)),
        Expr::Pieces(pieces) => pieces.iter().all(|p| match p {
            TextPiece::Code(x) => plain_expr(x, me, size),
            TextPiece::Lit(_) => true,
        }),
        Expr::Kept(a, _, _) | Expr::Field(a, _) | Expr::Neg(a, _, _) | Expr::Not(a) => plain_expr(a, me, size),
        Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::Binary(_, a, b, _) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) | Expr::Try(a, b, _) => plain_expr(a, me, size) && plain_expr(b, me, size),
        _ => true,
    }
}

/// How many places of its own a function needs for what's written into it: each call of a
/// function to be written in, its frame, and what's written into that in turn.
pub fn inline_room(b: &Block, inline: &[Option<Callee>], deep: usize) -> u32 {
    if deep >= INLINE_DEEP {
        return 0;
    }
    let mut room = 0;
    each_call(b, &mut |f| {
        if let Some(Some(c)) = inline.get(f as usize) {
            room += c.slots + inline_room(&c.body, inline, deep + 1);
        }
    });
    room
}

/// Every call of one of the program's functions in a block, wherever it stands.
pub fn each_call(b: &Block, f: &mut dyn FnMut(u32)) {
    fn expr(x: &Expr, f: &mut dyn FnMut(u32)) {
        match x {
            Expr::Call(g, a, _) => {
                f(*g);
                args(a, f);
            }
            Expr::Builtin(_, a, _) => args(a, f),
            Expr::Kit(_, _, v, _) | Expr::Record(_, v) | Expr::Case(_, _, v) | Expr::List(v) => v.iter().for_each(|x| expr(x, f)),
            Expr::Table(pairs) => pairs.iter().for_each(|(k, v)| {
                expr(k, f);
                expr(v, f);
            }),
            Expr::Pieces(pieces) => pieces.iter().for_each(|p| {
                if let TextPiece::Code(x) = p {
                    expr(x, f);
                }
            }),
            Expr::Kept(a, _, _) | Expr::Field(a, _) | Expr::Neg(a, _, _) | Expr::Not(a) => expr(a, f),
            Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::Binary(_, a, b, _) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) | Expr::Try(a, b, _) => {
                expr(a, f);
                expr(b, f);
            }
            Expr::From(q) => {
                expr(&q.over, f);
                [&q.filter, &q.sort, &q.select].into_iter().flatten().for_each(|x| expr(x, f));
            }
            _ => {}
        }
    }
    fn args(a: &[Arg], f: &mut dyn FnMut(u32)) {
        for a in a {
            match a {
                Arg::Value(x) => expr(x, f),
                Arg::Change(p) => place(p, f),
            }
        }
    }
    fn place(p: &Place, f: &mut dyn FnMut(u32)) {
        match p {
            Place::Local(_) => {}
            Place::Field(inner, _) => place(inner, f),
            Place::Item(inner, x, _) | Place::Entry(inner, x) => {
                place(inner, f);
                expr(x, f);
            }
        }
    }
    fn block(b: &Block, f: &mut dyn FnMut(u32)) {
        for (_, s) in b {
            match s {
                Stmt::Let(_, x) | Stmt::Show(x) | Stmt::Fail(x) | Stmt::Expr(x) | Stmt::Label(x) => expr(x, f),
                Stmt::Assign(p, x) => {
                    place(p, f);
                    expr(x, f);
                }
                Stmt::If(arms, otherwise) => {
                    for (c, b) in arms {
                        match c {
                            Cond::Expr(x) | Cond::Have(_, x) => expr(x, f),
                        }
                        block(b, f);
                    }
                    if let Some(b) = otherwise {
                        block(b, f);
                    }
                }
                Stmt::While(x, b) | Stmt::Repeat(x, b, _) | Stmt::ForEach(_, x, b) | Stmt::ForEachEntry(_, _, x, b) | Stmt::Try(x, _, b) => {
                    expr(x, f);
                    block(b, f);
                }
                Stmt::ForEachChange(_, p, b) => {
                    place(p, f);
                    block(b, f);
                }
                Stmt::ForRange(_, a, z, step, b, _) => {
                    expr(a, f);
                    expr(z, f);
                    if let Some(x) = step {
                        expr(x, f);
                    }
                    block(b, f);
                }
                Stmt::When(x, arms, otherwise) => {
                    expr(x, f);
                    arms.iter().for_each(|(_, b)| block(b, f));
                    if let Some(b) = otherwise {
                        block(b, f);
                    }
                }
                Stmt::Return(Some(x)) => expr(x, f),
                _ => {}
            }
        }
    }
    block(b, f);
}

/// A function's body with its places moved to where its caller has them (`map`: for each
/// of its places, the caller's).
fn renamed(b: Block, map: &[u32]) -> Block {
    let m = |s: u32| map.get(s as usize).copied().unwrap_or(s);
    fn expr(x: Expr, m: &dyn Fn(u32) -> u32) -> Expr {
        let bx = |a: Box<Expr>| Box::new(expr(*a, m));
        let v = |v: Vec<Expr>| v.into_iter().map(|x| expr(x, m)).collect::<Vec<_>>();
        match x {
            Expr::Local(s) => Expr::Local(m(s)),
            Expr::Call(g, a, l) => Expr::Call(g, args(a, m), l),
            Expr::Builtin(b, a, l) => Expr::Builtin(b, args(a, m), l),
            Expr::Kit(k, f, a, l) => Expr::Kit(k, f, v(a), l),
            Expr::Record(r, a) => Expr::Record(r, v(a)),
            Expr::Case(c, k, a) => Expr::Case(c, k, v(a)),
            Expr::List(a) => Expr::List(v(a)),
            Expr::Table(pairs) => Expr::Table(pairs.into_iter().map(|(k, x)| (expr(k, m), expr(x, m))).collect()),
            Expr::Pieces(pieces) => Expr::Pieces(
                pieces
                    .into_iter()
                    .map(|p| match p {
                        TextPiece::Code(x) => TextPiece::Code(expr(x, m)),
                        lit => lit,
                    })
                    .collect(),
            ),
            Expr::Kept(a, t, l) => Expr::Kept(bx(a), t, l),
            Expr::Field(a, k) => Expr::Field(bx(a), k),
            Expr::Neg(a, n, l) => Expr::Neg(bx(a), n, l),
            Expr::Not(a) => Expr::Not(bx(a)),
            Expr::Item(a, b, l) => Expr::Item(bx(a), bx(b), l),
            Expr::Entry(a, b) => Expr::Entry(bx(a), bx(b)),
            Expr::Binary(op, a, b, l) => Expr::Binary(op, bx(a), bx(b), l),
            Expr::And(a, b) => Expr::And(bx(a), bx(b)),
            Expr::Or(a, b) => Expr::Or(bx(a), bx(b)),
            Expr::OrElse(a, b) => Expr::OrElse(bx(a), bx(b)),
            Expr::Try(a, b, s) => Expr::Try(bx(a), bx(b), m(s)),
            other => other,
        }
    }
    fn args(a: Vec<Arg>, m: &dyn Fn(u32) -> u32) -> Vec<Arg> {
        a.into_iter()
            .map(|a| match a {
                Arg::Value(x) => Arg::Value(expr(x, m)),
                Arg::Change(p) => Arg::Change(place(p, m)),
            })
            .collect()
    }
    fn place(p: Place, m: &dyn Fn(u32) -> u32) -> Place {
        match p {
            Place::Local(s) => Place::Local(m(s)),
            Place::Field(inner, k) => Place::Field(Box::new(place(*inner, m)), k),
            Place::Item(inner, x, l) => Place::Item(Box::new(place(*inner, m)), Box::new(expr(*x, m)), l),
            Place::Entry(inner, x) => Place::Entry(Box::new(place(*inner, m)), Box::new(expr(*x, m))),
        }
    }
    fn block(b: Block, m: &dyn Fn(u32) -> u32) -> Block {
        b.into_iter()
            .map(|(line, s)| {
                let s = match s {
                    Stmt::Let(s, x) => Stmt::Let(m(s), expr(x, m)),
                    Stmt::Assign(p, x) => Stmt::Assign(place(p, m), expr(x, m)),
                    Stmt::If(arms, otherwise) => Stmt::If(
                        arms.into_iter()
                            .map(|(c, b)| {
                                (
                                    match c {
                                        Cond::Expr(x) => Cond::Expr(expr(x, m)),
                                        Cond::Have(s, x) => Cond::Have(m(s), expr(x, m)),
                                    },
                                    block(b, m),
                                )
                            })
                            .collect(),
                        otherwise.map(|b| block(b, m)),
                    ),
                    Stmt::While(x, b) => Stmt::While(expr(x, m), block(b, m)),
                    Stmt::Repeat(x, b, l) => Stmt::Repeat(expr(x, m), block(b, m), l),
                    Stmt::ForEach(s, x, b) => Stmt::ForEach(m(s), expr(x, m), block(b, m)),
                    Stmt::ForEachEntry(k, v, x, b) => Stmt::ForEachEntry(m(k), m(v), expr(x, m), block(b, m)),
                    Stmt::ForRange(s, a, z, step, b, l) => Stmt::ForRange(m(s), expr(a, m), expr(z, m), step.map(|x| expr(x, m)), block(b, m), l),
                    Stmt::When(x, arms, otherwise) => Stmt::When(
                        expr(x, m),
                        arms.into_iter()
                            .map(|(ps, b)| {
                                (
                                    ps.into_iter()
                                        .map(|p| match p {
                                            Pattern::Case(c, held) => Pattern::Case(c, held.into_iter().map(m).collect()),
                                            other => other,
                                        })
                                        .collect(),
                                    block(b, m),
                                )
                            })
                            .collect(),
                        otherwise.map(|b| block(b, m)),
                    ),
                    Stmt::Return(x) => Stmt::Return(x.map(|x| expr(x, m))),
                    Stmt::Show(x) => Stmt::Show(expr(x, m)),
                    Stmt::Fail(x) => Stmt::Fail(expr(x, m)),
                    Stmt::Expr(x) => Stmt::Expr(expr(x, m)),
                    Stmt::Try(x, s, b) => Stmt::Try(expr(x, m), m(s), block(b, m)),
                    other => other,
                };
                (line, s)
            })
            .collect()
    }
    block(b, &m)
}

/// A record's whole-number fields a loop can keep in places of its own while it goes round
/// (its condition and body): each the record's name, the field, and whether the loop
/// writes it. Only for a loop with one way out, its condition (no call, `fail`, `return`,
/// `leave` or `try` in it, nothing that waits, nothing of a window's), and only records the
/// loop uses by those fields alone (read, or set), so each field's own place stands for it
/// until the loop's done, when the fields set are written back. (A stop ends the program,
/// so nothing sees the record in between.)
fn loop_fields(cond: &Expr, body: &Block, own: Option<u32>, types: &[Type], fields: &[Vec<Type>], locals: u32) -> Vec<(u32, u32, bool)> {
    struct Seen {
        bad: bool,
        whole: Vec<u32>,
        used: Vec<(u32, u32, bool)>,
    }
    let record = |s: u32| -> Option<usize> {
        match types.get(s as usize) {
            Some(Type::Record(r)) if s < locals => Some(*r),
            _ => None,
        }
    };
    let whole_field = |s: u32, k: u32| record(s).and_then(|r| fields.get(r)).and_then(|f| f.get(k as usize)) == Some(&Type::Whole);
    fn note(seen: &mut Seen, s: u32, k: u32, write: bool) {
        match seen.used.iter_mut().find(|(r, f, _)| *r == s && *f == k) {
            Some(u) => u.2 |= write,
            None => seen.used.push((s, k, write)),
        }
    }
    fn expr(x: &Expr, seen: &mut Seen, whole_field: &dyn Fn(u32, u32) -> bool) {
        let e = |x: &Expr, seen: &mut Seen| expr(x, seen, whole_field);
        match x {
            Expr::Field(inner, k) => match &**inner {
                Expr::Local(s) => {
                    if whole_field(*s, *k) {
                        note(seen, *s, *k, false);
                    }
                }
                other => e(other, seen),
            },
            Expr::Local(s) => seen.whole.push(*s),
            Expr::Take(_) | Expr::From(_) | Expr::Try(..) | Expr::Kept(..) => seen.bad = true,
            Expr::Call(..) => seen.bad = true,
            Expr::Kit(k, f, v, _) => {
                if bit_op(*k, *f).is_none() {
                    seen.bad = true;
                }
                v.iter().for_each(|x| e(x, seen));
            }
            Expr::Builtin(b, args, _) => {
                if matches!(b, Builtin::Ask | Builtin::Copy | Builtin::Copied | Builtin::Random) {
                    seen.bad = true;
                }
                for a in args {
                    match a {
                        Arg::Value(x) => e(x, seen),
                        Arg::Change(p) => place(p, seen, whole_field, true),
                    }
                }
            }
            Expr::Record(_, v) | Expr::Case(_, _, v) | Expr::List(v) => v.iter().for_each(|x| e(x, seen)),
            Expr::Table(pairs) => pairs.iter().for_each(|(k, v)| {
                e(k, seen);
                e(v, seen);
            }),
            Expr::Pieces(pieces) => pieces.iter().for_each(|p| {
                if let TextPiece::Code(x) = p {
                    e(x, seen);
                }
            }),
            Expr::Neg(a, _, _) | Expr::Not(a) => e(a, seen),
            Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::Binary(_, a, b, _) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) => {
                e(a, seen);
                e(b, seen);
            }
            _ => {}
        }
    }
    // (A place set or handed over to be changed: a field of a record set is noted; anything
    // else set inside a record uses the record as a whole.)
    fn place(p: &Place, seen: &mut Seen, whole_field: &dyn Fn(u32, u32) -> bool, changed: bool) {
        match p {
            Place::Local(s) => seen.whole.push(*s),
            Place::Field(inner, k) if matches!(**inner, Place::Local(_)) && !changed => {
                let Place::Local(s) = **inner else { return };
                if whole_field(s, *k) {
                    note(seen, s, *k, true);
                } else {
                    seen.whole.push(s);
                }
            }
            Place::Field(inner, _) => place(inner, seen, whole_field, changed),
            Place::Item(inner, x, _) | Place::Entry(inner, x) => {
                place(inner, seen, whole_field, changed);
                expr(x, seen, whole_field);
            }
        }
    }
    fn block(b: &Block, seen: &mut Seen, whole_field: &dyn Fn(u32, u32) -> bool) {
        for (_, s) in b {
            let e = |x: &Expr, seen: &mut Seen| expr(x, seen, whole_field);
            // (A name a statement sets, by `let`, `have`, a loop of its own or a case's
            // parts, is used as a whole: its fields aren't the same from one round to the next.)
            match s {
                Stmt::Let(slot, x) => {
                    seen.whole.push(*slot);
                    e(x, seen);
                }
                Stmt::Show(x) | Stmt::Expr(x) => e(x, seen),
                Stmt::Assign(p, x) => {
                    place(p, seen, whole_field, false);
                    e(x, seen);
                }
                Stmt::If(arms, otherwise) => {
                    for (c, b) in arms {
                        match c {
                            Cond::Expr(x) => e(x, seen),
                            Cond::Have(slot, x) => {
                                seen.whole.push(*slot);
                                e(x, seen);
                            }
                        }
                        block(b, seen, whole_field);
                    }
                    if let Some(b) = otherwise {
                        block(b, seen, whole_field);
                    }
                }
                Stmt::While(x, b) | Stmt::Repeat(x, b, _) => {
                    e(x, seen);
                    block(b, seen, whole_field);
                }
                Stmt::ForEach(slot, x, b) => {
                    seen.whole.push(*slot);
                    e(x, seen);
                    block(b, seen, whole_field);
                }
                Stmt::ForRange(slot, a, z, step, b, _) => {
                    seen.whole.push(*slot);
                    e(a, seen);
                    e(z, seen);
                    if let Some(x) = step {
                        e(x, seen);
                    }
                    block(b, seen, whole_field);
                }
                Stmt::When(x, arms, otherwise) => {
                    e(x, seen);
                    for (patterns, b) in arms {
                        for p in patterns {
                            if let Pattern::Case(_, held) = p {
                                seen.whole.extend(held.iter().copied());
                            }
                        }
                        block(b, seen, whole_field);
                    }
                    if let Some(b) = otherwise {
                        block(b, seen, whole_field);
                    }
                }
                Stmt::Skip => {}
                _ => seen.bad = true,
            }
        }
    }
    let mut seen = Seen { bad: false, whole: own.into_iter().collect(), used: Vec::new() };
    expr(cond, &mut seen, &whole_field);
    block(body, &mut seen, &whole_field);
    if seen.bad {
        return Vec::new();
    }
    let mut out: Vec<(u32, u32, bool)> = seen.used.into_iter().filter(|(s, _, _)| !seen.whole.contains(s)).collect();
    out.truncate(6);
    out
}

/// The name a `for` or a `for each` sets each round.
fn own_name(s: &Stmt) -> Option<u32> {
    match s {
        Stmt::ForRange(slot, ..) | Stmt::ForEach(slot, ..) => Some(*slot),
        _ => None,
    }
}

/// A loop's condition and body with the fields `loop_fields` found read and set in the
/// places that stand for them (`at` on, in the same order).
fn fields_held(cond: Expr, body: Block, held: &[(u32, u32, bool)], at: u32) -> (Expr, Block) {
    let find = |s: u32, k: u32| held.iter().position(|(r, f, _)| *r == s && *f == k).map(|i| at + i as u32);
    fn expr(x: Expr, find: &dyn Fn(u32, u32) -> Option<u32>) -> Expr {
        let bx = |a: Box<Expr>| Box::new(expr(*a, find));
        let v = |v: Vec<Expr>| v.into_iter().map(|x| expr(x, find)).collect::<Vec<_>>();
        match x {
            Expr::Field(inner, k) => match *inner {
                Expr::Local(s) => match find(s, k) {
                    Some(t) => Expr::Local(t),
                    None => Expr::Field(Box::new(Expr::Local(s)), k),
                },
                other => Expr::Field(Box::new(expr(other, find)), k),
            },
            Expr::Builtin(b, a, l) => Expr::Builtin(b, args(a, find), l),
            Expr::Kit(k, f, a, l) => Expr::Kit(k, f, v(a), l),
            Expr::Record(r, a) => Expr::Record(r, v(a)),
            Expr::Case(c, k, a) => Expr::Case(c, k, v(a)),
            Expr::List(a) => Expr::List(v(a)),
            Expr::Table(pairs) => Expr::Table(pairs.into_iter().map(|(k, x)| (expr(k, find), expr(x, find))).collect()),
            Expr::Pieces(pieces) => Expr::Pieces(
                pieces
                    .into_iter()
                    .map(|p| match p {
                        TextPiece::Code(x) => TextPiece::Code(expr(x, find)),
                        lit => lit,
                    })
                    .collect(),
            ),
            Expr::Neg(a, n, l) => Expr::Neg(bx(a), n, l),
            Expr::Not(a) => Expr::Not(bx(a)),
            Expr::Item(a, b, l) => Expr::Item(bx(a), bx(b), l),
            Expr::Entry(a, b) => Expr::Entry(bx(a), bx(b)),
            Expr::Binary(op, a, b, l) => Expr::Binary(op, bx(a), bx(b), l),
            Expr::And(a, b) => Expr::And(bx(a), bx(b)),
            Expr::Or(a, b) => Expr::Or(bx(a), bx(b)),
            Expr::OrElse(a, b) => Expr::OrElse(bx(a), bx(b)),
            other => other,
        }
    }
    fn args(a: Vec<Arg>, find: &dyn Fn(u32, u32) -> Option<u32>) -> Vec<Arg> {
        a.into_iter()
            .map(|a| match a {
                Arg::Value(x) => Arg::Value(expr(x, find)),
                Arg::Change(p) => Arg::Change(place(p, find)),
            })
            .collect()
    }
    fn place(p: Place, find: &dyn Fn(u32, u32) -> Option<u32>) -> Place {
        match p {
            Place::Field(inner, k) => match *inner {
                Place::Local(s) => match find(s, k) {
                    Some(t) => Place::Local(t),
                    None => Place::Field(Box::new(Place::Local(s)), k),
                },
                other => Place::Field(Box::new(place(other, find)), k),
            },
            Place::Item(inner, x, l) => Place::Item(Box::new(place(*inner, find)), Box::new(expr(*x, find)), l),
            Place::Entry(inner, x) => Place::Entry(Box::new(place(*inner, find)), Box::new(expr(*x, find))),
            other => other,
        }
    }
    fn block(b: Block, find: &dyn Fn(u32, u32) -> Option<u32>) -> Block {
        b.into_iter()
            .map(|(line, s)| {
                let s = match s {
                    Stmt::Let(s, x) => Stmt::Let(s, expr(x, find)),
                    Stmt::Assign(p, x) => Stmt::Assign(place(p, find), expr(x, find)),
                    Stmt::If(arms, otherwise) => Stmt::If(
                        arms.into_iter()
                            .map(|(c, b)| {
                                (
                                    match c {
                                        Cond::Expr(x) => Cond::Expr(expr(x, find)),
                                        Cond::Have(s, x) => Cond::Have(s, expr(x, find)),
                                    },
                                    block(b, find),
                                )
                            })
                            .collect(),
                        otherwise.map(|b| block(b, find)),
                    ),
                    Stmt::While(x, b) => Stmt::While(expr(x, find), block(b, find)),
                    Stmt::Repeat(x, b, l) => Stmt::Repeat(expr(x, find), block(b, find), l),
                    Stmt::ForEach(s, x, b) => Stmt::ForEach(s, expr(x, find), block(b, find)),
                    Stmt::ForRange(s, a, z, step, b, l) => Stmt::ForRange(s, expr(a, find), expr(z, find), step.map(|x| expr(x, find)), block(b, find), l),
                    Stmt::When(x, arms, otherwise) => Stmt::When(expr(x, find), arms.into_iter().map(|(ps, b)| (ps, block(b, find))).collect(), otherwise.map(|b| block(b, find))),
                    Stmt::Show(x) => Stmt::Show(expr(x, find)),
                    Stmt::Expr(x) => Stmt::Expr(expr(x, find)),
                    other => other,
                };
                (line, s)
            })
            .collect()
    }
    (expr(cond, &find), block(body, &find))
}

/// The kind of value a type's values are, where machine code works on it directly.
pub fn kind_of(t: &Type) -> Kind {
    match t {
        // (A thing in a game's world is its number.)
        Type::Whole | Type::Thing => Kind::Whole,
        Type::Number => Kind::Number,
        Type::Truth => Kind::Truth,
        // (A case of a choice is held as a record is, or holds nothing: `native::Layout::case`.)
        Type::Text | Type::List(_) | Type::Table(..) | Type::Record(_) | Type::Choice(_) => Kind::Counted,
        // (One of those, or nothing.)
        Type::Maybe(of) if kind_of(of) == Kind::Counted => Kind::Counted,
        _ => Kind::Other,
    }
}

/// The kind of what a sum or a comparison gives.
pub fn op_kind(op: Op) -> Kind {
    match op {
        Op::AddW | Op::SubW | Op::MulW | Op::DivW | Op::ModW | Op::AndW | Op::OrW | Op::XorW | Op::ShlW | Op::ShrW | Op::LowW | Op::AddU | Op::SubU | Op::MulU | Op::ShrU | Op::OnesW | Op::FirstW | Op::LastW | Op::Un1 | Op::Un2 | Op::Un4 | Op::Un8 | Op::Big2 | Op::Big4 | Op::Big8 | Op::Si1 | Op::Si2 | Op::Si4 | Op::SiBig2 | Op::SiBig4 | Op::UnN | Op::BigN | Op::SiN | Op::SiBigN | Op::WordAt | Op::WordTo => Kind::Whole,
        Op::DivWN | Op::AddN | Op::SubN | Op::MulN | Op::DivN | Op::SingleN | Op::Maths(_) | Op::AbsN | Op::NegN => Kind::Number,
        Op::Join | Op::TextN => Kind::Other,
        Op::Eq | Op::Ne | Op::LtW | Op::LeW | Op::GtW | Op::GeW | Op::LtN | Op::LeN | Op::GtN | Op::GeN | Op::LtT | Op::LeT | Op::GtT | Op::GeT | Op::LtU | Op::FiniteN | Op::EqC | Op::NeC | Op::LtC | Op::LeC | Op::GtC | Op::GeC => Kind::Truth,
    }
}

/// What kind of value each of a function's named places holds, by its type; and, for each
/// instruction that reads a record's field or a list's item, the kind of what it reads
/// (which nothing but the types can say). Machine code is made by these (`maker.rs`).
/// The kind of value a tree works out, where its shape says (a number written out, a
/// comparison, a sum, a name, a record's field, a minus sign before one of those). `Other`
/// wherever it isn't plain: that's always safe to say.
pub fn tree_kind(e: &Expr, locals: u32, types: &[Type], fields: &[Vec<Type>], constants: &[Type]) -> Kind {
    match e {
        Expr::Whole(_) => Kind::Whole,
        // (One of the program's own values, made as it starts; or, from after those, a list
        // written out in full.)
        Expr::Constant(k) => constants.get(*k as usize).map_or(Kind::Other, kind_of),
        Expr::Number(_) => Kind::Number,
        Expr::Truth(_) | Expr::Not(_) | Expr::And(..) | Expr::Or(..) => Kind::Truth,
        Expr::Binary(op, ..) => op_kind(*op),
        Expr::Local(slot) if *slot < locals => types.get(*slot as usize).map_or(Kind::Other, kind_of),
        Expr::Field(inner, k) => match &**inner {
            Expr::Local(slot) if *slot < locals => match types.get(*slot as usize) {
                Some(Type::Record(r)) => fields.get(*r).and_then(|f| f.get(*k as usize)).map_or(Kind::Other, kind_of),
                _ => Kind::Other,
            },
            _ => Kind::Other,
        },
        // (A minus sign gives what it was given: a whole number or a number.)
        Expr::Neg(inner, ..) => match tree_kind(inner, locals, types, fields, constants) {
            kind @ (Kind::Whole | Kind::Number) => kind,
            _ => Kind::Other,
        },
        Expr::Builtin(Builtin::WholeToNumber, ..) => Kind::Number,
        // (What's made: a text, a list, a record, a case; texts joined. And how many there are.)
        Expr::Text(_) | Expr::List(_) | Expr::Record(..) | Expr::Case(..) | Expr::Builtin(Builtin::Join, ..) => Kind::Counted,
        Expr::Builtin(Builtin::Count, ..) => Kind::Whole,
        Expr::Builtin(Builtin::MinW | Builtin::MaxW | Builtin::AbsW, ..) => Kind::Whole,
        Expr::Builtin(Builtin::MinN | Builtin::MaxN | Builtin::AbsN, ..) => Kind::Number,
        Expr::Kit(k, f, ..) if bit_op(*k, *f).is_some() => bit_op(*k, *f).map_or(Kind::Other, |(op, _)| op_kind(op)),
        // (What the text words and the words worked out here always give.)
        Expr::Kit(k, f, ..) => kit_kind(*k, *f),
        // (`x or else y`: one or the other, and they're of one type.)
        Expr::OrElse(_, otherwise) => tree_kind(otherwise, locals, types, fields, constants),
        // (Words that say yes or no; a text with worked-out parts in it; a table written out.)
        Expr::Builtin(Builtin::Has | Builtin::Contains | Builtin::StartsWith | Builtin::EndsWith, ..) => Kind::Truth,
        Expr::Pieces(_) | Expr::Table(_) => Kind::Counted,
        _ => Kind::Other,
    }
}

/// What a sub-language's word always gives: one worked out by Bravo itself, and one whoever
/// runs the program answers, whose answer the interpreter makes sure is of the kind the word
/// gives before anything goes by it (`run.rs`: `kit_given`).
pub fn kit_kind(k: u16, f: u16) -> Kind {
    let Some(the) = kit::KITS.get(k as usize) else { return Kind::Other };
    let Some(function) = the.functions.get(f as usize) else { return Kind::Other };
    match function.gives {
        kit::T::Whole => Kind::Whole,
        kit::T::Number => Kind::Number,
        kit::T::Truth => Kind::Truth,
        kit::T::Text | kit::T::Texts | kit::T::Numbers | kit::T::Wholes | kit::T::Tally | kit::T::Bytes => Kind::Counted,
        _ => Kind::Other,
    }
}

fn kinds(ops: &[Ins], exprs: &[Expr], places: &[Place], locals: u32, slots: u32, types: &[Type], fields: &[Vec<Type>], constants: &[Type]) -> (Vec<Kind>, Vec<Kind>, Vec<u8>) {
    // (How many bytes a list's items take, where it's a list of numbers of a size.)
    let of_bytes = |t: Option<&Type>| match t {
        Some(Type::List(i)) => match **i {
            Type::Byte => 1u8,
            Type::Int16 => 2,
            Type::Int32 => 4,
            _ => 0,
        },
        _ => 0,
    };
    // (A place kept for a function written in that its copy didn't use, a parameter read
    // where it was, has no type, and only ever holds nothing.)
    let named = |s: u32| if s < locals { types.get(s as usize).map_or(Kind::Other, |t| if *t == Type::Unit { Kind::Nothing } else { kind_of(t) }) } else { Kind::Other };
    let field = |record: Option<&Type>, k: u32| -> Option<&Type> {
        match record {
            Some(Type::Record(r)) => fields.get(*r).and_then(|f| f.get(k as usize)),
            _ => None,
        }
    };
    // A working place a field was read into by the instruction just before, and the field's
    // type: a field of that, an item of its list, or its count is read next. (Not where an
    // instruction is gone to from elsewhere, where the place may have come by something
    // else.)
    let mut aimed = vec![false; ops.len() + 1];
    for ins in ops {
        if let Some(a) = super::native::goes_to(ins).and_then(|t| aimed.get_mut(t as usize)) {
            *a = true;
        }
    }
    let mut just: Option<(u32, &Type)> = None;
    let mut reads = Vec::with_capacity(ops.len());
    let mut bytes = Vec::with_capacity(ops.len());
    for (pc, ins) in ops.iter().enumerate() {
        if aimed[pc] {
            just = None;
        }
        let type_of = |s: u32| -> Option<&Type> {
            if s < locals {
                types.get(s as usize)
            } else {
                just.filter(|(t, _)| *t == s).map(|(_, ty)| ty)
            }
        };
        // (A list of bytes: what's read of it is a whole number.)
        let list_bytes = match *ins {
            Ins::Item(_, list, _) | Ins::Count(_, list) => of_bytes(type_of(list)),
            // (A number read out of a list's bytes: whether it's a list of bytes by its type.)
            Ins::Binary(op, _, list, _) | Ins::BinaryK(op, _, list, _) if op.read().is_some() || op.read_many().is_some() => of_bytes(type_of(list)),
            Ins::SetItem(list, ..) | Ins::Push(list, _) | Ins::EachNext(list, ..) if list < locals => of_bytes(types.get(list as usize)),
            Ins::Put(p, _) => match places.get(p as usize) {
                Some(Place::Item(inner, ..)) => match &**inner {
                    Place::Field(r, k) => match &**r {
                        Place::Local(r) => of_bytes(field(types.get(*r as usize), *k)),
                        _ => 0,
                    },
                    _ => 0,
                },
                _ => 0,
            },
            _ => 0,
        };
        bytes.push(list_bytes);
        reads.push(match *ins {
            Ins::Item(..) | Ins::EachNext(..) if list_bytes != 0 => Kind::Whole,
            Ins::Field(_, record, k) => field(type_of(record), k).map_or(Kind::Other, kind_of),
            Ins::Item(_, list, _) => match type_of(list) {
                Some(Type::List(of)) => kind_of(of),
                _ => Kind::Other,
            },
            Ins::EachNext(list, ..) if list < locals => match types.get(list as usize) {
                Some(Type::List(of)) => kind_of(of),
                _ => Kind::Other,
            },
            // (A loop's list is in a working place: the kind of the place its items go to
            // says what they are.)
            Ins::EachNext(_, slot, _) => named(slot),
            Ins::Binary(op, ..) | Ins::BinaryK(op, ..) | Ins::BinaryF(op, ..) => op_kind(op),
            // (What a case holds goes into a name of its pattern's, of the type it's held as.)
            Ins::Held(d, ..) => named(d),
            // (The last item of a list taken off, `native::removed_last` and `removed_at`,
            // and a list emptied where it is, `native::emptied`: what its items are.)
            Ins::Do(tree) => {
                let list = exprs.get(tree as usize).and_then(|e| {
                    let taken = super::native::removed_last(e).or_else(|| super::native::removed_at(e).map(|(l, _)| l));
                    match (taken, super::native::emptied(e)) {
                        (Some(l), _) => type_of(l),
                        (None, Some((slot, None))) => type_of(slot),
                        (None, Some((slot, Some(k)))) => field(type_of(slot), k),
                        (None, None) => None,
                    }
                });
                match list {
                    Some(Type::List(of)) => kind_of(of),
                    _ => Kind::Other,
                }
            }
            // (A tree worked out into a place: what kind of value that is, where the
            // tree's shape says.)
            Ins::Eval(tree, _) => exprs.get(tree as usize).map_or(Kind::Other, |e| tree_kind(e, locals, types, fields, constants)),
            _ => Kind::Other,
        });
        just = match *ins {
            Ins::Field(d, record, k) if d >= locals => field(type_of(record), k).map(|t| (d, t)),
            // (One of the program's own values, for an item of it next.)
            Ins::Eval(tree, d) if d >= locals => match exprs.get(tree as usize) {
                Some(Expr::Constant(k)) => constants.get(*k as usize).map(|t| (d, t)),
                _ => None,
            },
            // (A list's item into a working place: what that is, for an item of it next.)
            Ins::Item(d, list, _) if d >= locals => match type_of(list) {
                Some(Type::List(of)) => Some((d, &**of)),
                _ => None,
            },
            // (Another working place emptied in between, as the place a list's list was
            // read from is before an item of it is read: `codes[k][i]`. What the first
            // holds is still known.)
            Ins::Clear(r) if just.is_some_and(|(t, _)| t != r) => just,
            _ => None,
        };
    }
    ((0..slots).map(named).collect(), reads, bytes)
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
    // (The state's own types are kept with the app: what it remembered when it was last
    // used is read back by them, `Machine::state_back`.)
    app.types = types.iter().take(app.state.len()).cloned().collect();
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
    /// and, of a `for each change`, the instruction that puts its item back in first.
    Loop { leaves: Vec<usize>, skips: Vec<usize>, change: Option<Ins> },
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
    /// The function's places kept for what's written into it (`inline`): the next that's
    /// free, and one past the last.
    next_extra: u32,
    extra_end: u32,
    /// Places of copies written in that are over, to be used again by the next copy of the
    /// same function (which holds the same types in them): the function, and where they
    /// begin. And one past the last place used.
    free_extra: Vec<(u32, u32)>,
    extra_most: u32,
    /// The functions being written in now, innermost last; and for each, where its answer
    /// goes, its `return`s (jumps to its end), and how many scopes were open before it.
    inline_stack: Vec<u32>,
    inlined: Vec<(u32, Vec<usize>, usize)>,
    /// How many copies of each function have been written in outside loops (by function).
    copies: Vec<(u32, u32)>,
}

/// Does working this out need instructions of its own: does it call one of the program's
/// functions, wait for something, or catch a failure? (If not it can stay a tree.)
pub fn busy(e: &Expr) -> bool {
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

pub fn busy_query(q: &Query) -> bool {
    busy(&q.over) || [&q.filter, &q.sort, &q.select].into_iter().flatten().any(busy)
}

/// An empty list written out: `[]`, or one where a list of bytes or of numbers of a size is
/// wanted (`bytes([])`, as the checker writes it).
pub fn empty_list(e: &Expr) -> bool {
    let none = |e: &Expr| matches!(e, Expr::List(items) if items.is_empty());
    match e {
        Expr::Builtin(Builtin::ToBytes | Builtin::ToInt16 | Builtin::ToInt32, args, _) => matches!(args.as_slice(), [Arg::Value(e)] if none(e)),
        e => none(e),
    }
}

/// Is it written out in full where it stands (so when it's read makes no difference)?
pub fn simple(e: &Expr) -> bool {
    matches!(e, Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Constant(_) | Expr::Colour(_) | Expr::Take(_))
}

pub fn busy_place(p: &Place) -> bool {
    match p {
        Place::Local(_) => false,
        Place::Field(inner, _) => busy_place(inner),
        Place::Item(inner, e, _) | Place::Entry(inner, e) => busy_place(inner) || busy(e),
    }
}

/// Does working this out hand something over to be changed? (Then whatever's read before
/// it has to be read before it, not after.)
pub fn changes(e: &Expr) -> bool {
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

/// Is it sure not to read one of the function's names, nor to change anything? (Anything
/// this doesn't know the inside of is taken to.)
pub fn apart(e: &Expr, name: u32) -> bool {
    let all = |v: &[Expr]| v.iter().all(|x| apart(x, name));
    let values = |args: &[Arg]| args.iter().all(|a| matches!(a, Arg::Value(x) if apart(x, name)));
    match e {
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Constant(_) | Expr::Colour(_) => true,
        Expr::Local(s) | Expr::Take(s) => *s != name,
        Expr::Field(x, _) | Expr::Not(x) | Expr::Neg(x, ..) => apart(x, name),
        Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::Binary(_, a, b, _) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) => apart(a, name) && apart(b, name),
        Expr::Record(_, v) | Expr::Case(_, _, v) | Expr::List(v) => all(v),
        Expr::Builtin(_, args, _) | Expr::Call(_, args, _) => values(args),
        Expr::Kit(_, _, args, _) => all(args),
        Expr::Pieces(pieces) => pieces.iter().all(|p| match p {
            TextPiece::Lit(_) => true,
            TextPiece::Code(x) => apart(x, name),
        }),
        _ => false,
    }
}

/// Is its value sure to be a whole number, a number or a truth: something that takes no
/// room of its own? (Such a value can be left lying in a working place.)
pub fn plain(e: &Expr) -> bool {
    match e {
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Not(_) | Expr::And(..) | Expr::Or(..) | Expr::Neg(..) => true,
        Expr::Binary(op, ..) => *op != Op::Join,
        _ => false,
    }
}

/// Sums and comparisons of whole numbers and of numbers: the ones with an instruction of
/// their own.
pub fn sums(op: Op) -> bool {
    !matches!(op, Op::Join | Op::Eq | Op::Ne | Op::LtT | Op::LeT | Op::GtT | Op::GeT | Op::EqC | Op::NeC | Op::LtC | Op::LeC | Op::GtC | Op::GeC)
}

/// A comparison (its answer is a truth).
pub fn compares(op: Op) -> bool {
    matches!(op, Op::Eq | Op::Ne | Op::LtW | Op::LeW | Op::GtW | Op::GeW | Op::LtN | Op::LeN | Op::GtN | Op::GeN | Op::LtT | Op::LeT | Op::GtT | Op::GeT | Op::LtU)
}

/// Is it worked on whole numbers (so its right-hand side can be written in the
/// instruction)?
pub fn of_wholes(op: Op) -> bool {
    matches!(op, Op::AddW | Op::SubW | Op::MulW | Op::DivW | Op::ModW | Op::DivWN | Op::LtW | Op::LeW | Op::GtW | Op::GeW | Op::AndW | Op::OrW | Op::XorW | Op::ShlW | Op::ShrW | Op::LowW | Op::AddU | Op::SubU | Op::MulU | Op::LtU | Op::ShrU | Op::OnesW | Op::FirstW | Op::LastW | Op::Un1 | Op::Un2 | Op::Un4 | Op::Un8 | Op::Big2 | Op::Big4 | Op::Big8 | Op::Si1 | Op::Si2 | Op::Si4 | Op::SiBig2 | Op::SiBig4 | Op::WordAt | Op::WordTo)
}

/// A `machine` word that works bits out, as the operation it is; and, for a word of one
/// value, what's written out for the other (`bits_not` is a `bits_xor` with every bit; the
/// words a processor has an instruction for take nought, which means nothing to them).
pub fn bit_op(k: u16, f: u16) -> Option<(Op, Option<i64>)> {
    let kit = kit::KITS.get(k as usize)?;
    // (And `maths`'s words that make a number of one number or two: sums on numbers, which
    // Rust's own function for the word does, `Op::Maths`.)
    if kit.name == "maths" {
        // (`finite` is a sum of its own: machine code does it without a call.)
        if kit.functions.get(f as usize)?.name == "finite" {
            return Some((Op::FiniteN, Some(0)));
        }
        let which = u8::try_from(f).ok()?;
        return Some((Op::Maths(which), (kit::maths_takes(f as usize)? == 1).then_some(0)));
    }
    if kit.name != "machine" {
        return None;
    }
    Some(match kit.functions.get(f as usize)?.name {
        "bits_and" => (Op::AndW, None),
        "bits_or" => (Op::OrW, None),
        "bits_xor" => (Op::XorW, None),
        "bits_not" => (Op::XorW, Some(-1)),
        "shift_left" => (Op::ShlW, None),
        "shift_right" => (Op::ShrW, None),
        "low_bits" => (Op::LowW, None),
        "add64" => (Op::AddU, None),
        "sub64" => (Op::SubU, None),
        "mul64" => (Op::MulU, None),
        "below64" => (Op::LtU, None),
        "shift_down" => (Op::ShrU, None),
        "count_ones" => (Op::OnesW, Some(0)),
        "first_one" => (Op::FirstW, Some(0)),
        "last_one" => (Op::LastW, Some(0)),
        // (A number rounded to what four bytes keep: a sum on numbers, of one number.)
        "single" => (Op::SingleN, Some(0)),
        _ => return None,
    })
}

/// `machine`'s `unsigned`, `unsigned_big`, `signed` or `signed_big` of one of the
/// function's own names, with how many bytes written out as 1, 2, 4 or 8: the operation
/// that reads so many (`Op::read`). Anything else of those words is the word's own Rust's.
pub fn read_op(k: u16, f: u16, args: &[Expr]) -> Option<Op> {
    let kit = kit::KITS.get(k as usize)?;
    if kit.name != "machine" || args.len() != 3 || !matches!(args[0], Expr::Local(_)) {
        return None;
    }
    let (big, sign) = match kit.functions.get(f as usize)?.name {
        "unsigned" => (false, false),
        "unsigned_big" => (true, false),
        "signed" => (false, true),
        "signed_big" => (true, true),
        _ => return None,
    };
    // (All eight bytes are the whole number, with a sign or without.)
    Some(match (&args[2], big, sign) {
        (Expr::Whole(1), _, false) => Op::Un1,
        (Expr::Whole(2), false, false) => Op::Un2,
        (Expr::Whole(4), false, false) => Op::Un4,
        (Expr::Whole(8), false, _) => Op::Un8,
        (Expr::Whole(2), true, false) => Op::Big2,
        (Expr::Whole(4), true, false) => Op::Big4,
        (Expr::Whole(8), true, _) => Op::Big8,
        (Expr::Whole(1), _, true) => Op::Si1,
        (Expr::Whole(2), false, true) => Op::Si2,
        (Expr::Whole(4), false, true) => Op::Si4,
        (Expr::Whole(2), true, true) => Op::SiBig2,
        (Expr::Whole(4), true, true) => Op::SiBig4,
        _ => return None,
    })
}

/// The same four words where how many bytes isn't written out as 1, 2, 4 or 8 (or as 8
/// with a sign, which they have an operation for): the operation that reads as many as a
/// place says (`Op::read_many`). Only where working out the place and how many changes
/// nothing (they're worked out into two working places after the list is looked at).
pub fn read_many_op(k: u16, f: u16, args: &[Expr]) -> Option<Op> {
    let kit = kit::KITS.get(k as usize)?;
    if kit.name != "machine" || args.len() != 3 || !matches!(args[0], Expr::Local(_)) || read_op(k, f, args).is_some() || changes(&args[1]) || changes(&args[2]) {
        return None;
    }
    Some(match kit.functions.get(f as usize)?.name {
        "unsigned" => Op::UnN,
        "unsigned_big" => Op::BigN,
        "signed" => Op::SiN,
        "signed_big" => Op::SiBigN,
        // (A text made of bytes: laid out the same, though what it gives is no number.)
        "text_at" => Op::TextN,
        _ => return None,
    })
}

/// A field of a field ... of one of the function's names: what an instruction can reach
/// by working the outer parts out into working places first.
pub fn reachable(e: &Expr) -> bool {
    match e {
        Expr::Local(_) => true,
        Expr::Field(inner, _) => reachable(inner),
        // (And an item of one by a plain index, `a.lists[k][j]`: the outer list worked out into
        // a working place by the instruction for an item.)
        Expr::Item(list, index, _) => reachable(list) && (plain_index(index) || reachable(index) || counted(index)),
        _ => false,
    }
}

/// How many there are in something reachable (`count(a.list)`): an instruction's work.
pub fn counted(e: &Expr) -> bool {
    matches!(e, Expr::Builtin(Builtin::Count, args, _) if args.len() == 1 && matches!(&args[0], Arg::Value(v) if reachable(v)))
}

pub fn small(e: &Expr) -> Option<i32> {
    match e {
        Expr::Whole(w) => i32::try_from(*w).ok(),
        // (A whole number written out with a minus sign: `-1`.)
        Expr::Neg(inner, ..) => match **inner {
            Expr::Whole(w) => i32::try_from(w.checked_neg()?).ok(),
            _ => None,
        },
        _ => None,
    }
}

/// A number written out, if thirty-two bits hold it exactly (0.5 and 200 are; 0.1 isn't).
pub fn short(e: &Expr) -> Option<f32> {
    match e {
        Expr::Number(n) if (*n as f32) as f64 == *n && n.is_finite() => Some(*n as f32),
        _ => None,
    }
}

/// Can a record, a list or a case be made with this as a part as it stands (what Rust makes
/// for machine code, `native::helps`): a value written out, a name's or a working place's,
/// or a constant.
pub fn made_of(e: &Expr) -> bool {
    matches!(e, Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Local(_) | Expr::Take(_) | Expr::Constant(_))
}

/// Is it worked on numbers?
pub fn of_numbers(op: Op) -> bool {
    matches!(op, Op::AddN | Op::SubN | Op::MulN | Op::DivN | Op::LtN | Op::LeN | Op::GtN | Op::GeN | Op::SingleN | Op::Maths(_) | Op::FiniteN | Op::AbsN | Op::NegN)
}

impl<'a> Lower<'a> {
    fn new(locals: u32, part: bool, all: &'a mut All) -> Lower<'a> {
        Lower { all, types: Vec::new(), inner: false, shares: Vec::new(), ops: Vec::new(), lines: Vec::new(), exprs: Vec::new(), places: Vec::new(), locals, temp: locals, most: locals, line: 0, scopes: Vec::new(), part, window: false, returns: Vec::new(), next_extra: locals, extra_end: locals, free_extra: Vec::new(), extra_most: locals, inline_stack: Vec::new(), inlined: Vec::new(), copies: Vec::new() }
    }

    fn done(self) -> Chunk {
        let (kinds, reads, bytes) = kinds(&self.ops, &self.exprs, &self.places, self.locals, self.most, &self.types, &self.all.fields, &self.all.constant_types);
        Chunk { ops: self.ops, lines: self.lines, exprs: self.exprs, places: self.places, slots: self.most, locals: self.locals, params: 0, changes: Vec::new(), part: self.part, shares: self.shares, kinds, reads, bytes, fast: Vec::new(), native: 0, gives: Some(Kind::Other), name: String::new(), names: Vec::new(), changing: Vec::new(), inside: Vec::new() }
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
    /// A working place emptied once what was worked out into it has been used (not one of
    /// the function's names, which `operand` gives as it is).
    fn clear_working(&mut self, s: u32) {
        if s >= self.locals {
            self.emit(Ins::Clear(s));
        }
    }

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
    /// the tree reads. Otherwise it stays as it is, unless it needs instructions itself, or
    /// is quicker worked out by them (`quick`).
    fn leaf(&mut self, e: Expr, early: bool, changed_later: bool) -> Expr {
        if simple(&e) {
            return e;
        }
        if let Expr::Local(_) = e {
            if !changed_later {
                return e;
            }
        } else if !early && !busy(&e) && !self.quick(&e) {
            return e;
        }
        let t = self.temp();
        self.value(e, t);
        Expr::Take(t)
    }

    /// Is this worked out, by instructions machine code has, into a whole number, a number or a
    /// truth: a sum of such things, a field or an item, how many there are, a word for bits?
    /// (A name, or something written out, is no work.) In a tree handed to Rust each step of it
    /// would cost dozens of times as much, so it's worked out before the tree is; and whatever
    /// comes before it in the tree is too, as if this called a function, so that what goes
    /// wrong first is what would have.
    /// Are these each no work, or quick work (`quick`)?
    fn quick_parts(&self, parts: &[Expr]) -> bool {
        parts.iter().all(|x| simple(x) || matches!(x, Expr::Local(_)) || self.quick(x))
    }

    fn quick(&self, e: &Expr) -> bool {
        let part = |x: &Expr| simple(x) || matches!(x, Expr::Local(_)) || self.quick(x);
        match e {
            Expr::Binary(op, a, b, _) => matches!(op_kind(*op), Kind::Whole | Kind::Number) && part(a) && part(b),
            Expr::Kit(k, f, args, _) if read_op(*k, *f, args).is_some() => part(&args[1]),
            Expr::Kit(k, f, args, _) if read_many_op(*k, *f, args).is_some_and(|op| op != Op::TextN) => part(&args[1]) && part(&args[2]),
            Expr::Kit(k, f, args, _) => bit_op(*k, *f).is_some() && args.iter().all(part),
            Expr::Field(inner, _) => reachable(inner) && self.kind(e).plain(),
            Expr::Item(list, index, _) => (reachable(list) || matches!(**list, Expr::Constant(_))) && part(index) && self.kind(e).plain(),
            Expr::Builtin(Builtin::Count, args, _) => matches!(args.as_slice(), [Arg::Value(v)] if reachable(v)),
            Expr::Builtin(Builtin::MinW | Builtin::MaxW | Builtin::AbsW | Builtin::WholeToNumber, args, _) => args.iter().all(|a| matches!(a, Arg::Value(v) if part(v))),
            _ => false,
        }
    }

    /// Has a tree a part that's `quick`? (Not one of a record's, a list's or a case's: each of
    /// those is worked out by itself already.)
    fn has_quick(&self, e: &Expr) -> bool {
        match e {
            Expr::Binary(_, a, b, _) | Expr::Item(a, b, _) | Expr::Entry(a, b) => self.quick(a) || self.quick(b),
            Expr::Neg(a, ..) | Expr::Field(a, _) => self.quick(a),
            Expr::Builtin(_, args, _) => args.iter().any(|a| matches!(a, Arg::Value(v) if self.quick(v))),
            Expr::Kit(_, _, args, _) => args.iter().any(|a| self.quick(a)),
            Expr::Pieces(pieces) => pieces.iter().any(|p| matches!(p, TextPiece::Code(e) if self.quick(e))),
            _ => false,
        }
    }

    /// What type something reachable is (a name, a field or an item of something that is, one
    /// of the program's own values), where it's known.
    fn type_of(&self, e: &Expr) -> Option<&Type> {
        match e {
            Expr::Local(s) if *s < self.locals => self.types.get(*s as usize),
            Expr::Constant(k) => self.all.constant_types.get(*k as usize),
            Expr::Field(inner, k) => match self.type_of(inner)? {
                Type::Record(r) => self.all.fields.get(*r)?.get(*k as usize),
                _ => None,
            },
            Expr::Item(list, ..) => match self.type_of(list)? {
                Type::List(of) => Some(&**of),
                _ => None,
            },
            _ => None,
        }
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
        let b: Vec<bool> = all.iter().map(|e| busy(e) || self.quick(e)).collect();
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
                Arg::Value(e) => busy(e) || self.quick(e),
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
                let b = match one {
                    Some(other) if of_numbers(op) => Expr::Number(other as f64),
                    Some(other) => Expr::Whole(other),
                    None => given.next().unwrap_or(Expr::Whole(0)),
                };
                self.value(Expr::Binary(op, Box::new(a), Box::new(b), line), dst);
            }
            // (And its words that read a number out of a list of bytes are a sum of the list
            // and the place: one instruction of a processor's, where machine code is made.)
            Expr::Kit(k, f, args, line) if read_op(k, f, &args).is_some() => {
                let Some(op) = read_op(k, f, &args) else { return };
                let mut given = args.into_iter();
                let (Some(list), Some(place)) = (given.next(), given.next()) else { return };
                self.value(Expr::Binary(op, Box::new(list), Box::new(place), line), dst);
            }
            // (And with how many bytes not written out: the place and how many worked out
            // into two working places in a row, which the instruction names the first of.
            // Machine code has the word's own Rust called straight for it.)
            Expr::Kit(k, f, args, line) if read_many_op(k, f, &args).is_some() && self.quick_parts(&args[1..]) => {
                let Some(op) = read_many_op(k, f, &args) else { return };
                let mut given = args.into_iter();
                let (Some(Expr::Local(list)), Some(place), Some(many)) = (given.next(), given.next(), given.next()) else { return };
                let t = self.temps(2);
                self.value(place, t);
                self.value(many, t + 1);
                self.emit_at(Ins::Binary(op, dst, list, t), line);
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
            // (A whole number or a number written out with a minus sign, as a constant.)
            Expr::Neg(inner, ..) if small(&Expr::Neg(inner.clone(), false, 0)).is_some() => {
                let k = small(&Expr::Neg(inner, false, 0)).unwrap_or(0);
                self.emit(Ins::Small(dst, k));
            }
            Expr::Neg(inner, ..) if matches!(*inner, Expr::Number(n) if n.is_finite()) => {
                let Expr::Number(n) = *inner else { return };
                self.emit(Ins::Number(dst, -n));
            }
            // (A number with a minus sign before it, and `abs` of a number: sums of the one
            // number, which a processor does in an instruction each, `Op::NegN` and
            // `Op::AbsN`. They were trees for the interpreter.)
            Expr::Neg(inner, true, line) if self.kind(&inner) == Kind::Number => {
                let a = self.operand(*inner, false);
                self.emit_at(Ins::BinaryF(Op::NegN, dst, a, 0.0), line);
            }
            Expr::Builtin(Builtin::AbsN, args, line) if args.len() == 1 && matches!(args.first(), Some(Arg::Value(v)) if self.kind(v) == Kind::Number) => {
                let Some(Arg::Value(v)) = args.into_iter().next() else { return };
                let a = self.operand(v, false);
                self.emit_at(Ins::BinaryF(Op::AbsN, dst, a, 0.0), line);
            }
            Expr::Truth(t) => {
                self.emit(Ins::Truth(dst, t));
            }
            Expr::Number(n) => {
                self.emit(Ins::Number(dst, n));
            }
            // Two things joined (`a & b`), each in a place: an instruction, which machine code
            // asks Rust for straight. Onto a name's own value (`out = out & more`), what's
            // joined on is added where the first lies, if nothing else holds it.
            // (Several joined in a row, `a & b & c`: every piece into a place first, in the
            // order written, so that whatever goes wrong in one goes wrong before anything
            // is joined; then the first two joined into a working place and each of the
            // rest onto that where it lies. And where the first is the very name the whole
            // goes into and no other piece reads it, `s = s & line & "\n"`, each piece is
            // joined onto the name's own value, which is never copied.)
            Expr::Binary(Op::Join, l, r, line) => {
                let mut pieces = vec![(*r, line)];
                let mut first = *l;
                while let Expr::Binary(Op::Join, inner, piece, at) = first {
                    pieces.push((*piece, at));
                    first = *inner;
                }
                pieces.reverse();
                // (Does anything after each hand something over to be changed? Then a name
                // before it is read now, not where it is later.)
                let mut later = vec![false; pieces.len() + 1];
                for k in (0..pieces.len()).rev() {
                    later[k] = later[k + 1] || changes(&pieces[k].0);
                }
                let onto_itself = pieces.len() > 1 && dst < self.locals && matches!(first, Expr::Local(s) if s == dst) && pieces.iter().all(|(piece, _)| apart(piece, dst));
                let a = if onto_itself { dst } else { self.operand(first, later[0]) };
                let places: Vec<(u32, u32)> = pieces.into_iter().enumerate().map(|(k, (piece, at))| (self.operand(piece, later[k + 1]), at)).collect();
                if places.len() == 1 {
                    self.emit_at(Ins::Binary(Op::Join, dst, a, places[0].0), places[0].1);
                } else if onto_itself {
                    for (b, at) in places {
                        self.emit_at(Ins::Binary(Op::Join, dst, dst, b), at);
                    }
                } else {
                    let t = self.temp();
                    let mut onto = a;
                    for (b, at) in places {
                        self.emit_at(Ins::Binary(Op::Join, t, onto, b), at);
                        onto = t;
                    }
                    self.emit(Ins::Take(dst, t));
                }
            }
            // Something compared with a text written out (`key is "enter"`, `c >= "a"`): the
            // text is one of the program's constants, read where it lies, and the comparison
            // an instruction of its own (`Op::EqC` and the rest), which machine code asks
            // Rust's comparison for straight. Nothing is made or let go of for it.
            Expr::Binary(op, l, r, line) if self.with_text(op, &l, &r) => {
                let (c, a, k) = self.against_text(op, *l, *r);
                self.emit_at(Ins::BinaryK(c, dst, a, k), line);
            }
            Expr::Binary(op, l, r, line) if sums(op) || (matches!(op, Op::Eq | Op::Ne) && self.worth(&l) && self.worth(&r)) || self.two_texts(op, &l, &r) => {
                if let (true, Some(k)) = (of_wholes(op), small(&r)) {
                    let a = self.operand(*l, false);
                    // (By a power of two written out, `div` is the bits moved down that many
                    // places and `mod` the low bits, for any whole number, those below nought
                    // too: what `machine`'s `shift_right` and `low_bits` are. A processor
                    // divides in tens of steps and does these in one; a file's bytes are
                    // taken apart with `div 256` and `mod 8` all day.)
                    let (op, k) = match op {
                        Op::DivW if k > 0 && k & (k - 1) == 0 => (Op::ShrW, k.trailing_zeros() as i32),
                        Op::ModW if k > 0 && k & (k - 1) == 0 => (Op::LowW, k.trailing_zeros() as i32),
                        _ => (op, k),
                    };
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
            // (Into a name that's a whole number, a number or a truth, the side that may be
            // nothing is worked out in a working place first: such a name never holds
            // nothing, even for a moment, which machine code counts on when it keeps it in a
            // register as what its type says.)
            Expr::OrElse(l, r) if dst < self.locals && self.types.get(dst as usize).is_some_and(|t| kind_of(t).plain()) => {
                let t = self.temp();
                self.value(*l, t);
                let some = self.emit(Ins::IfSome(t, 0));
                self.emit(Ins::Clear(t));
                self.value(*r, dst);
                let over = self.emit(Ins::Jump(0));
                let here = self.here();
                self.patch(some, here);
                self.emit(Ins::Take(dst, t));
                let end = self.here();
                self.patch(over, end);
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
                self.clear_working(s);
            }
            // (An item of a list that's reachable, or one of the program's own: its number
            // worked out first, whatever it is, then the list, as the tree does it.)
            Expr::Item(list, index, line) if reachable(&list) || matches!(*list, Expr::Constant(_)) => {
                let i = self.operand(*index, false);
                let s = self.operand(*list, false);
                self.emit_at(Ins::Item(dst, s, i), line);
                self.clear_working(s);
            }
            Expr::Builtin(Builtin::Count, args, _) if matches!(args.first(), Some(Arg::Value(Expr::Local(_)))) && args.len() == 1 => {
                let Some(Arg::Value(Expr::Local(s))) = args.first() else { return };
                self.emit(Ins::Count(dst, *s));
            }
            Expr::Builtin(Builtin::Count, args, _) if matches!(args.first(), Some(Arg::Value(e)) if reachable(e)) && args.len() == 1 => {
                let Some(Arg::Value(e)) = args.into_iter().next() else { return };
                let s = self.operand(e, false);
                self.emit(Ins::Count(dst, s));
                self.clear_working(s);
            }
            // `min`, `max` and `abs` of whole numbers: by instructions (machine code), the
            // answer made in a working place first where it goes into one of the names it
            // may read. (`abs` of the most negative whole number stops the program as the
            // subtraction it becomes does, with the same words.)
            // (What they're given may call functions: it's worked out into working places
            // first, in order, the first copied if the second hands something over to be
            // changed.)
            Expr::Builtin(b @ (Builtin::MinW | Builtin::MaxW), args, line) if args.len() == 2 && args.iter().all(|a| matches!(a, Arg::Value(_))) => {
                let mut given = args.into_iter().filter_map(|a| if let Arg::Value(v) = a { Some(v) } else { None });
                let (a, b2) = (given.next().unwrap_or(Expr::Whole(0)), given.next().unwrap_or(Expr::Whole(0)));
                let later = changes(&b2);
                let x = self.operand(a, later);
                let y = self.operand(b2, false);
                let t = if dst < self.locals || dst == x || dst == y { self.temp() } else { dst };
                self.emit(Ins::Move(t, x));
                // (The other one where it's the bigger, for `max`; the smaller, for `min`.)
                let keep = if b == Builtin::MaxW { self.emit_at(Ins::UnlessOp(Op::LtW, x, y, 0), line) } else { self.emit_at(Ins::UnlessOp(Op::LtW, y, x, 0), line) };
                self.emit(Ins::Move(t, y));
                let here = self.here();
                self.patch(keep, here);
                if t != dst {
                    self.emit(Ins::Take(dst, t));
                }
            }
            Expr::Builtin(Builtin::AbsW, args, line) if args.len() == 1 && matches!(args.first(), Some(Arg::Value(_))) => {
                let Some(Arg::Value(v)) = args.into_iter().next() else { return };
                let x = self.operand(v, false);
                let t = if dst < self.locals || dst == x { self.temp() } else { dst };
                self.emit(Ins::Move(t, x));
                let keep = self.emit_at(Ins::UnlessOpK(Op::LtW, t, 0, 0), line);
                let zero = self.temp();
                self.emit(Ins::Small(zero, 0));
                self.emit_at(Ins::Binary(Op::SubW, t, zero, t), line);
                let here = self.here();
                self.patch(keep, here);
                if t != dst {
                    self.emit(Ins::Take(dst, t));
                }
            }
            // A text written out: one of the program's constants, made once as it starts
            // (`All::hoisted`); here it gets one more holder, which machine code does itself.
            Expr::Text(_) if !self.all.stepping => {
                let k = self.text_constant(e);
                let tree = self.tree(Expr::Constant(k));
                self.emit(Ins::Eval(tree, dst));
            }
            // A list written out in full: made once (`All::hoisted`), and only shared here.
            Expr::List(items) if !self.all.stepping && items.len() >= 2 && items.iter().all(|i| matches!(i, Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_))) => {
                let k = match self.all.hoisted.iter().position(|h| matches!(h, Expr::List(o) if same_literals(o, &items))) {
                    Some(k) => k,
                    None => {
                        self.all.constant_types.push(written_type(&items));
                        self.all.hoisted.push(Expr::List(items));
                        self.all.hoisted.len() - 1
                    }
                };
                let tree = self.tree(Expr::Constant(self.all.constants + k as u32));
                self.emit(Ins::Eval(tree, dst));
            }
            // A record, a list or a case made of what has to be worked out first: each such
            // part into a working place, in order (a name read where it is, unless something
            // after it hands it over to be changed), then the thing made of those, which
            // machine code has Rust do (`native::help`).
            Expr::Record(_, ref parts) | Expr::List(ref parts) | Expr::Case(_, _, ref parts) if !parts.is_empty() && parts.iter().any(|f| !made_of(f)) => {
                let (make, parts): (Box<dyn Fn(Vec<Expr>) -> Expr>, Vec<Expr>) = match e {
                    Expr::Record(r, parts) => (Box::new(move |v| Expr::Record(r, v)), parts),
                    Expr::List(parts) => (Box::new(Expr::List), parts),
                    Expr::Case(c, k, parts) => (Box::new(move |v| Expr::Case(c, k, v)), parts),
                    _ => return,
                };
                let b: Vec<bool> = parts.iter().map(busy).collect();
                let c: Vec<bool> = parts.iter().map(changes).collect();
                let after = Self::after(&b, &c);
                let mut made = Vec::with_capacity(parts.len());
                for (f, (_, changed_later)) in parts.into_iter().zip(after) {
                    if made_of(&f) && !(matches!(f, Expr::Local(_)) && changed_later) {
                        made.push(f);
                    } else {
                        let t = self.operand(f, changed_later);
                        made.push(if t >= self.locals { Expr::Take(t) } else { Expr::Local(t) });
                    }
                }
                let tree = self.tree(make(made));
                self.emit(Ins::Eval(tree, dst));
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
            e if !busy(&e) && !self.has_quick(&e) => {
                let tree = self.tree(e);
                self.emit(Ins::Eval(tree, dst));
            }
            // What's left has something in it that needs instructions, or is quicker by them:
            // that's worked out first, into working places, and the tree made over to read
            // those.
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
                        let b: Vec<bool> = pieces.iter().map(|p| matches!(p, TextPiece::Code(e) if busy(e) || self.quick(e))).collect();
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

    /// Is this a comparison of something with a text written out, to be made the instruction
    /// for that (`against_text`)? (Not in a program that's to be stepped through, whose
    /// written-out values stay where they're written.)
    fn with_text(&self, op: Op, l: &Expr, r: &Expr) -> bool {
        !self.all.stepping && op.with_constant().is_some() && (matches!(l, Expr::Text(_)) || matches!(r, Expr::Text(_)))
    }

    /// A comparison of something with a text written out, as what its instruction takes:
    /// the operation, the place the something is in (worked out into one if need be), and
    /// the text's number among the program's constants. With the text written first, the
    /// comparison is turned round (`"m" < name` is `name > "m"`).
    fn against_text(&mut self, op: Op, l: Expr, r: Expr) -> (Op, u32, i32) {
        let (op, other, text) = match (l, r) {
            (other, text @ Expr::Text(_)) => (op, other, text),
            (text, other) => (op.turned().unwrap_or(op), other, text),
        };
        let k = self.text_constant(text);
        let a = self.operand(other, false);
        (op.with_constant().unwrap_or(op), a, k as i32)
    }

    /// A text written out, as one of the program's constants: made once as the program
    /// starts and only read after (`All::hoisted`, where each text is kept once however
    /// often it's written). Its number among the constants.
    fn text_constant(&mut self, text: Expr) -> u32 {
        let Expr::Text(t) = &text else { return 0 };
        let k = match self.all.hoisted.iter().position(|h| matches!(h, Expr::Text(o) if o.as_str() == t.as_str())) {
            Some(k) => k,
            None => {
                self.all.constant_types.push(Type::Text);
                self.all.hoisted.push(text);
                self.all.hoisted.len() - 1
            }
        };
        self.all.constants + k as u32
    }

    /// Are these two texts being compared (which comes first; or whether they're the same,
    /// where their types say both are texts)? Then each goes into a place, if it isn't in
    /// one, and an instruction compares them: machine code asks Rust's comparison straight,
    /// where a tree would be handed to the interpreter whole.
    fn two_texts(&self, op: Op, l: &Expr, r: &Expr) -> bool {
        let text = |e: &Expr| matches!(e, Expr::Text(_)) || self.type_of(e) == Some(&Type::Text);
        // (And two things of any kind that takes room of its own, a list, a record, a text
        // that a function gave: each in a place already, or to be worked out into one
        // whatever is done with it.)
        let placed = |e: &Expr| !self.kind(e).plain() && !plain(e) && (matches!(e, Expr::Local(_) | Expr::Take(_)) || busy(e));
        match op {
            Op::LtT | Op::LeT | Op::GtT | Op::GeT => true,
            Op::Eq | Op::Ne => (text(l) && text(r)) || (placed(l) && placed(r)),
            _ => false,
        }
    }

    /// Can it be compared by an instruction: one of the function's names, or something
    /// that takes no room of its own (worked out by instructions into a whole number or a
    /// number, if need be)?
    fn comparable(&self, e: &Expr) -> bool {
        matches!(e, Expr::Local(_) | Expr::Take(_)) || plain(e) || self.whole_work(e)
    }

    /// Worth working out into a place to compare by an instruction: what `comparable` says,
    /// or anything whose type says it's a whole number, a number or a truth (a function's
    /// answer, an item whose number is worked out).
    fn worth(&self, e: &Expr) -> bool {
        self.comparable(e) || matches!(self.kind(e), Kind::Whole | Kind::Number | Kind::Truth)
    }

    /// What kind of value it is, where its types say.
    fn kind(&self, e: &Expr) -> Kind {
        match e {
            Expr::Call(f, _, _) => self.all.returns.get(*f as usize).copied().unwrap_or(Kind::Other),
            // (A byte, or a 16- or 32-bit number, out of a list of them is a whole number.)
            Expr::Item(..) => match self.type_of(e) {
                Some(Type::Byte | Type::Int16 | Type::Int32) => Kind::Whole,
                Some(ty) if kind_of(ty).plain() => kind_of(ty),
                _ => Kind::Other,
            },
            Expr::Field(..) => self.type_of(e).map_or(Kind::Other, kind_of),
            e => tree_kind(e, self.locals, &self.types, &self.all.fields, &self.all.constant_types),
        }
    }

    /// Worked out by instructions into a whole number or a number, with nothing made: a
    /// field of one of the function's records, a `machine` word for bits, `min`, `max` or
    /// `abs` of whole numbers, an item of one of its lists of numbers.
    fn whole_work(&self, e: &Expr) -> bool {
        if !matches!(self.kind(e), Kind::Whole | Kind::Number) {
            return false;
        }
        match e {
            Expr::Field(inner, _) => matches!(**inner, Expr::Local(_)),
            Expr::Kit(k, f, args, _) => bit_op(*k, *f).is_some() && args.iter().all(|a| self.comparable(a)),
            Expr::Builtin(Builtin::MinW | Builtin::MaxW | Builtin::AbsW, args, _) => args.iter().all(|a| matches!(a, Arg::Value(v) if self.comparable(v))),
            Expr::Item(list, index, _) => matches!(**list, Expr::Local(_) | Expr::Constant(_)) && (plain_index(index) || self.quick(index)),
            _ => false,
        }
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
        if let Some(Some(callee)) = self.all.inline.get(f as usize) {
            if self.can_inline(f, callee, &args) {
                let callee = callee.clone();
                return self.inline(f, callee, args, dst);
            }
        }
        let at = self.temps(args.len() as u32);
        // (What's handed over to be changed is opened last, just before the call, where
        // nothing worked out after it could change it: then machine code makes the call
        // itself, the places handed over in a row. That's when every value after the first
        // such place only reads; otherwise each in the order written.)
        let quiet_after = args.iter().skip_while(|a| !matches!(a, Arg::Change(_))).all(|a| match a {
            Arg::Value(e) => !busy(e) && !changes(e),
            Arg::Change(_) => true,
        });
        // (And when everything handed over is one of the function's names, or a field in one:
        // finding such a place works nothing out and takes nothing, so it's the same found
        // after the values as before them, whatever they do.)
        fn in_a_name(p: &Place) -> bool {
            match p {
                Place::Local(_) => true,
                Place::Field(inner, _) => in_a_name(inner),
                _ => false,
            }
        }
        let names_only = args.iter().all(|a| !matches!(a, Arg::Change(p) if !in_a_name(p)));
        if quiet_after || names_only {
            let mut handed = Vec::new();
            for (k, a) in args.into_iter().enumerate() {
                match a {
                    Arg::Value(e) => self.value(e, at + k as u32),
                    Arg::Change(p) => handed.push(p),
                }
            }
            for p in handed {
                let p = self.a_place(p);
                self.emit_at(Ins::Open(p), line);
            }
        } else {
            for (k, a) in args.into_iter().enumerate() {
                match a {
                    Arg::Value(e) => self.value(e, at + k as u32),
                    Arg::Change(p) => {
                        let p = self.a_place(p);
                        self.emit_at(Ins::Open(p), line);
                    }
                }
            }
        }
        self.emit_at(Ins::Call(f, at, dst), line);
    }

    /// Inside a loop (of this function's, or of one written into it).
    fn in_loop(&self) -> bool {
        self.scopes.iter().any(|s| matches!(s, Scope::Loop { .. }))
    }

    /// Can this call have the function written in instead? Not in a window's description,
    /// not too deep, not inside itself, if there's room, and if what it's handed to change
    /// is each one of this function's own names, no two the same (anything else is handed
    /// over the ordinary way, which checks two aren't the same thing as it goes).
    fn can_inline(&self, f: u32, callee: &Callee, args: &[Arg]) -> bool {
        if self.window || self.part || self.inner || self.inline_stack.len() >= INLINE_DEEP || self.inline_stack.contains(&f) || (self.next_extra + callee.slots > self.extra_end && !self.free_extra.iter().any(|(g, _)| *g == f)) || args.len() != callee.params.len() {
            return false;
        }
        if callee.size > INLINE_TINY && !self.in_loop() && self.copies.iter().any(|&(g, n)| g == f && n >= INLINE_COPIES) {
            return false;
        }
        let mut changed: Vec<u32> = Vec::new();
        for a in args {
            if let Arg::Change(p) = a {
                match p {
                    Place::Local(s) if *s < self.locals && !changed.contains(s) => changed.push(*s),
                    _ => return false,
                }
            }
        }
        true
    }

    /// The function written in where it's called: its places given places of this one's own
    /// (a `change` parameter is the caller's variable itself), what it's handed worked out
    /// into them, its body, and its places let go of after (as its frame would have been).
    /// A `return` in it is a jump to its end, its answer put where the call's goes; a
    /// `fail` in it goes where the call's would, to the `try` around the call.
    fn inline(&mut self, f: u32, callee: Callee, args: Vec<Arg>, dst: u32) {
        if !self.in_loop() {
            match self.copies.iter_mut().find(|(g, _)| *g == f) {
                Some((_, n)) => *n += 1,
                None => self.copies.push((f, 1)),
            }
        }
        let base = match self.free_extra.iter().position(|(g, _)| *g == f) {
            Some(k) => self.free_extra.swap_remove(k).1,
            None => {
                let b = self.next_extra;
                self.next_extra += callee.slots;
                self.extra_most = self.extra_most.max(self.next_extra);
                b
            }
        };
        let mut map: Vec<u32> = (0..callee.slots).map(|k| base + k).collect();
        // (A value handed over that's one of this function's names, which the function
        // never changes, is read where it is, rather than copied, when nothing can change
        // it while the function runs: it isn't also handed over to be changed, and nothing
        // else handed over changes anything.)
        let changed: Vec<u32> = args.iter().filter_map(|a| if let Arg::Change(Place::Local(s)) = a { Some(*s) } else { None }).collect();
        let quiet = !args.iter().any(|a| matches!(a, Arg::Value(e) if changes(e)));
        for (k, a) in args.into_iter().enumerate() {
            match a {
                Arg::Value(Expr::Local(s)) if quiet && s < self.locals && !changed.contains(&s) && !callee.changed.contains(&(k as u32)) => map[k] = s,
                // (The place has its type before the value goes in, so that what may be
                // nothing, or else something, is worked out apart from a place that's a
                // whole number, a number or a truth: see `OrElse`.)
                Arg::Value(e) => {
                    if let Some(t) = callee.types.get(k) {
                        self.types[base as usize + k] = t.clone();
                    }
                    self.value(e, base + k as u32)
                }
                Arg::Change(Place::Local(s)) => map[k] = s,
                Arg::Change(_) => {}
            }
        }
        for k in 0..callee.slots {
            if map[k as usize] == base + k {
                if let Some(t) = callee.types.get(k as usize) {
                    self.types[(base + k) as usize] = t.clone();
                }
            }
        }
        let body = renamed(callee.body, &map);
        let line = self.line;
        self.inline_stack.push(f);
        self.inlined.push((dst, Vec::new(), self.scopes.len()));
        self.block(body);
        let (_, ends, _) = self.inlined.pop().unwrap_or((NOWHERE, Vec::new(), 0));
        self.inline_stack.pop();
        self.line = line;
        let here = self.here();
        self.patch_all(ends, here);
        // (Only what's counted has anything to let go of: a whole number, a number or a
        // truth is left where it is, to be written over.)
        for k in 0..callee.slots {
            if map[k as usize] == base + k && !callee.types.get(k as usize).is_some_and(|t| kind_of(t).plain()) {
                self.emit(Ins::Clear(base + k));
            }
        }
        // (Its places are free for the next copy of it.)
        self.free_extra.push((f, base));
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
            Expr::Binary(op, l, r, line) if self.with_text(op, &l, &r) => {
                let mark = self.temp;
                let (c, a, k) = self.against_text(op, *l, *r);
                let at = self.emit_at(if sense { Ins::IfOpK(c, a, k, 0) } else { Ins::UnlessOpK(c, a, k, 0) }, line);
                self.temp = mark;
                vec![at]
            }
            Expr::Binary(op, l, r, line) if compares(op) && (sums(op) || (matches!(op, Op::Eq | Op::Ne) && self.worth(&l) && self.worth(&r)) || (self.comparable(&l) && self.comparable(&r)) || self.two_texts(op, &l, &r)) => {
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
                    if let Some(back) = change {
                        closes.push(*back);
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
    fn body(&mut self, body: Block, change: Option<Ins>) -> (Vec<usize>, Vec<usize>) {
        self.scopes.push(Scope::Loop { leaves: Vec::new(), skips: Vec::new(), change });
        self.block(body);
        match self.scopes.pop() {
            Some(Scope::Loop { leaves, skips, .. }) => (leaves, skips),
            _ => (Vec::new(), Vec::new()),
        }
    }

    /// `Builtin::Empty` of a place, as a tree done for what it does.
    fn emptied(&mut self, p: Place, e: Expr, line: u32) {
        let tree = self.tree(Expr::Builtin(Builtin::Empty, alloc::vec![Arg::Change(p), Arg::Value(e)], line));
        self.emit(Ins::Do(tree));
    }

    fn stmt(&mut self, s: Stmt, line: u32) {
        match s {
            // (A name of the function's, or a field of the record in one, set to an empty
            // list: a step of its own, `Builtin::Empty`, which empties the list that's there
            // where it is when that can be done, and puts a new one there when it can't.
            // A pile filled and emptied over and over is then one list, not one made and
            // let go of each time.)
            Stmt::Let(slot, e) if empty_list(&e) => self.emptied(Place::Local(slot), e, line),
            Stmt::Assign(p, e) if empty_list(&e) && matches!(&p, Place::Local(_)) => self.emptied(p, e, line),
            Stmt::Assign(p, e) if empty_list(&e) && matches!(&p, Place::Field(r, _) if matches!(**r, Place::Local(_))) => self.emptied(p, e, line),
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
                // An item of a variable's field's list (`c.quick[j + 1] = v`): the item's
                // number worked out into a place first (after the value, as the tree does
                // it), so machine code can find the item.
                Place::Item(inner, index, at) if matches!(&*inner, Place::Field(r, _) if matches!(**r, Place::Local(_))) && !changes(&index) => {
                    let later = busy(&index);
                    let v = self.operand(e, later);
                    let i = self.operand(*index, false);
                    let index = if i >= self.locals { Expr::Take(i) } else { Expr::Local(i) };
                    self.places.push(Place::Item(inner, Box::new(index), at));
                    let p = self.places.len() as u32 - 1;
                    self.emit(Ins::Put(p, v));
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
            // A loop that keeps some record's whole-number fields in places of its own while
            // it goes round (`loop_fields`): those read first, and those set written back
            // when it's done. (Not where the program's to be stepped through, where what's
            // looked at has to be where it is.)
            Stmt::While(cond, body) if !self.all.stepping && !self.window && !self.part && {
                let held = loop_fields(&cond, &body, None, &self.types, &self.all.fields, self.locals);
                !held.is_empty()
            } =>
            {
                let held = loop_fields(&cond, &body, None, &self.types, &self.all.fields, self.locals);
                let at = self.temps(held.len() as u32);
                for (i, &(r, k, _)) in held.iter().enumerate() {
                    self.value(Expr::Field(Box::new(Expr::Local(r)), k), at + i as u32);
                }
                let (cond, body) = fields_held(cond, body, &held, at);
                self.stmt(Stmt::While(cond, body), line);
                for (i, &(r, k, set)) in held.iter().enumerate() {
                    if set {
                        self.stmt(Stmt::Assign(Place::Field(Box::new(Place::Local(r)), k), Expr::Local(at + i as u32)), line);
                    }
                }
            }
            // The same for a `for`, a `repeat` and a `for each`, whose body alone goes round
            // (what they count to, or go through, is worked out before the fields' places
            // are read, and reads the record as it is).
            Stmt::ForRange(_, _, _, _, ref body, _) | Stmt::Repeat(_, ref body, _) | Stmt::ForEach(_, _, ref body) if !self.all.stepping && !self.window && !self.part && !loop_fields(&Expr::Truth(true), body, own_name(&s), &self.types, &self.all.fields, self.locals).is_empty() => {
                let own = own_name(&s);
                let (body, rebuild): (Block, Box<dyn FnOnce(Block) -> Stmt>) = match s {
                    Stmt::ForRange(slot, a, z, step, body, l) => (body, Box::new(move |b| Stmt::ForRange(slot, a, z, step, b, l))),
                    Stmt::Repeat(count, body, l) => (body, Box::new(move |b| Stmt::Repeat(count, b, l))),
                    Stmt::ForEach(slot, list, body) => (body, Box::new(move |b| Stmt::ForEach(slot, list, b))),
                    _ => return,
                };
                let held = loop_fields(&Expr::Truth(true), &body, own, &self.types, &self.all.fields, self.locals);
                let at = self.temps(held.len() as u32);
                for (i, &(r, k, _)) in held.iter().enumerate() {
                    self.value(Expr::Field(Box::new(Expr::Local(r)), k), at + i as u32);
                }
                let (_, body) = fields_held(Expr::Truth(true), body, &held, at);
                self.stmt(rebuild(body), line);
                for (i, &(r, k, set)) in held.iter().enumerate() {
                    if set {
                        self.stmt(Stmt::Assign(Place::Field(Box::new(Place::Local(r)), k), Expr::Local(at + i as u32)), line);
                    }
                }
            }
            Stmt::While(cond, body) => {
                let top = self.here();
                self.round_line(line);
                let mut out = self.jump_if(cond, false);
                self.emit(Ins::Round);
                let (mut leaves, skips) = self.body(body, None);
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
                let (mut leaves, skips) = self.body(body, None);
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
                let (mut leaves, skips) = self.body(body, None);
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
                let (mut leaves, skips) = self.body(body, None);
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
                let item_back = match named {
                    Some(list) => Ins::ChangeBackIn(list, slot | state << 16),
                    None => Ins::ChangeBack,
                };
                let (leaves, skips) = self.body(body, Some(item_back));
                self.line = line;
                // A round's end (and where `skip` goes): the item back in, and round again.
                let back = self.here();
                self.emit(item_back);
                self.emit(Ins::Jump(top));
                // Where `leave` goes: the item back in, and the loop over.
                let left = self.here();
                if !leaves.is_empty() {
                    self.emit(item_back);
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
                let (mut leaves, skips) = self.body(body, None);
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
            // (In a function written in: its answer where the call's goes, and on to its end.)
            Stmt::Return(value) if !self.inlined.is_empty() => {
                let (dst, scopes) = self.inlined.last().map_or((NOWHERE, 0), |c| (c.0, c.2));
                if let Some(e) = value {
                    if dst == NOWHERE {
                        let t = self.temp();
                        self.value(e, t);
                        self.emit(Ins::Clear(t));
                    } else {
                        self.value(e, dst);
                    }
                }
                let inner: Vec<Scope> = self.scopes.split_off(scopes.min(self.scopes.len()));
                let saved = core::mem::replace(&mut self.scopes, inner);
                self.close(true);
                let inner = core::mem::replace(&mut self.scopes, saved);
                self.scopes.extend(inner);
                let j = self.emit(Ins::Jump(0));
                if let Some(c) = self.inlined.last_mut() {
                    c.1.push(j);
                }
            }
            Stmt::Return(value) => {
                let leaving = self.scopes.iter().any(|s| matches!(s, Scope::Open(_) | Scope::Loop { change: Some(_), .. }));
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
                // (A whole number written to memory or read from it, in a part that stands alone:
                // an instruction of its own, whose answer nobody reads.)
                e @ Expr::Binary(Op::WordTo | Op::WordAt, ..) => {
                    let t = self.temp();
                    self.value(e, t);
                }
                // (Something added to the end of one of the function's own lists: an
                // instruction of its own, the value worked out first.)
                Expr::Builtin(Builtin::Add, args, _) if matches!(args.as_slice(), [Arg::Change(Place::Local(_)), Arg::Value(_)]) => {
                    let mut given = args.into_iter();
                    let (Some(Arg::Change(Place::Local(list))), Some(Arg::Value(x))) = (given.next(), given.next()) else { return };
                    let v = self.operand(x, false);
                    self.emit(Ins::Push(list, v));
                }
                // (And to the end of a list that's a field of one of them, `add(change r.f, v)`:
                // the value worked out first likewise, then added by machine code,
                // `native::add_to_field`.)
                Expr::Builtin(Builtin::Add, args, line) if matches!(args.as_slice(), [Arg::Change(Place::Field(r, _)), Arg::Value(_)] if matches!(**r, Place::Local(_))) => {
                    let mut given = args.into_iter();
                    let (Some(Arg::Change(place)), Some(Arg::Value(x))) = (given.next(), given.next()) else { return };
                    let v = self.operand(x, false);
                    let added = if v >= self.locals { Expr::Take(v) } else { Expr::Local(v) };
                    let tree = self.tree(Expr::Builtin(Builtin::Add, alloc::vec![Arg::Change(place), Arg::Value(added)], line));
                    self.emit(Ins::Do(tree));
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
            Stmt::Opened(does, floor, at) => {
                self.emit(Ins::Typed(does, floor, at | 2 << 30));
            }
            Stmt::Closing(does, floor) => {
                self.emit(Ins::Typed(does, floor, 1 << 30));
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
                        self.emit(Ins::CanvasHeld(*does, *floor, *at | [0, 0, 2 << 30, 1 << 30][k]));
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
/// Two lists written out in full, the same item for item.
fn same_literals(a: &[Expr], b: &[Expr]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| match (x, y) {
            (Expr::Whole(x), Expr::Whole(y)) => x == y,
            (Expr::Number(x), Expr::Number(y)) => x.to_bits() == y.to_bits(),
            (Expr::Truth(x), Expr::Truth(y)) => x == y,
            (Expr::Text(x), Expr::Text(y)) => x.as_str() == y.as_str(),
            _ => false,
        })
}

/// The type of a list written out in full, by what its items are.
fn written_type(items: &[Expr]) -> Type {
    let one = |e: &Expr| match e {
        Expr::Whole(_) => Type::Whole,
        Expr::Number(_) => Type::Number,
        Expr::Truth(_) => Type::Truth,
        Expr::Text(_) => Type::Text,
        _ => Type::Unit,
    };
    let first = items.first().map_or(Type::Unit, one);
    Type::List(super::share::Counted::new(if items.iter().all(|e| one(e) == first) { first } else { Type::Unit }))
}

pub fn plain_index(e: &Expr) -> bool {
    matches!(e, Expr::Local(_)) || plain(e)
}
