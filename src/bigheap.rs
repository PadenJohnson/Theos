//! The heap's big blocks, handed out by a part of Theos written in Bravo (`src/parts/heap.bravo`:
//! a two-level segregated fit allocator, the same few steps however broken up the memory is):
//! here it's gone into, for what `memory.rs` asks. Until January 2027 it was Rust, `tlsf.rs`,
//! which is what `bravotest heap` holds it to now: the same address for every request.
//!
//! It's a part that stands alone (`alone.rs`), since everything else stands on it: no
//! interpreter and no heap, only its own machine code, and the room set aside here for its
//! places and its words. Each `Big` is behind a lock, so one goes into it at a time.

use crate::alone::{Room, Way};

/// The part as whoever carries it has it: where its machine code is, how a place says it holds
/// a whole number, and its functions.
pub struct Functions {
    pub code: *const u8,
    pub whole: u64,
    pub words_long: Way,
    pub region: Way,
    pub take: Way,
    pub give: Way,
    pub stretch: Way,
    pub next_free: Way,
}

// SAFETY: what it points at is machine code, which is never written.
unsafe impl Sync for Functions {}

/// How many words of eight bytes the heap keeps of its own (`words_long` in the part).
pub const WORDS: usize = 1290;

/// One heap: its own words, and room for the part's places while it's asked something
/// (`PLACES` and `CALLS`: as many as it was made for).
pub struct Big<const PLACES: usize, const CALLS: usize> {
    words: [u64; WORDS],
    room: Room<PLACES, CALLS>,
    with: &'static Functions,
}

impl<const PLACES: usize, const CALLS: usize> Big<PLACES, CALLS> {
    pub const fn new(with: &'static Functions) -> Self {
        Big { words: [0; WORDS], room: Room::new(), with }
    }

    #[inline]
    fn ask<const N: usize>(&mut self, way: &'static Way, given: [i64; N]) -> i64 {
        // SAFETY: `with` is the part's own, and what's handed over is what the functions below
        // were promised.
        unsafe { self.room.ask(self.with.code as usize, self.with.whole, way, given) }
    }

    #[inline]
    fn heap(&mut self) -> i64 {
        self.words.as_mut_ptr() as i64
    }

    /// Hand it the region `base .. base + size` (lined up inside to 16 bytes). Can be given
    /// more than one region.
    ///
    /// # Safety
    /// The region must be memory no one else uses, for as long as this is used.
    pub unsafe fn add_region(&mut self, base: *mut u8, size: usize) {
        assert!(self.ask(&self.with.words_long, []) as usize <= size_of_val(&self.words), "the heap's words have outgrown their place");
        let heap = self.heap();
        self.ask(&self.with.region, [heap, base as i64, size as i64]);
    }

    /// `size` bytes lined up to `align` (a power of two), or null if there's no room.
    #[inline]
    pub fn alloc(&mut self, size: usize, align: usize) -> *mut u8 {
        let heap = self.heap();
        self.ask(&self.with.take, [heap, size as i64, align as i64]) as *mut u8
    }

    /// Give back what `alloc` handed out.
    ///
    /// # Safety
    /// `p` must be from this one's `alloc` (or `realloc`) and not given back already.
    #[inline]
    pub unsafe fn dealloc(&mut self, p: *mut u8) {
        let heap = self.heap();
        self.ask(&self.with.give, [heap, p as i64]);
    }

    /// Make what `p` holds `size` bytes: in place where it can (smaller, or the next block is
    /// free and big enough: a growing list needn't be copied), else moved (`copy` bytes of
    /// it). Null if there's no room (`p` then stays as it was).
    ///
    /// # Safety
    /// As `dealloc`; `align` as it was allocated.
    pub unsafe fn realloc(&mut self, p: *mut u8, copy: usize, size: usize, align: usize) -> *mut u8 {
        let heap = self.heap();
        if self.ask(&self.with.stretch, [heap, p as i64, size as i64]) != 0 {
            return p;
        }
        let q = self.alloc(size, align);
        if !q.is_null() {
            // SAFETY: two blocks of its own, apart from each other, each with room for it.
            unsafe {
                core::ptr::copy_nonoverlapping(p, q, copy.min(size));
                self.dealloc(p);
            }
        }
        q
    }

    /// Every free block's room that holds nothing: (address, bytes). (Its first 16 bytes are
    /// the free list's links, which are left out; the block's header is before it.) For
    /// hibernation, which doesn't save what's in memory nobody is using.
    #[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))] // (hibernation: PCs only so far)
    pub fn for_each_free(&mut self, mut f: impl FnMut(usize, usize)) {
        let heap = self.heap();
        let mut block = 0;
        loop {
            block = self.ask(&self.with.next_free, [heap, block]);
            if block == 0 {
                break;
            }
            // SAFETY: the part's lists hold its own free blocks, whose second word is their room.
            let room = unsafe { *(block as *const usize).add(1) } & !15;
            if room > 16 {
                f(block as usize + 32, room - 16);
            }
        }
    }

    /// The heap's own words, for whoever holds it to another (`bravotest heap`).
    #[allow(dead_code)]
    pub fn words(&self) -> &[u64; WORDS] {
        &self.words
    }
}
