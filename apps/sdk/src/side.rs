//! Long work done a little at a time: a stack of its own for it, which the app steps onto
//! and off again.
//!
//! An app is called for one thing at a time (a key, a click, a frame) and has to give each
//! back soon, or Theos takes it for stuck. Work that can't be cut into pieces by hand (running
//! somebody's program, say) is given a `Side`: it runs on its own stack until it calls
//! `pause()`, which puts the app back where it called `resume()`; the next `resume()` carries
//! the work on from that `pause()`.
//!
//! Stepping across is a dozen instructions: the registers a function must keep are put on
//! the stack being left, the stack pointer is changed, and the same registers are taken off
//! the stack arrived at.

use alloc::alloc::{alloc, dealloc, Layout};
use alloc::boxed::Box;

/// What a stack is filled with before it's used, to see afterwards how far down work got.
const UNUSED: u64 = 0x5AC3_5AC3_5AC3_5AC3;
/// Words at a stack's very bottom that must stay as they were: work that reached them has
/// run over, and would be writing on whatever lies below next.
const FLOOR: usize = 64;

pub struct Side {
    /// Its stack: this many words, the work's calls going down from the top.
    stack: *mut u64,
    words: usize,
    /// All of the stack was filled before use, so `deepest` can tell how much was used.
    measured: bool,
    /// Where the work stopped, and where the app was when it stepped across.
    sp: usize,
    back: usize,
    work: Option<Box<dyn FnOnce()>>,
    done: bool,
}

/// The side whose work is running now (work can itself step onto another).
static mut NOW: *mut Side = core::ptr::null_mut();

impl Side {
    /// Work to be done on a stack of `stack_bytes`. Nothing of it happens until `resume`.
    pub fn new(stack_bytes: usize, work: Box<dyn FnOnce()>) -> Box<Side> {
        Side::make(stack_bytes, work, false)
    }

    /// The same, with the whole stack filled first so that `deepest` can say afterwards how
    /// much of it the work used (for trying out how big a stack some work needs).
    pub fn measured(stack_bytes: usize, work: Box<dyn FnOnce()>) -> Box<Side> {
        Side::make(stack_bytes, work, true)
    }

    fn make(stack_bytes: usize, work: Box<dyn FnOnce()>, measured: bool) -> Box<Side> {
        let words = (stack_bytes / 8).max(2 * FLOOR + 512) & !1;
        let stack = unsafe { alloc(Layout::from_size_align(words * 8, 16).unwrap()) } as *mut u64;
        if stack.is_null() {
            crate::exit("no memory for a side stack");
        }
        unsafe {
            for k in 0..if measured { words } else { FLOOR } {
                stack.add(k).write(UNUSED);
            }
        }
        let sp = unsafe { first(stack as usize + words * 8) };
        Box::new(Side { stack, words, measured, sp, back: 0, work: Some(work), done: false })
    }

    fn floor(&self) -> &[u64] {
        unsafe { core::slice::from_raw_parts(self.stack, FLOOR) }
    }

    /// Carry the work on until it pauses or ends. True: there's more of it to do.
    pub fn resume(&mut self) -> bool {
        if self.done {
            return false;
        }
        let me: *mut Side = self;
        unsafe {
            let before = NOW;
            NOW = me;
            theos_side_switch(&raw mut (*me).back, (*me).sp);
            NOW = before;
        }
        if self.floor().iter().any(|w| *w != UNUSED) {
            crate::exit("work on a side stack ran over its stack");
        }
        !self.done
    }

    pub fn done(&self) -> bool {
        self.done
    }

    /// The most of its stack the work has used so far, in bytes (0 unless it was made with
    /// `measured`).
    pub fn deepest(&self) -> usize {
        if !self.measured {
            return 0;
        }
        let all = unsafe { core::slice::from_raw_parts(self.stack, self.words) };
        (self.words - all.iter().take_while(|w| **w == UNUSED).count()) * 8
    }

    pub fn stack_bytes(&self) -> usize {
        self.words * 8
    }
}

impl Drop for Side {
    fn drop(&mut self) {
        unsafe { dealloc(self.stack as *mut u8, Layout::from_size_align(self.words * 8, 16).unwrap()) };
    }
}

/// Called by the work itself: the app carries on from its `resume()`, and the work from here
/// when it's next resumed. (Outside any work it does nothing.)
pub fn pause() {
    unsafe {
        let side = NOW;
        if !side.is_null() {
            theos_side_switch(&raw mut (*side).sp, (*side).back);
        }
    }
}

/// Where a new stack's work starts: the first step across "returns" here.
extern "C" fn begin() -> ! {
    unsafe {
        let side = NOW;
        if let Some(work) = (*side).work.take() {
            work();
        }
        (*side).done = true;
        theos_side_switch(&raw mut (*side).sp, (*side).back);
    }
    // (A side that's done is never stepped onto again.)
    loop {
        core::hint::spin_loop();
    }
}

unsafe extern "C" {
    /// Keep where this stack is in `*from`, and carry on at `to`.
    fn theos_side_switch(from: *mut usize, to: usize);
}

// The PC: rbx, rbp and r12 to r15 are a function's to keep.
#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    ".global theos_side_switch",
    "theos_side_switch:",
    "push rbp",
    "push rbx",
    "push r12",
    "push r13",
    "push r14",
    "push r15",
    "mov [rdi], rsp",
    "mov rsp, rsi",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rbx",
    "pop rbp",
    "ret",
);

/// A new stack as a step across expects to find one: six registers, then where to go.
#[cfg(target_arch = "x86_64")]
unsafe fn first(top: usize) -> usize {
    let sp = top - 64;
    let frame = sp as *mut u64;
    unsafe {
        for k in 0..6 {
            frame.add(k).write(0);
        }
        frame.add(6).write(begin as *const () as usize as u64);
        // (So the stack is lined up at `begin` as it is after any call.)
        frame.add(7).write(0);
    }
    sp
}

// ARM: x19 to x30 and the low halves of v8 to v15.
#[cfg(target_arch = "aarch64")]
core::arch::global_asm!(
    ".global theos_side_switch",
    "theos_side_switch:",
    "sub sp, sp, #160",
    "stp x19, x20, [sp, #0]",
    "stp x21, x22, [sp, #16]",
    "stp x23, x24, [sp, #32]",
    "stp x25, x26, [sp, #48]",
    "stp x27, x28, [sp, #64]",
    "stp x29, x30, [sp, #80]",
    "stp d8, d9, [sp, #96]",
    "stp d10, d11, [sp, #112]",
    "stp d12, d13, [sp, #128]",
    "stp d14, d15, [sp, #144]",
    "mov x9, sp",
    "str x9, [x0]",
    "mov sp, x1",
    "ldp x19, x20, [sp, #0]",
    "ldp x21, x22, [sp, #16]",
    "ldp x23, x24, [sp, #32]",
    "ldp x25, x26, [sp, #48]",
    "ldp x27, x28, [sp, #64]",
    "ldp x29, x30, [sp, #80]",
    "ldp d8, d9, [sp, #96]",
    "ldp d10, d11, [sp, #112]",
    "ldp d12, d13, [sp, #128]",
    "ldp d14, d15, [sp, #144]",
    "add sp, sp, #160",
    "ret",
);

#[cfg(target_arch = "aarch64")]
unsafe fn first(top: usize) -> usize {
    let sp = top - 160;
    let frame = sp as *mut u64;
    unsafe {
        for k in 0..20 {
            frame.add(k).write(0);
        }
        // (x30: where `ret` goes.)
        frame.add(11).write(begin as *const () as usize as u64);
    }
    sp
}
