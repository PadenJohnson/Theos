//! A value that several hold at once, and how many do: what `Rc` is, with one thing more.
//!
//! A program's lists, tables, records and texts are shared behind the scenes until one of
//! the sharers changes its own (`run.rs`), so each has a count of how many hold it. While
//! one core works on a program that count is a plain number, the cheapest there is. When
//! work is shared out over the cores, the others are shown values this one made; from then
//! on two cores may both be counting, and the count has to be kept in the way that's safe
//! for that, which costs more. So a count starts plain, and is marked (`show`) the moment
//! before anything else can see its value; a marked count is kept the safe way for as long
//! as it's shared. That is the whole of what's here: programs that never share work out
//! pay nothing for those that do.
//!
//! The rule the interpreter keeps (`cores.rs` is the only place values cross): **whatever
//! another core can reach has been marked, with everything inside it, by the core that made
//! it, before the other core starts.** A value that's changed in place is its holder's
//! alone (that's checked first, as it always was), and is unmarked again by the change, so
//! that showing it once more marks what was newly put inside it.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::marker::PhantomData;
use core::ptr::NonNull;
use core::sync::atomic::{fence, AtomicBool, AtomicUsize, Ordering};

/// The count's top bit: other cores may see this value.
const SEEN: usize = 1 << (usize::BITS - 1);

/// (The count first, then the value: machine code made from a program looks at both.)
#[repr(C)]
struct Inner<T> {
    count: AtomicUsize,
    value: T,
}

/// A value and the count of how many hold it.
pub struct Counted<T> {
    at: NonNull<Inner<T>>,
    _owns: PhantomData<Inner<T>>,
}

// SAFETY: a `Counted` is handed to another core, or looked at from one, only after `show`
// has marked it (the rule above), and a marked count is only ever changed by the atomic
// operations below; the value itself is then only read, or freed by whoever brings the
// count to nothing. So it's as `Arc` is from then on.
unsafe impl<T: Send + Sync> Send for Counted<T> {}
unsafe impl<T: Send + Sync> Sync for Counted<T> {}

/// How much memory a value and its count take.
pub const fn counted_size<T>() -> usize {
    core::mem::size_of::<Inner<T>>()
}

impl<T> Counted<T> {
    pub fn new(value: T) -> Counted<T> {
        let inner = Box::new(Inner { count: AtomicUsize::new(1), value });
        Counted { at: NonNull::from(Box::leak(inner)), _owns: PhantomData }
    }

    #[inline]
    fn inner(&self) -> &Inner<T> {
        // SAFETY: the place is kept until the last holder lets go (`drop`), and this is a
        // holder.
        unsafe { self.at.as_ref() }
    }

    /// Is this the only holder?
    #[inline]
    pub fn alone(this: &Counted<T>) -> bool {
        this.inner().count.load(Ordering::Acquire) & !SEEN == 1
    }

    /// Where the count is kept in memory (the value comes straight after it).
    pub fn address(this: &Counted<T>) -> usize {
        this.at.as_ptr() as usize
    }

    /// Are these the same value in the same place?
    #[inline]
    pub fn ptr_eq(a: &Counted<T>, b: &Counted<T>) -> bool {
        a.at == b.at
    }

    /// Marked as something other cores may see: true if it wasn't before (then whatever it
    /// holds wants marking too).
    #[inline]
    pub fn show(this: &Counted<T>) -> bool {
        let count = &this.inner().count;
        let now = count.load(Ordering::Relaxed);
        if now & SEEN != 0 {
            return false;
        }
        // (Still this core's alone: nothing else can be counting.)
        count.store(now | SEEN, Ordering::Release);
        true
    }

    /// The value itself, if this is its only holder (which then holds it no more).
    pub fn into_inner(this: Counted<T>) -> Option<T> {
        if !Counted::alone(&this) {
            return None;
        }
        // SAFETY: the only holder, so nothing else can reach the place; `forget` keeps
        // `drop` from freeing it a second time.
        let inner = unsafe { Box::from_raw(this.at.as_ptr()) };
        core::mem::forget(this);
        Some(inner.value)
    }
}

impl<T: Clone> Counted<T> {
    /// The value, to change: this holder's own copy first, if others hold it too.
    #[inline]
    pub fn make_mut(this: &mut Counted<T>) -> &mut T {
        if !Counted::alone(this) {
            *this = Counted::new((**this).clone());
        } else if this.inner().count.load(Ordering::Relaxed) & SEEN != 0 {
            // (Its holder's alone again, and about to hold things that weren't shown:
            // unmarked, so that showing it again goes into them.)
            this.inner().count.store(1, Ordering::Relaxed);
        }
        // SAFETY: the only holder (checked, or just made), so nothing else reads the value
        // while it's changed through this, which borrows `this` for as long.
        unsafe { &mut (*this.at.as_ptr()).value }
    }
}

impl<T> Clone for Counted<T> {
    #[inline]
    fn clone(&self) -> Counted<T> {
        let count = &self.inner().count;
        let now = count.load(Ordering::Relaxed);
        if now & SEEN == 0 {
            // (Only this core counts: a plain sum.)
            count.store(now + 1, Ordering::Relaxed);
        } else {
            count.fetch_add(1, Ordering::Relaxed);
        }
        Counted { at: self.at, _owns: PhantomData }
    }
}

impl<T> Counted<T> {
    /// The last holder lets go, or one of several cores' holders does: off the quick path.
    #[cold]
    #[inline(never)]
    fn let_go(&mut self, now: usize) {
        let last = if now & SEEN != 0 {
            let last = self.inner().count.fetch_sub(1, Ordering::Release) & !SEEN == 1;
            if last {
                fence(Ordering::Acquire);
            }
            last
        } else {
            true
        };
        if last {
            // SAFETY: the count has come to nothing, so this was the last holder, and the
            // place was made by `Box` in `new`.
            drop(unsafe { Box::from_raw(self.at.as_ptr()) });
        }
    }
}

impl<T> Drop for Counted<T> {
    #[inline]
    fn drop(&mut self) {
        let count = &self.inner().count;
        let now = count.load(Ordering::Relaxed);
        // (Plainly counted, and others hold it still: one fewer. The top bit set, or the
        // last holder: `let_go`.)
        if now.wrapping_sub(2) < SEEN - 2 {
            count.store(now - 1, Ordering::Relaxed);
        } else {
            self.let_go(now);
        }
    }
}

impl<T> core::ops::Deref for Counted<T> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        &self.inner().value
    }
}

impl<T: core::fmt::Debug> core::fmt::Debug for Counted<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        (**self).fmt(f)
    }
}

impl<T: PartialEq> PartialEq for Counted<T> {
    #[inline]
    fn eq(&self, other: &Counted<T>) -> bool {
        Counted::ptr_eq(self, other) || **self == **other
    }
}

impl<T: Eq> Eq for Counted<T> {}

impl<T: PartialOrd> PartialOrd for Counted<T> {
    #[inline]
    fn partial_cmp(&self, other: &Counted<T>) -> Option<core::cmp::Ordering> {
        (**self).partial_cmp(&**other)
    }
}

impl<T: Ord> Ord for Counted<T> {
    #[inline]
    fn cmp(&self, other: &Counted<T>) -> core::cmp::Ordering {
        (**self).cmp(&**other)
    }
}

impl<T: core::fmt::Display> core::fmt::Display for Counted<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        (**self).fmt(f)
    }
}

/// Something a `Row` can be a row of. It may be, itself, only another row of the same (a
/// record inside a record): then letting go of it is letting go of that row, which
/// `Row` does without going as deep as they do.
pub trait Holds: Sized {
    /// The row this is, if that's all it is; else itself.
    fn row(self) -> Result<Row<Self>, Self>;
}

/// What a row begins with in memory: the count of how many hold it, and how many things
/// there are, which come straight after (`ROW_ITEMS` bytes from the beginning). (Machine
/// code made from a program looks at all of it.)
#[repr(C)]
struct Head {
    count: AtomicUsize,
    len: usize,
}

/// Where a row's length and its things are, from where its count is.
pub const ROW_LEN: usize = 8;
pub const ROW_ITEMS: usize = 16;
const _: () = assert!(core::mem::size_of::<Head>() == ROW_ITEMS || core::mem::size_of::<usize>() != 8);

/// Several things that are never more or fewer (a record's fields, what a case holds) and
/// the count of how many hold them, in one piece of memory. What `Counted` is for a list
/// that grows, with one piece to ask for and give back where that has two, and one step to
/// a thing in it where that has two. Counted, marked and changed by the same rules.
pub struct Row<T: Holds> {
    at: NonNull<Head>,
    _owns: PhantomData<T>,
}

// SAFETY: as for `Counted`, by the same rule: another core only sees a row that's been
// marked, whose count is then kept by the atomic operations below, and only reads it.
unsafe impl<T: Holds + Send + Sync> Send for Row<T> {}
unsafe impl<T: Holds + Send + Sync> Sync for Row<T> {}

/// The memory a row of so many takes.
fn row_layout<T>(len: usize) -> core::alloc::Layout {
    const { assert!(core::mem::align_of::<T>() <= ROW_ITEMS && core::mem::align_of::<T>() >= core::mem::align_of::<Head>()) };
    // (More things than there's memory for can't be asked for: nobody has them to put in.)
    core::mem::size_of::<T>().checked_mul(len).and_then(|n| core::alloc::Layout::from_size_align(core::mem::size_of::<Head>().max(ROW_ITEMS) + n, core::mem::align_of::<T>()).ok()).expect("a row too long for memory")
}

/// Where a row's things begin.
///
/// # Safety
/// `at` is a row's memory (`row_layout`).
unsafe fn row_items<T>(at: NonNull<Head>) -> *mut T {
    // SAFETY: the things begin so far into it.
    unsafe { at.as_ptr().cast::<u8>().add(ROW_ITEMS).cast::<T>() }
}

/// A row being filled: if what's to go in it fails part way, what's there is let go of.
struct Filling<T> {
    at: NonNull<Head>,
    len: usize,
    done: usize,
    _owns: PhantomData<T>,
}

impl<T> Drop for Filling<T> {
    fn drop(&mut self) {
        for k in 0..self.done {
            // SAFETY: the first `done` have been written, and nothing else has them.
            unsafe { core::ptr::drop_in_place(row_items::<T>(self.at).add(k)) };
        }
        // SAFETY: made with this layout by `try_of`, and nobody else's.
        unsafe { alloc::alloc::dealloc(self.at.as_ptr().cast(), row_layout::<T>(self.len)) };
    }
}

impl<T: Holds> Row<T> {
    /// A row of `len` things, each worked out in turn into its place: the first that can't
    /// be is what comes back, with those before it let go of.
    pub fn try_of<E>(len: usize, mut thing: impl FnMut(usize) -> Result<T, E>) -> Result<Row<T>, E> {
        let layout = row_layout::<T>(len);
        // SAFETY: the layout isn't nought bytes long (it has the head in it).
        let Some(at) = NonNull::new(unsafe { alloc::alloc::alloc(layout) }.cast::<Head>()) else { alloc::alloc::handle_alloc_error(layout) };
        // SAFETY: just asked for, and long enough.
        unsafe { at.as_ptr().write(Head { count: AtomicUsize::new(1), len }) };
        let mut filling = Filling::<T> { at, len, done: 0, _owns: PhantomData };
        for k in 0..len {
            let v = thing(k)?;
            // SAFETY: the `k`th of `len`, not written before.
            unsafe { row_items::<T>(at).add(k).write(v) };
            filling.done = k + 1;
        }
        core::mem::forget(filling);
        Ok(Row { at, _owns: PhantomData })
    }

    /// The same of things that can always be worked out.
    #[inline]
    pub fn of(len: usize, mut thing: impl FnMut(usize) -> T) -> Row<T> {
        match Row::try_of(len, |k| Ok::<T, core::convert::Infallible>(thing(k))) {
            Ok(row) => row,
            Err(never) => match never {},
        }
    }

    #[inline]
    fn head(&self) -> &Head {
        // SAFETY: the memory is kept until the last holder lets go, and this is a holder.
        unsafe { self.at.as_ref() }
    }

    /// Is this the only holder?
    #[inline]
    pub fn alone(this: &Row<T>) -> bool {
        this.head().count.load(Ordering::Acquire) & !SEEN == 1
    }

    /// Where the count is kept in memory (the length, and then the things, come after it).
    pub fn address(this: &Row<T>) -> usize {
        this.at.as_ptr() as usize
    }

    /// Are these the same row in the same place?
    #[inline]
    pub fn ptr_eq(a: &Row<T>, b: &Row<T>) -> bool {
        a.at == b.at
    }

    /// Marked as something other cores may see (`Counted::show`).
    #[inline]
    pub fn show(this: &Row<T>) -> bool {
        let count = &this.head().count;
        let now = count.load(Ordering::Relaxed);
        if now & SEEN != 0 {
            return false;
        }
        count.store(now | SEEN, Ordering::Release);
        true
    }

    /// One holder fewer: the memory, if this was the last (then whoever has it lets go of
    /// what's in it, and gives it back).
    #[inline]
    fn released(this: Row<T>) -> Option<NonNull<Head>> {
        let at = this.at;
        let count = &this.head().count;
        let now = count.load(Ordering::Relaxed);
        let last = if now & SEEN != 0 {
            let last = count.fetch_sub(1, Ordering::Release) & !SEEN == 1;
            if last {
                fence(Ordering::Acquire);
            }
            last
        } else {
            // (Only this core counts: a plain sum.)
            count.store(now - 1, Ordering::Relaxed);
            now == 1
        };
        core::mem::forget(this);
        last.then_some(at)
    }

    /// What's in it, put at the end of a pile, if this was its last holder; else only let
    /// go of.
    pub fn onto(this: Row<T>, pile: &mut Vec<T>) {
        if let Some(at) = Row::released(this) {
            // SAFETY: the last holder's: its things are moved out, once, and the memory
            // given back as it was asked for.
            unsafe {
                let len = at.as_ref().len;
                pile.reserve(len);
                core::ptr::copy_nonoverlapping(row_items::<T>(at), pile.as_mut_ptr().add(pile.len()), len);
                pile.set_len(pile.len() + len);
                alloc::alloc::dealloc(at.as_ptr().cast(), row_layout::<T>(len));
            }
        }
    }

    /// The last holder has let go: everything in it is let go of, and the memory given
    /// back. A row can hold rows as deeply as a program likes, and this mustn't go as deep
    /// as they do: a row found to be let go of too waits its turn, on a pile that's
    /// threaded through the rows themselves (nothing is asked for to let go of something).
    #[cold]
    #[inline(never)]
    fn last(at: NonNull<Head>) {
        // (While it waits, a row's count is the address of the next that does, or nought,
        // and the top half of its length how many of its things have been let go of.)
        const DONE: usize = 1 << (usize::BITS / 2);
        let mut waiting = at.as_ptr();
        // SAFETY: every row here has come to its last holder and is this function's: its
        // memory is as `try_of` made it, each of its things is taken out once, and it's
        // given back once, when the last of them has been.
        unsafe {
            *(*waiting).count.get_mut() = 0;
            while !waiting.is_null() {
                let (len, done) = ((*waiting).len % DONE, (*waiting).len / DONE);
                if done == len {
                    let next = *(*waiting).count.get_mut() as *mut Head;
                    alloc::alloc::dealloc(waiting.cast(), row_layout::<T>(len));
                    waiting = next;
                    continue;
                }
                let v = row_items::<T>(NonNull::new_unchecked(waiting)).add(done).read();
                (*waiting).len += DONE;
                match v.row() {
                    Ok(row) => {
                        if let Some(inner) = Row::released(row) {
                            let inner = inner.as_ptr();
                            *(*inner).count.get_mut() = waiting as usize;
                            waiting = inner;
                        }
                    }
                    Err(v) => drop(v),
                }
            }
        }
    }
}

impl<T: Holds + Clone> Row<T> {
    /// What's in it, to change: this holder's own copy first, if others hold it too.
    #[inline]
    pub fn make_mut(this: &mut Row<T>) -> &mut [T] {
        if !Row::alone(this) {
            *this = Row::of(this.len(), |k| this[k].clone());
        } else if this.head().count.load(Ordering::Relaxed) & SEEN != 0 {
            // (Its holder's alone again, and about to hold things that weren't shown.)
            this.head().count.store(1, Ordering::Relaxed);
        }
        // SAFETY: the only holder (checked, or just made), so nothing else reads it while
        // it's changed through this, which borrows `this` for as long.
        unsafe { core::slice::from_raw_parts_mut(row_items::<T>(this.at), this.at.as_ref().len) }
    }

    /// What's in it, as a list: taken out if this is its only holder, else copied.
    pub fn into_vec(this: Row<T>) -> Vec<T> {
        if Row::alone(&this) {
            let mut out = Vec::with_capacity(this.len());
            Row::onto(this, &mut out);
            out
        } else {
            this.to_vec()
        }
    }
}

impl<T: Holds> From<Vec<T>> for Row<T> {
    fn from(things: Vec<T>) -> Row<T> {
        let mut things = things.into_iter();
        Row::of(things.len(), |_| things.next().expect("a list as long as it said it was"))
    }
}

impl<T: Holds> Clone for Row<T> {
    #[inline]
    fn clone(&self) -> Row<T> {
        let count = &self.head().count;
        let now = count.load(Ordering::Relaxed);
        if now & SEEN == 0 {
            count.store(now + 1, Ordering::Relaxed);
        } else {
            count.fetch_add(1, Ordering::Relaxed);
        }
        Row { at: self.at, _owns: PhantomData }
    }
}

impl<T: Holds> Drop for Row<T> {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: `self` isn't used again: what's released is a second name for it, and
        // forgotten by `released`.
        if let Some(at) = Row::released(Row { at: self.at, _owns: PhantomData::<T> }) {
            Row::<T>::last(at);
        }
    }
}

impl<T: Holds> core::ops::Deref for Row<T> {
    type Target = [T];
    #[inline]
    fn deref(&self) -> &[T] {
        // SAFETY: the memory is kept while this holds it, and nothing in it is changed
        // while others may read it (`make_mut`).
        unsafe { core::slice::from_raw_parts(row_items::<T>(self.at), self.head().len) }
    }
}

/// A row of places for cores to put what they've each worked out: each place is put into
/// once, by whichever core gets to it, and they're all read when the cores are done.
pub struct Places<T> {
    taken: Vec<AtomicBool>,
    at: Vec<UnsafeCell<Option<T>>>,
}

// SAFETY: a place is written by one core at the most (`put` makes sure with `taken`), and
// read only by `into_all`, which has the whole row to itself.
unsafe impl<T: Send> Sync for Places<T> {}

impl<T> Places<T> {
    pub fn new(n: usize) -> Places<T> {
        Places { taken: (0..n).map(|_| AtomicBool::new(false)).collect(), at: (0..n).map(|_| UnsafeCell::new(None)).collect() }
    }

    /// Something into a place (false, and nothing done, if the place was put into before).
    pub fn put(&self, k: usize, value: T) -> bool {
        let (Some(taken), Some(at)) = (self.taken.get(k), self.at.get(k)) else { return false };
        if taken.swap(true, Ordering::AcqRel) {
            return false;
        }
        // SAFETY: `taken` was false until this core set it, so no other core writes here,
        // and nothing reads until `into_all` has the row to itself.
        unsafe { *at.get() = Some(value) };
        true
    }

    /// A row with something in every place already, for cores to take from.
    pub fn full(things: Vec<T>) -> Places<T> {
        Places { taken: things.iter().map(|_| AtomicBool::new(false)).collect(), at: things.into_iter().map(|t| UnsafeCell::new(Some(t))).collect() }
    }

    /// What's in a place, taken out (nothing, if it was taken before, or put into).
    pub fn take(&self, k: usize) -> Option<T> {
        let (Some(taken), Some(at)) = (self.taken.get(k), self.at.get(k)) else { return None };
        if taken.swap(true, Ordering::AcqRel) {
            return None;
        }
        // SAFETY: `taken` was false until this core set it, so no other core is here, and
        // none will be (a place is taken from, or put into, once).
        unsafe { (*at.get()).take() }
    }

    /// What was put in each place.
    pub fn into_all(self) -> Vec<Option<T>> {
        self.at.into_iter().map(UnsafeCell::into_inner).collect()
    }
}
