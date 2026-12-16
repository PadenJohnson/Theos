//! Theos's own locks: one at a time (`Mutex`), made once (`Once`), and made when first
//! wanted (`Lazy`).
//!
//! Theos has no threads that sleep: a core that finds a lock taken goes round until it's
//! free ("spins"), which is right when locks are held for moments, as they are here. These
//! three took the place of the `spin` library in December 2026, with its names and its
//! ways, so nothing that uses them had to change but the line that says where they're from.
//!
//! - `Mutex<T>`: what's inside is reached only through `lock()`, which waits for whoever
//!   has it; `try_lock()` doesn't wait. The lock is given back when what `lock()` gave is
//!   dropped.
//! - `Once<T>`: empty until `call_once` fills it; if two cores come at once, one fills it
//!   and the other waits, and both get the same value.
//! - `Lazy<T>`: a `Once` that knows how to fill itself the first time it's read.
//!
//! A lock here is not for an interrupt handler to wait on while the code it interrupted
//! holds it: that would wait for ever. Handlers that share with the rest use `try_lock`
//! (see `crash.rs`, `guard.rs`).

use core::cell::{Cell, UnsafeCell};
use core::fmt;
use core::mem::MaybeUninit;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// One at a time.
pub struct Mutex<T: ?Sized> {
    held: AtomicBool,
    value: UnsafeCell<T>,
}

// (What's inside is only ever reached by whoever holds the lock, one at a time: sharing
// the lock between cores is as safe as sending what's inside from one to another.)
unsafe impl<T: ?Sized + Send> Sync for Mutex<T> {}
unsafe impl<T: ?Sized + Send> Send for Mutex<T> {}

/// What `lock()` gives: the way to what's inside, for as long as it's kept. Dropping it
/// gives the lock back.
pub struct MutexGuard<'a, T: ?Sized + 'a> {
    held: &'a AtomicBool,
    value: *mut T,
}

unsafe impl<T: ?Sized + Sync> Sync for MutexGuard<'_, T> {}
unsafe impl<T: ?Sized + Send> Send for MutexGuard<'_, T> {}

impl<T> Mutex<T> {
    pub const fn new(value: T) -> Mutex<T> {
        Mutex { held: AtomicBool::new(false), value: UnsafeCell::new(value) }
    }

    /// What's inside, the lock done with.
    pub fn into_inner(self) -> T {
        self.value.into_inner()
    }
}

impl<T: ?Sized> Mutex<T> {
    /// Wait for the lock, and take it.
    #[inline]
    pub fn lock(&self) -> MutexGuard<'_, T> {
        // (Trying to take it writes to the memory every core is watching; while it's
        // taken, only look, which doesn't, and try again when it looks free.)
        while self.held.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
            while self.held.load(Ordering::Relaxed) {
                core::hint::spin_loop();
            }
        }
        MutexGuard { held: &self.held, value: self.value.get() }
    }

    /// Take the lock if nobody has it.
    #[inline]
    pub fn try_lock(&self) -> Option<MutexGuard<'_, T>> {
        // (Not the "weak" kind: that may fail with the lock free, and whoever asks here
        // takes "no" to mean somebody has it.)
        match self.held.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed) {
            Ok(_) => Some(MutexGuard { held: &self.held, value: self.value.get() }),
            Err(_) => None,
        }
    }

    /// Whether somebody has it at this moment (it may have changed by the time it's read).
    #[inline]
    pub fn is_locked(&self) -> bool {
        self.held.load(Ordering::Relaxed)
    }

    /// What's inside, for whoever has the lock itself to themselves: nobody else can.
    pub fn get_mut(&mut self) -> &mut T {
        self.value.get_mut()
    }

    /// Give the lock back although whoever took it hasn't.
    ///
    /// # Safety
    /// Only when whoever held it will never touch what's inside again (the crash screen,
    /// taking the serial port from code that will not run any more).
    #[allow(dead_code)]
    pub unsafe fn force_unlock(&self) {
        self.held.store(false, Ordering::Release);
    }
}

impl<T: ?Sized> Deref for MutexGuard<'_, T> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        // (Held: nobody else reaches it until this is dropped.)
        unsafe { &*self.value }
    }
}

impl<T: ?Sized> DerefMut for MutexGuard<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.value }
    }
}

impl<T: ?Sized> Drop for MutexGuard<'_, T> {
    #[inline]
    fn drop(&mut self) {
        self.held.store(false, Ordering::Release);
    }
}

impl<T: Default> Default for Mutex<T> {
    fn default() -> Mutex<T> {
        Mutex::new(T::default())
    }
}

impl<T> From<T> for Mutex<T> {
    fn from(value: T) -> Mutex<T> {
        Mutex::new(value)
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for Mutex<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.try_lock() {
            Some(inside) => write!(f, "Mutex {{ {:?} }}", &*inside),
            None => write!(f, "Mutex {{ <held> }}"),
        }
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for MutexGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<T: ?Sized + fmt::Display> fmt::Display for MutexGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

const EMPTY: u8 = 0;
const FILLING: u8 = 1;
const FULL: u8 = 2;

/// Filled once, read ever after.
pub struct Once<T> {
    state: AtomicU8,
    value: UnsafeCell<MaybeUninit<T>>,
}

// (Filling it hands a `T` made on one core to every core that reads it.)
unsafe impl<T: Send + Sync> Sync for Once<T> {}
unsafe impl<T: Send> Send for Once<T> {}

impl<T> Once<T> {
    pub const fn new() -> Once<T> {
        Once { state: AtomicU8::new(EMPTY), value: UnsafeCell::new(MaybeUninit::uninit()) }
    }

    /// What it holds, filled with what `make` gives if it was empty. `make` is called once
    /// at the most, whoever asks and however many at the same moment: the others wait for
    /// the one that's filling it.
    pub fn call_once(&self, make: impl FnOnce() -> T) -> &T {
        if self.state.load(Ordering::Acquire) != FULL {
            match self.state.compare_exchange(EMPTY, FILLING, Ordering::Acquire, Ordering::Acquire) {
                Ok(_) => {
                    let made = make();
                    // (Nobody else writes it, in the `FILLING` state, and nobody reads it
                    // before `FULL`.)
                    unsafe { (*self.value.get()).write(made) };
                    self.state.store(FULL, Ordering::Release);
                }
                Err(_) => {
                    while self.state.load(Ordering::Acquire) != FULL {
                        core::hint::spin_loop();
                    }
                }
            }
        }
        // (Full, and it stays full.)
        unsafe { (*self.value.get()).assume_init_ref() }
    }

    /// What it holds, if it's been filled.
    #[inline]
    pub fn get(&self) -> Option<&T> {
        if self.state.load(Ordering::Acquire) == FULL {
            Some(unsafe { (*self.value.get()).assume_init_ref() })
        } else {
            None
        }
    }

    /// Whether it's been filled.
    #[inline]
    #[allow(dead_code)]
    pub fn is_completed(&self) -> bool {
        self.state.load(Ordering::Acquire) == FULL
    }
}

impl<T> Default for Once<T> {
    fn default() -> Once<T> {
        Once::new()
    }
}

impl<T> Drop for Once<T> {
    fn drop(&mut self) {
        if *self.state.get_mut() == FULL {
            unsafe { self.value.get_mut().assume_init_drop() };
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for Once<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.get() {
            Some(inside) => write!(f, "Once {{ {:?} }}", inside),
            None => write!(f, "Once {{ <empty> }}"),
        }
    }
}

/// Made the first time it's read, by the function it was given; the same value ever after.
pub struct Lazy<T, F = fn() -> T> {
    cell: Once<T>,
    make: Cell<Option<F>>,
}

// (`make` is taken out by whichever core fills the `Once`, and only by that one.)
unsafe impl<T: Send + Sync, F: Send> Sync for Lazy<T, F> {}

impl<T, F> Lazy<T, F> {
    pub const fn new(make: F) -> Lazy<T, F> {
        Lazy { cell: Once::new(), make: Cell::new(Some(make)) }
    }
}

impl<T, F: FnOnce() -> T> Lazy<T, F> {
    /// The value, made now if this is the first time.
    pub fn force(this: &Lazy<T, F>) -> &T {
        this.cell.call_once(|| match this.make.take() {
            Some(make) => make(),
            None => panic!("a value made when first wanted was wanted again while being made"),
        })
    }
}

impl<T, F: FnOnce() -> T> Deref for Lazy<T, F> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        Lazy::force(self)
    }
}

impl<T: fmt::Debug, F> fmt::Debug for Lazy<T, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.cell.get() {
            Some(inside) => write!(f, "Lazy {{ {:?} }}", inside),
            None => write!(f, "Lazy {{ <not made yet> }}"),
        }
    }
}
