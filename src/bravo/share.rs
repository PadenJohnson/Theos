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
