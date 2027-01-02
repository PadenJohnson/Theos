//! Machine code for the PC's processors (x86-64): what `maker.rs` asks for, as the
//! processor's own instructions.
//!
//! The frame's address stays in rdi, as it arrives. The `Ctx`'s arrives in rdx, which
//! dividing needs, so it's moved to r9 on the way in. The four registers for whole numbers
//! are rax, rcx, rdx and rsi, the two for numbers xmm0 and xmm1; r8 and xmm2 are used
//! inside a piece and never kept across one. The seven that keep whole numbers from one
//! instruction to the next are r10, r11, rbx, r12, r13, r14 and rbp, and the one for a
//! record's fields r15. rbx, rbp and r12 to r15 are the caller's to have back as they
//! were: they're kept on the stack on the way in and put back on the way out (every way
//! back goes through the one way out).

use alloc::vec::Vec;

use super::native::{Asm, At, Bit, Cond, Label, Sum};

#[derive(Default)]
pub struct X64 {
    code: Vec<u8>,
    /// Where each label was bound, and the jumps still to be pointed: where the four bytes
    /// of "how far" are, and the label.
    bound: Vec<Option<u32>>,
    jumps: Vec<(u32, Label)>,
    /// Something was to be gone to that was never bound.
    unbound: bool,
    /// The one way out, where the registers the caller wants back are put back.
    out: Option<Label>,
}

const RDI: u8 = 7;
const R8: u8 = 8;
const R9: u8 = 9;

fn r(reg: u8) -> u8 {
    [0, 1, 2, 6, 10, 11, 3, 12, 13, 14, 5, 15][reg as usize]
}

impl X64 {
    fn put(&mut self, bytes: &[u8]) {
        self.code.extend_from_slice(bytes);
    }

    /// The byte before an instruction that says it's 64 bits wide and which of the upper
    /// eight registers it names.
    fn rex(&mut self, wide: bool, reg: u8, base: u8) {
        self.code.push(0x40 | (wide as u8) << 3 | (reg >> 3) << 2 | (base >> 3));
    }

    /// The byte before an instruction whose address has a second register in it: as `rex`,
    /// with which of the upper eight that one is.
    fn rex_ix(&mut self, wide: bool, reg: u8, index: u8, base: u8) {
        self.code.push(0x40 | (wide as u8) << 3 | (reg >> 3) << 2 | (index >> 3) << 1 | (base >> 3));
    }

    /// The bytes that say "register `reg`, and memory at `base` + `index` * `size`" (1, 2
    /// or 4). From rbp or r13 a byte of "no further" is needed; rsp can't be the second.
    fn mem_ix(&mut self, reg: u8, base: u8, index: u8, size: u8) {
        let far = base & 7 == 5;
        self.code.push((far as u8) << 6 | (reg & 7) << 3 | 4);
        self.code.push((size.trailing_zeros() as u8) << 6 | (index & 7) << 3 | (base & 7));
        if far {
            self.code.push(0);
        }
    }

    /// The bytes that say "register `reg`, and memory at `base` + `at`".
    fn mem(&mut self, reg: u8, base: u8, at: u32) {
        // (How far in one byte where it fits, as it does for a frame's first eight places and
        // most of what a record's or a list's address leads to; in none where it's nothing.
        // From r12 a byte more says there's no second register in the address: without it
        // the processor would look for one. Never from rsp.)
        let regs = (reg & 7) << 3 | (base & 7);
        let how = if at == 0 && base & 7 != 5 { 0x00 } else if at < 128 { 0x40 } else { 0x80 };
        self.code.push(how | regs);
        if base & 7 == 4 {
            self.code.push(0x24);
        }
        match how {
            0x00 => {}
            0x40 => self.code.push(at as u8),
            _ => self.put(&at.to_le_bytes()),
        }
    }

    /// A whole number into a register, in as few bytes as it takes (and the flags left as
    /// they are).
    fn whole(&mut self, reg: u8, v: i64) {
        if let Ok(v) = u32::try_from(v) {
            // mov reg32, v (the top half cleared)
            if reg >= 8 {
                self.code.push(0x41);
            }
            self.code.push(0xB8 | (reg & 7));
            self.put(&v.to_le_bytes());
        } else if let Ok(v) = i32::try_from(v) {
            // mov reg, v (its sign carried up)
            self.rex(true, 0, reg);
            self.code.push(0xC7);
            self.regs(0, reg);
            self.put(&v.to_le_bytes());
        } else {
            self.rex(true, 0, reg);
            self.code.push(0xB8 | (reg & 7));
            self.put(&v.to_le_bytes());
        }
    }

    /// `op` (0 add, 5 less, 7 compare) with a number written out, in one byte where it fits.
    fn with(&mut self, op: u8, reg: u8, k: i32) {
        self.rex(true, 0, reg);
        match i8::try_from(k) {
            Ok(k) => {
                self.code.push(0x83);
                self.regs(op, reg);
                self.code.push(k as u8);
            }
            Err(_) => {
                self.code.push(0x81);
                self.regs(op, reg);
                self.put(&k.to_le_bytes());
            }
        }
    }

    /// Which register an address is in, and how many bytes on.
    fn at(at: At) -> (u8, u32) {
        match at {
            At::Place(slot) => (RDI, slot * 16),
            At::On(reg, bytes) => (r(reg), bytes),
        }
    }

    /// Eight bytes from memory into a register, or (`store`) back.
    fn eight(&mut self, store: bool, reg: u8, base: u8, at: u32) {
        self.rex(true, reg, base);
        self.code.push(if store { 0x89 } else { 0x8B });
        self.mem(reg, base, at);
    }

    /// Back to Rust, by the one way out.
    fn go_out(&mut self) {
        match self.out {
            Some(out) => self.far(&[0xE9], out),
            None => self.unbound = true,
        }
    }

    /// Rust's `help` called from inside a shared piece (where the stack is on sixteen), with
    /// what it's asked in rsi already: `mov rdx, r9; call [r9 + help]`.
    fn call_help(&mut self) {
        self.put(&[0x4C, 0x89, 0xCA]);
        self.put(&[0x41, 0xFF, 0x51, super::native::CTX_HELP as u8]);
    }

    /// The byte that says "register `reg` and register `other`".
    fn regs(&mut self, reg: u8, other: u8) {
        self.code.push(0xC0 | (reg & 7) << 3 | (other & 7));
    }

    /// A jump of the long kind (the bytes of its instruction, then how far, filled in
    /// when the label is bound).
    fn far(&mut self, op: &[u8], to: Label) {
        self.put(op);
        self.jumps.push((self.code.len() as u32, to));
        self.put(&[0; 4]);
    }

    /// Flags from `a - b`.
    fn cmp(&mut self, a: u8, b: u8) {
        self.rex(true, b, a);
        self.code.push(0x39);
        self.regs(b, a);
    }

    /// Numbers compared: `a` with `b`.
    fn ucomisd(&mut self, a: u8, b: u8) {
        self.put(&[0x66, 0x0F, 0x2E]);
        self.regs(a, b);
    }
}

impl Asm for X64 {
    fn bytes(&mut self) -> Vec<u8> {
        for (at, label) in core::mem::take(&mut self.jumps) {
            let Some(to) = self.bound.get(label.0 as usize).copied().flatten() else {
                self.unbound = true;
                continue;
            };
            let by = (to as i64 - (at as i64 + 4)) as i32;
            self.code[at as usize..at as usize + 4].copy_from_slice(&by.to_le_bytes());
        }
        self.code.clone()
    }

    fn here(&self) -> usize {
        self.code.len()
    }

    fn way_in(&mut self) {
        // push rbx; push rbp; push r12; push r13; push r14; push r15; mov r9, rdx; jmp rsi
        self.put(&[0x53, 0x55, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57]);
        self.put(&[0x49, 0x89, 0xD1, 0xFF, 0xE6]);
        // The way out: pop r15; pop r14; pop r13; pop r12; pop rbp; pop rbx; ret
        let out = self.label();
        self.bind(out);
        self.put(&[0x41, 0x5F, 0x41, 0x5E, 0x41, 0x5D, 0x41, 0x5C, 0x5D, 0x5B, 0xC3]);
        self.out = Some(out);
    }

    fn align(&mut self, bytes: usize) {
        // nop (one byte at a time: few are ever needed, and only on the way into a loop)
        while self.code.len() % bytes != 0 {
            self.code.push(0x90);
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
        self.bound.get(l.0 as usize).copied().flatten().map(|at| at as usize)
    }

    fn jump(&mut self, to: Label) {
        self.far(&[0xE9], to);
    }

    fn leave(&mut self, pc: u32) {
        // mov eax, pc; jmp out
        self.code.push(0xB8);
        self.put(&pc.to_le_bytes());
        self.go_out();
    }

    fn leave_to(&mut self, pc: u32, tail: Label) {
        // mov eax, pc; jmp tail
        self.code.push(0xB8);
        self.put(&pc.to_le_bytes());
        self.far(&[0xE9], tail);
    }

    fn leave_held(&mut self) {
        // jmp out (eax holds the instruction)
        self.go_out();
    }

    fn call(&mut self, piece: Label) {
        self.far(&[0xE8], piece);
    }

    fn back(&mut self) {
        // ret
        self.code.push(0xC3);
    }

    fn leave_from_piece(&mut self, reg: u8) {
        // mov eax, reg32; add rsp, 8 (the way back into the function isn't taken); jmp out
        self.rex(false, r(reg), 0);
        self.code.push(0x89);
        self.regs(r(reg), 0);
        self.put(&[0x48, 0x83, 0xC4, 0x08]);
        self.go_out();
    }

    fn ask(&mut self, piece: Label, which: u32) {
        // mov esi, which; call piece
        self.code.push(0xBE);
        self.put(&which.to_le_bytes());
        self.call(piece);
    }

    fn help_piece(&mut self, keeping: bool, leaves: bool, whats: &[(u64, Label)]) {
        let body = self.label();
        for (k, &(what, l)) in whats.iter().enumerate() {
            // mov rcx, what and `SHORT`; jmp body
            self.bind(l);
            self.whole(1, (what << 56 | super::native::SHORT) as i64);
            if k + 1 < whats.len() {
                self.jump(body);
            }
        }
        self.bind(body);
        // or rsi, rcx; push rdi; push r9; (push r10; push r11;) push rsi; sub rsp, 8; the call;
        // all put back
        self.put(&[0x48, 0x09, 0xCE, 0x57, 0x41, 0x51]);
        if keeping {
            self.put(&[0x41, 0x52, 0x41, 0x53]);
        }
        self.put(&[0x56, 0x48, 0x83, 0xEC, 0x08]);
        self.call_help();
        self.put(&[0x48, 0x83, 0xC4, 0x08, 0x5E]);
        if keeping {
            self.put(&[0x41, 0x5B, 0x41, 0x5A]);
        }
        self.put(&[0x41, 0x59, 0x5F]);
        if leaves {
            // test rax, rax; jnz no; ret; no: movzx eax, si; add rsp, 8; jmp out
            let no = self.label();
            self.if_zero(0, false, no);
            self.back();
            self.bind(no);
            self.put(&[0x0F, 0xB7, 0xC6, 0x48, 0x83, 0xC4, 0x08]);
            self.go_out();
        } else {
            self.back();
        }
    }

    fn help_place(&mut self, what: u64) {
        // push rdi; push r9; push r10; push r11; mov rdi, rsi (the place); mov rsi, what; the
        // call; all put back
        self.put(&[0x57, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53, 0x48, 0x89, 0xF7]);
        self.whole(6, (what << 56) as i64);
        self.call_help();
        self.put(&[0x41, 0x5B, 0x41, 0x5A, 0x41, 0x59, 0x5F]);
    }

    fn copy16(&mut self, to: At, from: At) {
        // Eight bytes at a time, by r8 (as they were written: a processor hands on what was
        // just written only to a read of the same bytes or fewer).
        let ((f, f_at), (t, t_at)) = (Self::at(from), Self::at(to));
        for k in [0, 8] {
            self.eight(false, R8, f, f_at + k);
            self.eight(true, R8, t, t_at + k);
        }
    }

    fn store_two(&mut self, to: At, a: u8, b: u8) {
        let (base, at) = Self::at(to);
        self.eight(true, r(a), base, at);
        self.eight(true, r(b), base, at + 8);
    }

    fn store_whole(&mut self, to: At, kind: u8, reg: u8) {
        // mov byte to, kind; mov to + 8, reg
        let (base, at) = Self::at(to);
        if base >= 8 {
            self.code.push(0x41);
        }
        self.code.push(0xC6);
        self.mem(0, base, at);
        self.code.push(kind);
        self.eight(true, r(reg), base, at + 8);
    }

    fn plus(&mut self, d: u8, base: u8, bytes: u32) {
        // lea d, [base + bytes]
        self.rex(true, r(d), r(base));
        self.code.push(0x8D);
        self.mem(r(d), r(base), bytes);
    }

    fn one_more(&mut self, d: u8, a: u8) {
        // mov d, a; inc d
        if d != a {
            self.mov(d, a);
        }
        self.rex(true, 0, r(d));
        self.code.push(0xFF);
        self.code.push(0xC0 | (r(d) & 7));
    }

    fn count_shared(&mut self, at: u8) {
        // lock inc qword [at]
        self.code.push(0xF0);
        self.rex(true, 0, r(at));
        self.code.push(0xFF);
        self.mem(0, r(at), 0);
    }

    fn to_number(&mut self, f: u8, a: u8) {
        // xorps xmmf, xmmf (what was there would be waited for); cvtsi2sd xmmf, a
        self.put(&[0x0F, 0x57]);
        self.regs(f, f);
        self.code.push(0xF2);
        self.rex(true, 0, r(a));
        self.put(&[0x0F, 0x2A]);
        self.regs(f, r(a));
    }

    fn same(&mut self, l: Label, there: Label) {
        self.bound[l.0 as usize] = self.bound[there.0 as usize];
    }

    fn help(&mut self, which: u64) {
        // push rdi; push r9; sub rsp, 8 (the stack is 8 past 16 in machine code: a call
        // wants it on 16); mov rsi, which; mov rdx, r9; call [r9 + help]; add rsp, 8;
        // pop r9; pop rdi (the answer stays in rax)
        self.put(&[0x57, 0x41, 0x51, 0x48, 0x83, 0xEC, 0x08]);
        self.put(&[0x48, 0xBE]);
        self.put(&which.to_le_bytes());
        self.put(&[0x4C, 0x89, 0xCA]);
        self.put(&[0x41, 0xFF, 0x51, super::native::CTX_HELP as u8]);
        self.put(&[0x48, 0x83, 0xC4, 0x08, 0x41, 0x59, 0x5F]);
    }

    fn help_keeping(&mut self, which: u64) {
        // push rdi; push r9; push r10; push r11 (the kept registers the callee may change:
        // rbx, rbp and r12 to r15 it gives back as they were); sub rsp, 8; the call as
        // `help` makes it; add rsp, 8; pop r11; pop r10; pop r9; pop rdi
        self.put(&[0x57, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53, 0x48, 0x83, 0xEC, 0x08]);
        self.put(&[0x48, 0xBE]);
        self.put(&which.to_le_bytes());
        self.put(&[0x4C, 0x89, 0xCA]);
        self.put(&[0x41, 0xFF, 0x51, super::native::CTX_HELP as u8]);
        self.put(&[0x48, 0x83, 0xC4, 0x08, 0x41, 0x5B, 0x41, 0x5A, 0x41, 0x59, 0x5F]);
    }

    fn less_one(&mut self, d: u8, a: u8) {
        // mov d, a; dec d
        if d != a {
            self.mov(d, a);
        }
        self.rex(true, 0, r(d));
        self.code.push(0xFF);
        self.code.push(0xC8 | (r(d) & 7));
    }

    fn round(&mut self, none: Label, on: Label) {
        // mov r8, [r9]; test r8, r8; jz none; on: dec r8; mov [r9], r8
        self.put(&[0x4D, 0x8B, 0x01, 0x4D, 0x85, 0xC0]);
        self.far(&[0x0F, 0x84], none);
        self.bind(on);
        self.put(&[0x49, 0xFF, 0xC8, 0x4D, 0x89, 0x01]);
    }

    fn more_rounds(&mut self) {
        // push rdi; push r9; push r10; push r11; push rax; push rcx; push rdx; push rsi (eight:
        // the stack is on sixteen as it was); mov rsi, `HELP_ROUND`; the call; all put back;
        // mov r8, [r9]
        self.put(&[0x57, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53, 0x50, 0x51, 0x52, 0x56]);
        self.put(&[0x48, 0xBE]);
        self.put(&(super::native::HELP_ROUND << 56).to_le_bytes());
        self.call_help();
        self.put(&[0x5E, 0x5A, 0x59, 0x58, 0x41, 0x5B, 0x41, 0x5A, 0x41, 0x59, 0x5F]);
        self.put(&[0x4D, 0x8B, 0x01]);
    }

    fn if_rounds(&mut self, on: Label, none: Label) {
        // test r8, r8; jz none; jmp on
        self.put(&[0x4D, 0x85, 0xC0]);
        self.far(&[0x0F, 0x84], none);
        self.jump(on);
    }

    fn mov(&mut self, to: u8, from: u8) {
        // mov to, from
        self.rex(true, r(from), r(to));
        self.code.push(0x89);
        self.regs(r(from), r(to));
    }

    fn load(&mut self, reg: u8, slot: u32, at: u32) {
        self.rex(true, r(reg), RDI);
        self.code.push(0x8B);
        self.mem(r(reg), RDI, slot * 16 + at);
    }

    fn store(&mut self, slot: u32, at: u32, reg: u8) {
        self.rex(true, r(reg), RDI);
        self.code.push(0x89);
        self.mem(r(reg), RDI, slot * 16 + at);
    }

    fn load_byte(&mut self, reg: u8, slot: u32, at: u32) {
        // movzx r32, byte [rdi + at]
        self.put(&[0x0F, 0xB6]);
        self.mem(r(reg), RDI, slot * 16 + at);
    }

    fn store_byte(&mut self, slot: u32, at: u32, reg: u8) {
        // (The byte before says "the low byte of the register", whichever it is.)
        self.rex(false, r(reg), RDI);
        self.code.push(0x88);
        self.mem(r(reg), RDI, slot * 16 + at);
    }

    fn store_kind(&mut self, slot: u32, kind: u8) {
        self.code.push(0xC6);
        self.mem(0, RDI, slot * 16);
        self.code.push(kind);
    }

    fn store_kinds(&mut self, slots: &[u32], kind: u8) {
        for &slot in slots {
            self.store_kind(slot, kind);
        }
    }

    fn number(&mut self, reg: u8, v: i64) {
        self.whole(r(reg), v);
    }

    fn add(&mut self, a: u8, b: u8, over: Label) {
        self.rex(true, r(b), r(a));
        self.code.push(0x01);
        self.regs(r(b), r(a));
        self.far(&[0x0F, 0x80], over);
    }

    fn sub(&mut self, a: u8, b: u8, over: Label) {
        self.rex(true, r(b), r(a));
        self.code.push(0x29);
        self.regs(r(b), r(a));
        self.far(&[0x0F, 0x80], over);
    }

    fn mul(&mut self, a: u8, b: u8, over: Label) {
        // imul a, b; jo over
        self.rex(true, r(a), r(b));
        self.put(&[0x0F, 0xAF]);
        self.regs(r(a), r(b));
        self.far(&[0x0F, 0x80], over);
    }

    fn sum3(&mut self, s: Sum, d: u8, a: u8, b: u8, over: Label) {
        // (Where the answer goes is the second thing: the two the other way round for a sum
        // or a product; for a difference, worked out in r8 and moved.)
        let (a, b) = if d == b && d != a && s != Sum::Sub { (b, a) } else { (a, b) };
        if d == b && d != a {
            // mov r8, a; sub r8, b; jo over; mov d, r8
            self.rex(true, r(a), R8);
            self.code.push(0x89);
            self.regs(r(a), R8);
            self.rex(true, r(b), R8);
            self.code.push(0x29);
            self.regs(r(b), R8);
            self.far(&[0x0F, 0x80], over);
            self.rex(true, R8, r(d));
            self.code.push(0x89);
            self.regs(R8, r(d));
            return;
        }
        if d != a {
            self.mov(d, a);
        }
        match s {
            Sum::Add => self.add(d, b, over),
            Sum::Sub => self.sub(d, b, over),
            _ => self.mul(d, b, over),
        }
    }

    fn wrap3(&mut self, s: Sum, d: u8, a: u8, b: u8) {
        // (As `sum3`, without looking at what went past: a difference into the second of
        // the two worked out in r8 and moved.)
        let (a, b) = if d == b && d != a && s != Sum::Sub { (b, a) } else { (a, b) };
        if d == b && d != a {
            // mov r8, a; sub r8, b; mov d, r8
            self.rex(true, r(a), R8);
            self.code.push(0x89);
            self.regs(r(a), R8);
            self.rex(true, r(b), R8);
            self.code.push(0x29);
            self.regs(r(b), R8);
            self.rex(true, R8, r(d));
            self.code.push(0x89);
            self.regs(R8, r(d));
            return;
        }
        if d != a {
            self.mov(d, a);
        }
        match s {
            // add / sub d, b
            Sum::Add | Sum::Sub => {
                self.rex(true, r(b), r(d));
                self.code.push(if s == Sum::Add { 0x01 } else { 0x29 });
                self.regs(r(b), r(d));
            }
            // imul d, b
            _ => {
                self.rex(true, r(d), r(b));
                self.put(&[0x0F, 0xAF]);
                self.regs(r(d), r(b));
            }
        }
    }

    fn ones(&mut self, d: u8, a: u8, out: Label) {
        // test byte [r9 + CTX_CAN], 1; jz out; popcnt d, a
        self.put(&[0x41, 0xF6, 0x41, super::native::CTX_CAN as u8, 0x01]);
        self.far(&[0x0F, 0x84], out);
        self.code.push(0xF3);
        self.rex(true, r(d), r(a));
        self.put(&[0x0F, 0xB8]);
        self.regs(r(d), r(a));
    }

    fn first_one(&mut self, d: u8, a: u8) {
        // bsf r8, a; mov d (its low half: the top is cleared), 64; cmovnz d, r8 (the moving
        // in between leaves the flags as `bsf` set them: no bit is 1, and d stays 64)
        self.rex(true, R8, r(a));
        self.put(&[0x0F, 0xBC]);
        self.regs(R8, r(a));
        if r(d) >= 8 {
            self.code.push(0x41);
        }
        self.code.push(0xB8 | (r(d) & 7));
        self.put(&64u32.to_le_bytes());
        self.rex(true, r(d), R8);
        self.put(&[0x0F, 0x45]);
        self.regs(r(d), R8);
    }

    fn last_one(&mut self, d: u8, a: u8) {
        // bsr r8, a; mov d, -1; cmovnz d, r8
        self.rex(true, R8, r(a));
        self.put(&[0x0F, 0xBD]);
        self.regs(R8, r(a));
        self.rex(true, 0, r(d));
        self.code.push(0xC7);
        self.regs(0, r(d));
        self.put(&(-1i32).to_le_bytes());
        self.rex(true, r(d), R8);
        self.put(&[0x0F, 0x45]);
        self.regs(r(d), R8);
    }

    fn shift_k_u(&mut self, d: u8, a: u8, k: u32) {
        if d != a {
            self.mov(d, a);
        }
        // shr d, k
        self.rex(true, 0, r(d));
        self.code.push(0xC1);
        self.regs(5, r(d));
        self.code.push((k & 63) as u8);
    }

    fn shift_u(&mut self, out: Label) {
        // cmp rcx, 63; ja out; shr rax, cl
        self.put(&[0x48, 0x83, 0xF9, 0x3F]);
        self.far(&[0x0F, 0x87], out);
        self.put(&[0x48, 0xD3, 0xE8]);
    }

    fn sum_k(&mut self, sub: bool, d: u8, a: u8, k: i64, over: Label) {
        if d != a {
            self.mov(d, a);
        }
        match i32::try_from(k) {
            // add / sub d, k; jo over
            Ok(k) => {
                self.with(if sub { 5 } else { 0 }, r(d), k);
                self.far(&[0x0F, 0x80], over);
            }
            Err(_) => {
                // mov r8, k; add / sub d, r8; jo over
                self.put(&[0x49, 0xB8]);
                self.put(&k.to_le_bytes());
                self.rex(true, R8, r(d));
                self.code.push(if sub { 0x29 } else { 0x01 });
                self.regs(R8, r(d));
                self.far(&[0x0F, 0x80], over);
            }
        }
    }

    fn if_cmp_k(&mut self, c: Cond, a: u8, k: i64, to: Label) {
        match i32::try_from(k) {
            // cmp a, k
            Ok(k) => self.with(7, r(a), k),
            Err(_) => {
                // mov r8, k; cmp a, r8
                self.put(&[0x49, 0xB8]);
                self.put(&k.to_le_bytes());
                self.cmp(r(a), R8);
            }
        }
        let op = match c {
            Cond::Eq => 0x84,
            Cond::Ne => 0x85,
            Cond::Lt => 0x8C,
            Cond::Le => 0x8E,
            Cond::Gt => 0x8F,
            Cond::Ge => 0x8D,
            Cond::Lo => 0x82,
            Cond::Hs => 0x83,
        };
        self.far(&[0x0F, op], to);
    }

    fn logic(&mut self, b: Bit, d: u8, a: u8, bb: u8) {
        // (All three are the same either way round.)
        let (a, bb) = if d == bb && d != a { (bb, a) } else { (a, bb) };
        if d != a {
            self.mov(d, a);
        }
        self.rex(true, r(bb), r(d));
        self.code.push(match b {
            Bit::And => 0x21,
            Bit::Or => 0x09,
            _ => 0x31,
        });
        self.regs(r(bb), r(d));
    }

    fn logic_k(&mut self, b: Bit, d: u8, a: u8, k: i64) {
        if d != a {
            self.mov(d, a);
        }
        match i32::try_from(k) {
            // and / or / xor d, imm32 (made 64 bits wide by its sign)
            Ok(k) => {
                self.rex(true, 0, r(d));
                self.code.push(0x81);
                self.regs(
                    match b {
                        Bit::And => 4,
                        Bit::Or => 1,
                        _ => 6,
                    },
                    r(d),
                );
                self.put(&k.to_le_bytes());
            }
            // mov r8, k; and / or / xor d, r8
            Err(_) => {
                self.put(&[0x49, 0xB8]);
                self.put(&k.to_le_bytes());
                self.rex(true, R8, r(d));
                self.code.push(match b {
                    Bit::And => 0x21,
                    Bit::Or => 0x09,
                    _ => 0x31,
                });
                self.regs(R8, r(d));
            }
        }
    }

    fn shift_k(&mut self, left: bool, d: u8, a: u8, k: u32) {
        if d != a {
            self.mov(d, a);
        }
        // shl / sar d, k
        self.rex(true, 0, r(d));
        self.code.push(0xC1);
        self.regs(if left { 4 } else { 7 }, r(d));
        self.code.push((k & 63) as u8);
    }

    fn low_k(&mut self, d: u8, a: u8, k: u32) {
        match k {
            0 => self.number(d, 0),
            64.. => {
                if d != a {
                    self.mov(d, a);
                }
            }
            _ => self.logic_k(Bit::And, d, a, ((1u64 << k) - 1) as i64),
        }
    }

    fn bits(&mut self, b: Bit, out: Label) {
        match b {
            // and / or / xor rax, rcx
            Bit::And | Bit::Or | Bit::Xor => {
                self.rex(true, r(1), r(0));
                self.code.push(match b {
                    Bit::And => 0x21,
                    Bit::Or => 0x09,
                    _ => 0x31,
                });
                self.regs(r(1), r(0));
            }
            _ => {
                // cmp rcx, 63; ja out (a count below nothing is a very big one here)
                self.put(&[0x48, 0x83, 0xF9, 0x3F]);
                self.far(&[0x0F, 0x87], out);
                match b {
                    // shl rax, cl / sar rax, cl
                    Bit::Left => self.put(&[0x48, 0xD3, 0xE0]),
                    Bit::Right => self.put(&[0x48, 0xD3, 0xF8]),
                    // rsi = (1 << cl) - 1; and rax, rsi
                    _ => {
                        self.number(3, 1);
                        self.put(&[0x48, 0xD3, 0xE6, 0x48, 0xFF, 0xCE, 0x48, 0x21, 0xF0]);
                    }
                }
            }
        }
    }

    fn div(&mut self, rest: bool, hard: Label) {
        // test rcx, rcx; jz hard; cmp rcx, -1; je hard
        self.put(&[0x48, 0x85, 0xC9]);
        self.far(&[0x0F, 0x84], hard);
        self.put(&[0x48, 0x83, 0xF9, 0xFF]);
        self.far(&[0x0F, 0x84], hard);
        // Both from 0 to 4,294,967,295, as they nearly always are: the 32-bit instruction,
        // which processors until about 2019 do in a half to a quarter of the time the 64-bit
        // one takes them. Nothing to round after it: neither is below nothing.
        // mov r8, rax; or r8, rcx; shr r8, 32; jnz wide; xor edx, edx; div ecx; jmp done
        let (wide, done) = (self.label(), self.label());
        self.put(&[0x49, 0x89, 0xC0, 0x49, 0x09, 0xC8, 0x49, 0xC1, 0xE8, 0x20]);
        self.far(&[0x0F, 0x85], wide);
        self.put(&[0x31, 0xD2, 0xF7, 0xF1]);
        self.jump(done);
        self.bind(wide);
        // cqo; idiv rcx: how many times in rax, what's left over in rdx.
        self.put(&[0x48, 0x99, 0x48, 0xF7, 0xF9]);
        // Rounded towards nothing so far: one further down if there's something left over
        // and it's on the other side of nothing from the divisor.
        // test rdx, rdx; jz done; mov r8, rdx; xor r8, rcx; jns done; dec rax; add rdx, rcx
        self.put(&[0x48, 0x85, 0xD2]);
        self.far(&[0x0F, 0x84], done);
        self.put(&[0x49, 0x89, 0xD0, 0x49, 0x31, 0xC8]);
        self.far(&[0x0F, 0x89], done);
        self.put(&[0x48, 0xFF, 0xC8, 0x48, 0x01, 0xCA]);
        self.bind(done);
        if rest {
            // mov rax, rdx
            self.put(&[0x48, 0x89, 0xD0]);
        }
    }

    fn if_cmp(&mut self, c: Cond, a: u8, b: u8, to: Label) {
        self.cmp(r(a), r(b));
        let op = match c {
            Cond::Eq => 0x84,
            Cond::Ne => 0x85,
            Cond::Lt => 0x8C,
            Cond::Le => 0x8E,
            Cond::Gt => 0x8F,
            Cond::Ge => 0x8D,
            Cond::Lo => 0x82,
            Cond::Hs => 0x83,
        };
        self.far(&[0x0F, op], to);
    }

    fn if_below(&mut self, a: u8, b: u8, below: bool, to: Label) {
        self.cmp(r(a), r(b));
        self.far(&[0x0F, if below { 0x82 } else { 0x83 }], to);
    }

    fn set_cmp(&mut self, c: Cond, a: u8, b: u8) {
        self.cmp(r(a), r(b));
        let op = match c {
            Cond::Eq => 0x94,
            Cond::Ne => 0x95,
            Cond::Lt => 0x9C,
            Cond::Le => 0x9E,
            Cond::Gt => 0x9F,
            Cond::Ge => 0x9D,
            Cond::Lo => 0x92,
            Cond::Hs => 0x93,
        };
        // setcc r8b; movzx a, r8b
        self.put(&[0x41, 0x0F, op, 0xC0]);
        self.rex(true, r(a), R8);
        self.put(&[0x0F, 0xB6]);
        self.regs(r(a), R8);
    }

    fn if_zero(&mut self, reg: u8, zero: bool, to: Label) {
        // test reg, reg
        self.rex(true, r(reg), r(reg));
        self.code.push(0x85);
        self.regs(r(reg), r(reg));
        self.far(&[0x0F, if zero { 0x84 } else { 0x85 }], to);
    }

    fn flip(&mut self, reg: u8) {
        // xor reg, 1
        self.rex(true, 0, r(reg));
        self.code.push(0x83);
        self.regs(6, r(reg));
        self.code.push(1);
    }

    fn load_at(&mut self, reg: u8, base: u8, at: u32) {
        self.rex(true, r(reg), r(base));
        self.code.push(0x8B);
        self.mem(r(reg), r(base), at);
    }

    fn store_at(&mut self, base: u8, at: u32, reg: u8) {
        self.rex(true, r(reg), r(base));
        self.code.push(0x89);
        self.mem(r(reg), r(base), at);
    }

    fn step_on(&mut self, base: u8, count: u8) {
        // mov r8, count; shl r8, 4; add base, r8
        self.rex(true, r(count), R8);
        self.code.push(0x89);
        self.regs(r(count), R8);
        self.put(&[0x49, 0xC1, 0xE0, 0x04]);
        self.rex(true, R8, r(base));
        self.code.push(0x01);
        self.regs(R8, r(base));
    }

    fn step_bytes(&mut self, base: u8, count: u8) {
        // add base, count
        self.rex(true, r(count), r(base));
        self.code.push(0x01);
        self.regs(r(count), r(base));
    }

    fn step_sized(&mut self, base: u8, count: u8, size: u8) {
        if size == 1 {
            return self.step_bytes(base, count);
        }
        // mov r8, count; shl r8, 1 or 2; add base, r8
        self.rex(true, r(count), R8);
        self.code.push(0x89);
        self.regs(r(count), R8);
        self.put(&[0x49, 0xC1, 0xE0, size.trailing_zeros() as u8]);
        self.rex(true, R8, r(base));
        self.code.push(0x01);
        self.regs(R8, r(base));
    }

    fn load_sized(&mut self, reg: u8, base: u8, at: u32, size: u8) {
        match size {
            1 => self.load_byte_at(reg, base, at),
            // movsx reg64, word [base + at]
            2 => {
                self.rex(true, r(reg), r(base));
                self.put(&[0x0F, 0xBF]);
                self.mem(r(reg), r(base), at);
            }
            // movsxd reg64, dword [base + at]
            _ => {
                self.rex(true, r(reg), r(base));
                self.code.push(0x63);
                self.mem(r(reg), r(base), at);
            }
        }
    }

    fn load_item(&mut self, reg: u8, base: u8, index: u8, size: u8) {
        let (reg, base, index) = (r(reg), r(base), r(index));
        match size {
            // movzx reg32, byte [base + index]
            1 => {
                self.rex_ix(false, reg, index, base);
                self.put(&[0x0F, 0xB6]);
            }
            // movsx reg64, word [base + index * 2]
            2 => {
                self.rex_ix(true, reg, index, base);
                self.put(&[0x0F, 0xBF]);
            }
            // movsxd reg64, dword [base + index * 4]
            _ => {
                self.rex_ix(true, reg, index, base);
                self.code.push(0x63);
            }
        }
        self.mem_ix(reg, base, index, size);
    }

    fn store_item(&mut self, base: u8, index: u8, reg: u8, size: u8) {
        let (reg, base, index) = (r(reg), r(base), r(index));
        // mov [base + index * size], reg's low byte, its 16 bits or its 32 (the size's
        // byte first for 16; the byte before the instruction makes a byte the low byte of
        // whichever register)
        if size == 2 {
            self.code.push(0x66);
        }
        self.rex_ix(false, reg, index, base);
        self.code.push(if size == 1 { 0x88 } else { 0x89 });
        self.mem_ix(reg, base, index, size);
    }

    fn load_wide(&mut self, reg: u8, base: u8, at: u32, size: u8) {
        // movzx reg32, word [base + at]; mov reg32, dword [base + at] (the top of the
        // register is nought after either)
        if r(reg) >= 8 || r(base) >= 8 {
            self.rex(false, r(reg), r(base));
        }
        if size == 2 {
            self.put(&[0x0F, 0xB7]);
        } else {
            self.code.push(0x8B);
        }
        self.mem(r(reg), r(base), at);
    }

    fn reverse(&mut self, d: u8, a: u8) {
        // mov d, a; bswap d
        if d != a {
            self.mov(d, a);
        }
        let d = r(d);
        self.put(&[0x48 | d >> 3, 0x0F, 0xC8 | (d & 7)]);
    }

    fn store_sized(&mut self, base: u8, at: u32, reg: u8, size: u8) {
        match size {
            1 => self.store_byte_at(base, at, reg),
            // mov word [base + at], reg16 (the size's byte first, then the register's)
            2 => {
                self.code.push(0x66);
                self.rex(false, r(reg), r(base));
                self.code.push(0x89);
                self.mem(r(reg), r(base), at);
            }
            // mov dword [base + at], reg32
            _ => {
                self.rex(false, r(reg), r(base));
                self.code.push(0x89);
                self.mem(r(reg), r(base), at);
            }
        }
    }

    fn store_byte_at(&mut self, base: u8, at: u32, reg: u8) {
        // mov byte [base + at], reg's low byte (the byte before makes it the low byte of
        // whichever register, sil and r8b to r15b alike)
        self.rex(false, r(reg), r(base));
        self.code.push(0x88);
        self.mem(r(reg), r(base), at);
    }

    fn load_n(&mut self, f: u8, slot: u32) {
        self.put(&[0xF2, 0x0F, 0x10]);
        self.mem(f, RDI, slot * 16 + 8);
    }

    fn store_n(&mut self, slot: u32, f: u8) {
        self.put(&[0xF2, 0x0F, 0x11]);
        self.mem(f, RDI, slot * 16 + 8);
    }

    fn number_n(&mut self, f: u8, bits: u64) {
        // mov r8, bits; movq xmm, r8
        self.put(&[0x49, 0xB8]);
        self.put(&bits.to_le_bytes());
        self.put(&[0x66, 0x49, 0x0F, 0x6E]);
        self.regs(f, R8);
    }

    fn sum_n(&mut self, s: Sum, a: u8, b: u8) {
        let op = match s {
            Sum::Add => 0x58,
            Sum::Sub => 0x5C,
            Sum::Mul => 0x59,
            Sum::Div => 0x5E,
        };
        self.put(&[0xF2, 0x0F, op]);
        self.regs(a, b);
    }

    fn single_n(&mut self, f: u8) {
        // cvtsd2ss f, f; cvtss2sd f, f
        self.put(&[0xF2, 0x0F, 0x5A]);
        self.regs(f, f);
        self.put(&[0xF3, 0x0F, 0x5A]);
        self.regs(f, f);
    }

    fn sign_n(&mut self, f: u8, turned: bool) {
        // pcmpeqd xmm2, xmm2 (every bit 1); then, to turn the sign over, psllq xmm2, 63 (only
        // the sign's bit left) and xorpd f, xmm2; or, to take it off, psrlq xmm2, 1 (every
        // bit but the sign's) and andpd f, xmm2
        self.put(&[0x66, 0x0F, 0x76, 0xD2]);
        if turned {
            self.put(&[0x66, 0x0F, 0x73, 0xF2, 0x3F]);
            self.put(&[0x66, 0x0F, 0x57, 0xC2 | (f & 7) << 3]);
        } else {
            self.put(&[0x66, 0x0F, 0x73, 0xD2, 0x01]);
            self.put(&[0x66, 0x0F, 0x54, 0xC2 | (f & 7) << 3]);
        }
    }

    fn maths_n(&mut self, which: u8) {
        // As `help_keeping` keeps things: push rdi; push r9; push r10; push r11; sub rsp, 8;
        // mov edi, which; call [r9 + maths] (the numbers are in xmm0 and xmm1, where a
        // function takes them, and its answer comes back in xmm0); add rsp, 8; pop r11;
        // pop r10; pop r9; pop rdi
        self.put(&[0x57, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53, 0x48, 0x83, 0xEC, 0x08]);
        self.put(&[0xBF]);
        self.put(&(which as u32).to_le_bytes());
        self.put(&[0x41, 0xFF, 0x51, super::native::CTX_MATHS as u8]);
        self.put(&[0x48, 0x83, 0xC4, 0x08, 0x41, 0x5B, 0x41, 0x5A, 0x41, 0x59, 0x5F]);
    }

    fn straight(&mut self) {
        // As `help_keeping` keeps things: push rdi; push r9; push r10; push r11; sub rsp, 8;
        // then what a function takes, where it takes it: mov rdi, rax; mov rsi, rcx (rdx is
        // the third already); mov rcx, r9 (the Ctx's address); call [r9 + straight]; add
        // rsp, 8; pop r11; pop r10; pop r9; pop rdi. Its answer is in rax, the first
        // working register.
        self.put(&[0x57, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53, 0x48, 0x83, 0xEC, 0x08]);
        self.put(&[0x48, 0x89, 0xC7]);
        self.put(&[0x48, 0x89, 0xCE]);
        self.put(&[0x4C, 0x89, 0xC9]);
        self.put(&[0x41, 0xFF, 0x51, super::native::CTX_STRAIGHT as u8]);
        self.put(&[0x48, 0x83, 0xC4, 0x08, 0x41, 0x5B, 0x41, 0x5A, 0x41, 0x59, 0x5F]);
    }

    fn if_cmp_n(&mut self, c: Cond, a: u8, b: u8, so: bool, to: Label) {
        // ("Not a number" leaves the flags a comparison "below or the same" leaves, with
        // one more set; so "more" is asked for, turned round for "less".)
        match c {
            // (No sign is for whole numbers only: never asked of numbers.)
            Cond::Gt | Cond::Ge | Cond::Lt | Cond::Le | Cond::Lo | Cond::Hs => {
                let c = match c {
                    Cond::Lo => Cond::Lt,
                    Cond::Hs => Cond::Ge,
                    c => c,
                };
                if matches!(c, Cond::Gt | Cond::Ge) {
                    self.ucomisd(a, b);
                } else {
                    self.ucomisd(b, a);
                }
                let strict = matches!(c, Cond::Gt | Cond::Lt);
                let op = match (strict, so) {
                    (true, true) => 0x87,
                    (true, false) => 0x86,
                    (false, true) => 0x83,
                    (false, false) => 0x82,
                };
                self.far(&[0x0F, op], to);
            }
            Cond::Eq | Cond::Ne => {
                self.ucomisd(a, b);
                if (c == Cond::Eq) == so {
                    // The same, and both numbers: jp past; je to.
                    let past = self.label();
                    self.far(&[0x0F, 0x8A], past);
                    self.far(&[0x0F, 0x84], to);
                    self.bind(past);
                } else {
                    // Different, or one isn't a number: jp to; jne to.
                    self.far(&[0x0F, 0x8A], to);
                    self.far(&[0x0F, 0x85], to);
                }
            }
        }
    }

    fn if_zero_n(&mut self, f: u8, to: Label) {
        // xorpd xmm2, xmm2; ucomisd f, xmm2; jp past; je to
        self.put(&[0x66, 0x0F, 0x57, 0xD2]);
        self.ucomisd(f, 2);
        let past = self.label();
        self.far(&[0x0F, 0x8A], past);
        self.far(&[0x0F, 0x84], to);
        self.bind(past);
    }

    fn ctx_load(&mut self, reg: u8, at: u32) {
        // mov reg, [r9 + at]
        self.rex(true, r(reg), R9);
        self.code.push(0x8B);
        self.mem(r(reg), R9, at);
    }

    fn ctx_store(&mut self, at: u32, reg: u8) {
        self.rex(true, r(reg), R9);
        self.code.push(0x89);
        self.mem(r(reg), R9, at);
    }

    fn frame_plus(&mut self, reg: u8, bytes: u32) {
        // lea reg, [rdi + bytes]
        self.rex(true, r(reg), RDI);
        self.code.push(0x8D);
        self.mem(r(reg), RDI, bytes);
    }

    fn set_frame(&mut self, reg: u8) {
        // mov rdi, reg
        self.rex(true, r(reg), RDI);
        self.code.push(0x89);
        self.regs(r(reg), RDI);
    }

    fn address(&mut self, reg: u8, of: Label) {
        // lea reg, [rip + how far]
        self.rex(true, r(reg), 0);
        self.far(&[0x8D, 0x05 | (r(reg) & 7) << 3], of);
    }

    fn jump_to(&mut self, reg: u8) {
        // jmp reg
        self.put(&[0xFF, 0xE0 | r(reg)]);
    }

    fn store_kind_at(&mut self, base: u8, at: u32, kind: u8) {
        // mov byte [base + at], kind
        self.code.push(0xC6);
        self.mem(0, r(base), at);
        self.code.push(kind);
    }

    fn load_byte_at(&mut self, reg: u8, base: u8, at: u32) {
        // movzx reg32, byte [base + at] (with the byte before for registers past the eighth)
        if r(reg) >= 8 || r(base) >= 8 {
            self.rex(false, r(reg), r(base));
        }
        self.put(&[0x0F, 0xB6]);
        self.mem(r(reg), r(base), at);
    }

    fn sound(&self) -> bool {
        !self.unbound
    }
}
