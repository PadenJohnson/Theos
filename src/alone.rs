//! Theos's own parts that stand alone (docs/language.md, "Parts that stand alone"): written in
//! Bravo, made into machine code that asks nobody anything, and gone into from here. The
//! kernel's memory is one (`src/parts/heap.bravo`, by `bigheap.rs`).
//!
//! Such a part is carried as its machine code, among the kernel's own, and a few numbers
//! `bravoc` writes with it when Theos is built (`src/bravo/alone.rs`): where each function
//! begins, and which of its places the answer is in when it gives back. Going into one is
//! writing what it's handed into its first places, and going where it begins; coming back is
//! reading a place. There's no heap under it, so the room for its places is set aside by whoever
//! has it (`Room`), and whoever goes into it holds a lock that keeps the others out.

use crate::bravo::native::{Ctx, Enter};

/// A function of such a part, as `bravoc` writes it: its name, where its machine code is gone
/// into, how many whole numbers it's handed, whether it answers with a truth, and for each
/// instruction that gives back, the place the answer's in there (`u32::MAX`: it gives nothing).
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub name: &'static str,
    pub at: usize,
    pub params: u32,
    pub truth: bool,
    pub gives: &'static [(u32, u32)],
}

/// Room for a part's places (as many as its functions take inside one another at the most),
/// for a note of each call it's in, and for what machine code goes by.
pub struct Room<const PLACES: usize, const CALLS: usize> {
    /// (A place is sixteen bytes: what kind of value it holds, and the value.)
    places: [[u64; 2]; PLACES],
    calls: [[u64; 4]; CALLS],
    ctx: Ctx,
}

// SAFETY: what it points at is set each time it's used, by whoever has it then.
unsafe impl<const PLACES: usize, const CALLS: usize> Send for Room<PLACES, CALLS> {}

impl<const PLACES: usize, const CALLS: usize> Room<PLACES, CALLS> {
    pub const fn new() -> Self {
        Room { places: [[0; 2]; PLACES], calls: [[0; 4]; CALLS], ctx: Ctx::alone() }
    }

    /// One of the part's functions asked: what it gives back (a truth is 0 or 1; and 0:
    /// nothing). `code`: where the
    /// part's machine code is; `whole`: how a place says it holds a whole number.
    ///
    /// If it ends any other way than by giving back, what it was holding can't be trusted any
    /// more, and the kernel stops here.
    ///
    /// # Safety
    /// `code` must be the machine code `way` and the two numbers `PLACES` and `CALLS` were
    /// written with, made for this processor; and what it does with what it's handed (the
    /// addresses, above all) has to be right: nothing looks after it.
    #[inline]
    pub unsafe fn ask<const N: usize>(&mut self, code: usize, whole: u64, way: &Way, given: [i64; N]) -> i64 {
        debug_assert!(way.params as usize == N);
        for (place, v) in self.places.iter_mut().zip(given) {
            *place = [whole, v as u64];
        }
        self.ctx.begin(CALLS as u64, self.calls.as_mut_ptr() as *mut _, self.places.as_mut_ptr_range().end as *mut _);
        // SAFETY: as the caller says; the places and the calls are as many as it was made for.
        let back = unsafe {
            let enter: Enter = core::mem::transmute::<usize, Enter>(code);
            enter(self.places.as_mut_ptr() as *mut _, code + way.at, &mut self.ctx)
        };
        match way.gives.iter().find(|(pc, _)| *pc as u64 == back) {
            Some(&(_, u32::MAX)) if self.ctx.made == 0 => 0,
            // (A truth is the byte after the one that says it's one.)
            Some(&(_, place)) if self.ctx.made == 0 && way.truth => (self.places[place as usize][0] >> 8 & 1) as i64,
            Some(&(_, place)) if self.ctx.made == 0 => self.places[place as usize][1] as i64,
            _ => panic!("`{}`, a part of Theos that stands alone, stopped at instruction {} ({} calls in)", way.name, back, self.ctx.made),
        }
    }
}
