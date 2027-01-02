//! The compiler in Bravo's makers of machine code (`src/parts/compiler_asm.bravo`, with
//! `compiler_arm` and `compiler_pc`), held to the Rust's (`src/bravo/arm64.rs`, `x64.rs`):
//! the first two pieces of its third stage.
//!
//! Each is asked for the same things one after another, and what both wrote is compared,
//! byte for byte, with where each label was bound and whether everything gone to could be.
//! The things: every one there is, with every register it can be asked of, and numbers on
//! both sides of every size an instruction has room for; sixty at a time with labels among
//! them, bound before and after they're gone to, or not at all; and jumps of each kind just
//! near enough and just too far. Where the Rust has two ways to ask for one thing (a place of
//! the frame, or an address that happens to be the frame's), both are held to the one.
//!
//! A part of `bravotest compiler`: `COMPILER_ONLY=asm` for this alone, `COMPILER_ROUNDS=N`
//! for so many runs of sixty on each processor.

use bravotest::bravo::native::{Asm, At, Bit, Cond, Label, Sum};
use bravotest::bravo::run::Host;

use crate::host_parts::{Counted, Value};
use crate::six::Dice;
use crate::Score;

struct Quiet;

impl Host for Quiet {
    fn show(&mut self, _line: &str) {}
}

/// Everything that can be asked, by its number (from 1), and what it's given: a number each,
/// but for a truth (`?`) and a list (`*`, how many and then each). The same table is the
/// order of `tests/used/compiler_asm_asked.bravo`'s `one_asked`.
const ASKS: [(&str, &str); 73] = [
    ("label", ""),
    ("bind", "l"),
    ("same", "l there"),
    ("way_in", ""),
    ("align", "bytes"),
    ("jump", "l"),
    ("leave", "at"),
    ("leave_to", "at tail"),
    ("leave_held", ""),
    ("leave_from_piece", "r"),
    ("call", "piece"),
    ("back", ""),
    ("ask", "piece which"),
    ("help_piece", "keeping? leaves? whats* labels*"),
    ("help_place", "what"),
    ("help", "which"),
    ("help_keeping", "which"),
    ("round", "l l"),
    ("mov", "d x"),
    ("number", "r n"),
    ("load_at", "r base at"),
    ("store_at", "base at r"),
    ("load_sized", "r base at size"),
    ("load_wide", "r base at size"),
    ("store_sized", "base at r size"),
    ("load_item", "r base n size"),
    ("store_item", "base n r size"),
    ("store_kind_at", "base at kind"),
    ("store_kinds", "slots* kind"),
    ("copy16", "base at from_base from_at"),
    ("store_two", "base at x y"),
    ("store_whole", "base at kind r"),
    ("plus", "d base bytes"),
    ("one_more", "d x"),
    ("less_one", "d x"),
    ("step", "base n size"),
    ("count_shared", "at"),
    ("sum3", "s d x y l"),
    ("sum_k", "less? d x k l"),
    ("wrap3", "s d x y"),
    ("if_compared", "c x y l"),
    ("if_compared_k", "c x k l"),
    ("set_compared", "c x y"),
    ("logic", "b d x y"),
    ("logic_k", "b d x k"),
    ("shift_left_k", "d x k"),
    ("shift_right_k", "d x k"),
    ("shift_down_k", "d x k"),
    ("low_k", "d x k"),
    ("bits", "b l"),
    ("shift_u", "l"),
    ("div", "rest? hard"),
    ("ones", "d x l"),
    ("first_one", "d x"),
    ("last_one", "d x"),
    ("if_zero", "r zero? l"),
    ("flip", "r"),
    ("reverse", "d x"),
    ("load_n", "f slot"),
    ("store_n", "slot f"),
    ("number_n", "f bits"),
    ("to_number", "f x"),
    ("sum_n", "s x y"),
    ("single_n", "f"),
    ("sign_n", "f turned?"),
    ("if_compared_n", "c x y so? l"),
    ("if_zero_n", "f l"),
    ("maths_n", "which"),
    ("straight", ""),
    ("address", "r l"),
    ("jump_to", "r"),
    ("more_rounds", ""),
    ("if_rounds", "l l"),
];

/// The frame's and the `Ctx`'s addresses, as the part's registers count them.
const FRAME: i64 = 12;
const CTX: i64 = 13;

const CONDS: [Cond; 8] = [Cond::Eq, Cond::Ne, Cond::Lt, Cond::Le, Cond::Gt, Cond::Ge, Cond::Lo, Cond::Hs];
const SUMS: [Sum; 4] = [Sum::Add, Sum::Sub, Sum::Mul, Sum::Div];
const BITS: [Bit; 6] = [Bit::And, Bit::Or, Bit::Xor, Bit::Left, Bit::Right, Bit::Low];

/// What was written: the code, whether everything gone to was bound and near enough, how long
/// it is, and where each label was bound (-1: nowhere).
#[derive(PartialEq, Debug)]
struct Written {
    code: Vec<u8>,
    sound: bool,
    long: i64,
    bound: Vec<i64>,
}

/// The Rust's maker asked these things.
fn rust_writes(a: &mut dyn Asm, asks: &[i64]) -> Written {
    let mut at = 0;
    let mut labels = 0;
    while at < asks.len() {
        // (Every other ask of a thing the Rust has two ways to ask, the other way.)
        let other = at % 2 == 0;
        let (name, takes) = ASKS[asks[at] as usize - 1];
        at += 1;
        let (mut v, mut lists): (Vec<i64>, Vec<Vec<i64>>) = (Vec::new(), Vec::new());
        for t in takes.split_whitespace() {
            if t.ends_with('*') {
                let n = asks[at] as usize;
                lists.push(asks[at + 1..at + 1 + n].to_vec());
                at += 1 + n;
            } else {
                v.push(asks[at]);
                at += 1;
            }
        }
        let l = |k: usize| Label(v[k] as u32 - 1);
        let r = |k: usize| v[k] as u8;
        let n = |k: usize| v[k] as u32;
        let yes = |k: usize| v[k] == 1;
        let place = |base: i64, at: i64| if base == FRAME { At::Place(at as u32 / 16) } else { At::On(base as u8, at as u32) };
        match name {
            "label" => {
                a.label();
            }
            "bind" => a.bind(l(0)),
            "same" => a.same(l(0), l(1)),
            "way_in" => a.way_in(),
            "align" => a.align(v[0] as usize),
            "jump" => a.jump(l(0)),
            "leave" => a.leave(n(0)),
            "leave_to" => a.leave_to(n(0), l(1)),
            "leave_held" => a.leave_held(),
            "leave_from_piece" => a.leave_from_piece(r(0)),
            "call" => a.call(l(0)),
            "back" => a.back(),
            "ask" => a.ask(l(0), n(1)),
            "help_piece" => {
                let whats: Vec<(u64, Label)> = lists[0].iter().zip(&lists[1]).map(|(w, l)| (*w as u64, Label(*l as u32 - 1))).collect();
                a.help_piece(yes(0), yes(1), &whats);
            }
            "help_place" => a.help_place(v[0] as u64),
            "help" => a.help(v[0] as u64),
            "help_keeping" => a.help_keeping(v[0] as u64),
            "round" => a.round(l(0), l(1)),
            "more_rounds" => a.more_rounds(),
            "if_rounds" => a.if_rounds(l(0), l(1)),
            "mov" if v[0] == FRAME => a.set_frame(r(1)),
            "mov" => a.mov(r(0), r(1)),
            "number" => a.number(r(0), v[1]),
            "load_at" if v[1] == FRAME => a.load(r(0), n(2) / 16, n(2) % 16),
            "load_at" if v[1] == CTX => a.ctx_load(r(0), n(2)),
            "load_at" => a.load_at(r(0), r(1), n(2)),
            "store_at" if v[0] == FRAME => a.store(n(1) / 16, n(1) % 16, r(2)),
            "store_at" if v[0] == CTX => a.ctx_store(n(1), r(2)),
            "store_at" => a.store_at(r(0), n(1), r(2)),
            "load_sized" if v[1] == FRAME => a.load_byte(r(0), n(2) / 16, n(2) % 16),
            "load_sized" if v[3] == 1 && other => a.load_byte_at(r(0), r(1), n(2)),
            "load_sized" => a.load_sized(r(0), r(1), n(2), r(3)),
            "load_wide" => a.load_wide(r(0), r(1), n(2), r(3)),
            "store_sized" if v[0] == FRAME => a.store_byte(n(1) / 16, n(1) % 16, r(2)),
            "store_sized" if v[3] == 1 && other => a.store_byte_at(r(0), n(1), r(2)),
            "store_sized" => a.store_sized(r(0), n(1), r(2), r(3)),
            "load_item" => a.load_item(r(0), r(1), r(2), r(3)),
            "store_item" => a.store_item(r(0), r(1), r(2), r(3)),
            "store_kind_at" if v[0] == FRAME => a.store_kind(n(1) / 16, r(2)),
            "store_kind_at" => a.store_kind_at(r(0), n(1), r(2)),
            "store_kinds" => a.store_kinds(&lists[0].iter().map(|s| *s as u32).collect::<Vec<_>>(), r(0)),
            "copy16" => a.copy16(place(v[0], v[1]), place(v[2], v[3])),
            "store_two" => a.store_two(place(v[0], v[1]), r(2), r(3)),
            "store_whole" => a.store_whole(place(v[0], v[1]), r(2), r(3)),
            "plus" if v[1] == FRAME => a.frame_plus(r(0), n(2)),
            "plus" => a.plus(r(0), r(1), n(2)),
            "one_more" => a.one_more(r(0), r(1)),
            "less_one" => a.less_one(r(0), r(1)),
            "step" if v[2] == 16 => a.step_on(r(0), r(1)),
            "step" if v[2] == 1 && other => a.step_bytes(r(0), r(1)),
            "step" => a.step_sized(r(0), r(1), r(2)),
            "count_shared" => a.count_shared(r(0)),
            "sum3" if v[1] == v[2] && other => match SUMS[v[0] as usize - 1] {
                Sum::Add => a.add(r(1), r(3), l(4)),
                Sum::Sub => a.sub(r(1), r(3), l(4)),
                _ => a.mul(r(1), r(3), l(4)),
            },
            "sum3" => a.sum3(SUMS[v[0] as usize - 1], r(1), r(2), r(3), l(4)),
            "sum_k" => a.sum_k(yes(0), r(1), r(2), v[3], l(4)),
            "wrap3" => a.wrap3(SUMS[v[0] as usize - 1], r(1), r(2), r(3)),
            "if_compared" if v[0] >= 7 && other => a.if_below(r(1), r(2), v[0] == 7, l(3)),
            "if_compared" => a.if_cmp(CONDS[v[0] as usize - 1], r(1), r(2), l(3)),
            "if_compared_k" => a.if_cmp_k(CONDS[v[0] as usize - 1], r(1), v[2], l(3)),
            "set_compared" => a.set_cmp(CONDS[v[0] as usize - 1], r(1), r(2)),
            "logic" => a.logic(BITS[v[0] as usize - 1], r(1), r(2), r(3)),
            "logic_k" => a.logic_k(BITS[v[0] as usize - 1], r(1), r(2), v[3]),
            "shift_left_k" => a.shift_k(true, r(0), r(1), n(2)),
            "shift_right_k" => a.shift_k(false, r(0), r(1), n(2)),
            "shift_down_k" => a.shift_k_u(r(0), r(1), n(2)),
            "low_k" => a.low_k(r(0), r(1), n(2)),
            "bits" => a.bits(BITS[v[0] as usize - 1], l(1)),
            "shift_u" => a.shift_u(l(0)),
            "div" => a.div(yes(0), l(1)),
            "ones" => a.ones(r(0), r(1), l(2)),
            "first_one" => a.first_one(r(0), r(1)),
            "last_one" => a.last_one(r(0), r(1)),
            "if_zero" => a.if_zero(r(0), yes(1), l(2)),
            "flip" => a.flip(r(0)),
            "reverse" => a.reverse(r(0), r(1)),
            "load_n" => a.load_n(r(0), n(1)),
            "store_n" => a.store_n(n(0), r(1)),
            "number_n" => a.number_n(r(0), v[1] as u64),
            "to_number" => a.to_number(r(0), r(1)),
            "sum_n" => a.sum_n(SUMS[v[0] as usize - 1], r(1), r(2)),
            "single_n" => a.single_n(r(0)),
            "sign_n" => a.sign_n(r(0), yes(1)),
            "if_compared_n" => a.if_cmp_n(CONDS[v[0] as usize - 1], r(1), r(2), yes(3), l(4)),
            "if_zero_n" => a.if_zero_n(r(0), l(1)),
            "maths_n" => a.maths_n(r(0)),
            "straight" => a.straight(),
            "address" => a.address(r(0), l(1)),
            "jump_to" => a.jump_to(r(0)),
            _ => panic!("nothing is called {}", name),
        }
        labels = labels.max(at);
    }
    // (How many labels there are is found out by making one more, which is asked for nothing.)
    let count = a.label().0;
    let bound = (0..count).map(|k| a.bound(Label(k)).map_or(-1, |at| at as i64)).collect();
    let long = a.here() as i64;
    let code = a.bytes();
    Written { code, sound: a.sound(), long, bound }
}

fn bravo_writes(pc: bool, asks: &[i64]) -> Result<Written, String> {
    let list = Value::List(Counted::new(crate::host_parts::Items(asks.iter().map(|n| Value::Whole(*n)).collect())));
    let Value::Record(_, made) = crate::host_parts::run_with("compiler_asm_asked", "asked", vec![Value::Truth(pc), list], &mut Quiet)? else { return Err(String::from("`asked` didn't give its record")) };
    let whole = |v: &Value| match v {
        Value::Whole(n) => *n,
        _ => i64::MIN,
    };
    let code = match &made[0] {
        Value::Bytes(b) => b.0.clone(),
        Value::List(items) => items.0.iter().map(|v| whole(v) as u8).collect(),
        _ => Vec::new(),
    };
    let bound = match &made[3] {
        Value::List(items) => items.0.iter().map(whole).collect(),
        _ => Vec::new(),
    };
    Ok(Written { code, sound: matches!(made[1], Value::Truth(true)), long: whole(&made[2]), bound })
}

/// What was asked, in words.
fn said(asks: &[i64]) -> String {
    let mut out = Vec::new();
    let mut at = 0;
    while at < asks.len() {
        let (name, takes) = ASKS[asks[at] as usize - 1];
        at += 1;
        let mut one = String::from(name);
        for t in takes.split_whitespace() {
            let n = if t.ends_with('*') { 1 + asks[at] as usize } else { 1 };
            one += &format!(" {}={:?}", t, &asks[at..at + n]);
            at += n;
        }
        out.push(one);
    }
    out.join("; ")
}

fn held(pc: bool, asks: &[i64]) -> Result<usize, String> {
    let was = if pc { rust_writes(&mut bravotest::bravo::x64::X64::default(), asks) } else { rust_writes(&mut bravotest::bravo::arm64::Arm64::default(), asks) };
    let is = bravo_writes(pc, asks)?;
    if was == is {
        return Ok(was.code.len());
    }
    let k = was.code.iter().zip(&is.code).position(|(a, b)| a != b).unwrap_or(was.code.len().min(is.code.len()));
    let near = |c: &[u8]| c[k.saturating_sub(8).min(c.len())..(k + 16).min(c.len())].iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" ");
    Err(format!(
        "for {}: {}\n    the Rust:  {} bytes, sound {}, bound {:?}, from byte {}: {}\n    the Bravo: {} bytes, sound {}, bound {:?}, from byte {}: {}",
        if pc { "a PC" } else { "ARM" },
        said(asks).chars().take(1500).collect::<String>(),
        was.code.len(), was.sound, was.bound, k.saturating_sub(8), near(&was.code),
        is.code.len(), is.sound, is.bound, k.saturating_sub(8), near(&is.code)
    ))
}

/// Whole numbers on both sides of every size an instruction has room for.
const EDGES: [i64; 41] = [
    0, 1, -1, 2, 7, 8, 126, 127, 128, 129, -127, -128, -129, 255, 256, -255, -256, 4094, 4095, 4096, 4097, -4094, -4095, -4096, -4097, 65_535, 65_536, -65_536, 2_147_483_647, 2_147_483_648, -2_147_483_648, -2_147_483_649, 4_294_967_295, 4_294_967_296,
    -4_294_967_296, 0xFFFF_0000_0000, 0x1234_0000_5678_0000, 0x7FFF_FFFF_FFFF_FFFF, i64::MIN, i64::MIN + 1, 0x00FF_00FF_00FF_00FF,
];

fn any_number(d: &mut Dice) -> i64 {
    match d.below(4) {
        0 | 1 => *d.pick(&EDGES),
        // (All ones up to some place, which keeping the lowest bits has a case for.)
        2 => ((1u64 << d.below(64)).wrapping_sub(d.below(2))) as i64,
        _ => (d.next() >> d.below(64)) as i64 * if d.below(2) == 0 { 1 } else { -1 },
    }
}

/// One thing asked, with what it can be given.
fn any_ask(d: &mut Dice, which: usize, labels: i64) -> Vec<i64> {
    let (name, takes) = ASKS[which];
    let mut out = vec![which as i64 + 1];
    let reg = |d: &mut Dice| d.below(12) as i64;
    let few = |d: &mut Dice| d.below(4) as i64;
    let label = |d: &mut Dice| 1 + d.below(labels as u64) as i64;
    // (Two registers the same more often than they'd be by chance, in each of the ways.)
    let same = d.below(6);
    let (mut regs, mut base) = (Vec::new(), 0);
    for t in takes.split_whitespace() {
        let v = match (name, t) {
            (_, "l" | "tail" | "piece" | "hard" | "there") => label(d),
            ("help_piece", "whats*") => {
                let n = d.below(5) as i64;
                out.push(n);
                out.extend((0..n).map(|_| d.below(256) as i64));
                // (As many labels after it.)
                out.push(n);
                out.extend((0..n).map(|_| 1 + d.below(labels as u64) as i64));
                continue;
            }
            ("help_piece", "labels*") => continue,
            ("store_kinds", _) if t == "slots*" => {
                let n = d.below(5) as i64;
                out.push(n);
                out.extend((0..n).map(|_| d.below(250) as i64));
                continue;
            }
            (_, "bytes") if name == "align" => *d.pick(&[4, 8, 16, 32, 64]),
            (_, "bytes") if base == FRAME => d.below(4096) as i64,
            (_, "bytes") => *d.pick(&[0, 1, 8, 16, 127, 128, 4080, 4095, 4096, 4097, 8192, 65_536, 1_000_000, 16_777_215]),
            ("leave" | "leave_to", "at") => *d.pick(&[0, 1, 255, 65_535, 65_536, 65_537, 1_000_000, 0xFFFF_FFFF]),
            ("ask", "which") => *d.pick(&[0, 1, 65_535, 65_536, 0x0012_0034, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF]),
            ("help" | "help_keeping", "which") => any_number(d),
            ("maths_n", "which") => d.below(64) as i64,
            ("help_place", "what") => d.below(256) as i64,
            (_, "c") => 1 + d.below(8) as i64,
            ("sum3" | "wrap3", "s") => 1 + d.below(3) as i64,
            (_, "s") => 1 + d.below(4) as i64,
            ("bits", "b") => 1 + d.below(6) as i64,
            (_, "b") => 1 + d.below(3) as i64,
            (_, "kind") => d.below(20) as i64,
            ("shift_left_k" | "shift_right_k" | "shift_down_k", "k") => d.below(64) as i64,
            ("low_k", "k") => d.below(65) as i64,
            (_, "k") => any_number(d),
            ("number", "n") => any_number(d),
            (_, "bits") => any_number(d),
            (_, "slot") => d.below(250) as i64,
            (_, "f") => d.below(2) as i64,
            ("sum_n" | "if_compared_n", "x" | "y") => d.below(2) as i64,
            (_, "keeping?" | "leaves?" | "less?" | "zero?" | "turned?" | "so?" | "rest?") => d.below(2) as i64,
            ("step", "size") => *d.pick(&[1, 2, 4, 16]),
            ("load_wide", "size") => *d.pick(&[2, 4]),
            // (A byte alone is read and written in the frame.)
            ("load_sized" | "store_sized", "size") if base == FRAME => 1,
            (_, "size") => *d.pick(&[1, 2, 4]),
            // Where an address is: the frame's and the `Ctx`'s where those are asked of.
            ("load_at" | "store_at", "base") => d.below(14) as i64,
            ("load_sized" | "store_sized" | "copy16" | "store_two" | "store_whole" | "plus", "base" | "from_base") => if d.below(3) == 0 { FRAME } else { reg(d) },
            ("store_kind_at", "base") => if d.below(3) == 0 { FRAME } else { few(d) },
            // (So many bytes on: a place of the frame's beginning for what's asked of places.)
            ("copy16" | "store_two" | "store_whole" | "store_kind_at", "at" | "from_at") if base == FRAME => 16 * d.below(250) as i64,
            ("load_at" | "store_at" | "copy16" | "store_two" | "store_whole", "at" | "from_at") => 8 * *d.pick(&[0, 1, 2, 14, 15, 16, 17, 31, 32, 62, 63, 64, 65, 100, 255, 256, 499, 510]),
            ("count_shared", "at") => reg(d),
            // (A constant's kind can be further on than an instruction's own number reaches;
            // a place of the frame can't.)
            ("load_sized", "at") if base != FRAME => 4 * *d.pick(&[0, 1, 2, 30, 31, 32, 33, 63, 64, 100, 500, 1023, 1024, 1025, 2047, 2048, 2336, 3996]),
            (_, "at") => 4 * *d.pick(&[0, 1, 2, 30, 31, 32, 33, 63, 64, 100, 500, 1023]),
            ("leave_from_piece" | "jump_to" | "set_compared", "r") => few(d),
            ("load_sized", "r") => few(d),
            ("mov", "d") => d.below(13) as i64,
            (_, "d" | "x" | "y" | "r" | "n" | "base") => {
                let r = reg(d);
                match (same, regs.as_slice()) {
                    (0, [.., last]) => *last,
                    (1, [first, _, ..]) => *first,
                    _ => r,
                }
            }
            _ => panic!("what `{}` is given for `{}` isn't said", name, t),
        };
        if matches!(t, "base" | "from_base") {
            base = v;
        }
        if matches!(t, "d" | "x" | "y") && v != FRAME {
            regs.push(v);
        }
        out.push(v);
    }
    out
}

fn same(rounds: usize) -> Result<(usize, usize, usize), String> {
    let home = crate::host_parts::home();
    let parts = std::env::var_os("BRAVO_PARTS").map_or_else(|| home.join("../../src/parts"), std::path::PathBuf::from);
    let source = std::fs::read_to_string(home.join("tests/used/compiler_asm_asked.bravo")).map_err(|e| e.to_string())?;
    crate::host_parts::given("compiler_asm_asked", &source, &parts);
    let (mut asked, mut bytes) = (0, 0);
    let mut d = Dice(0xa5_5e_3b_1e_5d_07_11_03);
    for pc in [false, true] {
        // Each thing by itself, so that what's wrong is said about the one it's wrong in.
        for which in 0..ASKS.len() {
            for _ in 0..40 {
                let mut asks = vec![1, 1, 1, 4];
                asks.extend(any_ask(&mut d, which, 3));
                asks.extend([2, 1, 2, 2, 2, 3]);
                bytes += held(pc, &asks)?;
                asked += 1;
            }
            // (Every edge there is for what takes a number written out.)
            if let Some(at) = ASKS[which].1.split_whitespace().position(|t| t == "k" || t == "n" && ASKS[which].0 == "number") {
                // (But how many bits, which has edges of its own and is tried whole above.)
                let bits = matches!(ASKS[which].0, "shift_left_k" | "shift_right_k" | "shift_down_k" | "low_k");
                for k in EDGES.iter().filter(|_| !bits) {
                    let mut asks = vec![1, 1, 1, 4];
                    let from = asks.len() + 1;
                    asks.extend(any_ask(&mut d, which, 3));
                    asks[from + at] = *k;
                    asks.extend([2, 1, 2, 2, 2, 3]);
                    bytes += held(pc, &asks)?;
                    asked += 1;
                }
            }
        }
        for _ in 0..rounds {
            let labels = 1 + d.below(6) as i64;
            let mut asks = vec![1; labels as usize];
            if d.below(8) != 0 {
                asks.push(4);
            }
            // (Each label bound somewhere among them; one in ten nowhere.)
            let mut binds: Vec<(u64, i64)> = (1..=labels).filter_map(|l| (d.below(10) != 0).then(|| (d.below(61), l))).collect();
            binds.sort();
            for k in 0..60 {
                for (_, l) in binds.iter().filter(|b| b.0 == k) {
                    asks.extend([2, *l]);
                }
                let which = 1 + d.below(ASKS.len() as u64 - 1) as usize;
                asks.extend(any_ask(&mut d, which, labels));
                asked += 1;
            }
            for (_, l) in binds.iter().filter(|b| b.0 == 60) {
                asks.extend([2, *l]);
            }
            bytes += held(pc, &asks)?;
        }
    }
    // Jumps of both of ARM's kinds just near enough and just too far, before and after where
    // they go (the short kind reaches 262,144 instructions). The long kind's 33,554,432 would be
    // 128 MB of code: never met, as a program's machine code is refused long before.
    for more in 0..3i64 {
        let near = 1_048_576 - 8 + 4 * more;
        // (`align` writes nothing to do, until the code is so long.)
        for (what, rest) in [(56, vec![0, 1]), (70, vec![0]), (6, vec![]), (11, vec![])] {
            // Forwards: the jump, then the label so far on.
            let mut asks = vec![1, what];
            asks.extend(&rest);
            asks.extend([1, 5, 524_288, 19, 0, 1, 5, 1_048_576]);
            asks.extend((0..more).flat_map(|_| [19, 0, 1]));
            asks.extend([2, 1]);
            bytes += held(false, &asks)?;
            // Backwards.
            let mut asks = vec![1, 2, 1, 19, 0, 1, 5, near];
            asks.push(what);
            asks.extend(&rest);
            asks.push(1);
            bytes += held(false, &asks)?;
            asked += 2;
        }
    }
    Ok((asked, rounds, bytes))
}

pub fn exact(score: &mut Score) {
    let rounds = std::env::var("COMPILER_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(4000);
    let quiet = std::panic::take_hook();
    if std::env::var("COMPILER_LOUD").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let done = std::panic::catch_unwind(|| same(rounds)).unwrap_or_else(|e| Err(format!("something stopped the tool: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| String::from(*s))).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (asked, rounds, bytes) = *done.as_ref().unwrap_or(&(0, 0, 0));
    score.check(
        &format!("the compiler in Bravo, machine code: {} things asked of its two makers, ARM's and a PC's ({} runs of sixty on each, with labels among them, and jumps just near enough and just too far): the Rust's {} bytes, every one", asked, rounds, bytes),
        done.is_ok(),
        || done.clone().err().unwrap_or_default(),
    );
}
