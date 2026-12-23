//! Machine code for 64-bit ARM processors (a Raspberry Pi's): what `native.rs` asks for,
//! as the processor's own instructions, four bytes each.
//!
//! The frame's address stays in x0 and the `Ctx`'s in x2, as they arrive. The four
//! registers for whole numbers are x9 to x12, the two for numbers d16 and d17; x13 to x15
//! are used inside a piece and never kept across one. The seven that keep whole numbers
//! from one instruction to the next are x3 to x8 and x17, and the one for a record's fields
//! x16. None of these has to be put back before going back.

use alloc::vec::Vec;

use super::native::{Asm, Bit, Cond, Label, Sum};

#[derive(Default)]
pub struct Arm64 {
    code: Vec<u32>,
    /// Where each label was bound (in instructions), and the jumps still to be pointed:
    /// the instruction's place, its label, and whether it's the short kind.
    bound: Vec<Option<u32>>,
    jumps: Vec<(u32, Label, bool)>,
    /// Something was to be gone to that's too far away, or was never bound.
    far: bool,
}

const FRAME: u32 = 0;
const CTX: u32 = 2;
const T: u32 = 13;

fn x(r: u8) -> u32 {
    match r {
        0..=3 => 9 + r as u32,
        4..=9 => r as u32 - 1,
        10 => 17,
        _ => 16,
    }
}

fn d(f: u8) -> u32 {
    16 + f as u32
}

/// The condition codes a processor's comparisons leave.
const EQ: u32 = 0;
const NE: u32 = 1;
const HS: u32 = 2;
const LO: u32 = 3;
const MI: u32 = 4;
const PL: u32 = 5;
const VS: u32 = 6;
const HI: u32 = 8;
const LS: u32 = 9;
const GE: u32 = 10;
const LT: u32 = 11;
const GT: u32 = 12;
const LE: u32 = 13;

fn signed(c: Cond) -> u32 {
    match c {
        Cond::Eq => EQ,
        Cond::Ne => NE,
        Cond::Lt => LT,
        Cond::Le => LE,
        Cond::Gt => GT,
        Cond::Ge => GE,
        Cond::Lo => LO,
        Cond::Hs => HS,
    }
}

impl Arm64 {
    fn put(&mut self, word: u32) {
        self.code.push(word);
    }

    /// A 64-bit number into a register, sixteen bits at a time.
    fn wide(&mut self, reg: u32, v: u64) {
        let parts = [v & 0xFFFF, (v >> 16) & 0xFFFF, (v >> 32) & 0xFFFF, (v >> 48) & 0xFFFF];
        // movz for the first, movk for whichever of the rest aren't nothing.
        self.put(0xD280_0000 | (parts[0] as u32) << 5 | reg);
        for (k, part) in parts.iter().enumerate().skip(1) {
            if *part != 0 {
                self.put(0xF280_0000 | (k as u32) << 21 | (*part as u32) << 5 | reg);
            }
        }
    }

    /// Go to a label if a condition holds.
    fn b_cond(&mut self, cond: u32, to: Label) {
        self.jumps.push((self.code.len() as u32, to, true));
        self.put(0x5400_0000 | cond);
    }

    fn cmp(&mut self, a: u32, b: u32) {
        self.put(0xEB00_001F | b << 16 | a << 5);
    }

    /// Eight bytes at `base + at` into or out of a register (`at` a multiple of 8).
    fn ldr(&mut self, r: u32, base: u32, at: u32) {
        self.put(0xF940_0000 | (at / 8) << 10 | base << 5 | r);
    }

    fn str(&mut self, r: u32, base: u32, at: u32) {
        self.put(0xF900_0000 | (at / 8) << 10 | base << 5 | r);
    }
}

impl Asm for Arm64 {
    fn bytes(&mut self) -> Vec<u8> {
        for (at, label, short) in core::mem::take(&mut self.jumps) {
            let Some(to) = self.bound.get(label.0 as usize).copied().flatten() else {
                self.far = true;
                continue;
            };
            let by = to as i64 - at as i64;
            // (The short kind reaches a million bytes either way, the long kind 128.)
            let reach = if short { 1 << 18 } else { 1 << 25 };
            if by >= reach || by < -reach {
                self.far = true;
            }
            let word = &mut self.code[at as usize];
            if short {
                *word |= ((by as u32) & 0x7_FFFF) << 5;
            } else {
                *word |= (by as u32) & 0x3FF_FFFF;
            }
        }
        self.code.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    fn here(&self) -> usize {
        self.code.len() * 4
    }

    fn way_in(&mut self) {
        // br x1
        self.put(0xD61F_0020);
    }

    fn align(&mut self, bytes: usize) {
        // nop
        while (self.code.len() * 4) % bytes != 0 {
            self.put(0xD503_201F);
        }
    }

    fn label(&mut self) -> Label {
        self.bound.push(None);
        Label(self.bound.len() as u32 - 1)
    }

    fn bind(&mut self, l: Label) {
        self.bound[l.0 as usize] = Some(self.code.len() as u32);
    }

    fn bound(&self, l: Label) -> Option<usize> {
        self.bound.get(l.0 as usize).copied().flatten().map(|at| at as usize * 4)
    }

    fn jump(&mut self, to: Label) {
        self.jumps.push((self.code.len() as u32, to, false));
        self.put(0x1400_0000);
    }

    fn leave(&mut self, pc: u32) {
        // mov w0, pc; ret
        self.put(0x5280_0000 | (pc & 0xFFFF) << 5);
        if pc >> 16 != 0 {
            self.put(0x72A0_0000 | (pc >> 16) << 5);
        }
        self.put(0xD65F_03C0);
    }

    fn leave_to(&mut self, pc: u32, tail: Label) {
        // mov w9, pc; b tail
        self.put(0x5280_0000 | (pc & 0xFFFF) << 5 | x(0));
        if pc >> 16 != 0 {
            self.put(0x72A0_0000 | (pc >> 16) << 5 | x(0));
        }
        self.jump(tail);
    }

    fn leave_held(&mut self) {
        // mov w0, w9; ret
        self.put(0x2A00_03E0 | x(0) << 16);
        self.put(0xD65F_03C0);
    }

    fn help(&mut self, which: u64) {
        // stp x0, x2, [sp, #-32]!; str x30, [sp, #16]; x1 = which; ldr x16, [x2, #help];
        // blr x16; mov x9, x0; ldr x30, [sp, #16]; ldp x0, x2, [sp], #32
        self.put(0xA9BE_0BE0);
        self.put(0xF900_0BFE);
        self.wide(1, which);
        self.ldr(16, CTX, super::native::CTX_HELP);
        self.put(0xD63F_0200);
        self.put(0xAA00_03E0 | x(0));
        self.put(0xF940_0BFE);
        self.put(0xA8C2_0BE0);
    }

    fn help_keeping(&mut self, which: u64) {
        // Twelve registers' room on the stack: the frame's and the Ctx's, the six and the
        // one kept registers, the fields' address and the return address; `help` called
        // as above; all put back.
        let pairs = [(3, 4, 16), (5, 6, 32), (7, 8, 48), (16, 17, 64)];
        self.put(0xA980_0000 | (((-96i32 / 8) as u32) & 0x7F) << 15 | 2 << 10 | 31 << 5);
        for (a, b, at) in pairs {
            self.put(0xA900_0000 | (at / 8) << 15 | b << 10 | 31 << 5 | a);
        }
        self.put(0xF900_0000 | (80 / 8) << 10 | 31 << 5 | 30);
        self.wide(1, which);
        self.ldr(16, CTX, super::native::CTX_HELP);
        self.put(0xD63F_0200);
        self.put(0xAA00_03E0 | x(0));
        self.put(0xF940_0000 | (80 / 8) << 10 | 31 << 5 | 30);
        for (a, b, at) in pairs {
            self.put(0xA940_0000 | (at / 8) << 15 | b << 10 | 31 << 5 | a);
        }
        self.put(0xA8C0_0000 | (96 / 8) << 15 | 2 << 10 | 31 << 5);
    }

    fn save(&mut self, r: u8) {
        // str r, [sp, #-16]!
        self.put(0xF81F_0FE0 | x(r));
    }

    fn restore(&mut self, r: u8) {
        // ldr r, [sp], #16
        self.put(0xF841_07E0 | x(r));
    }

    fn less_one(&mut self, d: u8, a: u8) {
        // sub d, a, #1
        self.put(0xD100_0400 | x(a) << 5 | x(d));
    }

    fn round(&mut self, out: Label) {
        self.ldr(T, CTX, 0);
        // cbz x13, out
        self.jumps.push((self.code.len() as u32, out, true));
        self.put(0xB400_0000 | T);
        // sub x13, x13, #1
        self.put(0xD100_0400 | T << 5 | T);
        self.str(T, CTX, 0);
    }

    fn mov(&mut self, to: u8, from: u8) {
        // mov to, from (orr to, xzr, from)
        self.put(0xAA00_03E0 | x(from) << 16 | x(to));
    }

    fn load(&mut self, r: u8, slot: u32, at: u32) {
        self.ldr(x(r), FRAME, slot * 16 + at);
    }

    fn store(&mut self, slot: u32, at: u32, r: u8) {
        self.str(x(r), FRAME, slot * 16 + at);
    }

    fn load_byte(&mut self, r: u8, slot: u32, at: u32) {
        // ldrb w, [x0, #at]
        self.put(0x3940_0000 | (slot * 16 + at) << 10 | FRAME << 5 | x(r));
    }

    fn store_byte(&mut self, slot: u32, at: u32, r: u8) {
        self.put(0x3900_0000 | (slot * 16 + at) << 10 | FRAME << 5 | x(r));
    }

    fn store_kind(&mut self, slot: u32, kind: u8) {
        // mov w13, #kind; strb w13, [x0, #slot]
        self.put(0x5280_0000 | (kind as u32) << 5 | T);
        self.put(0x3900_0000 | (slot * 16) << 10 | FRAME << 5 | T);
    }

    fn store_kinds(&mut self, slots: &[u32], kind: u8) {
        // mov w13, #kind; strb w13, [x0, #slot] for each
        self.put(0x5280_0000 | (kind as u32) << 5 | T);
        for slot in slots {
            self.put(0x3900_0000 | (slot * 16) << 10 | FRAME << 5 | T);
        }
    }

    fn number(&mut self, r: u8, v: i64) {
        self.wide(x(r), v as u64);
    }

    fn add(&mut self, a: u8, b: u8, over: Label) {
        // adds a, a, b; b.vs over
        self.put(0xAB00_0000 | x(b) << 16 | x(a) << 5 | x(a));
        self.b_cond(VS, over);
    }

    fn sub(&mut self, a: u8, b: u8, over: Label) {
        self.put(0xEB00_0000 | x(b) << 16 | x(a) << 5 | x(a));
        self.b_cond(VS, over);
    }

    fn mul(&mut self, a: u8, b: u8, over: Label) {
        // The top half of the product, then the bottom: it fits if the top is nothing but
        // the bottom's sign.
        self.put(0x9B40_7C00 | x(b) << 16 | x(a) << 5 | T);
        self.put(0x9B00_7C00 | x(b) << 16 | x(a) << 5 | x(a));
        // cmp x13, a, asr #63
        self.put(0xEB80_001F | x(a) << 16 | 63 << 10 | T << 5);
        self.b_cond(NE, over);
    }

    fn sum3(&mut self, s: Sum, d: u8, a: u8, b: u8, over: Label) {
        let (d, a, b) = (x(d), x(a), x(b));
        match s {
            // adds / subs d, a, b; b.vs over
            Sum::Add | Sum::Sub => {
                self.put(if s == Sum::Add { 0xAB00_0000 } else { 0xEB00_0000 } | b << 16 | a << 5 | d);
                self.b_cond(VS, over);
            }
            // The top half of the product, then the bottom: it fits if the top is nothing
            // but the bottom's sign.
            _ => {
                self.put(0x9B40_7C00 | b << 16 | a << 5 | T);
                self.put(0x9B00_7C00 | b << 16 | a << 5 | d);
                self.put(0xEB80_001F | d << 16 | 63 << 10 | T << 5);
                self.b_cond(NE, over);
            }
        }
    }

    fn sum_k(&mut self, sub: bool, d: u8, a: u8, k: i64, over: Label) {
        let (d, a) = (x(d), x(a));
        // (A small number in the instruction itself; a bigger one in x13 first.)
        let (sub, k) = if k < 0 && k > -4096 { (!sub, -k) } else { (sub, k) };
        if (0..4096).contains(&k) {
            self.put(if sub { 0xF100_0000 } else { 0xB100_0000 } | (k as u32) << 10 | a << 5 | d);
        } else {
            self.wide(T, k as u64);
            self.put(if sub { 0xEB00_0000 } else { 0xAB00_0000 } | T << 16 | a << 5 | d);
        }
        self.b_cond(VS, over);
    }

    fn if_cmp_k(&mut self, c: Cond, a: u8, k: i64, to: Label) {
        let a = x(a);
        if (0..4096).contains(&k) {
            // cmp a, #k
            self.put(0xF100_001F | (k as u32) << 10 | a << 5);
        } else if k < 0 && k > -4096 {
            // cmn a, #-k
            self.put(0xB100_001F | ((-k) as u32) << 10 | a << 5);
        } else {
            self.wide(T, k as u64);
            self.cmp(a, T);
        }
        self.b_cond(signed(c), to);
    }

    fn logic(&mut self, b: Bit, d: u8, a: u8, bb: u8) {
        let op = match b {
            Bit::And => 0x8A00_0000,
            Bit::Or => 0xAA00_0000,
            _ => 0xCA00_0000,
        };
        self.put(op | x(bb) << 16 | x(a) << 5 | x(d));
    }

    fn logic_k(&mut self, b: Bit, d: u8, a: u8, k: i64) {
        // (Keeping the lowest bits, `bits_and(n, 255)`: one instruction, as `low_k`.)
        if matches!(b, Bit::And) && k > 0 && (k as u64 + 1).is_power_of_two() {
            return self.low_k(d, a, (k as u64 + 1).trailing_zeros());
        }
        self.wide(T, k as u64);
        let op = match b {
            Bit::And => 0x8A00_0000,
            Bit::Or => 0xAA00_0000,
            _ => 0xCA00_0000,
        };
        self.put(op | T << 16 | x(a) << 5 | x(d));
    }

    fn shift_k(&mut self, left: bool, d: u8, a: u8, k: u32) {
        let k = k & 63;
        if left {
            // lsl d, a, #k (ubfm d, a, #(64 - k) mod 64, #(63 - k))
            self.put(0xD340_0000 | ((64 - k) % 64) << 16 | (63 - k) << 10 | x(a) << 5 | x(d));
        } else {
            // asr d, a, #k (sbfm d, a, #k, #63)
            self.put(0x9340_0000 | k << 16 | 63 << 10 | x(a) << 5 | x(d));
        }
    }

    fn low_k(&mut self, d: u8, a: u8, k: u32) {
        match k {
            0 => self.wide(x(d), 0),
            // mov d, a
            64.. => self.put(0xAA00_03E0 | x(a) << 16 | x(d)),
            // ubfx d, a, #0, #k (ubfm d, a, #0, #(k - 1))
            _ => self.put(0xD340_0000 | (k - 1) << 10 | x(a) << 5 | x(d)),
        }
    }

    fn bits(&mut self, b: Bit, out: Label) {
        let (a, c, t) = (x(0), x(1), x(3));
        match b {
            // and / orr / eor a, a, c
            Bit::And => self.put(0x8A00_0000 | c << 16 | a << 5 | a),
            Bit::Or => self.put(0xAA00_0000 | c << 16 | a << 5 | a),
            Bit::Xor => self.put(0xCA00_0000 | c << 16 | a << 5 | a),
            _ => {
                // cmp c, #63; b.hi out (a count below nothing is a very big one here)
                self.put(0xF100_FC1F | c << 5);
                self.b_cond(HI, out);
                match b {
                    // lslv / asrv a, a, c
                    Bit::Left => self.put(0x9AC0_2000 | c << 16 | a << 5 | a),
                    Bit::Right => self.put(0x9AC0_2800 | c << 16 | a << 5 | a),
                    // t = (1 << c) - 1; and a, a, t
                    _ => {
                        self.wide(t, 1);
                        self.put(0x9AC0_2000 | c << 16 | t << 5 | t);
                        self.put(0xD100_0400 | t << 5 | t);
                        self.put(0x8A00_0000 | t << 16 | a << 5 | a);
                    }
                }
            }
        }
    }

    fn div(&mut self, rest: bool, hard: Label) {
        let (a, b, q, r, s) = (x(0), x(1), 13, 14, 15);
        // cbz b, hard
        self.jumps.push((self.code.len() as u32, hard, true));
        self.put(0xB400_0000 | b);
        // cmn b, #1; b.eq hard
        self.put(0xB100_041F | b << 5);
        self.b_cond(EQ, hard);
        // sdiv q, a, b; msub r, q, b, a
        self.put(0x9AC0_0C00 | b << 16 | a << 5 | q);
        self.put(0x9B00_8000 | b << 16 | a << 10 | q << 5 | r);
        // Rounded towards nothing so far: one further down if there's something left
        // over and it's on the other side of nothing from the divisor.
        // cbz r, +5; eor s, r, b; tbz s, #63, +3; sub q, q, #1; add r, r, b
        self.put(0xB400_0000 | 5 << 5 | r);
        self.put(0xCA00_0000 | b << 16 | r << 5 | s);
        self.put(0xB6F8_0000 | 3 << 5 | s);
        self.put(0xD100_0400 | q << 5 | q);
        self.put(0x8B00_0000 | b << 16 | r << 5 | r);
        // mov a, q (or r)
        self.put(0xAA00_03E0 | (if rest { r } else { q }) << 16 | a);
    }

    fn if_cmp(&mut self, c: Cond, a: u8, b: u8, to: Label) {
        self.cmp(x(a), x(b));
        self.b_cond(signed(c), to);
    }

    fn if_below(&mut self, a: u8, b: u8, below: bool, to: Label) {
        self.cmp(x(a), x(b));
        self.b_cond(if below { LO } else { HS }, to);
    }

    fn wrap3(&mut self, s: Sum, d: u8, a: u8, b: u8) {
        let (d, a, b) = (x(d), x(a), x(b));
        match s {
            // add / sub d, a, b (no flags)
            Sum::Add => self.put(0x8B00_0000 | b << 16 | a << 5 | d),
            Sum::Sub => self.put(0xCB00_0000 | b << 16 | a << 5 | d),
            // mul d, a, b (madd d, a, b, xzr)
            _ => self.put(0x9B00_7C00 | b << 16 | a << 5 | d),
        }
    }

    fn ones(&mut self, d: u8, a: u8, _out: Label) {
        // fmov d18, a; cnt v18.8b, v18.8b; addv b18, v18.8b; fmov w(d), s18 (every 64-bit ARM
        // processor counts bits a byte at a time in its vector unit; v18 is nobody's)
        self.put(0x9E67_0000 | x(a) << 5 | 18);
        self.put(0x0E20_5800 | 18 << 5 | 18);
        self.put(0x0E31_B800 | 18 << 5 | 18);
        self.put(0x1E26_0000 | 18 << 5 | x(d));
    }

    fn first_one(&mut self, d: u8, a: u8) {
        // rbit x13, a; clz d, x13 (the bits turned end for end, then the noughts at the top
        // counted: 64 when no bit is 1)
        self.put(0xDAC0_0000 | x(a) << 5 | T);
        self.put(0xDAC0_1000 | T << 5 | x(d));
    }

    fn last_one(&mut self, d: u8, a: u8) {
        // clz x13, a; mov x14, #63; sub d, x14, x13 (-1 when no bit is 1)
        self.put(0xDAC0_1000 | x(a) << 5 | T);
        self.put(0xD280_07EE);
        self.put(0xCB00_0000 | T << 16 | 14 << 5 | x(d));
    }

    fn shift_k_u(&mut self, d: u8, a: u8, k: u32) {
        // lsr d, a, #k (ubfm d, a, #k, #63)
        self.put(0xD340_FC00 | (k & 63) << 16 | x(a) << 5 | x(d));
    }

    fn shift_u(&mut self, out: Label) {
        let (a, c) = (x(0), x(1));
        // cmp c, #63; b.hi out; lsrv a, a, c
        self.put(0xF100_FC1F | c << 5);
        self.b_cond(HI, out);
        self.put(0x9AC0_2400 | c << 16 | a << 5 | a);
    }

    fn set_cmp(&mut self, c: Cond, a: u8, b: u8) {
        self.cmp(x(a), x(b));
        // cset a, c (csinc a, xzr, xzr, not c)
        self.put(0x9A9F_07E0 | (signed(c) ^ 1) << 12 | x(a));
    }

    fn if_zero(&mut self, r: u8, zero: bool, to: Label) {
        self.jumps.push((self.code.len() as u32, to, true));
        self.put(if zero { 0xB400_0000 } else { 0xB500_0000 } | x(r));
    }

    fn flip(&mut self, r: u8) {
        // eor r, r, #1
        self.put(0xD240_0000 | x(r) << 5 | x(r));
    }

    fn load_at(&mut self, r: u8, base: u8, at: u32) {
        self.ldr(x(r), x(base), at);
    }

    fn store_at(&mut self, base: u8, at: u32, r: u8) {
        self.str(x(r), x(base), at);
    }

    fn step_on(&mut self, base: u8, count: u8) {
        // add base, base, count, lsl #4
        self.put(0x8B00_0000 | x(count) << 16 | 4 << 10 | x(base) << 5 | x(base));
    }

    fn step_bytes(&mut self, base: u8, count: u8) {
        // add base, base, count
        self.put(0x8B00_0000 | x(count) << 16 | x(base) << 5 | x(base));
    }

    fn store_byte_at(&mut self, base: u8, at: u32, r: u8) {
        // strb w, [base, #at]
        self.put(0x3900_0000 | (at & 0xFFF) << 10 | x(base) << 5 | x(r));
    }

    fn step_sized(&mut self, base: u8, count: u8, size: u8) {
        // add base, base, count, lsl #(0, 1 or 2)
        let shift = size.trailing_zeros();
        self.put(0x8B00_0000 | x(count) << 16 | shift << 10 | x(base) << 5 | x(base));
    }

    fn load_sized(&mut self, r: u8, base: u8, at: u32, size: u8) {
        match size {
            1 => self.load_byte_at(r, base, at),
            // ldrsh x, [base, #at]; ldrsw x, [base, #at] (the offset counted in items)
            2 => self.put(0x7980_0000 | (at / 2 & 0xFFF) << 10 | x(base) << 5 | x(r)),
            _ => self.put(0xB980_0000 | (at / 4 & 0xFFF) << 10 | x(base) << 5 | x(r)),
        }
    }

    fn store_sized(&mut self, base: u8, at: u32, r: u8, size: u8) {
        match size {
            1 => self.store_byte_at(base, at, r),
            // strh w, [base, #at]; str w, [base, #at]
            2 => self.put(0x7900_0000 | (at / 2 & 0xFFF) << 10 | x(base) << 5 | x(r)),
            _ => self.put(0xB900_0000 | (at / 4 & 0xFFF) << 10 | x(base) << 5 | x(r)),
        }
    }

    fn load_n(&mut self, f: u8, slot: u32) {
        self.put(0xFD40_0000 | ((slot * 16 + 8) / 8) << 10 | FRAME << 5 | d(f));
    }

    fn store_n(&mut self, slot: u32, f: u8) {
        self.put(0xFD00_0000 | ((slot * 16 + 8) / 8) << 10 | FRAME << 5 | d(f));
    }

    fn number_n(&mut self, f: u8, bits: u64) {
        self.wide(T, bits);
        // fmov d, x13
        self.put(0x9E67_0000 | T << 5 | d(f));
    }

    fn sum_n(&mut self, s: Sum, a: u8, b: u8) {
        let op = match s {
            Sum::Add => 0x1E60_2800,
            Sum::Sub => 0x1E60_3800,
            Sum::Mul => 0x1E60_0800,
            Sum::Div => 0x1E60_1800,
        };
        self.put(op | d(b) << 16 | d(a) << 5 | d(a));
    }

    fn if_cmp_n(&mut self, c: Cond, a: u8, b: u8, so: bool, to: Label) {
        // fcmp a, b
        self.put(0x1E60_2000 | d(b) << 16 | d(a) << 5);
        // (Chosen so that "not a number" never compares so, and always doesn't. No sign is for
        // whole numbers only: never asked of numbers.)
        let c = match c {
            Cond::Lo => Cond::Lt,
            Cond::Hs => Cond::Ge,
            c => c,
        };
        let cond = match (c, so) {
            (Cond::Eq, true) | (Cond::Ne, false) => EQ,
            (Cond::Ne, true) | (Cond::Eq, false) => NE,
            (Cond::Lt, true) => MI,
            (Cond::Lt, false) => PL,
            (Cond::Le, true) => LS,
            (Cond::Le, false) => HI,
            (Cond::Gt, true) => GT,
            (Cond::Gt, false) => LE,
            (Cond::Ge, true) => GE,
            (Cond::Ge, false) => LT,
            (Cond::Lo | Cond::Hs, _) => NE,
        };
        self.b_cond(cond, to);
    }

    fn if_zero_n(&mut self, f: u8, to: Label) {
        // fcmp f, #0.0; b.eq to
        self.put(0x1E60_2008 | d(f) << 5);
        self.b_cond(EQ, to);
    }

    fn ctx_load(&mut self, r: u8, at: u32) {
        self.ldr(x(r), CTX, at);
    }

    fn ctx_store(&mut self, at: u32, r: u8) {
        self.str(x(r), CTX, at);
    }

    fn frame_plus(&mut self, r: u8, bytes: u32) {
        // add r, x0, #bytes
        self.put(0x9100_0000 | (bytes & 0xFFF) << 10 | FRAME << 5 | x(r));
    }

    fn set_frame(&mut self, r: u8) {
        // mov x0, r
        self.put(0xAA00_03E0 | x(r) << 16 | FRAME);
    }

    fn address(&mut self, r: u8, of: Label) {
        // adr r, of (how far, in instructions, goes where a short jump's does)
        self.jumps.push((self.code.len() as u32, of, true));
        self.put(0x1000_0000 | x(r));
    }

    fn jump_to(&mut self, r: u8) {
        // br r
        self.put(0xD61F_0000 | x(r) << 5);
    }

    fn store_kind_at(&mut self, base: u8, at: u32, kind: u8) {
        // mov w13, #kind; strb w13, [base, #at]
        self.put(0x5280_0000 | (kind as u32) << 5 | T);
        self.put(0x3900_0000 | (at & 0xFFF) << 10 | x(base) << 5 | T);
    }

    fn load_byte_at(&mut self, r: u8, base: u8, at: u32) {
        // ldrb w, [base, #at]
        self.put(0x3940_0000 | (at & 0xFFF) << 10 | x(base) << 5 | x(r));
    }

    fn sound(&self) -> bool {
        !self.far
    }
}
