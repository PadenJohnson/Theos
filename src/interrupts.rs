//! Where interrupts come from on a PC, and what's done with each. (The processor's own
//! side of it, its tables and the one way every interrupt comes in, is `x86.rs`; `handle`
//! below is where they all arrive.)
//!
//! The 100 Hz timer and the PS/2 keyboard and mouse (everything else is polled) come one of two
//! ways. Where the firmware lists an I/O APIC (every PC since about 2005): the timer is the
//! first core's local APIC timer, its speed measured at start against the HPET or the ACPI
//! power-management timer (or worked out from CPUID), and the keyboard and mouse arrive
//! through the I/O APIC; the old 8259 PICs are silenced. That works on "legacy-free" computers
//! too, which have no PIT, no 8259s, or switch them off. Otherwise, or with the boot option
//! "legacytimer", or if the local APIC timer doesn't tick: the old way, the PIT through the
//! 8259 PIC.
//!
//! The timer doesn't tick steadily when nothing needs it to ("tickless", with the local APIC
//! timer): the first core, about to sleep with nothing going on, sets the timer once for when
//! Theos next needs to look (`idle_for`: up to a tenth of a second ahead, a quarter asleep)
//! instead of being woken a hundred times a second to find nothing to do; a key or the mouse
//! still wakes it at once. The count of ticks (`TICKS`, which everything times itself by) is
//! then read from the processor's time-stamp counter rather than counted, so it's right
//! however long the sleep was. Boot option "notickless": a steady tick, counted, as before.
//!
//! Real PCs send interrupts QEMU never does: "spurious" IRQ 7 / 15 from the 8259 PIC, and
//! timers or other local-APIC interrupts the firmware left switched on. Every one of the 256
//! vectors has a handler, so none of them can crash Theos, and every CPU exception gets its
//! own message. Double faults run on their own stack, so even running out of stack still
//! shows the crash screen.

use core::sync::atomic::{AtomicU64, Ordering};
use crate::x86::{self, FloatState, Frame, Msr, Port};

use crate::ps2;

const PIC1_CMD: u16 = 0x20;
const PIC1_DATA: u16 = 0x21;
const PIC2_CMD: u16 = 0xA0;
const PIC2_DATA: u16 = 0xA1;

const IRQ_BASE: u8 = 32;
const VEC_TIMER: u8 = IRQ_BASE;
const VEC_KEYBOARD: u8 = IRQ_BASE + 1;
const VEC_LAPIC_SPURIOUS: u8 = 0xFF;
/// Wakes a core that halted for lack of work (processors without MONITOR/MWAIT).
const VEC_WAKE: u8 = 0xF0;
/// An app's call into Theos, and the end of its turn (`user.rs`).
const VEC_APP_CALL: u8 = 0x80;
const VEC_APP_TURN: u8 = 0x81;

/// Timer ticks since boot (HZ per second).
/// What the rest of Theos uses to hold off interrupts, sleep until one, and so on (the ARM
/// version of this module has the same).
pub use crate::x86::{hlt, without_interrupts};
pub mod cpu_irq {
    pub use crate::x86::irq::{disable, enable, enable_and_hlt};
}

pub static TICKS: AtomicU64 = AtomicU64::new(0);
pub const HZ: u64 = 100;

/// Tickless: `TICKS` follows the time-stamp counter (from `TICK_BASE_US`, the counter's time
/// at tick 0), and `idle_for` may set the timer further ahead than one tick.
static TICKLESS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static TICK_BASE_US: AtomicU64 = AtomicU64::new(0);
/// Times the timer woke the first core, and long sleeps it was set for (for the log).
static TIMER_WAKES: AtomicU64 = AtomicU64::new(0);
static LONG_SLEEPS: AtomicU64 = AtomicU64::new(0);

/// `TICKS` brought up to the time-stamp counter's time (never back).
fn sync_ticks() {
    let us = crate::cpu::now_us().saturating_sub(TICK_BASE_US.load(Ordering::Relaxed));
    TICKS.fetch_max(us / (1_000_000 / HZ), Ordering::Relaxed);
}

/// Go tickless if the timer and the clock allow it: the local APIC timer (set for any time
/// ahead; the old PIT isn't), and a time-stamp counter that runs at one rate whatever the
/// processor does (or a virtual machine's). Says which in the log.
pub fn tickless_start(allowed: bool) {
    let c = core::arch::x86_64::__cpuid;
    let steady = c(0x8000_0000).eax >= 0x8000_0007 && c(0x8000_0007).edx & (1 << 8) != 0;
    let guest = c(1).ecx & (1 << 31) != 0;
    if !allowed || !APIC_MODE.load(Ordering::Relaxed) || !(steady || guest) {
        kprintln!(
            "timer: a steady tick, {} a second ({})",
            HZ,
            if !allowed {
                "boot option notickless"
            } else if !APIC_MODE.load(Ordering::Relaxed) {
                "the old PIT can't be set ahead"
            } else {
                "the time-stamp counter's rate isn't steady on this processor"
            }
        );
        return;
    }
    without_interrupts(|| {
        TICK_BASE_US.store(crate::cpu::now_us().saturating_sub(TICKS.load(Ordering::Relaxed) * (1_000_000 / HZ)), Ordering::Relaxed);
        TICKLESS.store(true, Ordering::Relaxed);
    });
    kprintln!("timer: tickless (set for when Theos next needs to look; the clock from the time-stamp counter)");
}

/// (Times the timer woke the first core, long sleeps it was set for) since the last call.
pub fn timer_wakes() -> (u64, u64) {
    let w = TIMER_WAKES.swap(0, Ordering::Relaxed);
    LAST_MINUTE.store(w, Ordering::Relaxed);
    (w, LONG_SLEEPS.swap(0, Ordering::Relaxed))
}

/// The wake-ups in the last minute the log counted (None before the first).
static LAST_MINUTE: AtomicU64 = AtomicU64::new(u64::MAX);

pub fn last_minute_wakes() -> Option<u64> {
    Some(LAST_MINUTE.load(Ordering::Relaxed)).filter(|&w| w != u64::MAX)
}

/// The first core with nothing to do: sleep until an interrupt, the timer's coming `ticks`
/// ticks from now at the latest (1: the next tick, as ever). Call with interrupts held off;
/// they're on again when this returns, with `TICKS` right whatever woke it.
pub fn idle_for(ticks: u64) {
    if ticks <= 1 || !TICKLESS.load(Ordering::Relaxed) {
        return crate::cpu::idle();
    }
    // The timer once, that far ahead (a tick that's already waiting still wakes at once).
    let per_tick = TIMER_COUNT.load(Ordering::Relaxed) as u64;
    let count = (per_tick * ticks).min(u32::MAX as u64) as u32;
    lapic_write(0x320, VEC_TIMER as u32);
    lapic_write(0x380, count);
    LONG_SLEEPS.fetch_add(1, Ordering::Relaxed);
    crate::cpu::idle();
    // Awake (the timer, a key, the mouse): the clock caught up, the steady tick back.
    without_interrupts(|| {
        sync_ticks();
        lapic_timer_start();
    });
}
const VEC_MOUSE: u8 = IRQ_BASE + 12;

/// Interrupts nobody asked for (counted for the diagnostics log).
pub static STRAY: AtomicU64 = AtomicU64::new(0);
/// Virtual address of the local APIC's registers (0 if it's off or not mapped yet).
static LAPIC: AtomicU64 = AtomicU64::new(0);

/// Busy-wait for at least `ms` milliseconds (interrupts must be enabled).
pub fn sleep_ms(ms: u64) {
    let end = TICKS.load(Ordering::Relaxed) + ms * HZ / 1000 + 1;
    while TICKS.load(Ordering::Relaxed) < end {
        core::hint::spin_loop();
    }
}

/// A double fault gets a stack of its own (in each core's task state), so that even running
/// out of stack still shows the crash screen.
const EMERGENCY_STACK: usize = 32 * 1024;

/// The interrupt table every core shares: every vector to its stub (`x86.rs`), which all
/// lead to `handle`; and the two ways an app comes back into Theos of its own accord
/// (`user.rs`), the only entries an app may use.
static TABLE: crate::sync::Once<&'static x86::InterruptTable> = crate::sync::Once::new();

/// Each core's own tables, by the core's number (its local APIC's): a core started again
/// after deep sleep takes up the ones it had.
static CORE_TABLES: crate::sync::Mutex<alloc::vec::Vec<(u32, usize)>> = crate::sync::Mutex::new(alloc::vec::Vec::new());

/// On each core: its own segment table and task state (a core needs its own for the stack
/// it comes out of an app on, and its own double-fault stack), so nothing depends on what
/// the boot loader left behind; then the interrupt table.
fn load_tables() {
    let id = core::arch::x86_64::__cpuid(1).ebx >> 24;
    // (Where the processor puts its stack when something brings it out of an app: this
    // core's own, with what it keeps for running apps at its top.)
    let rsp0 = crate::user::new_core();
    let at = {
        let mut made = CORE_TABLES.lock();
        match made.iter().find(|m| m.0 == id) {
            Some(m) => m.1,
            None => {
                // (Whole pages each: page table isolation shows them to an app, `pti.rs`.)
                let stack = unsafe { alloc::alloc::alloc_zeroed(core::alloc::Layout::from_size_align(EMERGENCY_STACK, 4096).unwrap()) };
                assert!(!stack.is_null(), "no memory for a core's double fault stack");
                let tables = alloc::boxed::Box::leak(alloc::boxed::Box::new(x86::CoreTables::new(rsp0, stack as u64 + EMERGENCY_STACK as u64)));
                let at = tables as *mut x86::CoreTables as usize;
                crate::pti::core_pages(stack as u64, EMERGENCY_STACK as u64, true);
                crate::pti::core_pages(at as u64, core::mem::size_of::<x86::CoreTables>() as u64, false);
                made.push((id, at));
                at
            }
        }
    };
    // (Only this core ever touches its own tables.)
    let tables: &'static mut x86::CoreTables = unsafe { &mut *(at as *mut x86::CoreTables) };
    tables.task_state.set_rsp0(rsp0);
    tables.load();
    let table = TABLE.call_once(|| {
        let (call, turn) = crate::user::gates();
        let t = alloc::boxed::Box::leak(alloc::boxed::Box::new(x86::InterruptTable::new(&[(VEC_APP_CALL, call, true), (VEC_APP_TURN, turn, true)])));
        crate::pti::core_pages(t as *const _ as u64, core::mem::size_of::<x86::InterruptTable>() as u64, false);
        t
    });
    x86::load_interrupts(table);
}

/// The timer and the PS/2 interrupts come through the local APIC and the I/O APIC (rather
/// than the PIT and the 8259 PIC).
static APIC_MODE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// The local APIC is in x2APIC mode (its registers are MSRs).
static X2APIC: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// The local APIC timer's count for one tick (divided by 16).
static TIMER_COUNT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// The I/O APICs (virtual address, first GSI, inputs) and what Theos routes through them
/// (GSI, vector, MPS flags), kept for after deep sleep.
static IOAPICS: crate::sync::Mutex<alloc::vec::Vec<(u64, u32, u32)>> = crate::sync::Mutex::new(alloc::vec::Vec::new());
static ROUTES: crate::sync::Mutex<alloc::vec::Vec<(u32, u8, u16)>> = crate::sync::Mutex::new(alloc::vec::Vec::new());

/// Whether the timer runs on the local APIC (for the log and diagnostics).
pub fn apic_timer() -> bool {
    APIC_MODE.load(Ordering::Relaxed)
}

/// `prefer_apic`: use the local APIC timer and the I/O APIC where the computer has them.
/// The first core's local APIC ID (for waking it).
static FIRST_ID: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(u32::MAX);

/// Wake the first core if it's waiting for an interrupt (an app on another core wants
/// something only it does: `user.rs`).
pub fn wake_first_core() {
    let id = FIRST_ID.load(Ordering::Relaxed);
    if id != u32::MAX && ipi_possible() {
        send_ipi(id, VEC_WAKE as u32);
    }
}

/// The first core's local APIC ID (once interrupts are set up).
pub fn first_core_id() -> u32 {
    FIRST_ID.load(Ordering::Relaxed)
}

pub fn init(prefer_apic: bool) {
    load_tables();
    quiet_lapic();
    FIRST_ID.store(lapic_id(), Ordering::Relaxed);
    // The 8259s (if there are any) send their interrupts, stray ones too, to vectors 32-47.
    unsafe { pic_init() };
    if prefer_apic && apic_init() {
        unsafe { pic_mask_all() };
    } else {
        unsafe { pit_init() };
        let mhz = tsc_by_pit();
        kprintln!("interrupts: timer from the PIT, keyboard and mouse through the 8259 PIC; time-stamp counter {} MHz", mhz);
    }
}

/// The time-stamp counter's rate, measured against the PIT's third counter (the one that
/// used to drive the speaker: it's set to run down for a hundredth of a second and watched,
/// which needs no interrupt). For a PC whose timer is the PIT: the clock (`cpu::now_us`)
/// is wanted before interrupts are let in, and would otherwise wait for ticks that can't
/// come yet (as it did from 15 December 2026, when the random numbers began to be
/// gathered there: such a PC stopped at "Getting the keyboard and mouse ready"). Answers
/// the rate in MHz, 0 if the counter never ran down (then the clock measures itself by
/// the ticks, as before, once there are some).
fn tsc_by_pit() -> u64 {
    const COUNT: u16 = 11932; // a hundredth of a second of the PIT's 1,193,182 a second
    let mut gate = Port::<u8>::new(0x61);
    let (start, end, ran_down);
    unsafe {
        let was = gate.read();
        // (Its gate open, the speaker itself off; then "counter 2, both bytes, run down once".)
        gate.write((was & !0x02) | 0x01);
        Port::<u8>::new(0x43).write(0xB0);
        Port::<u8>::new(0x42).write(COUNT as u8);
        Port::<u8>::new(0x42).write((COUNT >> 8) as u8);
        start = core::arch::x86_64::_rdtsc();
        let mut tries = 0u64;
        while gate.read() & 0x20 == 0 && tries < 20_000_000 {
            tries += 1;
        }
        end = core::arch::x86_64::_rdtsc();
        ran_down = gate.read() & 0x20 != 0;
        gate.write(was);
    }
    let per_us = (end - start) / 10_000;
    if !ran_down || per_us == 0 {
        return 0;
    }
    crate::cpu::set_tsc_per_us(per_us);
    per_us
}

/// The time it takes the local APIC timer is hard to know beforehand: measure it against a
/// clock whose speed is known.
enum Reference {
    /// The HPET's main counter (registers' virtual address, femtoseconds a count, 64-bit).
    Hpet(u64, u64, bool),
    /// The ACPI power-management timer (3.579545 MHz): address, in memory, 32 bits wide.
    Pm(u64, bool, bool),
    /// The time-stamp counter, its speed from CPUID (Hz).
    Tsc(u64),
}

impl Reference {
    fn find() -> Option<Reference> {
        if let Some(phys) = crate::firmware::hpet() {
            let v = crate::memory::map_mmio(phys, 0x400);
            let cap = unsafe { core::ptr::read_volatile(v as *const u64) };
            let fs = cap >> 32;
            if (100_000..=100_000_000).contains(&fs) {
                // Start its counter if the firmware left it stopped (bit 0 of the configuration).
                let cfg = (v + 0x10) as *mut u64;
                unsafe { core::ptr::write_volatile(cfg, core::ptr::read_volatile(cfg) | 1) };
                return Some(Reference::Hpet(v, fs, cap & (1 << 13) != 0));
            }
        }
        if let Some((addr, mmio, wide)) = crate::firmware::pm_timer() {
            let addr = if mmio { crate::memory::map_mmio(addr, 4) } else { addr };
            return Some(Reference::Pm(addr, mmio, wide));
        }
        // Intel since Skylake: the crystal's frequency and the TSC's ratio to it (leaf 0x15),
        // or the processor's base frequency (leaf 0x16).
        let max = core::arch::x86_64::__cpuid(0).eax;
        if max >= 0x15 {
            let l = core::arch::x86_64::__cpuid(0x15);
            if l.eax != 0 && l.ebx != 0 && l.ecx != 0 {
                return Some(Reference::Tsc(l.ecx as u64 * l.ebx as u64 / l.eax as u64));
            }
        }
        if max >= 0x16 {
            let mhz = core::arch::x86_64::__cpuid(0x16).eax & 0xFFFF;
            if mhz != 0 {
                return Some(Reference::Tsc(mhz as u64 * 1_000_000));
            }
        }
        None
    }

    fn name(&self) -> &'static str {
        match self {
            Reference::Hpet(..) => "the HPET",
            Reference::Pm(..) => "the ACPI power-management timer",
            Reference::Tsc(_) => "the processor's own description of its clock",
        }
    }

    fn hz(&self) -> u64 {
        match *self {
            Reference::Hpet(_, fs, _) => 1_000_000_000_000_000 / fs,
            Reference::Pm(..) => 3_579_545,
            Reference::Tsc(hz) => hz,
        }
    }

    fn now(&self) -> u64 {
        match *self {
            Reference::Hpet(v, _, true) => unsafe { core::ptr::read_volatile((v + 0xF0) as *const u64) },
            Reference::Hpet(v, _, false) => unsafe { core::ptr::read_volatile((v + 0xF0) as *const u32) as u64 },
            Reference::Pm(a, true, _) => unsafe { core::ptr::read_volatile(a as *const u32) as u64 },
            Reference::Pm(a, false, _) => unsafe { Port::<u32>::new(a as u16).read() as u64 },
            Reference::Tsc(_) => unsafe { core::arch::x86_64::_rdtsc() },
        }
    }

    /// Counts between two readings (the counter may wrap: 24 or 32 bits wide).
    fn since(&self, then: u64) -> u64 {
        let now = self.now();
        match *self {
            Reference::Hpet(_, _, false) | Reference::Pm(_, _, true) => (now as u32).wrapping_sub(then as u32) as u64,
            Reference::Pm(_, _, false) => now.wrapping_sub(then) & 0xFF_FFFF,
            _ => now.wrapping_sub(then),
        }
    }
}

fn lapic_read(off: u32) -> u32 {
    if X2APIC.load(Ordering::Relaxed) {
        return unsafe { Msr::new(0x800 + off / 16).read() } as u32;
    }
    let v = LAPIC.load(Ordering::Relaxed);
    if v == 0 { 0 } else { unsafe { core::ptr::read_volatile((v + off as u64) as *const u32) } }
}

fn lapic_write(off: u32, val: u32) {
    if X2APIC.load(Ordering::Relaxed) {
        unsafe { Msr::new(0x800 + off / 16).write(val as u64) };
        return;
    }
    let v = LAPIC.load(Ordering::Relaxed);
    if v != 0 {
        unsafe { core::ptr::write_volatile((v + off as u64) as *mut u32, val) };
    }
}

/// This core's local APIC ID.
fn lapic_id() -> u32 {
    if X2APIC.load(Ordering::Relaxed) { lapic_read(0x20) } else { lapic_read(0x20) >> 24 }
}

fn ioapic_reg(virt: u64, reg: u32) -> u32 {
    unsafe {
        core::ptr::write_volatile(virt as *mut u32, reg);
        core::ptr::read_volatile((virt + 0x10) as *const u32)
    }
}

fn ioapic_set(virt: u64, reg: u32, val: u32) {
    unsafe {
        core::ptr::write_volatile(virt as *mut u32, reg);
        core::ptr::write_volatile((virt + 0x10) as *mut u32, val);
    }
}

/// Every I/O APIC input masked, then Theos's routes (to this core, fixed delivery, with the
/// polarity and trigger the firmware's overrides give; ISA's are high and edge otherwise).
fn ioapic_program() {
    let apics = IOAPICS.lock();
    let dest = lapic_id() & 0xFF;
    for &(v, _, n) in apics.iter() {
        for i in 0..n {
            ioapic_set(v, 0x10 + 2 * i, 1 << 16);
        }
    }
    for &(gsi, vector, flags) in ROUTES.lock().iter() {
        let Some(&(v, base, _)) = apics.iter().find(|&&(_, base, n)| gsi >= base && gsi < base + n) else { continue };
        let i = gsi - base;
        let low = flags & 3 == 3;
        let level = (flags >> 2) & 3 == 3;
        ioapic_set(v, 0x11 + 2 * i, dest << 24);
        ioapic_set(v, 0x10 + 2 * i, vector as u32 | (low as u32) << 13 | (level as u32) << 15);
    }
}

/// The local APIC timer: periodic, `TIMER_COUNT` (divided by 16) a tick, on the timer vector.
fn lapic_timer_start() {
    lapic_write(0x3E0, 0x3);
    lapic_write(0x320, VEC_TIMER as u32 | 1 << 17);
    lapic_write(0x380, TIMER_COUNT.load(Ordering::Relaxed));
}

/// Set up the local APIC timer and the I/O APIC; false (and nothing changed) if this computer
/// can't have them.
fn apic_init() -> bool {
    let base = unsafe { Msr::new(0x1B).read() };
    if base & (1 << 11) == 0 {
        return false;
    }
    let (apics, overrides, _) = crate::firmware::ioapics();
    if apics.is_empty() {
        kprintln!("interrupts: the firmware lists no I/O APIC");
        return false;
    }
    let Some(reference) = Reference::find() else {
        kprintln!("interrupts: no clock to measure the local APIC timer against");
        return false;
    };
    // The APIC on (spurious vector register bit 8), then the timer counted down once from the
    // top for 20 ms of the reference clock.
    lapic_write(0xF0, lapic_read(0xF0) | 1 << 8);
    lapic_write(0x3E0, 0x3);
    lapic_write(0x320, VEC_TIMER as u32 | 1 << 16);
    let (counted, elapsed, tsc) = without_interrupts(|| {
        let want = reference.hz() / 50;
        let t0 = reference.now();
        let tsc0 = unsafe { core::arch::x86_64::_rdtsc() };
        lapic_write(0x380, u32::MAX);
        let mut elapsed = 0;
        for _ in 0..200_000_000u64 {
            elapsed = reference.since(t0);
            if elapsed >= want {
                break;
            }
            core::hint::spin_loop();
        }
        let left = lapic_read(0x390);
        let tsc = unsafe { core::arch::x86_64::_rdtsc() } - tsc0;
        lapic_write(0x380, 0);
        ((u32::MAX - left) as u64, elapsed, tsc)
    });
    if elapsed == 0 || counted == 0 {
        kprintln!("interrupts: measuring the local APIC timer against {} failed", reference.name());
        return false;
    }
    let per_sec = counted * reference.hz() / elapsed;
    if !(100_000..=2_000_000_000).contains(&per_sec) {
        kprintln!("interrupts: the local APIC timer seemed to run at {} Hz; not used", per_sec);
        return false;
    }
    let tsc_per_us = tsc * reference.hz() / elapsed / 1_000_000;
    crate::cpu::set_tsc_per_us(tsc_per_us);
    TIMER_COUNT.store((per_sec / HZ) as u32, Ordering::Relaxed);
    // The I/O APICs: mapped, every input masked, then the keyboard and the mouse.
    {
        let mut list = IOAPICS.lock();
        list.clear();
        for a in &apics {
            let v = crate::memory::map_mmio(a.addr, 0x20);
            let n = ((ioapic_reg(v, 1) >> 16) & 0xFF) + 1;
            kprintln!("interrupts: I/O APIC {} at {:#x}, interrupts {} to {}", a.id, a.addr, a.gsi_base, a.gsi_base + n - 1);
            list.push((v, a.gsi_base, n));
        }
    }
    {
        let mut routes = ROUTES.lock();
        routes.clear();
        for (irq, vector) in [(1u8, VEC_KEYBOARD), (12, VEC_MOUSE)] {
            let (gsi, flags) = crate::firmware::isa_route(&overrides, irq);
            routes.push((gsi, vector, flags));
            if gsi != irq as u32 || flags != 0 {
                kprintln!("interrupts: ISA IRQ {} arrives as interrupt {} (flags {:#x})", irq, gsi, flags);
            }
        }
    }
    ioapic_program();
    APIC_MODE.store(true, Ordering::Relaxed);
    lapic_timer_start();
    let arat = core::arch::x86_64::__cpuid(6).eax & (1 << 2) != 0;
    kprintln!(
        "interrupts: timer from the local APIC ({} kHz, measured against {}{}), keyboard and mouse through the I/O APIC; time-stamp counter {} MHz",
        per_sec / 1000,
        reference.name(),
        if arat { "; keeps running in sleep states" } else { "" },
        tsc_per_us
    );
    true
}

/// The local APIC timer didn't tick (seen at start): back to the PIT and the 8259 PIC.
pub fn fall_back_to_pit() {
    if !APIC_MODE.swap(false, Ordering::Relaxed) {
        return;
    }
    lapic_write(0x320, VEC_TIMER as u32 | 1 << 16);
    for &(v, _, n) in IOAPICS.lock().iter() {
        for i in 0..n {
            ioapic_set(v, 0x10 + 2 * i, 1 << 16);
        }
    }
    unsafe {
        pic_init();
        pit_init();
    }
    kprintln!("interrupts: the local APIC timer didn't tick; using the PIT and the 8259 PIC");
}

/// Another core, started to do work: its own tables, and the interrupt table every core
/// shares. Interrupts stay off there.
pub fn init_ap() {
    load_tables();
    crate::user::init_core();
}

/// Firmware sometimes leaves the local APIC's own timer (and other local interrupts)
/// running. Theos uses the old PIT and PIC, so switch those off; keep the APIC itself on,
/// because the PIC's interrupts pass through it on most PCs.
fn quiet_lapic() {
    let base = unsafe { Msr::new(0x1B).read() };
    if base & (1 << 11) == 0 {
        kprintln!("theos: local APIC off");
        return;
    }
    if base & (1 << 10) != 0 {
        // x2APIC mode: registers are MSRs.
        X2APIC.store(true, Ordering::Relaxed);
        unsafe {
            for msr in [0x832u32, 0x833, 0x834, 0x837] {
                let mut m = Msr::new(msr);
                let v = m.read();
                m.write(v | (1 << 16));
            }
            let mut svr = Msr::new(0x80F);
            let v = svr.read();
            svr.write((v & !0xFF) | VEC_LAPIC_SPURIOUS as u64);
        }
        kprintln!("theos: local APIC (x2APIC) quieted");
        return;
    }
    let phys = base & 0xF_FFFF_F000;
    let virt = crate::memory::map_mmio(phys, 0x1000);
    LAPIC.store(virt, Ordering::Relaxed);
    let reg = |off: u64| (virt + off) as *mut u32;
    unsafe {
        // Mask the timer, thermal, performance and error interrupts.
        for off in [0x320u64, 0x330, 0x340, 0x370] {
            let v = core::ptr::read_volatile(reg(off));
            core::ptr::write_volatile(reg(off), v | (1 << 16));
        }
        // Spurious interrupts from the APIC itself land on a vector we handle.
        let svr = core::ptr::read_volatile(reg(0xF0));
        core::ptr::write_volatile(reg(0xF0), (svr & !0xFF) | VEC_LAPIC_SPURIOUS as u32);
    }
    kprintln!("theos: local APIC at {:#x} quieted", phys);
}

/// Whether an interrupt on this vector is waiting at this core's local APIC (requested,
/// not yet taken: interrupts are held off).
pub fn apic_pending(vector: u8) -> bool {
    APIC_MODE.load(Ordering::Relaxed) && lapic_read(0x200 + (vector as u32 / 32) * 0x10) & (1 << (vector % 32)) != 0
}

fn lapic_eoi() {
    let v = LAPIC.load(Ordering::Relaxed);
    if v != 0 {
        unsafe { core::ptr::write_volatile((v + 0xB0) as *mut u32, 0) };
    } else if unsafe { Msr::new(0x1B).read() } & (1 << 10) != 0 {
        unsafe { Msr::new(0x80B).write(0) };
    }
}

/// The PIC's "in service" register (which IRQs it really raised).
fn pic_isr(cmd: u16) -> u8 {
    unsafe {
        Port::<u8>::new(cmd).write(0x0B);
        Port::<u8>::new(cmd).read()
    }
}

fn note_stray(what: &str) {
    let n = STRAY.fetch_add(1, Ordering::Relaxed);
    if n < 5 || n.is_power_of_two() {
        kprintln!("theos: ignored stray interrupt ({}), {} so far", what, n + 1);
    }
}

/// Program the PIT (channel 0, square wave) to fire IRQ0 at HZ.
unsafe fn pit_init() {
    let divisor = (1_193_182 / HZ) as u16;
    Port::<u8>::new(0x43).write(0x36);
    Port::<u8>::new(0x40).write(divisor as u8);
    Port::<u8>::new(0x40).write((divisor >> 8) as u8);
}

/// Remap the PIC so IRQs land on vectors 32..47, then unmask only keyboard + mouse.
unsafe fn pic_init() {
    let mut m_cmd = Port::<u8>::new(PIC1_CMD);
    let mut m_data = Port::<u8>::new(PIC1_DATA);
    let mut s_cmd = Port::<u8>::new(PIC2_CMD);
    let mut s_data = Port::<u8>::new(PIC2_DATA);
    let mut wait = Port::<u8>::new(0x80);

    m_cmd.write(0x11);
    wait.write(0);
    s_cmd.write(0x11);
    wait.write(0);
    m_data.write(IRQ_BASE);
    wait.write(0);
    s_data.write(IRQ_BASE + 8);
    wait.write(0);
    m_data.write(4); // slave PIC is on IRQ2
    wait.write(0);
    s_data.write(2);
    wait.write(0);
    m_data.write(1); // 8086 mode
    wait.write(0);
    s_data.write(1);
    wait.write(0);

    // Masks: 1 = disabled. Enable IRQ0 (timer), IRQ1 (keyboard), IRQ2 (cascade), IRQ12 (mouse).
    m_data.write(!((1u8 << 0) | (1 << 1) | (1 << 2)));
    s_data.write(!(1u8 << 4));
}

/// Silence the 8259s (the I/O APIC brings the interrupts instead).
unsafe fn pic_mask_all() {
    Port::<u8>::new(PIC1_DATA).write(0xFF);
    Port::<u8>::new(PIC2_DATA).write(0xFF);
}

fn eoi(irq: u8) {
    if APIC_MODE.load(Ordering::Relaxed) {
        lapic_eoi();
        return;
    }
    unsafe {
        if irq >= 8 {
            Port::<u8>::new(PIC2_CMD).write(0x20);
        }
        Port::<u8>::new(PIC1_CMD).write(0x20);
    }
}

/// Every interrupt and every fault arrives here (from `x86.rs`'s one way in), with
/// everything about where the processor was. All 256 vectors are seen to, so none of them
/// can crash Theos, and every fault of the processor's says what it was. `float`: the
/// floating-point state as it was, which goes back with the rest.
pub fn handle(f: &mut Frame, float: &mut FloatState) {
    match f.vector as u8 {
        0 => fatal(f, "DIVIDE BY ZERO"),
        1 => {
            crate::user::fault(f, "DEBUG TRAP", None);
            note_stray("debug");
        }
        // (Hardware errors and watchdogs; nothing Theos can fix, so carry on.)
        2 => note_stray("NMI"),
        3 => {
            crate::user::fault(f, "BREAKPOINT", None);
            kprintln!("BREAKPOINT\n{}", f);
        }
        4 => fatal(f, "OVERFLOW"),
        5 => fatal(f, "BOUND RANGE EXCEEDED"),
        6 => fatal(f, "INVALID INSTRUCTION"),
        7 => fatal(f, "FPU NOT AVAILABLE"),
        // (On its own stack: see `load_tables`.)
        8 => panic!("DOUBLE FAULT\n{}", f),
        10 => fatal(f, "INVALID TSS"),
        11 => fatal(f, "SEGMENT NOT PRESENT"),
        12 => fatal(f, "STACK SEGMENT FAULT"),
        13 => general_protection(f),
        14 => page_fault(f),
        16 => fatal(f, "x87 FLOATING POINT ERROR"),
        17 => fatal(f, "ALIGNMENT CHECK"),
        18 => panic!("MACHINE CHECK (the processor reported a hardware error)\n{}", f),
        19 => simd_floating_point(f, float),
        20 => fatal(f, "VIRTUALIZATION EXCEPTION"),
        // (The rest of the processor's own thirty-two: none it sends as Theos sets it up.)
        9 | 15 | 21..=31 => fatal(f, "PROCESSOR EXCEPTION"),
        VEC_TIMER => timer(f),
        VEC_KEYBOARD => keyboard(),
        VEC_MOUSE => mouse(),
        // The old interrupt controllers' other lines, which nothing of Theos's uses.
        // Spurious IRQ 7: the PIC raises it without a real interrupt (no acknowledgement
        // then). Spurious IRQ 15: only the first PIC gets acknowledged.
        v if v == IRQ_BASE + 7 => {
            if pic_isr(PIC1_CMD) & 0x80 != 0 {
                eoi(7);
            }
            note_stray("IRQ 7");
        }
        v if v == IRQ_BASE + 15 => {
            if pic_isr(PIC2_CMD) & 0x80 != 0 {
                eoi(15);
            } else {
                unsafe { Port::<u8>::new(PIC1_CMD).write(0x20) };
            }
            note_stray("IRQ 15");
        }
        v if (IRQ_BASE..IRQ_BASE + 8).contains(&v) => {
            eoi(0);
            note_stray("PIC");
        }
        v if (IRQ_BASE + 8..IRQ_BASE + 16).contains(&v) => {
            eoi(8);
            note_stray("PIC 2");
        }
        // A halted core's wake-up call: nothing to do but take it.
        VEC_WAKE => lapic_eoi(),
        // Theos wants the app running on this core stopped (`user.rs`).
        crate::user::VEC_STOP => {
            lapic_eoi();
            crate::user::stop_here(f);
        }
        // The local APIC's own spurious interrupt: needs no acknowledgement.
        VEC_LAPIC_SPURIOUS => note_stray("APIC spurious"),
        // A device's own interrupt (`irq.rs`): its doorbell rung, nothing more here.
        v if crate::irq::owns(v) => {
            crate::irq::arrived(v);
            lapic_eoi();
        }
        // Any other vector (an interrupt the firmware set up): acknowledged at the APIC.
        _ => {
            lapic_eoi();
            note_stray("APIC");
        }
    }
}

/// A fault of the processor's that nothing can be done about: an app's is the app's alone
/// (`user::fault` doesn't come back then); in Theos itself, the crash screen.
fn fatal(f: &Frame, what: &'static str) -> ! {
    crate::user::fault(f, what, None);
    if x86::has_error_code(f.vector as u8) {
        panic!("{} (vector {}, code {:#x})\n{}", what, f.vector, f.error, f);
    }
    panic!("{} (vector {})\n{}", what, f.vector, f);
}

/// A model-specific register is being probed: a #GP on its RDMSR means "not here".
static MSR_PROBE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static MSR_FAULTED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Read a model-specific register that this processor may not have (another make or
/// generation, or an emulator): None instead of a crash.
pub fn rdmsr_safe(msr: u32) -> Option<u64> {
    without_interrupts(|| {
        MSR_FAULTED.store(false, Ordering::SeqCst);
        MSR_PROBE.store(true, Ordering::SeqCst);
        let (lo, hi): (u32, u32);
        unsafe { core::arch::asm!("rdmsr", in("ecx") msr, out("eax") lo, out("edx") hi, options(nostack)) };
        MSR_PROBE.store(false, Ordering::SeqCst);
        if MSR_FAULTED.swap(false, Ordering::SeqCst) {
            None
        } else {
            Some((hi as u64) << 32 | lo as u64)
        }
    })
}

/// Write a model-specific register that this processor may not have, or may refuse the value
/// for: false instead of a crash.
pub fn wrmsr_safe(msr: u32, v: u64) -> bool {
    without_interrupts(|| {
        MSR_FAULTED.store(false, Ordering::SeqCst);
        MSR_PROBE.store(true, Ordering::SeqCst);
        unsafe { core::arch::asm!("wrmsr", in("ecx") msr, in("eax") v as u32, in("edx") (v >> 32) as u32, options(nostack)) };
        MSR_PROBE.store(false, Ordering::SeqCst);
        !MSR_FAULTED.swap(false, Ordering::SeqCst)
    })
}

fn general_protection(f: &mut Frame) {
    // A probed RDMSR (0F 32) or WRMSR (0F 30) faulted: skip it and say so.
    if MSR_PROBE.load(Ordering::SeqCst) && matches!(unsafe { core::ptr::read_volatile(f.rip as *const [u8; 2]) }, [0x0f, 0x32] | [0x0f, 0x30]) {
        MSR_FAULTED.store(true, Ordering::SeqCst);
        f.rip += 2;
        return;
    }
    crate::user::fault(f, "GENERAL PROTECTION FAULT", None);
    panic!("GENERAL PROTECTION FAULT (code {:#x})\n{}", f.error, f);
}

fn page_fault(f: &Frame) {
    let address = x86::fault_address();
    crate::user::fault(f, "PAGE FAULT", Some(address));
    // (The processor's code for it: what was being done, and whether anything is there.)
    let doing = if f.error & 1 << 4 != 0 {
        "running"
    } else if f.error & 1 << 1 != 0 {
        "writing"
    } else {
        "reading"
    };
    let why = if f.error & 1 << 3 != 0 {
        "a page table with something wrong in it"
    } else if f.error & 1 != 0 {
        "memory that may not be used that way"
    } else {
        "memory that isn't there"
    };
    panic!("PAGE FAULT at {:#x}: {} {} (code {:#x})\n{}", address, doing, why, f.error, f);
}

fn timer(f: &mut Frame) {
    if TICKLESS.load(Ordering::Relaxed) {
        sync_ticks();
    } else {
        TICKS.fetch_add(1, Ordering::Relaxed);
    }
    TIMER_WAKES.fetch_add(1, Ordering::Relaxed);
    eoi(0);
    // A halted core waiting for this tick (the start-up screen's animation, on a
    // processor without MONITOR/MWAIT) is told.
    crate::smp::on_tick();
    // An app whose turn is over is sent back into Theos (`user.rs`). Otherwise: watched
    // work of Theos's own that has gone on too long is abandoned from here (the interrupt
    // is already answered; this doesn't return then).
    if !crate::user::on_tick(f) {
        crate::guard::check_overdue();
    }
}

/// On a worker core: its local APIC set to take the wake-up call and nothing else (its own
/// timer, thermal, counter, error and wired interrupts masked; the APIC on). False if the
/// processor's local APIC is switched off (then nothing can wake a halted core).
pub fn ap_wakeable() -> bool {
    if unsafe { Msr::new(0x1B).read() } & (1 << 11) == 0 {
        return false;
    }
    for off in [0x320u32, 0x330, 0x340, 0x350, 0x360, 0x370] {
        lapic_write(off, lapic_read(off) | 1 << 16);
    }
    lapic_write(0x80, 0); // takes every priority
    lapic_write(0xF0, (lapic_read(0xF0) & !0xFF) | VEC_LAPIC_SPURIOUS as u32 | 1 << 8);
    true
}

/// Whether cores can send each other interrupts at all (the first core's local APIC is on,
/// and its registers are reachable).
pub fn ipi_possible() -> bool {
    let base = unsafe { Msr::new(0x1B).read() };
    base & (1 << 11) != 0 && (base & (1 << 10) != 0 || LAPIC.load(Ordering::Relaxed) != 0)
}

/// Wake every other core that's halted (an interrupt to "all but me").
pub fn wake_others() {
    send_ipi(0, VEC_WAKE as u32 | 3 << 18);
}

fn keyboard() {
    let sc = unsafe { Port::<u8>::new(0x60).read() };
    ps2::on_key_byte(sc);
    eoi(1);
}

fn mouse() {
    let b = unsafe { Port::<u8>::new(0x60).read() };
    ps2::on_mouse_byte(b);
    eoi(12);
}

fn simd_floating_point(f: &Frame, float: &mut FloatState) {
    crate::user::fault(f, "SIMD FLOATING POINT ERROR", None);
    // In Theos itself. It can only be with floating-point settings that aren't Theos's
    // (Theos's own stop for nothing): a net under the two places that see to that, the one
    // way in (`x86.rs`) and an app's way back into Theos (`user.rs`). Theos's own settings
    // go back with the rest, and the instruction is done once more.
    if float.settings() & x86::FLOAT_SETTINGS != x86::FLOAT_SETTINGS {
        float.set_settings(x86::FLOAT_SETTINGS);
        return;
    }
    panic!("SIMD FLOATING POINT ERROR\n{}", f);
}

// ---- deep sleep ------------------------------------------------------------------------------

/// After deep sleep, on the first core: the local APIC passes the PIC's interrupts on again
/// (LINT0 as ExtINT, LINT1 as NMI, the APIC enabled), and the PIC and PIT as at start.
pub fn resume() {
    let base = unsafe { Msr::new(0x1B).read() };
    if base & (1 << 11) != 0 && base & (1 << 10) == 0 {
        let virt = LAPIC.load(Ordering::Relaxed);
        if virt != 0 {
            let reg = |off: u64| (virt + off) as *mut u32;
            unsafe {
                let svr = core::ptr::read_volatile(reg(0xF0));
                core::ptr::write_volatile(reg(0xF0), svr | 1 << 8);
                core::ptr::write_volatile(reg(0x350), 0x700);
                core::ptr::write_volatile(reg(0x360), 0x400);
            }
        }
    } else if base & (1 << 10) != 0 {
        unsafe {
            let mut svr = Msr::new(0x80F);
            let v = svr.read();
            svr.write(v | 1 << 8);
            Msr::new(0x835).write(0x700);
            Msr::new(0x836).write(0x400);
        }
    }
    quiet_lapic();
    unsafe { pic_init() };
    if APIC_MODE.load(Ordering::Relaxed) {
        // The same routes and timer as before (the I/O APIC forgot them).
        unsafe { pic_mask_all() };
        lapic_write(0xF0, lapic_read(0xF0) | 1 << 8);
        ioapic_program();
        lapic_timer_start();
    } else {
        unsafe { pit_init() };
    }
}

/// An inter-processor interrupt to the core with local APIC ID `id` (`low`: the ICR's low
/// word: delivery mode, level, vector).
pub fn send_ipi(id: u32, low: u32) {
    let base = unsafe { Msr::new(0x1B).read() };
    if base & (1 << 10) != 0 {
        unsafe { Msr::new(0x830).write((id as u64) << 32 | low as u64) };
        return;
    }
    let virt = LAPIC.load(Ordering::Relaxed);
    if virt == 0 {
        return;
    }
    // Two registers: nothing may send another in between (the timer's interrupt wakes
    // halted cores this way too).
    without_interrupts(|| unsafe {
        core::ptr::write_volatile((virt + 0x310) as *mut u32, id << 24);
        core::ptr::write_volatile((virt + 0x300) as *mut u32, low);
        // Wait until it's sent.
        for _ in 0..1_000_000 {
            if core::ptr::read_volatile((virt + 0x300) as *const u32) & (1 << 12) == 0 {
                break;
            }
            core::hint::spin_loop();
        }
    });
}
