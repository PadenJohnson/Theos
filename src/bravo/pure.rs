//! Which of a program's functions only work values out: they change nothing they're handed,
//! show nothing, ask nothing and keep nothing, and call only functions that are the same.
//!
//! What such a function gives depends on what it's handed and on nothing else, so it makes
//! no difference when it's called, how often, or on which of the processor's cores; that's
//! what lets work be shared out over them (`cores.rs`) with no word of the program saying
//! so, and what's worked out twice (after trouble on a core) be the same both times.
//!
//! Read off the checked program, before it's turned into instructions.

use alloc::vec;
use alloc::vec::Vec;

use super::code::{Arg, Block, Builtin, Code, Cond, Expr, Op, Place, Query, Stmt, TextPiece};
use super::kit;

/// For each function: does it only work values out?
pub fn functions(code: &Code) -> Vec<bool> {
    // What each says for itself, and whom it calls.
    let mut pure = vec![true; code.functions.len()];
    let mut calls: Vec<Vec<u32>> = vec![Vec::new(); code.functions.len()];
    for (k, f) in code.functions.iter().enumerate() {
        pure[k] = !f.params.iter().any(|change| *change) && block(&f.body, &mut calls[k]);
    }
    // One that calls one that isn't, isn't: round and round until nothing changes.
    loop {
        let mut changed = false;
        for k in 0..pure.len() {
            if pure[k] && calls[k].iter().any(|c| !pure.get(*c as usize).copied().unwrap_or(false)) {
                pure[k] = false;
                changed = true;
            }
        }
        if !changed {
            return pure;
        }
    }
}

/// A question's own parts (what's asked of each item): do they only work values out, given
/// which functions do? (They may not change the function's variables either: each item is
/// worked on by itself.)
pub fn question(q: &Query, pure: &[bool]) -> bool {
    let mut calls = Vec::new();
    [&q.filter, &q.sort, &q.select].into_iter().flatten().all(|e| expr(e, &mut calls, true)) && calls.iter().all(|c| pure.get(*c as usize).copied().unwrap_or(false))
}

fn block(b: &Block, calls: &mut Vec<u32>) -> bool {
    b.iter().all(|(_, s)| stmt(s, calls))
}

fn stmt(s: &Stmt, calls: &mut Vec<u32>) -> bool {
    let e = |e: &Expr, calls: &mut Vec<u32>| expr(e, calls, false);
    match s {
        Stmt::Let(_, v) | Stmt::Expr(v) | Stmt::Fail(v) | Stmt::Return(Some(v)) => e(v, calls),
        Stmt::Assign(p, v) => place(p, calls, false) && e(v, calls),
        Stmt::If(branches, otherwise) => {
            branches.iter().all(|(c, b)| {
                let (Cond::Expr(c) | Cond::Have(_, c)) = c;
                e(c, calls) && block(b, calls)
            }) && otherwise.as_ref().is_none_or(|b| block(b, calls))
        }
        Stmt::While(c, b) | Stmt::Repeat(c, b, _) | Stmt::ForEach(_, c, b) | Stmt::ForEachEntry(_, _, c, b) => e(c, calls) && block(b, calls),
        Stmt::ForEachChange(_, p, b) => place(p, calls, false) && block(b, calls),
        Stmt::ForRange(_, from, to, step, b, _) => e(from, calls) && e(to, calls) && step.as_ref().is_none_or(|s| e(s, calls)) && block(b, calls),
        Stmt::When(subject, arms, otherwise) => e(subject, calls) && arms.iter().all(|(_, b)| block(b, calls)) && otherwise.as_ref().is_none_or(|b| block(b, calls)),
        Stmt::Return(None) | Stmt::Leave | Stmt::Skip => true,
        Stmt::Try(call, _, b) => e(call, calls) && block(b, calls),
        // Showing, starting tasks, and what's on a screen are all about the world.
        Stmt::Show(_) | Stmt::Together(_) | Stmt::Column(_) | Stmt::Row(_) | Stmt::Label(_) | Stmt::Button(..) | Stmt::Field(..) | Stmt::Tick(..) | Stmt::Space => false,
        Stmt::Every(..) | Stmt::Pick(..) | Stmt::Canvas(..) | Stmt::Dialog(..) | Stmt::Menu(..) | Stmt::Slider(..) | Stmt::Window(..) | Stmt::Typed(..) | Stmt::Opened(..) | Stmt::Closing(..) => false,
    }
}

fn place(p: &Place, calls: &mut Vec<u32>, question: bool) -> bool {
    match p {
        Place::Local(_) => true,
        Place::Field(inner, _) => place(inner, calls, question),
        Place::Item(inner, e, _) | Place::Entry(inner, e) => place(inner, calls, question) && expr(e, calls, question),
    }
}

/// `question`: inside a question's own parts, where nothing of the function's may be
/// changed (elsewhere a function may change its own variables as it likes).
fn expr(e: &Expr, calls: &mut Vec<u32>, question: bool) -> bool {
    let all = |v: &[Expr], calls: &mut Vec<u32>| v.iter().all(|e| expr(e, calls, question));
    let args = |a: &[Arg], calls: &mut Vec<u32>| {
        a.iter().all(|a| match a {
            Arg::Value(e) => expr(e, calls, question),
            Arg::Change(p) => !question && place(p, calls, question),
        })
    };
    match e {
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Local(_) | Expr::Take(_) | Expr::Constant(_) | Expr::Colour(_) => true,
        Expr::Call(f, a, _) => {
            calls.push(*f);
            // (Handing something over to be changed: the function called isn't one of these.)
            args(a, calls)
        }
        Expr::Builtin(b, a, _) => !matches!(b, Builtin::Ask | Builtin::Random | Builtin::Copy | Builtin::Copied) && args(a, calls),
        Expr::Kit(k, f, a, _) => kit::KITS[*k as usize].functions[*f as usize].pure && all(a, calls),
        Expr::Kept(..) | Expr::Binary(Op::WordAt | Op::WordTo, ..) => false,
        Expr::From(q) => expr(&q.over, calls, question) && [&q.filter, &q.sort, &q.select].into_iter().flatten().all(|e| expr(e, calls, question)),
        Expr::Field(inner, _) | Expr::Not(inner) | Expr::Neg(inner, ..) => expr(inner, calls, question),
        Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) | Expr::Binary(_, a, b, _) | Expr::Try(a, b, _) => expr(a, calls, question) && expr(b, calls, question),
        Expr::Record(_, v) | Expr::Case(_, _, v) | Expr::List(v) => all(v, calls),
        Expr::Table(pairs) => pairs.iter().all(|(k, v)| expr(k, calls, question) && expr(v, calls, question)),
        Expr::Pieces(pieces) => pieces.iter().all(|p| match p {
            TextPiece::Lit(_) => true,
            TextPiece::Code(e) => expr(e, calls, question),
        }),
    }
}

/// How much is written in a question's parts (each thing to work out counts one, a call of
/// the program's own functions a good many, since what's in them isn't seen from here):
/// what there is to go on, before anything is run, for whether sharing it out is worth it.
pub fn weight(q: &Query) -> u32 {
    [&q.filter, &q.sort, &q.select].into_iter().flatten().map(size).fold(1u32, u32::saturating_add)
}

fn size(e: &Expr) -> u32 {
    let all = |v: &[Expr]| v.iter().map(size).fold(0u32, u32::saturating_add);
    let args = |a: &[Arg]| {
        a.iter()
            .map(|a| match a {
                Arg::Value(e) => size(e),
                Arg::Change(_) => 1,
            })
            .fold(0u32, u32::saturating_add)
    };
    1u32.saturating_add(match e {
        Expr::Call(_, a, _) => 60u32.saturating_add(args(a)),
        Expr::Builtin(_, a, _) => 4u32.saturating_add(args(a)),
        Expr::Kit(_, _, a, _) => 20u32.saturating_add(all(a)),
        Expr::From(q) => 60u32.saturating_add(weight(q)),
        Expr::Field(inner, _) | Expr::Not(inner) | Expr::Neg(inner, ..) | Expr::Kept(inner, ..) => size(inner),
        Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) | Expr::Binary(_, a, b, _) | Expr::Try(a, b, _) => size(a).saturating_add(size(b)),
        Expr::Record(_, v) | Expr::Case(_, _, v) | Expr::List(v) => 2u32.saturating_add(all(v)),
        Expr::Table(pairs) => pairs.iter().map(|(k, v)| size(k).saturating_add(size(v))).fold(4u32, u32::saturating_add),
        Expr::Pieces(pieces) => pieces
            .iter()
            .map(|p| match p {
                TextPiece::Lit(_) => 1,
                TextPiece::Code(e) => 2u32.saturating_add(size(e)),
            })
            .fold(2u32, u32::saturating_add),
        _ => 0,
    })
}

/// The function's places a question's parts read (each once), apart from the item's own.
pub fn reads(q: &Query) -> Vec<u32> {
    let mut out = Vec::new();
    for e in [&q.filter, &q.sort, &q.select].into_iter().flatten() {
        locals(e, &mut out);
    }
    out.retain(|s| *s != q.slot);
    out.sort_unstable();
    out.dedup();
    out
}

fn locals(e: &Expr, out: &mut Vec<u32>) {
    let args = |a: &[Arg], out: &mut Vec<u32>| {
        for a in a {
            match a {
                Arg::Value(e) => locals(e, out),
                Arg::Change(p) => place_locals(p, out),
            }
        }
    };
    match e {
        Expr::Local(s) | Expr::Take(s) => out.push(*s),
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Text(_) | Expr::Nothing | Expr::Constant(_) | Expr::Colour(_) => {}
        Expr::Call(_, a, _) | Expr::Builtin(_, a, _) => args(a, out),
        Expr::Kit(_, _, a, _) | Expr::Record(_, a) | Expr::Case(_, _, a) | Expr::List(a) => a.iter().for_each(|e| locals(e, out)),
        Expr::From(q) => {
            locals(&q.over, out);
            [&q.filter, &q.sort, &q.select].into_iter().flatten().for_each(|e| locals(e, out));
        }
        Expr::Field(inner, _) | Expr::Not(inner) | Expr::Neg(inner, ..) | Expr::Kept(inner, ..) => locals(inner, out),
        Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) | Expr::Binary(_, a, b, _) | Expr::Try(a, b, _) => {
            locals(a, out);
            locals(b, out);
        }
        Expr::Table(pairs) => pairs.iter().for_each(|(k, v)| {
            locals(k, out);
            locals(v, out);
        }),
        Expr::Pieces(pieces) => pieces.iter().for_each(|p| {
            if let TextPiece::Code(e) = p {
                locals(e, out);
            }
        }),
    }
}

fn place_locals(p: &Place, out: &mut Vec<u32>) {
    match p {
        Place::Local(s) => out.push(*s),
        Place::Field(inner, _) => place_locals(inner, out),
        Place::Item(inner, e, _) | Place::Entry(inner, e) => {
            place_locals(inner, out);
            locals(e, out);
        }
    }
}
