//! A shader written in Bravo, made into the instructions a graphics chip's driver (and
//! the processor, `src/g3d/shade.rs`) is handed.
//!
//! A shader is an ordinary Bravo program with two functions in it:
//!
//! - `corner`, which is asked once for each corner of every triangle: handed what the
//!   corner brings (a record: its place, the way it faces, its spot on a picture, as the
//!   shader names them), it gives the corner's place on the screen and what's to be carried
//!   from the corners to the dots between them;
//! - `colour`, which is asked once for each dot: handed what was carried, it gives the dot's
//!   red, green, blue and how solid it is (or `nothing`: the dot isn't drawn).
//!
//! Either may also take `given`, a record of whatever the shader is set for a drawing (where
//! the eye is, a light, a colour), and `colour` may take `front`, the truth of whether the
//! triangle faces the eye. They're told apart by those names.
//!
//! The same program runs as any Bravo program does, so a shader can be tried, stepped
//! through and checked like one. What's made here is something else: the two functions as
//! a straight row of sums on numbers, which is all a graphics chip can be given. Every
//! function is written into its caller; every record is taken apart into its numbers;
//! every loop is written out, round by round; an `if` works out both of its ways and
//! chooses. So a shader can have only what can be treated so, and is told in plain words
//! what can't: lists, texts and tables; a loop whose rounds aren't known when the shader is
//! made; a whole number that depends on what's worked out for a dot; a function that calls
//! itself.
//!
//! A shader's numbers are 32 bits long, as a chip's are, where a program's are 64. And a
//! number divided by nought is infinity, as chips have it, where a program stops.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::code::{Arg, Block, Builtin, Code, Cond, Expr, Function, Op, Place, Stmt, Type};
use super::Problem;

/// The words' form (`src/g3d/shade.rs` reads it, and says what each means).
pub const MAGIC: u32 = 0x4441_4853;
pub const VERSION: u32 = 1;
mod op {
    pub const CONST: u32 = 0;
    pub const IN: u32 = 1;
    pub const GIVEN: u32 = 2;
    pub const FRONT: u32 = 3;
    pub const ADD: u32 = 10;
    pub const SUB: u32 = 11;
    pub const MUL: u32 = 12;
    pub const DIV: u32 = 13;
    pub const MIN: u32 = 14;
    pub const MAX: u32 = 15;
    pub const POW: u32 = 16;
    pub const NEG: u32 = 20;
    pub const ABS: u32 = 21;
    pub const SQRT: u32 = 22;
    pub const FLOOR: u32 = 23;
    pub const CEIL: u32 = 24;
    pub const SIN: u32 = 25;
    pub const COS: u32 = 26;
    pub const TAN: u32 = 27;
    pub const LT: u32 = 30;
    pub const LE: u32 = 31;
    pub const EQ: u32 = 32;
    pub const NE: u32 = 33;
    pub const AND: u32 = 34;
    pub const OR: u32 = 35;
    pub const NOT: u32 = 36;
    pub const CHOOSE: u32 = 40;
    pub const PICTURE: u32 = 50;
    pub const OUT: u32 = 60;
}

/// The most a corner may bring, the most carried, the most pictures (as `g3d::shade` has
/// them), and how far a shader's loops and functions may go before it's told it's too much.
const CORNER_MOST: usize = 8;
const CARRIED_MOST: usize = 16;
const PICTURES_MOST: i64 = 8;
const ROUNDS_MOST: u32 = 4096;
const DEEP_MOST: u32 = 24;
const LONG_MOST: usize = 60_000;

/// A shader made ready: its words, and where each named thing's numbers are.
#[derive(Clone, Debug)]
pub struct Shader {
    pub words: Vec<u32>,
    /// What it's given, a thing of `given` at a time: its name, where its numbers begin
    /// among all that's given, and how many it has (a place in space has three).
    pub given: Vec<(String, usize, usize)>,
    pub given_len: usize,
    /// What a corner brings, the same way.
    pub brings: Vec<(String, usize, usize)>,
    pub brings_len: usize,
    /// How many numbers are carried from the corners to the dots, and how many pictures
    /// the shader looks in.
    pub carried: usize,
    pub pictures: usize,
}

impl Shader {
    /// Where the numbers of something it's given are (`None`: it's given nothing by that name).
    pub fn given_at(&self, name: &str) -> Option<core::ops::Range<usize>> {
        self.given.iter().find(|g| g.0 == name).map(|g| g.1..g.1 + g.2)
    }
}

/// Something worked out while the shader is made.
#[derive(Clone, Debug, PartialEq)]
enum Val {
    /// A number, by the instruction that makes it.
    Num(u32),
    Truth(u32),
    /// A whole number, known now.
    Whole(i64),
    Record(Vec<Val>),
    /// A `maybe`: the truth of whether there's a value, and the value (none: there never is).
    Maybe(u32, Option<Box<Val>>),
}

type Res<T> = Result<T, Problem>;

fn no<T>(line: u32, message: impl Into<String>) -> Res<T> {
    Err(Problem::new(line, 1, message))
}

/// What a function has given back so far, as its lines are gone through.
#[derive(Default)]
struct Back {
    /// The truth of "it has given something back already" (none: not on any way yet).
    done: Option<u32>,
    value: Option<Val>,
}

/// One stage being made.
struct Maker<'a> {
    code: &'a Code,
    ins: Vec<[u32; 5]>,
    made: u32,
    /// Instructions made already, by what they are: the same sum is made once.
    known: BTreeMap<[u32; 4], u32>,
    /// Numbers known now (what a `CONST` made), by their instruction.
    fixed: BTreeMap<u32, f32>,
    /// The top-level `let`s worked out so far.
    constants: BTreeMap<u32, Val>,
    deep: u32,
    rounds: u32,
    pictures: usize,
    /// The functions being written in, innermost last (one can't be inside itself).
    inside: Vec<u32>,
}

impl<'a> Maker<'a> {
    fn new(code: &'a Code) -> Maker<'a> {
        Maker { code, ins: Vec::new(), made: 0, known: BTreeMap::new(), fixed: BTreeMap::new(), constants: BTreeMap::new(), deep: 0, rounds: 0, pictures: 0, inside: Vec::new() }
    }

    fn emit(&mut self, code: u32, a: u32, b: u32, c: u32) -> u32 {
        if let Some(k) = self.known.get(&[code, a, b, c]) {
            return *k;
        }
        let dst = self.made;
        self.made += if code == op::PICTURE { 4 } else { 1 };
        self.ins.push([code, dst, a, b, c]);
        self.known.insert([code, a, b, c], dst);
        dst
    }

    fn number(&mut self, v: f32) -> u32 {
        let k = self.emit(op::CONST, v.to_bits(), 0, 0);
        self.fixed.insert(k, v);
        k
    }

    fn truth(&mut self, t: bool) -> u32 {
        // (A truth that's known: made by comparing two known numbers, so that it is one.)
        let (zero, one) = (self.number(0.0), self.number(1.0));
        let k = self.emit(op::LT, zero, if t { one } else { zero }, 0);
        self.fixed.insert(k, if t { 1.0 } else { 0.0 });
        k
    }

    /// A truth that's known now, if it is.
    fn known_truth(&self, t: u32) -> Option<bool> {
        self.fixed.get(&t).map(|v| *v != 0.0)
    }

    fn and(&mut self, a: u32, b: u32) -> u32 {
        match (self.known_truth(a), self.known_truth(b)) {
            (Some(true), _) => b,
            (_, Some(true)) => a,
            (Some(false), _) | (_, Some(false)) => self.truth(false),
            _ => self.emit(op::AND, a, b, 0),
        }
    }

    fn or(&mut self, a: u32, b: u32) -> u32 {
        match (self.known_truth(a), self.known_truth(b)) {
            (Some(false), _) => b,
            (_, Some(false)) => a,
            (Some(true), _) | (_, Some(true)) => self.truth(true),
            _ => self.emit(op::OR, a, b, 0),
        }
    }

    fn not(&mut self, a: u32) -> u32 {
        match self.known_truth(a) {
            Some(t) => self.truth(!t),
            None => self.emit(op::NOT, a, 0, 0),
        }
    }

    /// `a` where `t` holds, else `b`.
    fn choose(&mut self, t: u32, a: &Val, b: &Val, line: u32) -> Res<Val> {
        match self.known_truth(t) {
            Some(true) => return Ok(a.clone()),
            Some(false) => return Ok(b.clone()),
            None => {}
        }
        Ok(match (a, b) {
            (Val::Num(x), Val::Num(y)) => Val::Num(if x == y { *x } else { self.emit(op::CHOOSE, t, *x, *y) }),
            (Val::Truth(x), Val::Truth(y)) => Val::Truth(if x == y { *x } else { self.emit(op::CHOOSE, t, *x, *y) }),
            (Val::Whole(x), Val::Whole(y)) if x == y => Val::Whole(*x),
            (Val::Whole(_), Val::Whole(_)) => return no(line, "a shader's whole numbers are known when it's made: this one would depend on what's worked out for each dot (a number can)"),
            (Val::Record(x), Val::Record(y)) if x.len() == y.len() => {
                let mut fields = Vec::with_capacity(x.len());
                for (x, y) in x.iter().zip(y) {
                    fields.push(self.choose(t, x, y, line)?);
                }
                Val::Record(fields)
            }
            // (A value or nothing: whether there is one is itself chosen.)
            (Val::Maybe(..), _) | (_, Val::Maybe(..)) => {
                let yes = self.truth(true);
                let part = |v: &Val| match v {
                    Val::Maybe(has, v) => (*has, v.as_deref().cloned()),
                    v => (yes, Some(v.clone())),
                };
                let ((ha, va), (hb, vb)) = (part(a), part(b));
                let has = match self.choose(t, &Val::Truth(ha), &Val::Truth(hb), line)? {
                    Val::Truth(h) => h,
                    _ => ha,
                };
                let value = match (va, vb) {
                    (Some(x), Some(y)) => Some(self.choose(t, &x, &y, line)?),
                    (Some(x), None) | (None, Some(x)) => Some(x),
                    (None, None) => None,
                };
                Val::Maybe(has, value.map(Box::new))
            }
            _ => return no(line, "Bravo itself went wrong here (a shader's two ways gave different kinds of thing)"),
        })
    }

    // ---- what a shader is handed ---------------------------------------------------------------

    /// A value of a type made of the stage's inputs (`given`: of what the shader is given),
    /// its numbers taken one after another from `next` on.
    fn handed(&mut self, ty: &Type, given: bool, next: &mut u32, line: u32, what: &str) -> Res<Val> {
        match ty {
            Type::Number => {
                let k = self.emit(if given { op::GIVEN } else { op::IN }, *next, 0, 0);
                *next += 1;
                Ok(Val::Num(k))
            }
            Type::Record(r) => {
                let info = &self.code.records[*r];
                let mut fields = Vec::with_capacity(info.fields.len());
                for (_, t) in &info.fields {
                    fields.push(self.handed(t, given, next, line, what)?);
                }
                Ok(Val::Record(fields))
            }
            _ => no(line, format!("{} is made of numbers, by themselves or in records: nothing else can be handed to a shader", what)),
        }
    }

    // ---- lines ---------------------------------------------------------------------------------

    /// A block's lines. `way`: the truth of "this line is come to" (none: always). Whether
    /// every way through it gave something back.
    fn block(&mut self, block: &Block, slots: &mut Vec<Option<Val>>, back: &mut Back, way: Option<u32>) -> Res<bool> {
        for (line, stmt) in block {
            let line = *line;
            if self.ins.len() > LONG_MOST {
                return no(line, "this shader is too long once everything in it is written out");
            }
            match stmt {
                Stmt::Let(slot, e) => {
                    let v = self.expr(e, slots)?;
                    slots[*slot as usize] = Some(v);
                }
                Stmt::Assign(place, e) => {
                    let v = self.expr(e, slots)?;
                    *self.place(place, slots, line)? = v;
                }
                Stmt::Expr(e) => {
                    // (Worked out for nothing: a shader's functions only give values.)
                    self.expr(e, slots)?;
                }
                Stmt::Return(Some(e)) => {
                    let v = self.expr(e, slots)?;
                    let active = match (way, back.done) {
                        (None, None) => None,
                        (Some(w), None) => Some(w),
                        (None, Some(d)) => Some(self.not(d)),
                        (Some(w), Some(d)) => {
                            let free = self.not(d);
                            Some(self.and(w, free))
                        }
                    };
                    back.value = Some(match (active, back.value.take()) {
                        (Some(a), Some(before)) => self.choose(a, &v, &before, line)?,
                        _ => v,
                    });
                    back.done = Some(match (active, back.done) {
                        (None, _) => self.truth(true),
                        (Some(a), None) => a,
                        (Some(a), Some(d)) => self.or(d, a),
                    });
                    // (This way through the block is over; whoever has other ways goes on.)
                    return Ok(true);
                }
                Stmt::Return(None) => return no(line, "a shader's functions each give something back"),
                Stmt::If(arms, otherwise) => {
                    // Each way's own truth, the ways before it not having been taken.
                    let mut not_yet = way;
                    let mut ways: Vec<(u32, Vec<Option<Val>>)> = Vec::new();
                    let mut all_back = true;
                    let mut settled = false;
                    for (cond, inside) in arms {
                        let Cond::Expr(cond) = cond else {
                            return no(line, "a shader can't have `if have`: it has no values that may be missing but the one `colour` gives back");
                        };
                        let Val::Truth(t) = self.expr(cond, slots)? else { return no(line, "Bravo itself went wrong here (an `if` that doesn't ask a truth)") };
                        // (A way that's known now not to be taken isn't written out; one known
                        // to be taken is the last.)
                        if self.known_truth(t) == Some(false) {
                            continue;
                        }
                        let here = match not_yet {
                            Some(w) => Some(self.and(w, t)),
                            None => Some(t),
                        };
                        let here = if self.known_truth(t) == Some(true) { not_yet } else { here };
                        let mut theirs = slots.clone();
                        all_back &= self.block(inside, &mut theirs, back, here)?;
                        ways.push((t, theirs));
                        if self.known_truth(t) == Some(true) {
                            settled = true;
                            break;
                        }
                        let other = self.not(t);
                        not_yet = Some(match not_yet {
                            Some(w) => self.and(w, other),
                            None => other,
                        });
                    }
                    // What's left when none was taken.
                    let mut after = slots.clone();
                    if !settled {
                        match otherwise {
                            Some(inside) => all_back &= self.block(inside, &mut after, back, not_yet)?,
                            None => all_back = false,
                        }
                    }
                    // Each name is what its way made it, the first way that holds counting.
                    for (t, theirs) in ways.into_iter().rev() {
                        for (theirs, after) in theirs.iter().zip(after.iter_mut()) {
                            *after = match (theirs, after.take()) {
                                (Some(a), Some(b)) if *a == b => Some(b),
                                (Some(a), Some(b)) => Some(self.choose(t, a, &b, line)?),
                                // (Named inside one way only: nothing after the `if` can use it.)
                                (_, b) => b,
                            };
                        }
                    }
                    *slots = after;
                    if all_back {
                        return Ok(true);
                    }
                }
                Stmt::ForRange(slot, from, to, step, inside, _) => {
                    let (from, to) = (self.whole(from, slots, line)?, self.whole(to, slots, line)?);
                    let step = match step {
                        Some(s) => self.whole(s, slots, line)?,
                        None => 1,
                    };
                    if step == 0 {
                        return no(line, "a loop's step can't be nought");
                    }
                    let mut k = from;
                    while (step > 0 && k <= to) || (step < 0 && k >= to) {
                        self.round(line)?;
                        slots[*slot as usize] = Some(Val::Whole(k));
                        if self.block(inside, slots, back, way)? {
                            return Ok(true);
                        }
                        k = match k.checked_add(step) {
                            Some(k) => k,
                            None => break,
                        };
                    }
                }
                Stmt::Repeat(times, inside, _) => {
                    let times = self.whole(times, slots, line)?;
                    for _ in 0..times.max(0) {
                        self.round(line)?;
                        if self.block(inside, slots, back, way)? {
                            return Ok(true);
                        }
                    }
                }
                Stmt::While(..) => return no(line, "a shader can't have `while`: how many rounds a loop takes has to be known when the shader is made (`for k from 1 to 8`, `repeat 5 times`)"),
                Stmt::ForEach(..) | Stmt::ForEachEntry(..) | Stmt::ForEachChange(..) => return no(line, "a shader has no lists or tables to go through: it works in numbers"),
                Stmt::Leave | Stmt::Skip => return no(line, "a shader's loops are written out round by round when it's made, so one can't be left or cut short"),
                Stmt::Show(_) => return no(line, "a shader can't `show`: it's worked out by the graphics chip, for every dot"),
                Stmt::Fail(_) | Stmt::Try(..) => return no(line, "nothing in a shader can fail: it's worked out for every dot, and every dot gets an answer"),
                Stmt::When(..) => return no(line, "a shader can't have `when`: it has no choices, only numbers and truths (`if` chooses between two)"),
                _ => return no(line, "a shader can't have this: it's two functions that work numbers out, nothing more"),
            }
        }
        Ok(false)
    }

    fn round(&mut self, line: u32) -> Res<()> {
        self.rounds += 1;
        if self.rounds > ROUNDS_MOST {
            return no(line, format!("this shader's loops come to more than {} rounds: each is written out when the shader is made, and worked out for every dot", ROUNDS_MOST));
        }
        Ok(())
    }

    /// A whole number that's known now.
    fn whole(&mut self, e: &Expr, slots: &mut Vec<Option<Val>>, line: u32) -> Res<i64> {
        match self.expr(e, slots)? {
            Val::Whole(n) => Ok(n),
            _ => no(line, "this has to be a whole number that's known when the shader is made"),
        }
    }

    fn place<'s>(&mut self, place: &Place, slots: &'s mut Vec<Option<Val>>, line: u32) -> Res<&'s mut Val> {
        match place {
            Place::Local(slot) => {
                // (One with nothing in it yet is named now, by being given its first value.)
                let at = &mut slots[*slot as usize];
                Ok(at.get_or_insert(Val::Whole(0)))
            }
            Place::Field(inner, k) => match self.place(inner, slots, line)? {
                Val::Record(fields) if (*k as usize) < fields.len() => Ok(&mut fields[*k as usize]),
                _ => no(line, "Bravo itself went wrong here (a shader's record that isn't one)"),
            },
            _ => no(line, "a shader has no lists or tables: it works in numbers"),
        }
    }

    // ---- values --------------------------------------------------------------------------------

    fn expr(&mut self, e: &Expr, slots: &mut Vec<Option<Val>>) -> Res<Val> {
        Ok(match e {
            Expr::Whole(n) => Val::Whole(*n),
            Expr::Number(n) => Val::Num(self.number(*n as f32)),
            Expr::Truth(t) => Val::Truth(self.truth(*t)),
            Expr::Nothing => Val::Maybe(self.truth(false), None),
            Expr::Local(slot) | Expr::Take(slot) => match slots.get(*slot as usize).and_then(|v| v.clone()) {
                Some(v) => v,
                None => return no(0, "Bravo itself went wrong here (a shader's name with nothing in it)"),
            },
            Expr::Constant(k) => match self.constants.get(k) {
                Some(v) => v.clone(),
                None => {
                    let Some((_, e)) = self.code.constants.get(*k as usize) else { return no(0, "Bravo itself went wrong here (a shader's `let` that isn't there)") };
                    let v = self.expr(e, &mut Vec::new())?;
                    self.constants.insert(*k, v.clone());
                    v
                }
            },
            Expr::Field(inner, k) => match self.expr(inner, slots)? {
                Val::Record(mut fields) if (*k as usize) < fields.len() => fields.swap_remove(*k as usize),
                _ => return no(0, "Bravo itself went wrong here (a shader's record that isn't one)"),
            },
            Expr::Record(_, fields) => {
                let mut made = Vec::with_capacity(fields.len());
                for f in fields {
                    made.push(self.expr(f, slots)?);
                }
                Val::Record(made)
            }
            Expr::Neg(inner, _, line) => match self.expr(inner, slots)? {
                Val::Num(k) => Val::Num(self.emit(op::NEG, k, 0, 0)),
                Val::Whole(n) => match n.checked_neg() {
                    Some(n) => Val::Whole(n),
                    None => return no(*line, "that whole number is too big"),
                },
                _ => return no(*line, "Bravo itself went wrong here (a shader's number that isn't one)"),
            },
            Expr::Not(inner) => match self.expr(inner, slots)? {
                Val::Truth(t) => Val::Truth(self.not(t)),
                _ => return no(0, "Bravo itself went wrong here (a shader's truth that isn't one)"),
            },
            Expr::And(a, b) | Expr::Or(a, b) => {
                let (Val::Truth(x), Val::Truth(y)) = (self.expr(a, slots)?, self.expr(b, slots)?) else { return no(0, "Bravo itself went wrong here (a shader's truth that isn't one)") };
                Val::Truth(if matches!(e, Expr::And(..)) { self.and(x, y) } else { self.or(x, y) })
            }
            Expr::OrElse(a, b) => {
                let (a, b) = (self.expr(a, slots)?, self.expr(b, slots)?);
                match a {
                    Val::Maybe(has, Some(v)) => self.choose(has, &v, &b, 0)?,
                    Val::Maybe(_, None) => b,
                    v => v,
                }
            }
            Expr::Binary(o, a, b, line) => self.binary(*o, a, b, *line, slots)?,
            Expr::Builtin(b, args, line) => self.builtin(*b, args, *line, slots)?,
            Expr::Kit(kit, function, args, line) => self.kit(*kit, *function, args, *line, slots)?,
            Expr::Call(f, args, line) => self.call(*f, args, *line, slots)?,
            Expr::Text(_) | Expr::Pieces(_) => return no(0, "a shader has no texts: it works in numbers"),
            Expr::List(_) | Expr::Item(..) | Expr::From(_) => return no(0, "a shader has no lists: it works in numbers (a record holds several under names)"),
            Expr::Table(_) | Expr::Entry(..) => return no(0, "a shader has no tables: it works in numbers"),
            Expr::Case(..) => return no(0, "a shader has no choices, only numbers and truths"),
            Expr::Colour(_) => return no(0, "a shader's colours are numbers: red, green and blue, each from 0 to 1"),
            Expr::Kept(..) | Expr::Try(..) => return no(0, "a shader can't have this: it's two functions that work numbers out, nothing more"),
        })
    }

    fn binary(&mut self, o: Op, a: &Expr, b: &Expr, line: u32, slots: &mut Vec<Option<Val>>) -> Res<Val> {
        let (x, y) = (self.expr(a, slots)?, self.expr(b, slots)?);
        // Whole numbers: both known, worked out now.
        if let (Val::Whole(x), Val::Whole(y)) = (&x, &y) {
            let (x, y) = (*x, *y);
            let big = || no(line, "that whole number is too big");
            let whole = |v: Option<i64>| v.map(Val::Whole).map_or_else(big, Ok);
            return match o {
                Op::AddW => whole(x.checked_add(y)),
                Op::SubW => whole(x.checked_sub(y)),
                Op::MulW => whole(x.checked_mul(y)),
                Op::DivW | Op::ModW if y == 0 => no(line, "something is divided by nought"),
                Op::DivW => whole(div_floor(x, y).map(|d| d.0)),
                Op::ModW => whole(div_floor(x, y).map(|d| d.1)),
                Op::DivWN => Ok(Val::Num(self.number((x as f64 / y as f64) as f32))),
                Op::Eq => Ok(Val::Truth(self.truth(x == y))),
                Op::Ne => Ok(Val::Truth(self.truth(x != y))),
                Op::LtW => Ok(Val::Truth(self.truth(x < y))),
                Op::LeW => Ok(Val::Truth(self.truth(x <= y))),
                Op::GtW => Ok(Val::Truth(self.truth(x > y))),
                Op::GeW => Ok(Val::Truth(self.truth(x >= y))),
                _ => no(line, "a shader's whole numbers are for counting a loop's rounds: this isn't something it can do with them"),
            };
        }
        if let (Val::Truth(x), Val::Truth(y)) = (&x, &y) {
            // (The same truth, or not: one chosen by the other.)
            let (x, y) = (*x, *y);
            return match o {
                Op::Eq | Op::Ne => {
                    let other = self.not(y);
                    let same = match self.choose(x, &Val::Truth(y), &Val::Truth(other), line)? {
                        Val::Truth(t) => t,
                        _ => y,
                    };
                    Ok(Val::Truth(if o == Op::Eq { same } else { self.not(same) }))
                }
                _ => no(line, "Bravo itself went wrong here (a shader's truths in a sum)"),
            };
        }
        let number = |m: &mut Self, v: Val| match v {
            Val::Num(k) => Ok(k),
            Val::Whole(n) => Ok(m.number(n as f32)),
            _ => no(line, "a shader can only do sums on numbers (a record's are done a number at a time)"),
        };
        let (x, y) = (number(self, x)?, number(self, y)?);
        Ok(match o {
            Op::AddN => Val::Num(self.emit(op::ADD, x, y, 0)),
            Op::SubN => Val::Num(self.emit(op::SUB, x, y, 0)),
            Op::MulN => Val::Num(self.emit(op::MUL, x, y, 0)),
            Op::DivN | Op::DivWN => Val::Num(self.emit(op::DIV, x, y, 0)),
            Op::LtN => Val::Truth(self.emit(op::LT, x, y, 0)),
            Op::LeN => Val::Truth(self.emit(op::LE, x, y, 0)),
            Op::GtN => Val::Truth(self.emit(op::LT, y, x, 0)),
            Op::GeN => Val::Truth(self.emit(op::LE, y, x, 0)),
            Op::Eq => Val::Truth(self.emit(op::EQ, x, y, 0)),
            Op::Ne => Val::Truth(self.emit(op::NE, x, y, 0)),
            _ => return no(line, "a shader's whole numbers are known when it's made: a sum on whole numbers can't take a number that's worked out for each dot (write `2.0`, not `2`, for a number)"),
        })
    }

    fn args(&mut self, args: &[Arg], line: u32, slots: &mut Vec<Option<Val>>) -> Res<Vec<Val>> {
        let mut out = Vec::with_capacity(args.len());
        for a in args {
            match a {
                Arg::Value(e) => out.push(self.expr(e, slots)?),
                Arg::Change(_) => return no(line, "a shader's functions only give values back: none can `change` what it's handed"),
            }
        }
        Ok(out)
    }

    fn builtin(&mut self, b: Builtin, args: &[Arg], line: u32, slots: &mut Vec<Option<Val>>) -> Res<Val> {
        let given = self.args(args, line, slots)?;
        let number = |m: &mut Self, k: usize| match given.get(k) {
            Some(Val::Num(n)) => Ok(*n),
            Some(Val::Whole(n)) => Ok(m.number(*n as f32)),
            _ => no(line, "Bravo itself went wrong here (a shader's number that isn't one)"),
        };
        let one = |m: &mut Self, code: u32, a: u32| Val::Num(m.emit(code, a, 0, 0));
        Ok(match b {
            Builtin::WholeToNumber => Val::Num(number(self, 0)?),
            Builtin::Sqrt => {
                let a = number(self, 0)?;
                one(self, op::SQRT, a)
            }
            Builtin::Sin => {
                let a = number(self, 0)?;
                one(self, op::SIN, a)
            }
            Builtin::Cos => {
                let a = number(self, 0)?;
                one(self, op::COS, a)
            }
            Builtin::Tan => {
                let a = number(self, 0)?;
                one(self, op::TAN, a)
            }
            Builtin::AbsN => {
                let a = number(self, 0)?;
                one(self, op::ABS, a)
            }
            Builtin::MinN | Builtin::MaxN | Builtin::Power => {
                let (a, b2) = (number(self, 0)?, number(self, 1)?);
                let code = match b {
                    Builtin::MinN => op::MIN,
                    Builtin::MaxN => op::MAX,
                    _ => op::POW,
                };
                Val::Num(self.emit(code, a, b2, 0))
            }
            Builtin::AbsW | Builtin::MinW | Builtin::MaxW => match (given.first(), given.get(1), b) {
                (Some(Val::Whole(a)), _, Builtin::AbsW) => Val::Whole(a.checked_abs().unwrap_or(i64::MAX)),
                (Some(Val::Whole(a)), Some(Val::Whole(c)), Builtin::MinW) => Val::Whole(*a.min(c)),
                (Some(Val::Whole(a)), Some(Val::Whole(c)), _) => Val::Whole(*a.max(c)),
                _ => return no(line, "this has to be a whole number that's known when the shader is made"),
            },
            Builtin::Round | Builtin::Floor | Builtin::Ceiling => return no(line, "`round`, `floor` and `ceiling` give whole numbers, and a shader's whole numbers are known when it's made: `rounded_down` and `rounded_up` (with `use maths`) round a number and keep it a number"),
            Builtin::Random => return no(line, "a shader can't ask for a number by chance: it has to give the same dot the same colour each time (a picture of noise does this work)"),
            _ => return no(line, "a shader can't use this word: it works in numbers, with the sums, `sqrt`, `sin`, `cos`, `tan`, `power`, `abs`, `min` and `max`"),
        })
    }

    fn kit(&mut self, kit: u16, function: u16, args: &[Expr], line: u32, slots: &mut Vec<Option<Val>>) -> Res<Val> {
        let Some(the) = super::kit::KITS.get(kit as usize) else { return no(line, "Bravo itself went wrong here (a shader's sub-language that isn't there)") };
        let name = the.functions.get(function as usize).map_or("", |f| f.name);
        let mut given = Vec::with_capacity(args.len());
        for a in args {
            given.push(self.expr(a, slots)?);
        }
        let number = |m: &mut Self, k: usize| match given.get(k) {
            Some(Val::Num(n)) => Ok(*n),
            Some(Val::Whole(n)) => Ok(m.number(*n as f32)),
            _ => no(line, "Bravo itself went wrong here (a shader's number that isn't one)"),
        };
        match (the.name, name) {
            ("shade", "red_at" | "green_at" | "blue_at" | "solid_at") => {
                let Some(Val::Whole(which)) = given.first() else {
                    return no(line, "which picture has to be a whole number that's known when the shader is made (1 for its first)");
                };
                if *which < 1 || *which > PICTURES_MOST {
                    return no(line, format!("a shader's pictures are numbered from 1 to {}", PICTURES_MOST));
                }
                let (which, across, down) = (*which as u32 - 1, number(self, 1)?, number(self, 2)?);
                self.pictures = self.pictures.max(which as usize + 1);
                let first = self.emit(op::PICTURE, which, across, down);
                Ok(Val::Num(first + ["red_at", "green_at", "blue_at", "solid_at"].iter().position(|n| *n == name).unwrap_or(0) as u32))
            }
            ("maths", "rounded_down") => {
                let a = number(self, 0)?;
                Ok(Val::Num(self.emit(op::FLOOR, a, 0, 0)))
            }
            ("maths", "rounded_up") => {
                let a = number(self, 0)?;
                Ok(Val::Num(self.emit(op::CEIL, a, 0, 0)))
            }
            ("maths", "divided") => {
                let (a, b) = (number(self, 0)?, number(self, 1)?);
                Ok(Val::Num(self.emit(op::DIV, a, b, 0)))
            }
            _ => no(line, format!("a shader can't use `{}`: of the sub-languages' words it has the pictures' (`red_at`, `green_at`, `blue_at`, `solid_at`, with `use shade`) and `rounded_down`, `rounded_up` and `divided` (with `use maths`)", name)),
        }
    }

    /// A call: the function's lines written in here, with what it's handed in its names.
    fn call(&mut self, f: u32, args: &[Arg], line: u32, slots: &mut Vec<Option<Val>>) -> Res<Val> {
        let Some(function) = self.code.functions.get(f as usize) else { return no(line, "Bravo itself went wrong here (a shader's function that isn't there)") };
        if self.inside.contains(&f) {
            return no(line, format!("`{}` comes to call itself, which a shader's functions can't: each is written into the one that calls it", function.name));
        }
        if self.deep >= DEEP_MOST {
            return no(line, "this shader's functions call each other too deeply");
        }
        let given = self.args(args, line, slots)?;
        let mut theirs: Vec<Option<Val>> = vec![None; function.slots as usize];
        for (slot, v) in theirs.iter_mut().zip(given) {
            *slot = Some(v);
        }
        self.inside.push(f);
        self.deep += 1;
        let done = self.function(function, &mut theirs);
        self.deep -= 1;
        self.inside.pop();
        done
    }

    /// A function's lines gone through, and what it gives back.
    fn function(&mut self, function: &Function, slots: &mut Vec<Option<Val>>) -> Res<Val> {
        let mut back = Back::default();
        self.block(&function.body, slots, &mut back, None)?;
        match back.value {
            Some(v) => Ok(v),
            None => no(function.line, format!("`{}` gives nothing back, and a shader's functions each give something", function.name)),
        }
    }

    // ---- what a stage gives --------------------------------------------------------------------

    /// A value's numbers, one after another.
    fn numbers(&mut self, v: &Val, out: &mut Vec<u32>, line: u32) -> Res<()> {
        match v {
            Val::Num(k) => out.push(*k),
            Val::Whole(n) => out.push(self.number(*n as f32)),
            Val::Record(fields) => {
                for f in fields {
                    self.numbers(f, out, line)?;
                }
            }
            _ => return no(line, "what a shader's stage gives back is made of numbers"),
        }
        Ok(())
    }

    fn out(&mut self, k: usize, from: u32) {
        self.ins.push([op::OUT, 0, k as u32, from, 0]);
    }
}

/// A stage's instructions with only those an answer needs, and what's handed in (a number
/// that's given, one a corner brings, a number written in the shader) fetched just before
/// the first instruction that works from it: fewer to work out for every dot, and fewer
/// numbers held at the same time. (A function written in may work out more than its caller
/// uses: a place through a map has four numbers, and a direction wants three of them.)
fn tidy(ins: Vec<[u32; 5]>, made: u32) -> Vec<[u32; 5]> {
    // Which instruction makes each number, and what each works from.
    let mut maker = vec![usize::MAX; made as usize];
    for (k, i) in ins.iter().enumerate() {
        if i[0] != op::OUT {
            let wide = if i[0] == op::PICTURE { 4 } else { 1 };
            for j in 0..wide {
                maker[i[1] as usize + j] = k;
            }
        }
    }
    let from = |i: &[u32; 5]| -> [Option<u32>; 3] {
        match i[0] {
            op::CONST | op::IN | op::GIVEN | op::FRONT => [None; 3],
            op::NEG | op::ABS | op::SQRT | op::FLOOR | op::CEIL | op::SIN | op::COS | op::TAN | op::NOT => [Some(i[2]), None, None],
            op::CHOOSE => [Some(i[2]), Some(i[3]), Some(i[4])],
            op::PICTURE => [None, Some(i[3]), Some(i[4])],
            op::OUT => [None, Some(i[3]), None],
            _ => [Some(i[2]), Some(i[3]), None],
        }
    };
    // Needed: what an answer is, and whatever that's worked out from.
    let mut needed = vec![false; ins.len()];
    let mut todo: Vec<usize> = ins.iter().enumerate().filter(|(_, i)| i[0] == op::OUT).map(|(k, _)| k).collect();
    while let Some(k) = todo.pop() {
        if core::mem::replace(&mut needed[k], true) {
            continue;
        }
        for n in from(&ins[k]).into_iter().flatten() {
            let m = maker[n as usize];
            if m != usize::MAX && !needed[m] {
                todo.push(m);
            }
        }
    }
    let handed = |i: &[u32; 5]| matches!(i[0], op::CONST | op::IN | op::GIVEN | op::FRONT);
    let mut put = vec![false; ins.len()];
    let mut out = Vec::with_capacity(ins.len());
    for (k, i) in ins.iter().enumerate() {
        if !needed[k] || handed(i) {
            continue;
        }
        for n in from(i).into_iter().flatten() {
            let m = maker[n as usize];
            if m != usize::MAX && handed(&ins[m]) && !core::mem::replace(&mut put[m], true) {
                out.push(ins[m]);
            }
        }
        out.push(*i);
    }
    out
}

/// Whole division that rounds down, and its remainder, as a program's are (`run.rs`).
fn div_floor(a: i64, b: i64) -> Option<(i64, i64)> {
    let (q, r) = (a.checked_div(b)?, a.checked_rem(b)?);
    if r != 0 && ((r < 0) != (b < 0)) {
        Some((q - 1, r + b))
    } else {
        Some((q, r))
    }
}

/// How many numbers a type is made of (None: it isn't made of numbers alone).
fn count(code: &Code, ty: &Type) -> Option<usize> {
    match ty {
        Type::Number => Some(1),
        Type::Record(r) => code.records.get(*r)?.fields.iter().map(|(_, t)| count(code, t)).sum(),
        _ => None,
    }
}

/// A record's things by name: where each one's numbers begin, and how many.
fn named(code: &Code, ty: &Type) -> Vec<(String, usize, usize)> {
    let Type::Record(r) = ty else { return Vec::new() };
    let mut at = 0;
    code.records[*r]
        .fields
        .iter()
        .map(|(name, t)| {
            let n = count(code, t).unwrap_or(0);
            at += n;
            (name.clone(), at - n, n)
        })
        .collect()
}

/// A function's parameters: each one's name and type.
fn params(f: &Function) -> Vec<(&str, &Type)> {
    (0..f.params.len()).filter_map(|k| Some((f.names.iter().find(|n| n.slot as usize == k)?.name.as_str(), f.types.get(k)?))).collect()
}

/// The shader a checked program is: its `corner` and `colour` made into words. (Asked
/// before the program is made into instructions of Bravo's own: the functions' lines are
/// gone after that.)
pub fn make(code: &Code) -> Res<Shader> {
    let find = |name: &str| code.functions.iter().find(|f| f.name == name);
    let (Some(corner), Some(colour)) = (find("corner"), find("colour")) else {
        return no(1, "a shader has two functions: `corner`, asked for each corner of a triangle, and `colour`, asked for each dot");
    };
    // What each is handed, told apart by name.
    fn split<'a>(code: &Code, f: &'a Function, front_too: bool, given: &mut Option<&'a Type>) -> Res<(Option<usize>, Option<usize>, Option<usize>)> {
        let (mut main, mut front, mut given_at) = (None, None, None);
        for (k, (name, ty)) in params(f).into_iter().enumerate() {
            if f.params[k] {
                return no(f.line, format!("`{}` can't `change` what it's handed", f.name));
            }
            match name {
                "given" => {
                    if given.is_some_and(|g| g != ty) {
                        return no(f.line, "`corner` and `colour` are given the same things: their `given` has to be the same record");
                    }
                    if !matches!(ty, Type::Record(_)) || count(code, ty).is_none() {
                        return no(f.line, "`given` is a record of numbers (and of records of numbers): what the shader is set for a drawing");
                    }
                    *given = Some(ty);
                    given_at = Some(k);
                }
                "front" if front_too => {
                    if *ty != Type::Truth {
                        return no(f.line, "`front` is a truth: whether the triangle faces the eye");
                    }
                    front = Some(k);
                }
                _ if main.is_none() => main = Some(k),
                _ => return no(f.line, format!("`{}` is handed one thing besides `given`{}: `{}` is one too many", f.name, if front_too { " and `front`" } else { "" }, name)),
            }
        }
        Ok((main, front, given_at))
    }
    let mut given: Option<&Type> = None;
    let (c_main, _, c_given) = split(code, corner, false, &mut given)?;
    let (d_main, d_front, d_given) = split(code, colour, true, &mut given)?;
    let given_len = given.and_then(|g| count(code, g)).unwrap_or(0);

    // What a corner brings, and what `corner` gives: the place on the screen, and what's carried.
    let Some(c_main) = c_main else { return no(corner.line, "`corner` is handed what a corner brings: a record with its place in it") };
    let brings_ty = &corner.types[c_main];
    let Some(brings_len) = count(code, brings_ty).filter(|_| matches!(brings_ty, Type::Record(_))) else {
        return no(corner.line, "what a corner brings is a record of numbers (and of records of numbers): its place, and what else the mesh has for it");
    };
    if brings_len > CORNER_MOST {
        return no(corner.line, format!("a corner brings {} numbers, and a mesh's corner has {} (its place, the way it faces and its spot on a picture)", brings_len, CORNER_MOST));
    }
    let carried_ty = match &corner.returns {
        Type::Record(r) => match code.records[*r].fields.as_slice() {
            [(_, place), (_, carried)] if count(code, place) == Some(4) && count(code, carried).is_some() && matches!(carried, Type::Record(_)) => carried,
            _ => return no(corner.line, "`corner` gives back a record of two things: the corner's place on the screen (four numbers), then a record of what's carried to the dots"),
        },
        _ => return no(corner.line, "`corner` gives back a record of two things: the corner's place on the screen (four numbers), then a record of what's carried to the dots"),
    };
    let carried = count(code, carried_ty).unwrap_or(0);
    if carried > CARRIED_MOST {
        return no(corner.line, format!("{} numbers are carried from the corners, and there's room for {}", carried, CARRIED_MOST));
    }
    match d_main {
        Some(k) if colour.types[k] == *carried_ty => {}
        Some(_) => return no(colour.line, "`colour` is handed what `corner` said is carried: the same record"),
        None if carried == 0 => {}
        None => return no(colour.line, "`colour` is handed what `corner` said is carried"),
    }
    let dot_ty = match &colour.returns {
        Type::Maybe(inner) => &**inner,
        other => other,
    };
    if count(code, dot_ty) != Some(4) {
        return no(colour.line, "`colour` gives back a dot's red, green, blue and how solid it is: a record of four numbers (or `maybe` one, `nothing` for a dot that isn't drawn)");
    }

    // The corner's stage.
    let mut m = Maker::new(code);
    let mut slots: Vec<Option<Val>> = vec![None; corner.slots as usize];
    let mut next = 0;
    slots[c_main] = Some(m.handed(brings_ty, false, &mut next, corner.line, "what a corner brings")?);
    if let (Some(k), Some(g)) = (c_given, given) {
        let mut next = 0;
        slots[k] = Some(m.handed(g, true, &mut next, corner.line, "what a shader is given")?);
    }
    m.inside.push(code.functions.iter().position(|f| core::ptr::eq(f, corner)).unwrap_or(0) as u32);
    let gave = m.function(corner, &mut slots)?;
    let mut numbers = Vec::new();
    m.numbers(&gave, &mut numbers, corner.line)?;
    if numbers.len() != 4 + carried {
        return no(corner.line, "Bravo itself went wrong here (what `corner` gave isn't the numbers its type says)");
    }
    for (k, n) in numbers.iter().enumerate() {
        m.out(k, *n);
    }
    let (corner_ins, corner_made, corner_pictures) = (tidy(m.ins, m.made), m.made, m.pictures);

    // The dot's stage.
    let mut m = Maker::new(code);
    let mut slots: Vec<Option<Val>> = vec![None; colour.slots as usize];
    if let Some(k) = d_main {
        let mut next = 0;
        slots[k] = Some(m.handed(carried_ty, false, &mut next, colour.line, "what's carried")?);
    }
    if let (Some(k), Some(g)) = (d_given, given) {
        let mut next = 0;
        slots[k] = Some(m.handed(g, true, &mut next, colour.line, "what a shader is given")?);
    }
    if let Some(k) = d_front {
        slots[k] = Some(Val::Truth(m.emit(op::FRONT, 0, 0, 0)));
    }
    m.inside.push(code.functions.iter().position(|f| core::ptr::eq(f, colour)).unwrap_or(0) as u32);
    let gave = m.function(colour, &mut slots)?;
    let (kept, dot) = match gave {
        Val::Maybe(has, Some(v)) => (Some(has), *v),
        Val::Maybe(has, None) => {
            // (Nothing on every way: no dot is ever drawn.)
            let zero = m.number(0.0);
            (Some(has), Val::Record(vec![Val::Num(zero); 4]))
        }
        v => (None, v),
    };
    let mut numbers = Vec::new();
    m.numbers(&dot, &mut numbers, colour.line)?;
    if numbers.len() != 4 {
        return no(colour.line, "Bravo itself went wrong here (what `colour` gave isn't four numbers)");
    }
    for (k, n) in numbers.iter().enumerate() {
        m.out(k, *n);
    }
    if let Some(kept) = kept.filter(|k| m.known_truth(*k) != Some(true)) {
        m.out(4, kept);
    }
    let pictures = m.pictures.max(corner_pictures);
    let (dot_ins, dot_made) = (tidy(m.ins, m.made), m.made);

    let mut words = vec![MAGIC, VERSION, given_len as u32, pictures as u32, brings_len as u32, carried as u32, corner_made, corner_ins.len() as u32, dot_made, dot_ins.len() as u32];
    for i in corner_ins.iter().chain(dot_ins.iter()) {
        words.extend_from_slice(i);
    }
    Ok(Shader {
        words,
        given: given.map_or_else(Vec::new, |g| named(code, g)),
        given_len,
        brings: named(code, brings_ty),
        brings_len,
        carried,
        pictures,
    })
}
