//! Page table isolation (PCs): on a processor open to Meltdown, an app runs with almost none
//! of Theos's memory in its address space, so there's nothing there for it to read.
//!
//! Meltdown (2018) is a flaw of Intel's processors from before 2019 (the E6530's among them):
//! an app can read memory that's in its address space but marked for the kernel only, a
//! little at a time, through what the processor does ahead of time. Theos's apps have the
//! kernel's half of the address space in theirs (marked for ring 0), as every system did.
//! With this switched on, each app's address space comes as two top-level tables side by
//! side (8 KiB together, the second at the first's address plus 4096):
//!
//! - the **full** one, its own half and all of Theos's, used whenever Theos runs (serving a
//!   call, an interrupt, a fault);
//! - the **shadow**, its own half and only the few pages the processor needs to get back
//!   into Theos: the entry code (`.text.theos_entry`), the interrupt table, each core's
//!   segment table and task state, and the stacks an interrupt from an app lands on (the
//!   core's trap stack and its double fault stack). Nothing else of Theos's is there.
//!
//! The app runs on the shadow. The first thing the entry code does when anything brings
//! the processor out of the app is to clear bit 12 of CR3 (the full table); the last thing
//! before going back is to set it (`x86.rs`, `user.rs`). The kernel's own table is moved to
//! an address whose bit 12 is clear, so that bit only ever means "a shadow".
//!
//! The cost: two switches of the page tables, each emptying the processor's address cache,
//! for every call, interrupt and fault an app makes (counted in the log once a minute).
//! It's only on where it's needed: Intel processors that don't say they're free of
//! Meltdown (ARCH_CAPABILITIES' RDCL_NO). Boot options `pti` and `nopti` force it.
//!
//! What stays visible to an app on the shadow: the entry code (Theos's own, public), the
//! tables (where things are, nothing secret), and the stacks interrupts from an app land on
//! (what an interrupt's handler left on them: the app's own registers, mostly).

use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use crate::sync::Mutex;
use crate::x86::page;

/// The entry code's flag (its first byte): page table isolation is on. On a page of its own,
/// which the shadow tables have (the entry code reads it before it switches).
#[repr(C, align(4096))]
pub struct EntryPage([u8; 4096]);

#[no_mangle]
#[used]
static mut theos_pti_on: EntryPage = EntryPage([0; 4096]);

static ON: AtomicBool = AtomicBool::new(false);
/// Why it's on or off, for Settings.
static WHY: Mutex<&'static str> = Mutex::new("");
/// The shadow's kernel half: the physical addresses of its 256 top-level entries' tables
/// (index 256 to 511), made once; every app's shadow copies them.
static KERNEL_PART: Mutex<Vec<u64>> = Mutex::new(Vec::new());
/// Pages exposed so far (for the log), and ranges registered before it was switched on.
static EXPOSED: AtomicU64 = AtomicU64::new(0);
static WAITING: Mutex<Vec<(u64, u64, bool)>> = Mutex::new(Vec::new());
/// App address spaces entered (each a switch to the shadow), for the log.
pub static ENTERED: AtomicU64 = AtomicU64::new(0);

extern "C" {
    static __theos_entry_start: u8;
    static __theos_entry_end: u8;
}

/// Whether it's on.
pub fn on() -> bool {
    ON.load(Relaxed)
}

/// Whether this processor needs it (or a boot option says).
fn wanted() -> (bool, &'static str) {
    if crate::boot_option("nopti") {
        return (false, "boot option nopti");
    }
    if crate::boot_option("pti") {
        return (true, "boot option pti");
    }
    let i = crate::cpu::info();
    if !i.intel {
        return (false, "not an Intel processor");
    }
    let edx7 = if core::arch::x86_64::__cpuid(0).eax >= 7 { core::arch::x86_64::__cpuid_count(7, 0).edx } else { 0 };
    let free = edx7 & (1 << 29) != 0 && crate::interrupts::rdmsr_safe(0x10A).is_some_and(|c| c & 1 != 0);
    if free {
        (false, "this processor says it's free of Meltdown")
    } else {
        (true, "this processor is open to Meltdown")
    }
}

fn new_page() -> u64 {
    let p = unsafe { alloc::alloc::alloc_zeroed(core::alloc::Layout::from_size_align(4096, 4096).unwrap()) };
    assert!(!p.is_null(), "no memory for page tables");
    crate::memory::phys_of(p)
}

fn nx() -> u64 {
    if unsafe { crate::x86::Msr::new(0xC000_0080).read() } & (1 << 11) != 0 {
        1 << 63
    } else {
        0
    }
}

/// Put the page at kernel address `virt` into the shadow's kernel half, at the same
/// address: writable if `write`, runnable if `exec`.
fn expose_page(virt: u64, write: bool, exec: bool) {
    let hhdm = crate::memory::hhdm();
    let Some(found) = (unsafe { page::lookup(crate::x86::page_tables(), hhdm, virt) }) else { return };
    let phys = page::address(found, virt) & !0xFFF;
    let part = KERNEL_PART.lock();
    let slot = ((virt >> 39) & 511) as usize;
    let mut table = part[slot - 256];
    for level in (1..3).rev() {
        let e = (table + hhdm) as *mut u64;
        let e = unsafe { e.add(((virt >> (12 + 9 * level)) & 511) as usize) };
        if unsafe { *e } & 1 == 0 {
            unsafe { *e = new_page() | 3 };
        }
        table = unsafe { *e } & page::ADDRESS;
    }
    let leaf = unsafe { ((table + hhdm) as *mut u64).add(((virt >> 12) & 511) as usize) };
    let flags = 1 | if write { 2 } else { 0 } | if exec { 0 } else { nx() };
    if unsafe { *leaf } & 1 == 0 {
        EXPOSED.fetch_add(1, Relaxed);
    }
    unsafe { *leaf = phys | flags };
}

fn expose(start: u64, len: u64, write: bool, exec: bool) {
    let mut v = start & !0xFFF;
    while v < start + len {
        expose_page(v, write, exec);
        v += 4096;
    }
}

/// A core's pages the processor uses on the way in from an app (its tables, read only; its
/// stacks, writable): put in the shadow now if it's on, else kept for when it is.
pub fn core_pages(start: u64, len: u64, write: bool) {
    if on() {
        expose(start, len, write, false);
    } else {
        WAITING.lock().push((start, len, write));
    }
}

/// At start, before any app and before the other cores: switch it on if it's wanted.
/// `root` is the kernel's top-level table now; answers the one to use from now on (moved to
/// an address whose bit 12 is clear, when it's on).
pub fn start(root: u64) -> u64 {
    let (want, why) = wanted();
    *WHY.lock() = why;
    if !want {
        kprintln!("pti: off ({})", why);
        return root;
    }
    let hhdm = crate::memory::hhdm();
    // The kernel's table at an 8 KiB boundary (its second half unused).
    let pair = unsafe { alloc::alloc::alloc_zeroed(core::alloc::Layout::from_size_align(8192, 8192).unwrap()) };
    assert!(!pair.is_null(), "no memory for the kernel's page table");
    unsafe { core::ptr::copy_nonoverlapping((root + hhdm) as *const u8, pair, 4096) };
    let new = crate::memory::phys_of(pair);
    unsafe { core::arch::asm!("mov cr3, {}", in(reg) new, options(nostack, preserves_flags)) };
    crate::x86::forget_pages();
    // The shadow's kernel half: a table for each of its 256 entries, empty but for what's
    // exposed below.
    *KERNEL_PART.lock() = (256..512).map(|_| new_page()).collect();
    let (s, e) = (&raw const __theos_entry_start as u64, &raw const __theos_entry_end as u64);
    expose(s, e - s, false, true);
    let flag = (&raw const theos_pti_on) as u64;
    expose(flag, 4096, false, false);
    ON.store(true, Relaxed);
    for (start, len, write) in WAITING.lock().drain(..) {
        expose(start, len, write, false);
    }
    unsafe { core::ptr::write_volatile((&raw mut theos_pti_on) as *mut u8, 1) };
    global_off();
    kprintln!("pti: on ({}): an app's address space holds {} pages of Theos's (its entry code {} KiB, the tables, the stacks interrupts land on)", why, EXPOSED.load(Relaxed), (e - s) / 1024);
    new
}

/// On this core: no page kept in the address cache across a switch of page tables (pages
/// marked global would be), while it's on.
pub fn global_off() {
    if on() {
        unsafe {
            let mut cr4: u64;
            core::arch::asm!("mov {}, cr4", out(reg) cr4, options(nomem, nostack));
            if cr4 & (1 << 7) != 0 {
                core::arch::asm!("mov cr4, {}", in(reg) cr4 & !(1 << 7), options(nomem, nostack));
            }
        }
    }
}

/// Fill a new shadow's kernel half (`top`: its top-level table, as Theos sees it).
pub fn fill_shadow(top: *mut u64) {
    for (k, &t) in KERNEL_PART.lock().iter().enumerate() {
        unsafe { *top.add(256 + k) = t | 3 };
    }
}

/// For the check of this computer and Settings: on, and how many of Theos's pages an app's
/// address space holds.
pub fn state() -> (bool, u64) {
    (on(), EXPOSED.load(Relaxed))
}

/// Why it's on or off ("this processor is open to Meltdown", ...).
pub fn why() -> &'static str {
    *WHY.lock()
}

/// For the log, once a minute: how many times an app was entered (each a switch to its
/// shadow and one back).
pub fn report() -> Option<alloc::string::String> {
    on().then(|| alloc::format!("pti: apps entered {} times in the last minute", ENTERED.swap(0, Relaxed)))
}
