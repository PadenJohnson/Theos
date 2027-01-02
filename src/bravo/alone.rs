//! One of Theos's own parts that stand alone made ready: the machine code of a program made by
//! `compile_alone`, and what whoever goes into it has to know (`src/alone.rs`, in the kernel):
//! where each function begins, which of its places the answer is left in, and how much room
//! the functions inside one another take at the most.
//!
//! Nothing is under such a part but the processor: no interpreter, no heap, nobody to ask. So
//! everything it does has to be something machine code does by itself, and it's refused here,
//! while Theos is being built, if anything isn't. What's left that can go wrong as it runs (a
//! sum past what a whole number holds) ends it, and the kernel with it: it was holding what
//! everything else rests on.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::code::{Code, Ins, Op, Type};
use super::native::Layout;

/// A function of such a part: its name, where its machine code is gone into (from the
/// beginning of the part's), how many whole numbers it's handed, and for each instruction
/// that gives back, which of its places holds the answer there (none: it gives nothing);
/// and whether that's a truth.
#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    pub at: usize,
    pub params: u32,
    pub gives: Vec<(u32, Option<u32>)>,
    pub truth: bool,
}

/// The part: its machine code, its functions, how many places they take inside one another at
/// the most, and how many calls deep.
#[derive(Clone, Debug, PartialEq)]
pub struct Alone {
    pub machine: Vec<u8>,
    pub functions: Vec<Function>,
    pub places: u32,
    pub calls: u32,
}

/// The machine code of a part that stands alone, for a processor named; or the line of what it
/// can't do by itself, and why.
pub fn made(processor: &str, lay: Layout, code: &mut Code) -> Result<Alone, (u32, String)> {
    let whole = |t: &Type| matches!(t, Type::Whole | Type::Truth | Type::Unit);
    for f in &code.functions {
        if let Some(t) = f.types.iter().chain([&f.returns]).find(|t| !whole(t)) {
            return Err((f.line, format!("`{}`: a part that stands alone has nothing but whole numbers and truths, and this is {:?}", f.name, t)));
        }
    }
    let (machine, seen) = super::maker::make_alone(processor, lay, code);
    for (chunk, seen) in code.chunks.iter().zip(&seen) {
        // (Counting bits is asked about first: a PC's processor from before about 2008 hasn't
        // the instruction, and nobody's there to do it instead.)
        let counts = |pc: &usize| matches!(chunk.ops[*pc], Ins::Binary(Op::OnesW, ..) | Ins::BinaryK(Op::OnesW, ..));
        if let Some(pc) = (0..chunk.ops.len()).find(|pc| seen.get(*pc) != Some(&true) || counts(pc)) {
            return Err((chunk.lines.get(pc).copied().unwrap_or(0), format!("this isn't something machine code does by itself ({:?})", chunk.ops[pc])));
        }
    }
    let mut functions = Vec::new();
    for (k, f) in code.functions.iter().enumerate() {
        let chunk = &code.chunks[k];
        // (One that does nothing but give back has nothing to go into.)
        let Some(Ins::Native(at)) = chunk.fast.first() else { return Err((chunk.lines.first().copied().unwrap_or(f.line), format!("this isn't something machine code does by itself (`{}` has none)", f.name))) };
        // (One that goes to where it's given back does that there and then, as itself.)
        let gives = (0u32..).zip(&chunk.ops).filter_map(|(pc, ins)| {
            let ends = match ins {
                Ins::Jump(to) => chunk.ops.get(*to as usize)?,
                ins => ins,
            };
            match ends {
                Ins::Return(place) => Some((pc, Some(*place))),
                Ins::ReturnNothing => Some((pc, None)),
                _ => None,
            }
        });
        // (Only whole numbers are handed in from outside.)
        if f.types.iter().take(chunk.params as usize).any(|t| *t != Type::Whole) {
            continue;
        }
        functions.push(Function { name: f.name.clone(), at: chunk.native - code.enter + *at as usize, params: chunk.params, gives: gives.collect(), truth: f.returns == Type::Truth });
    }
    // (How deep they go: each called from the ones before it only, so it ends.)
    let mut deep: Vec<Option<(u32, u32)>> = vec![None; code.chunks.len()];
    let (mut places, mut calls) = (0, 0);
    for k in 0..code.functions.len() {
        let (p, c) = depth(code, k, &mut deep, 0)?;
        (places, calls) = (places.max(p), calls.max(c));
    }
    Ok(Alone { machine, functions, places, calls })
}

/// The most places a function and those it calls take, and how many calls deep they are.
fn depth(code: &Code, k: usize, deep: &mut Vec<Option<(u32, u32)>>, inside: u32) -> Result<(u32, u32), (u32, String)> {
    if let Some(known) = deep[k] {
        return Ok(known);
    }
    let chunk = &code.chunks[k];
    if inside as usize > code.chunks.len() {
        return Err((chunk.lines.first().copied().unwrap_or(0), String::from("a part that stands alone can't have a function that comes back to itself: its room is set aside beforehand")));
    }
    let (mut places, mut calls) = (0, 0);
    for ins in &chunk.ops {
        if let Ins::Call(f, ..) = ins {
            let (p, c) = depth(code, *f as usize, deep, inside + 1)?;
            (places, calls) = (places.max(p), calls.max(c + 1));
        }
    }
    let known = (places + chunk.slots, calls);
    deep[k] = Some(known);
    Ok(known)
}

/// What the kernel has to know of it, as Rust it takes in where it's asked (`src/alone.rs`).
pub fn as_rust(name: &str, part: &Alone, lay: Layout) -> String {
    let mut out = format!("// Made by `bravoc` from `{}.bravo`: what there is to know of its machine code.\n", name);
    out += &format!("pub const WHOLE: u64 = {};\npub const PLACES: usize = {};\npub const CALLS: usize = {};\n", lay.whole, part.places, part.calls);
    for f in &part.functions {
        let gives: Vec<String> = f.gives.iter().map(|(pc, place)| format!("({}, {})", pc, place.unwrap_or(u32::MAX))).collect();
        out += &format!("#[allow(dead_code)]\npub const {}: crate::alone::Way = crate::alone::Way {{ name: {:?}, at: {}, params: {}, truth: {}, gives: &[{}] }};\n", f.name.to_uppercase(), f.name, f.at, f.params, f.truth, gives.join(", "));
    }
    out
}
