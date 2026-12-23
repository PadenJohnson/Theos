//! A shader as instructions: the form a shader written in Bravo is handed over in, and the
//! processor working it out.
//!
//! A shader written in Bravo (`src/bravo/shade.rs` makes this of it) comes here as a row of
//! plain instructions on numbers: every function written into its caller, every record taken
//! apart into its numbers, every `if` a choice between two values that were both worked
//! out. No loops, no calls, no memory: a number is made once and never changed. That's the
//! one form every maker's graphics chip can be made code for, and the one this file works
//! out on the processor, which is the picture every chip's is held to.
//!
//! **The words** (32 bits each). Ten to begin with: `MAGIC`, `VERSION`, how many numbers the
//! shader is given (its uniforms, the same for both stages), how many pictures it looks
//! in, how many numbers a corner brings, how many are carried from the corners to the
//! dots between, then for the corner's stage and for the dot's each how many numbers it
//! makes and how many instructions it has. Then the instructions, the corner's first, five
//! words each: what to do (`op`), where the answer goes, and up to three things it's
//! worked out from. A number is known by the order it was made in, from 0.
//!
//! **What they mean** is each one operation on 32-bit numbers as IEEE 754 defines it,
//! rounded to nearest, with nothing joined (no multiply-and-add in one step) and nothing
//! reordered: so the processor gives the same bits on every computer, and a shader written
//! in Bravo after one written in Rust gives the same picture bit for bit. Where IEEE 754
//! leaves a choice, the words don't: `MAX` is its first number unless the second is larger
//! or the first isn't a number at all, and `MIN` the same with smaller (so of two noughts
//! of different sign, which compare equal, the first; and the one that is a number when
//! the other isn't); a comparison with something that isn't a number is false; and an
//! answer that isn't a number is given as the one plain "not a number" (processors make
//! different ones). A truth is the number 1 or 0. The square root, sine, cosine, tangent
//! and powers are Theos's own (`real`). (One thing still differs, and it's Theos's own
//! doing: on a PC its kernel has the processor take numbers too small to be normal, below
//! about 1e-38, as nought, `cpu::tiny_as_zero`, where apps there, and everything on ARM,
//! keep them. A shader's number that small is nought in the one place and itself in the
//! others; no dot's colour can show it. `tools/g3dtest shade` works a shader out both
//! ways on one computer.)
//!
//! **What the processor does with them.** A number that's the same for every dot of a
//! drawing (what's given, what's written in the shader, and whatever is worked out from
//! those alone) is worked out once for the drawing (`Stage::ones_for`): of the lit shader's
//! instructions, 52 of a corner's 132 and 19 of a dot's 126. The rest are worked out for
//! each dot: a run of up to 64 dots of a row at once (`Stage::work`: each number has a
//! place holding it for every dot of the run, and each instruction is a short loop over
//! those, so telling the instructions apart costs once a run and not once a dot), or one
//! dot or corner by itself (`Stage::work_one`). Numbers needed at the same time share
//! places (`places`). The three ways mean the same, to the bit, and the checks hold them
//! to each other.

use alloc::vec;
use alloc::vec::Vec;

use super::{mesh, Sampler, Shader, Texture, Varyings, MAX_VARYINGS, V4};

/// The first word, and the form's number.
pub const MAGIC: u32 = 0x4441_4853;
pub const VERSION: u32 = 1;
/// Words before the instructions, and words an instruction takes.
pub const HEAD: usize = 10;
pub const WORDS: usize = 5;
/// The most a corner may bring (a place, the way it faces and a spot on a picture, as a
/// mesh's corners have), and the most carried to the dots (the core's four varyings).
pub const CORNER_MOST: usize = 8;
pub const CARRIED_MOST: usize = MAX_VARYINGS * 4;
/// The most pictures a shader may look in.
pub const PICTURES_MOST: usize = 8;
/// The most numbers held at the same time (each takes a place 64 dots long).
pub const PLACES_MOST: usize = 96;
/// Dots worked out at once.
pub const RUN: usize = 64;

/// What an instruction does. (Its answer's place is the second word; `a`, `b`, `c` the
/// third to fifth.)
pub mod op {
    /// The number whose bits are `a`.
    pub const CONST: u32 = 0;
    /// The `a`-th number the stage is handed: of the corner, or of what's carried.
    pub const IN: u32 = 1;
    /// The `a`-th number the shader is given.
    pub const GIVEN: u32 = 2;
    /// Whether the triangle faces the eye (the dot's stage only): a truth.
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
    /// Comparisons of two numbers: a truth.
    pub const LT: u32 = 30;
    pub const LE: u32 = 31;
    pub const EQ: u32 = 32;
    pub const NE: u32 = 33;
    /// Truths: both, either, not.
    pub const AND: u32 = 34;
    pub const OR: u32 = 35;
    pub const NOT: u32 = 36;
    /// `b` where the truth `a` holds, else `c` (both numbers, or both truths).
    pub const CHOOSE: u32 = 40;
    /// Picture `a` at the spot (`b` across, `c` down, each from 0 to 1): four numbers, red,
    /// green, blue and how solid, in this place and the three after it.
    pub const PICTURE: u32 = 50;
    /// What the stage gives: its `a`-th answer is the number (or truth) `b`. The corner's
    /// stage gives the place on the screen (four numbers, before the divide) and then what's
    /// carried; the dot's gives red, green, blue and how solid, and fifth, if it says so, the
    /// truth of whether the dot is drawn at all.
    pub const OUT: u32 = 60;
}

#[derive(Clone, Copy)]
struct Ins {
    code: u8,
    /// Which of `a`, `b`, `c` and the answer are numbers that are the same for every dot
    /// (`A`, `B`, `C`, `D`): those are kept once for a drawing, apart from the places.
    one: u8,
    /// Places (after `read`: before it, the numbers of the numbers themselves).
    dst: u16,
    b: u16,
    c: u16,
    /// A place, or what a `CONST`, `IN`, `GIVEN`, `PICTURE` or `OUT` says.
    a: u32,
}

/// An instruction for one thing by itself: every number's place in one row (the places,
/// then the numbers kept once), and what it says besides (`x`).
#[derive(Clone, Copy)]
struct Single {
    code: u8,
    d: u16,
    a: u16,
    b: u16,
    c: u16,
    x: u32,
}

/// The rows a stage's own code is given to work in: one for each of its places and two
/// more. A stage with more places than that is given no code (`Stage::set_made`), so that
/// what's put by for those rows on a core's stack stays small.
const MADE_ROWS: usize = 24;

const A: u8 = 1;
const B: u8 = 2;
const C: u8 = 4;
const D: u8 = 8;
/// The most numbers that are the same for every dot of a drawing.
pub const ONES_MOST: usize = 1024;

/// The processor's own code for a stage's instructions, made by a code maker written in
/// Bravo (`makers/`: it's handed `Stage::placed`) and called as C code is, with: how many
/// dots (1 to 64); the rows of what the stage is handed (`RUN` numbers a row, one for each
/// dot); the numbers kept once for the drawing; whether the triangle faces the eye, as the
/// bits of 1.0 or 0.0; the rows the answers go to; rows to work in (one for each place,
/// and two more); whose pictures; and the function that looks in them. It works out four
/// dots at a time: up to three past the last are worked out and written too.
pub type Made = unsafe extern "C" fn(usize, *const f32, *const f32, u32, *mut f32, *mut f32, *const (), Look);

/// The function a stage's own code looks in a picture by: whose pictures, which of them,
/// where four spots' across and down are, where the four rows for what's seen begin
/// (red's, then green's, blue's and solidness's), and how many of the four dots there are.
pub type Look = unsafe extern "C" fn(*const (), usize, *const f32, *const f32, *mut f32, usize);

/// (`ctx`: a `&[(&Texture, Sampler)]`, where `Stage::work` keeps it for the call.)
unsafe extern "C" fn look(ctx: *const (), which: usize, across: *const f32, down: *const f32, out: *mut f32, dots: usize) {
    // SAFETY: `ctx` is what `work` handed the stage's code; the code hands on rows that
    // have these four dots in them.
    let pictures = unsafe { *(ctx as *const &[(&Texture, Sampler)]) };
    let picture = pictures.get(which);
    for k in 0..dots.min(4) {
        let c = unsafe { picture.map_or([0.0; 4], |(t, s)| t.sample(*s, *across.add(k), *down.add(k))) };
        for (row, c) in c.iter().enumerate() {
            unsafe { *out.add(row * RUN + k) = *c };
        }
    }
}

/// One of a shader's two stages, ready to be worked out.
pub struct Stage {
    /// What's worked out once for a drawing, and what's worked out for each dot (or
    /// corner): a run of them (`each`), or one by itself (`single`, the same instructions).
    once: Vec<Ins>,
    each: Vec<Ins>,
    single: Vec<Single>,
    /// The processor's own code for `each`, where some has been made.
    made: Option<Made>,
    /// How many numbers it's handed, and how many it gives.
    inputs: usize,
    outputs: usize,
    places: usize,
    ones: usize,
}

/// A shader ready to draw with: the corner's stage and the dot's.
pub struct Program {
    pub corner: Stage,
    pub dot: Stage,
    /// How many numbers it's given, how many pictures it looks in, how many numbers a
    /// corner brings and how many are carried.
    pub given: usize,
    pub pictures: usize,
    pub brings: usize,
    pub carried: usize,
    /// Whether the dot's stage ever says a dot isn't drawn.
    pub leaves_out: bool,
}

impl Program {
    /// A shader's words made ready, having looked at every one: an instruction works from
    /// numbers made before it, of the kind it needs (a number, or a truth), every answer is
    /// given once, and nothing reaches past what the words say there is. So working it out
    /// needs no looking, and a chip's code maker can take the words at their word.
    pub fn read(words: &[u32]) -> Result<Program, &'static str> {
        if words.len() < HEAD || words[0] != MAGIC {
            return Err("these aren't a shader's words");
        }
        if words[1] != VERSION {
            return Err("this shader was made for another Theos");
        }
        let n = |k: usize| words[k] as usize;
        let (given, pictures, brings, carried) = (n(2), n(3), n(4), n(5));
        if brings > CORNER_MOST {
            return Err("a corner brings more than a mesh's corner has (a place, the way it faces, a spot on a picture: eight numbers)");
        }
        if carried > CARRIED_MOST {
            return Err("more is carried from the corners than there's room for (sixteen numbers)");
        }
        if pictures > PICTURES_MOST || given > 4096 {
            return Err("the shader is given more than there's room for");
        }
        let (made_c, len_c, made_d, len_d) = (n(6), n(7), n(8), n(9));
        if words.len() != HEAD + (len_c.saturating_add(len_d)).saturating_mul(WORDS) {
            return Err("the shader's words are cut short");
        }
        let at = HEAD + len_c * WORDS;
        let corner = Stage::read(&words[HEAD..at], made_c, brings, given, pictures, 4 + carried, false)?;
        let dot = Stage::read(&words[at..], made_d, carried, given, pictures, 5, true)?;
        Ok(Program { leaves_out: dot.0, corner: corner.1, dot: dot.1, given, pictures, brings, carried })
    }
}

/// The larger of two numbers, as the words mean it: the first, unless the second is larger
/// or the first isn't a number. (Not `f32::max`: of two noughts of different sign it gives
/// one on a PC and the other on an ARM computer.)
#[inline(always)]
fn most(a: f32, b: f32) -> f32 {
    if a < b || a != a {
        b
    } else {
        a
    }
}

/// The smaller of two, likewise.
#[inline(always)]
fn least(a: f32, b: f32) -> f32 {
    if b < a || a != a {
        b
    } else {
        a
    }
}

/// An answer as it's given: one that isn't a number is the one plain "not a number".
#[inline(always)]
fn given_out(v: f32) -> f32 {
    if v != v {
        f32::from_bits(0x7FC0_0000)
    } else {
        v
    }
}

/// What one instruction on numbers gives: the one meaning of each, for everything that's
/// worked out a number at a time. (`Stage::work` has the same sums as loops.)
#[inline(always)]
fn sum(code: u32, a: f32, b: f32, c: f32) -> f32 {
    let truth = |t: bool| if t { 1.0f32 } else { 0.0 };
    match code {
        op::ADD => a + b,
        op::SUB => a - b,
        op::MUL => a * b,
        op::DIV => a / b,
        op::MIN => least(a, b),
        op::MAX => most(a, b),
        op::POW => real::powf(a, b),
        op::NEG => -a,
        op::ABS => a.abs(),
        op::SQRT => real::sqrtf(a),
        op::FLOOR => real::floorf(a),
        op::CEIL => real::ceilf(a),
        op::SIN => real::sinf(a),
        op::COS => real::cosf(a),
        op::TAN => real::tanf(a),
        op::LT => truth(a < b),
        op::LE => truth(a <= b),
        op::EQ => truth(a == b),
        op::NE => truth(a != b),
        op::AND => a * b,
        op::OR => most(a, b),
        op::NOT => 1.0 - a,
        // (`op::CHOOSE`: `read` lets nothing else come here.)
        _ => {
            if a != 0.0 {
                b
            } else {
                c
            }
        }
    }
}

impl Stage {
    /// (And whether its last answer, the one it needn't give, is given.)
    fn read(words: &[u32], made: usize, inputs: usize, given: usize, pictures: usize, outputs: usize, dot: bool) -> Result<(bool, Stage), &'static str> {
        const NUMBER: u8 = 1;
        const TRUTH: u8 = 2;
        if made > u16::MAX as usize {
            return Err("the shader is too long");
        }
        // What kind each number is, once it's made; and which answers are given.
        let mut kind = vec![0u8; made];
        let mut out = vec![false; outputs];
        let mut ins = Vec::with_capacity(words.len() / WORDS);
        for w in words.chunks_exact(WORDS) {
            let (code, dst, a, b, c) = (w[0], w[1] as usize, w[2], w[3] as usize, w[4] as usize);
            let is = |k: usize, want: u8| k < made && kind[k] == want;
            let gives = match code {
                op::CONST => NUMBER,
                op::IN if (a as usize) < inputs => NUMBER,
                op::GIVEN if (a as usize) < given => NUMBER,
                op::FRONT if dot => TRUTH,
                op::ADD | op::SUB | op::MUL | op::DIV | op::MIN | op::MAX | op::POW if is(a as usize, NUMBER) && is(b, NUMBER) => NUMBER,
                op::NEG | op::ABS | op::SQRT | op::FLOOR | op::CEIL | op::SIN | op::COS | op::TAN if is(a as usize, NUMBER) => NUMBER,
                op::LT | op::LE | op::EQ | op::NE if is(a as usize, NUMBER) && is(b, NUMBER) => TRUTH,
                op::AND | op::OR if is(a as usize, TRUTH) && is(b, TRUTH) => TRUTH,
                op::NOT if is(a as usize, TRUTH) => TRUTH,
                op::CHOOSE if is(a as usize, TRUTH) && b < made && c < made && kind[b] != 0 && kind[b] == kind[c] => kind[b],
                op::PICTURE if (a as usize) < pictures && is(b, NUMBER) && is(c, NUMBER) => NUMBER,
                op::OUT => {
                    let k = a as usize;
                    // (The dot's fifth answer is a truth; every other a number.)
                    let want = if dot && k == 4 { TRUTH } else { NUMBER };
                    if k >= outputs || out[k] || !is(b, want) {
                        return Err("the shader's words don't hold together (an answer)");
                    }
                    out[k] = true;
                    ins.push(Ins { code: code as u8, one: 0, dst: 0, a, b: b as u16, c: 0 });
                    continue;
                }
                _ => return Err("the shader's words don't hold together (an instruction)"),
            };
            let wide = if code == op::PICTURE { 4 } else { 1 };
            if dst + wide > made || kind[dst..dst + wide].iter().any(|k| *k != 0) {
                return Err("the shader's words don't hold together (a number made twice)");
            }
            kind[dst..dst + wide].fill(gives);
            ins.push(Ins { code: code as u8, one: 0, dst: dst as u16, a, b: b as u16, c: c as u16 });
        }
        // (The dot's stage needn't say whether the dot is drawn: then every one is.)
        let needed = if dot { 4 } else { outputs };
        if out[..needed].iter().any(|given| !given) {
            return Err("the shader's words don't hold together (an answer is missing)");
        }
        let leaves_out = dot && out[4];
        let (places, ones) = places(&mut ins, made)?;
        // What's worked out once for a drawing, apart from what's worked out for each dot;
        // and the second as one dot by itself takes it, every number's place in one row.
        let (once, each): (Vec<Ins>, Vec<Ins>) = ins.into_iter().partition(|i| i.one & D != 0);
        let row = |i: &Ins, which: u8, place: u32| if i.one & which != 0 { (places + place as usize) as u16 } else { place as u16 };
        let single = each
            .iter()
            .map(|i| {
                let t = takes(i.code as u32);
                Single {
                    code: i.code,
                    d: i.dst,
                    a: if t & A != 0 { row(i, A, i.a) } else { 0 },
                    b: if t & B != 0 { row(i, B, i.b as u32) } else { 0 },
                    c: if t & C != 0 { row(i, C, i.c as u32) } else { 0 },
                    x: i.a,
                }
            })
            .collect();
        Ok((leaves_out, Stage { once, each, single, made: None, inputs, outputs, places, ones }))
    }

    /// How many places the stage's numbers share, how many of its numbers are the same for
    /// every dot of a drawing, and how many instructions it has: for a drawing, and for
    /// each dot.
    pub fn places(&self) -> usize {
        self.places
    }

    pub fn ones(&self) -> usize {
        self.ones
    }

    pub fn len(&self) -> (usize, usize) {
        (self.once.len(), self.each.len())
    }

    /// What a code maker is handed: the instructions worked out for each dot, with their
    /// places, six numbers each (what to do; which of what it works from are numbers kept
    /// once, 1 the first, 2 the second, 4 the third; the answer's place; and the three it
    /// works from, a place or which of the numbers kept once, or what the instruction says
    /// besides); and how many places there are.
    pub fn placed(&self) -> (Vec<i64>, usize) {
        let mut out = Vec::with_capacity(self.each.len() * 6);
        for i in &self.each {
            out.extend([i.code as i64, i.one as i64, i.dst as i64, i.a as i64, i.b as i64, i.c as i64]);
        }
        (out, self.places)
    }

    /// The processor's own code for this stage, to be used from now on wherever it's
    /// worked out.
    ///
    /// # Safety
    /// It has to be code made for `self.placed()` that does what `work` does with it and
    /// touches nothing but what it's handed: it's run as it is.
    pub unsafe fn set_made(&mut self, code: Made) {
        // (Code for a stage with more places than there are rows for isn't taken: the
        // stage goes on being worked out the plain way.)
        if self.places + 2 <= MADE_ROWS {
            self.made = Some(code);
        }
    }

    /// Whether the stage has code of the processor's own.
    pub fn has_made(&self) -> bool {
        self.made.is_some()
    }

    /// (Back to working the instructions out, for holding the two ways to each other.)
    pub fn forget_made(&mut self) {
        self.made = None;
    }

    /// The numbers that are the same for every dot of a drawing, worked out from what the
    /// shader is given for it: `ones` is filled with them (`self.ones()` of them).
    pub fn ones_for(&self, given: &[f32], ones: &mut [f32]) {
        assert!(ones.len() >= self.ones);
        for i in &self.once {
            // (Everything it works from is one of these, made before it: `places`.)
            let v = match i.code as u32 {
                op::CONST => f32::from_bits(i.a),
                op::GIVEN => given[i.a as usize],
                code => sum(code, ones[i.a as usize], ones[i.b as usize], ones[i.c as usize]),
            };
            ones[i.dst as usize] = v;
        }
    }

    /// The stage worked out for a run of `n` things (dots, or corners): `inputs` holds each
    /// number it's handed, for each of them; `ones` is what `ones_for` gave; `outs` is given
    /// each answer for each of them. An answer the stage doesn't give is left as it was.
    #[inline(never)]
    pub fn work(&self, n: usize, inputs: &[[f32; RUN]], ones: &[f32], front: bool, pictures: &[(&Texture, Sampler)], outs: &mut [[f32; RUN]]) {
        assert!(n <= RUN && inputs.len() >= self.inputs && outs.len() >= self.outputs && ones.len() >= self.ones);
        if let Some(made) = self.made {
            if n > 0 {
                // SAFETY: `set_made`'s caller vouched for the code; the rows are as long as
                // it may reach (every row has `RUN` numbers, a multiple of four), and
                // there are as many as the stage is handed and gives (looked at above).
                unsafe { by_made(made, n, inputs.as_ptr() as *const f32, ones.as_ptr(), front, pictures, outs.as_mut_ptr() as *mut f32) };
            }
            return;
        }
        // The places, each with a number for every one of the `n`.
        let mut room = core::mem::MaybeUninit::<[[f32; RUN]; PLACES_MOST]>::uninit();
        let (base, ones) = (room.as_mut_ptr() as *mut f32, ones.as_ptr());
        // SAFETY (for all of what follows): `read` and `places` saw to it that every place is
        // below `self.places` (at most PLACES_MOST) and every number kept once below
        // `self.ones`, that a place is written before any instruction reads it, and that an
        // instruction's answer never shares a place with what it's worked out from; `n` is
        // at most RUN, and only the first `n` of a place are written or read.
        let lane = |place: u16| unsafe { base.add(place as usize * RUN) };
        macro_rules! own {
            ($i:expr) => {
                unsafe { core::slice::from_raw_parts_mut(lane($i.dst), n) }
            };
        }
        macro_rules! of {
            ($place:expr) => {
                unsafe { core::slice::from_raw_parts(lane($place as u16) as *const f32, n) }
            };
        }
        macro_rules! one {
            ($i:expr, $f:expr) => {{
                for (d, a) in own!($i).iter_mut().zip(of!($i.a)) {
                    *d = $f(*a);
                }
            }};
        }
        macro_rules! two {
            ($i:expr, $f:expr) => {{
                match $i.one & (A | B) {
                    0 => {
                        for ((d, a), b) in own!($i).iter_mut().zip(of!($i.a)).zip(of!($i.b)) {
                            *d = $f(*a, *b);
                        }
                    }
                    A => {
                        let a = unsafe { *ones.add($i.a as usize) };
                        for (d, b) in own!($i).iter_mut().zip(of!($i.b)) {
                            *d = $f(a, *b);
                        }
                    }
                    _ => {
                        let b = unsafe { *ones.add($i.b as usize) };
                        for (d, a) in own!($i).iter_mut().zip(of!($i.a)) {
                            *d = $f(*a, b);
                        }
                    }
                }
            }};
        }
        let truth = |t: bool| if t { 1.0f32 } else { 0.0 };
        for i in &self.each {
            // (One of an instruction's numbers for the `k`-th thing, wherever it's kept.)
            let at = |which: u8, place: u32, k: usize| unsafe {
                if i.one & which != 0 {
                    *ones.add(place as usize)
                } else {
                    *lane(place as u16).add(k)
                }
            };
            match i.code as u32 {
                op::FRONT => own!(i).fill(truth(front)),
                op::IN => own!(i).copy_from_slice(&inputs[i.a as usize][..n]),
                op::ADD => two!(i, |a: f32, b: f32| a + b),
                op::SUB => two!(i, |a: f32, b: f32| a - b),
                op::MUL => two!(i, |a: f32, b: f32| a * b),
                op::DIV => two!(i, |a: f32, b: f32| a / b),
                op::MIN => two!(i, least),
                op::MAX => two!(i, most),
                op::POW => two!(i, real::powf),
                op::NEG => one!(i, |a: f32| -a),
                op::ABS => one!(i, |a: f32| a.abs()),
                op::SQRT => one!(i, real::sqrtf),
                op::FLOOR => one!(i, real::floorf),
                op::CEIL => one!(i, real::ceilf),
                op::SIN => one!(i, real::sinf),
                op::COS => one!(i, real::cosf),
                op::TAN => one!(i, real::tanf),
                op::LT => two!(i, |a: f32, b: f32| truth(a < b)),
                op::LE => two!(i, |a: f32, b: f32| truth(a <= b)),
                op::EQ => two!(i, |a: f32, b: f32| truth(a == b)),
                op::NE => two!(i, |a: f32, b: f32| truth(a != b)),
                op::AND => two!(i, |a: f32, b: f32| a * b),
                op::OR => two!(i, most),
                op::NOT => one!(i, |a: f32| 1.0 - a),
                op::CHOOSE => {
                    for (k, d) in own!(i).iter_mut().enumerate() {
                        *d = if at(A, i.a, k) != 0.0 { at(B, i.b as u32, k) } else { at(C, i.c as u32, k) };
                    }
                }
                op::PICTURE => {
                    // (A picture that wasn't handed over is black and not there at all. Its
                    // four places are one after another, and no one else's: `places`.)
                    let picture = pictures.get(i.a as usize);
                    for k in 0..n {
                        let c = picture.map_or([0.0; 4], |(t, s)| t.sample(*s, at(B, i.b as u32, k), at(C, i.c as u32, k)));
                        for (j, c) in c.iter().enumerate() {
                            unsafe { *lane(i.dst + j as u16).add(k) = *c };
                        }
                    }
                }
                _ => {
                    // (`op::OUT`: nothing else gets past `read`.)
                    for (k, to) in outs[i.a as usize].iter_mut().enumerate().take(n) {
                        *to = given_out(at(B, i.b as u32, k));
                    }
                }
            }
        }
    }

    /// The stage worked out for one thing by itself (a corner, or a dot at a triangle's
    /// edge): the same instructions meaning the same, each a sum on numbers in one row.
    #[inline(never)]
    pub fn work_one(&self, inputs: &[f32], ones: &[f32], front: bool, pictures: &[(&Texture, Sampler)], outs: &mut [f32]) {
        assert!(inputs.len() >= self.inputs && outs.len() >= self.outputs && ones.len() >= self.ones);
        if let Some(made) = self.made {
            // The processor's own code, for a run of one: rows that only their first
            // number is put in and taken from (the code works out the four at the row's
            // start, and nothing is made of the other three).
            let mut rows_in = core::mem::MaybeUninit::<[[f32; RUN]; CARRIED_MOST]>::uninit();
            let mut rows_out = core::mem::MaybeUninit::<[[f32; RUN]; 4 + CARRIED_MOST]>::uninit();
            let (to, back) = (rows_in.as_mut_ptr() as *mut f32, rows_out.as_mut_ptr() as *mut f32);
            // SAFETY: a stage is handed at most CARRIED_MOST numbers and gives at most
            // 4 + CARRIED_MOST (`Program::read`); for the rest, as in `work`.
            unsafe {
                for (k, v) in inputs.iter().enumerate().take(self.inputs) {
                    core::ptr::write_bytes(to.add(k * RUN), 0, 4);
                    *to.add(k * RUN) = *v;
                }
                for (k, v) in outs.iter().enumerate().take(self.outputs) {
                    *back.add(k * RUN) = *v;
                }
                by_made(made, 1, to, ones.as_ptr(), front, pictures, back);
                for (k, v) in outs.iter_mut().enumerate().take(self.outputs) {
                    *v = *back.add(k * RUN);
                }
            }
            return;
        }
        // Every number in one row: the places (empty to begin with), then those kept once.
        let mut room = core::mem::MaybeUninit::<[f32; PLACES_MOST + ONES_MOST]>::uninit();
        let r = room.as_mut_ptr() as *mut f32;
        // SAFETY: the row has room for `self.places` (at most PLACES_MOST) and `self.ones` (at
        // most ONES_MOST) numbers, all of which are written here before anything is read;
        // every instruction's places are within them (`read`).
        unsafe {
            core::ptr::write_bytes(r, 0, self.places);
            core::ptr::copy_nonoverlapping(ones.as_ptr(), r.add(self.places), self.ones);
        }
        for i in &self.single {
            let (a, b, c) = unsafe { (*r.add(i.a as usize), *r.add(i.b as usize), *r.add(i.c as usize)) };
            let v = match i.code as u32 {
                op::FRONT => {
                    if front {
                        1.0
                    } else {
                        0.0
                    }
                }
                op::IN => inputs[i.x as usize],
                op::PICTURE => {
                    let four = pictures.get(i.x as usize).map_or([0.0; 4], |(t, s)| t.sample(*s, b, c));
                    for (j, v) in four.iter().enumerate() {
                        unsafe { *r.add(i.d as usize + j) = *v };
                    }
                    continue;
                }
                op::OUT => {
                    outs[i.x as usize] = given_out(b);
                    continue;
                }
                code => sum(code, a, b, c),
            };
            unsafe { *r.add(i.d as usize) = v };
        }
    }
}

/// A stage's own code called, with rows of its own to work in.
///
/// # Safety
/// As `Made` says of what the code is handed: rows of `RUN` numbers, as many as the stage
/// is handed and gives; and the code is one `Stage::set_made` took.
#[inline(never)]
unsafe fn by_made(made: Made, n: usize, inputs: *const f32, ones: *const f32, front: bool, pictures: &[(&Texture, Sampler)], outs: *mut f32) {
    let mut room = core::mem::MaybeUninit::<[[f32; RUN]; MADE_ROWS]>::uninit();
    // SAFETY: the caller's, and `pictures` lives through the call.
    unsafe { made(n, inputs, ones, if front { 1.0f32.to_bits() } else { 0 }, outs, room.as_mut_ptr() as *mut f32, &pictures as *const &[(&Texture, Sampler)] as *const (), look) };
}

/// What an instruction works from: which of `a`, `b` and `c` are numbers.
fn takes(code: u32) -> u8 {
    match code {
        op::CONST | op::IN | op::GIVEN | op::FRONT => 0,
        op::NEG | op::ABS | op::SQRT | op::FLOOR | op::CEIL | op::SIN | op::COS | op::TAN | op::NOT => A,
        op::CHOOSE => A | B | C,
        op::PICTURE => B | C,
        op::OUT => B,
        _ => A | B,
    }
}

/// The numbers of a stage given where to be kept. One that's the same for every dot of a
/// drawing (what's given, what's written in the shader, and whatever is worked out from
/// those alone) is kept once, apart. The others share places: a number's place is free
/// again after the last instruction that works from it, so a long shader needs only as many
/// places as it holds numbers at the same time; an instruction's answer never takes the
/// place of something it's worked out from (`work` hands the compiler both at once), and a
/// picture's four are kept one after another. The instructions are rewritten to say where;
/// how many places there are, and how many numbers kept once.
fn places(ins: &mut [Ins], made: usize) -> Result<(usize, usize), &'static str> {
    let from = |i: &Ins| -> [Option<(u8, usize)>; 3] {
        let t = takes(i.code as u32);
        [(t & A != 0).then_some((A, i.a as usize)), (t & B != 0).then_some((B, i.b as usize)), (t & C != 0).then_some((C, i.c as usize))]
    };
    // Which numbers are the same for every dot, and the last instruction that works from
    // each of the others. (Whether the triangle faces the eye is the same for a run's dots
    // and not for a drawing's: it has a place.)
    let mut same = vec![false; made];
    let mut last = vec![0usize; made];
    for (k, i) in ins.iter().enumerate() {
        let code = i.code as u32;
        let mut all = !matches!(code, op::IN | op::PICTURE | op::FRONT);
        for (_, n) in from(i).into_iter().flatten() {
            all &= same[n];
            last[n] = k;
        }
        if code != op::OUT && code != op::PICTURE {
            same[i.dst as usize] = all;
        }
    }
    let mut place = vec![u16::MAX; made];
    let mut free: Vec<u16> = Vec::new();
    let (mut used, mut ones) = (0usize, 0usize);
    for k in 0..ins.len() {
        let i = ins[k];
        let code = i.code as u32;
        let mut one = 0;
        // (What an instruction doesn't work from says nothing, whatever the words had there;
        // `a` is kept where it says something else: a number's bits, which input, which
        // answer.)
        let (mut a, mut b, mut c) = (if takes(code) & A != 0 { 0 } else { i.a }, 0, 0);
        // Numbers worked from here for the last time: their places are free after this.
        let mut going: [Option<usize>; 3] = [None; 3];
        for (slot, (which, n)) in from(&i).into_iter().flatten().enumerate() {
            if same[n] {
                one |= which;
            } else if last[n] == k && !going.contains(&Some(n)) {
                going[slot] = Some(n);
            }
            match which {
                A => a = place[n] as u32,
                B => b = place[n],
                _ => c = place[n],
            }
        }
        let dst = match code {
            op::OUT => 0,
            op::PICTURE => {
                // Four places in a row: new ones, at the end.
                let first = used;
                used += 4;
                for j in 0..4 {
                    place[i.dst as usize + j] = (first + j) as u16;
                }
                first as u16
            }
            _ if same[i.dst as usize] => {
                one |= D;
                place[i.dst as usize] = ones as u16;
                ones += 1;
                (ones - 1) as u16
            }
            _ => {
                let p = free.pop().unwrap_or_else(|| {
                    used += 1;
                    (used - 1) as u16
                });
                place[i.dst as usize] = p;
                p
            }
        };
        if used > PLACES_MOST || ones > ONES_MOST {
            return Err("the shader holds more numbers at once than there's room for");
        }
        for n in going.into_iter().flatten() {
            free.push(place[n]);
        }
        // (A number nothing works from afterwards is let go of at once: its `last` is
        // still what it began as, or an instruction before this one.)
        if code != op::OUT {
            let wide = if code == op::PICTURE { 4 } else { 1 };
            for j in 0..wide {
                let n = i.dst as usize + j;
                if !same[n] && last[n] <= k {
                    free.push(place[n]);
                }
            }
        }
        ins[k] = Ins { code: i.code, one, dst, a, b, c };
    }
    Ok((used, ones))
}

// ---- drawing with one -------------------------------------------------------------------------

/// A shader written in Bravo, set to draw: its program, what's the same for every dot of
/// this drawing (worked out here, once, from the numbers it's given, which are in the order
/// its `Given` has them) and the pictures it looks in. The corners are a mesh's: the place,
/// the way it faces, the spot on a picture, of which the shader takes as many numbers as
/// it says a corner brings.
pub struct Drawn<'a> {
    pub program: &'a Program,
    pub pictures: &'a [(&'a Texture, Sampler)],
    corner_ones: Vec<f32>,
    dot_ones: Vec<f32>,
}

impl<'a> Drawn<'a> {
    /// (None: what it's given isn't as many numbers as the shader wants.)
    pub fn new(program: &'a Program, given: &[f32], pictures: &'a [(&'a Texture, Sampler)]) -> Option<Drawn<'a>> {
        if given.len() != program.given {
            return None;
        }
        let (mut corner_ones, mut dot_ones) = (vec![0.0; program.corner.ones], vec![0.0; program.dot.ones]);
        program.corner.ones_for(given, &mut corner_ones);
        program.dot.ones_for(given, &mut dot_ones);
        Some(Drawn { program, pictures, corner_ones, dot_ones })
    }
}

impl Shader for Drawn<'_> {
    type Vertex = mesh::Vertex;
    const VARYINGS: usize = MAX_VARYINGS;
    const RUNS: bool = true;

    fn vertex(&self, v: &mesh::Vertex, out: &mut Varyings) -> V4 {
        let p = self.program;
        let inputs = [v.pos[0], v.pos[1], v.pos[2], v.normal[0], v.normal[1], v.normal[2], v.uv[0], v.uv[1]];
        let mut outs = [0.0f32; 4 + CARRIED_MOST];
        p.corner.work_one(&inputs, &self.corner_ones, true, self.pictures, &mut outs);
        for k in 0..p.carried {
            out[k / 4][k % 4] = outs[4 + k];
        }
        [outs[0], outs[1], outs[2], outs[3]]
    }

    fn fragment(&self, var: &Varyings, front: bool) -> Option<V4> {
        let p = self.program;
        let mut carried = [0.0f32; CARRIED_MOST];
        for k in 0..p.carried {
            carried[k] = var[k / 4][k % 4];
        }
        let mut outs = [0.0, 0.0, 0.0, 0.0, 1.0f32];
        p.dot.work_one(&carried, &self.dot_ones, front, self.pictures, &mut outs);
        (outs[4] != 0.0).then_some([outs[0], outs[1], outs[2], outs[3]])
    }

    /// A run of dots at once: what's carried is worked out for each as `run_by_fragment`
    /// works it out (the same sums in the same order, so the same bits), and the dot's
    /// stage once for all of them; their colours are packed as the screen has them.
    fn run(&self, r: &super::Run, wanted: u64, out: &mut [u32], write_alpha: bool) -> u64 {
        let p = self.program;
        let n = out.len().min(RUN);
        let mut carried = [[0.0f32; RUN]; CARRIED_MOST];
        let mut w = [0.0f32; RUN];
        for (k, w) in w.iter_mut().enumerate().take(n) {
            *w = 1.0 / (r.iw + k as f32 * r.iw_dx);
        }
        for (j, carried) in carried.iter_mut().enumerate().take(p.carried) {
            let (v, d) = (r.var[j / 4][j % 4], r.dx[j / 4][j % 4]);
            for k in 0..n {
                carried[k] = (v + k as f32 * d) * w[k];
            }
        }
        let mut outs = [[0.0f32; RUN]; 5];
        outs[4] = [1.0; RUN];
        p.dot.work(n, &carried, &self.dot_ones, r.front, self.pictures, &mut outs);
        let mut drawn = 0;
        for (k, px) in out.iter_mut().enumerate().take(n) {
            if wanted >> k & 1 != 0 && outs[4][k] != 0.0 {
                *px = super::blend(super::Blend::Opaque, [outs[0][k], outs[1][k], outs[2][k], outs[3][k]], 0, write_alpha);
                drawn |= 1 << k;
            }
        }
        drawn
    }
}
