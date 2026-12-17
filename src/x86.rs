//! The PC's processor as Theos uses it directly: its tables (segments, task state,
//! interrupts), the one way every interrupt comes in, its registers and ports, and its page
//! tables.
//!
//! Until December 2026 this was the `x86_64` library and the compiler's own experimental
//! way of writing interrupt handlers (`extern "x86-interrupt"`). It's Theos's own now, and
//! made the way Theos's ARM side already was (`arch/aarch64/interrupts.rs`):
//!
//! - **One way in.** Each of the 256 interrupt vectors has a stub of two or three
//!   instructions (`theos_vectors`) that says which it is and goes to one piece of code.
//!   That saves every register the processor has in ordinary use (the general ones and the
//!   whole floating-point and vector state) into one `Frame`, gives Theos its own
//!   floating-point settings, and calls one Rust function, `interrupts::handle`. So every
//!   handler is ordinary Rust, sees the whole frame (the crash screen shows all of it), and
//!   an interrupt that arrives while an app is running never runs with the app's
//!   floating-point settings.
//! - **Tables as plain data.** A core's segment table is seven numbers, its task state 104
//!   bytes, the interrupt table 256 entries of 16 bytes, each written here from the
//!   processor manual's layout; `tools/basetest` checks them against the manual's own
//!   numbers on whatever computer Theos is built on.
//! - **Page tables walked by one small function**, used for device memory (`mmio.rs`) and
//!   wherever an address is looked up.
//!
//! The first part of this file is arithmetic and layouts only, and builds on any computer
//! (for the test). The second part is the processor's own instructions, and is the PC's.
//!
//! What it deliberately doesn't do: save the upper halves of the 256-bit vector registers.
//! Nothing in Theos or its apps uses them yet (AVX is switched on, and only the AES code
//! uses the wider encodings, on the 128-bit registers); the day something does, the save
//! below becomes XSAVE.

// ---- segments ---------------------------------------------------------------------------

/// Where each segment is in a core's table (the numbers a segment register holds).
pub const KERNEL_CODE: u16 = 0x08;
pub const KERNEL_DATA: u16 = 0x10;
pub const TASK_STATE: u16 = 0x18;
/// An app's (ring 3: the low two bits say so).
pub const USER_DATA: u16 = 0x28 | 3;
pub const USER_CODE: u16 = 0x30 | 3;

/// A core's task state: the stack the processor takes when something brings it out of an
/// app (`rsp0`), and the stack a double fault gets (`ist1`), so that even running out of
/// stack still shows the crash screen. 104 bytes, as the processor reads them:
/// bytes 4..12 `rsp0`, 36..44 the first of seven stacks for chosen interrupts, 102..104
/// where the table of allowed ports starts (the end: there is none).
#[repr(C, align(16))]
pub struct TaskState(pub [u32; 26]);

impl TaskState {
    pub const fn new(rsp0: u64, double_fault_stack: u64) -> TaskState {
        let mut t = [0u32; 26];
        t[1] = rsp0 as u32;
        t[2] = (rsp0 >> 32) as u32;
        t[9] = double_fault_stack as u32;
        t[10] = (double_fault_stack >> 32) as u32;
        t[25] = 104 << 16;
        TaskState(t)
    }

    /// A new stack for coming out of an app (the core has been started again).
    pub fn set_rsp0(&mut self, rsp0: u64) {
        self.0[1] = rsp0 as u32;
        self.0[2] = (rsp0 >> 32) as u32;
    }
}

/// A core's segment table for a task state at `task_state`: nothing, Theos's code, Theos's
/// data, the task state (two places), an app's data, an app's code.
///
/// In 64-bit mode a code or data segment says almost nothing (no start, no end): what's
/// left is whose it is (ring 0 or 3), that it's there, and for code that it's 64-bit.
pub const fn segments(task_state: u64) -> [u64; 7] {
    const LIMIT: u64 = 0xFFFF | 0xF << 48; // (all of memory, as ever; ignored)
    const PRESENT: u64 = 1 << 47;
    const CODE_OR_DATA: u64 = 1 << 44;
    const RING3: u64 = 3 << 45;
    const PAGES: u64 = 1 << 55;
    // (Code: executable, readable, "accessed" already so the processor needn't write it.)
    const CODE: u64 = LIMIT | PRESENT | CODE_OR_DATA | PAGES | 0xB << 40 | 1 << 53;
    // (Data: writable, accessed; 32-bit operands by default, as every system sets it.)
    const DATA: u64 = LIMIT | PRESENT | CODE_OR_DATA | PAGES | 0x3 << 40 | 1 << 54;
    // (The task state's entry: where it is, how long (103: its last byte), "a 64-bit task
    // state that isn't in use", there.)
    let low = 103 | (task_state & 0xFF_FFFF) << 16 | 0x9 << 40 | PRESENT | (task_state >> 24 & 0xFF) << 56;
    [0, CODE, DATA, low, task_state >> 32, DATA | RING3, CODE | RING3]
}

/// One core's own tables, kept together (and kept for good: the processor goes on reading
/// them). A page to themselves, so that page table isolation (`pti.rs`) can show an app
/// these and nothing beside them.
#[repr(C, align(4096))]
pub struct CoreTables {
    pub segments: [u64; 7],
    pub task_state: TaskState,
}

// ---- interrupts ---------------------------------------------------------------------------

/// One entry of the interrupt table: where the processor goes for one vector.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Gate {
    low: u16,
    segment: u16,
    stack: u8,
    kind: u8,
    mid: u16,
    high: u32,
    zero: u32,
}

impl Gate {
    /// To `handler`, in Theos's code segment, with interrupts held off on the way in.
    /// `stack`: 0 for the stack in use (or the core's own, coming out of an app), 1 for the
    /// task state's first chosen stack. `from_app`: an app may ask for it itself (`int`).
    pub const fn new(handler: u64, stack: u8, from_app: bool) -> Gate {
        Gate {
            low: handler as u16,
            segment: KERNEL_CODE,
            stack,
            // (There; ring 3 may call it or only ring 0; "an interrupt gate".)
            kind: 0x80 | if from_app { 3 << 5 } else { 0 } | 0xE,
            mid: (handler >> 16) as u16,
            high: (handler >> 32) as u32,
            zero: 0,
        }
    }
}

/// The exceptions for which the processor itself puts a code on the stack before going to
/// the handler (the stubs put a zero there for every other vector, so `Frame` is one shape).
pub const fn has_error_code(vector: u8) -> bool {
    matches!(vector, 8 | 10..=14 | 17 | 21 | 29 | 30)
}

/// Everything about where the processor was when an interrupt came: saved by the one way
/// in, given to the handler, and put back when the handler returns. A handler may change it
/// (where to go on from: `rip`).
#[repr(C)]
pub struct Frame {
    pub rax: u64,
    pub rbx: u64,
    pub rcx: u64,
    pub rdx: u64,
    pub rsi: u64,
    pub rdi: u64,
    pub rbp: u64,
    pub r8: u64,
    pub r9: u64,
    pub r10: u64,
    pub r11: u64,
    pub r12: u64,
    pub r13: u64,
    pub r14: u64,
    pub r15: u64,
    /// Which of the 256.
    pub vector: u64,
    /// The processor's code for it (zero where it gives none).
    pub error: u64,
    /// The instruction it was at (or after), its code segment (the low two bits: 3 in an
    /// app, 0 in Theos), its flags, its stack and stack segment.
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub rsp: u64,
    pub ss: u64,
}

impl Frame {
    /// Whether it came while an app was running (ring 3).
    pub fn in_app(&self) -> bool {
        self.cs & 3 == 3
    }
}

/// The floating-point and vector state as it was when an interrupt came (the processor's
/// own 512-byte layout for it, `fxsave`): put back when the handler returns, so a handler
/// that changes it changes what the interrupted code goes on with.
#[repr(C, align(16))]
pub struct FloatState(pub [u8; 512]);

/// Theos's own floating-point settings (the processor's MXCSR register): every exception
/// quiet, rounding to nearest, as a program starts.
pub const FLOAT_SETTINGS: u32 = 0x1F80;

impl FloatState {
    /// Its settings (rounding, and which exceptions stop the program): bytes 24..28.
    pub fn settings(&self) -> u32 {
        u32::from_le_bytes([self.0[24], self.0[25], self.0[26], self.0[27]])
    }
    pub fn set_settings(&mut self, settings: u32) {
        self.0[24..28].copy_from_slice(&settings.to_le_bytes());
    }
}

impl core::fmt::Display for Frame {
    /// Where it was and every register, in lines short enough for a small screen (the crash
    /// screen shows them, for a photo of it to be enough to go on).
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        writeln!(f, "at {:#x} (code segment {:#x}), stack {:#x}, flags {:#x}", self.rip, self.cs, self.rsp, self.rflags)?;
        writeln!(f, "rax {:x} rbx {:x} rcx {:x} rdx {:x}", self.rax, self.rbx, self.rcx, self.rdx)?;
        writeln!(f, "rsi {:x} rdi {:x} rbp {:x} r8 {:x}", self.rsi, self.rdi, self.rbp, self.r8)?;
        writeln!(f, "r9 {:x} r10 {:x} r11 {:x} r12 {:x}", self.r9, self.r10, self.r11, self.r12)?;
        write!(f, "r13 {:x} r14 {:x} r15 {:x}", self.r13, self.r14, self.r15)
    }
}

// ---- page tables --------------------------------------------------------------------------

/// The PC's page tables: four levels of 512 entries, each entry the address of the next
/// table (or of the memory itself, at the last level or where an entry says "big") and what
/// may be done there.
pub mod page {
    pub const PRESENT: u64 = 1;
    pub const WRITABLE: u64 = 1 << 1;
    #[allow(dead_code)]
    pub const USER: u64 = 1 << 2;
    /// With `NO_CACHE` and `PAT`, an index into the processor's table of ways to cache
    /// (the PAT, register 0x277): 1 here, 2 for `NO_CACHE`, 4 for `PAT`.
    pub const WRITE_THROUGH: u64 = 1 << 3;
    pub const NO_CACHE: u64 = 1 << 4;
    /// In a last-level entry (4 KiB of memory). The same bit in a higher entry means `BIG`.
    pub const PAT: u64 = 1 << 7;
    pub const BIG: u64 = 1 << 7;
    /// The address in an entry.
    pub const ADDRESS: u64 = 0x000F_FFFF_FFFF_F000;

    fn index(virt: u64, level: u32) -> u64 {
        (virt >> (12 + 9 * (level - 1))) & 511
    }

    /// The entry that says where `virt` is, and its level (1: 4 KiB; 2: 2 MiB; 3: 1 GiB),
    /// in the tables that start at `root`; `None` if nothing is there. All memory is
    /// reached at its address plus `direct`.
    ///
    /// # Safety
    /// `root` must be a page table, reached with its tables at `direct`.
    pub unsafe fn lookup(root: u64, direct: u64, virt: u64) -> Option<(u64, u32)> {
        let mut table = root;
        let mut level = 4;
        loop {
            let entry = unsafe { *((table + direct + index(virt, level) * 8) as *const u64) };
            if entry & PRESENT == 0 {
                return None;
            }
            if level == 1 || entry & BIG != 0 {
                return Some((entry, level));
            }
            table = entry & ADDRESS;
            level -= 1;
        }
    }

    /// The physical address `virt` is at, by such an entry.
    pub fn address((entry, level): (u64, u32), virt: u64) -> u64 {
        let size = 1u64 << (12 + 9 * (level - 1));
        (entry & ADDRESS & !(size - 1)) + (virt & (size - 1))
    }

    /// Put the 4 KiB at `phys` at `virt`, with `flags` (`PRESENT` and the rest). Tables on
    /// the way that aren't there yet are made from `new_table`, which gives the physical
    /// address of an empty (zeroed) page each time it's asked, or `None` when there's no
    /// memory. Says what's wrong if it can't.
    ///
    /// # Safety
    /// As `lookup`; and what's put there must be right to reach that way.
    pub unsafe fn map(root: u64, direct: u64, virt: u64, phys: u64, flags: u64, new_table: &mut dyn FnMut() -> Option<u64>) -> Result<(), &'static str> {
        let mut table = root;
        for level in [4, 3, 2] {
            let at = (table + direct + index(virt, level) * 8) as *mut u64;
            let entry = unsafe { *at };
            if entry & PRESENT == 0 {
                let Some(new) = new_table() else { return Err("no memory for a page table") };
                unsafe { *at = new | PRESENT | WRITABLE };
                table = new;
            } else if entry & BIG != 0 {
                return Err("a big page is already there");
            } else {
                // (Whatever the last level allows must be allowed on the way to it.)
                unsafe { *at = entry | WRITABLE };
                table = entry & ADDRESS;
            }
        }
        let at = (table + direct + index(virt, 1) * 8) as *mut u64;
        if unsafe { *at } & PRESENT != 0 {
            return Err("something is already there");
        }
        unsafe { *at = (phys & ADDRESS) | flags };
        Ok(())
    }
}

// ---- the processor's own instructions (the PC only) ---------------------------------------

#[cfg(target_arch = "x86_64")]
pub use pc::*;

#[cfg(target_arch = "x86_64")]
mod pc {
    use super::{CoreTables, FloatState, Frame, Gate, TaskState};
    use core::arch::{asm, global_asm};
    use core::marker::PhantomData;

    // The 256 stubs, sixteen bytes apart, and the one way in they all go to. A stub: a zero
    // where the processor put no code of its own, the vector's number, and away. (The
    // number is written as the instruction's bytes, 0x68 and four bytes of number: "push"
    // with a name after it could be read as "push what's in memory there".) The rest:
    // every general register saved (`Frame`, lowest address first), then room for the
    // floating-point and vector state below it, saved too (512 bytes, at an address that
    // divides by 16; `rbp` keeps the frame's place, and a called function keeps `rbp`).
    // Theos's own floating-point settings for the handler (an app's may be the
    // processor's at this moment), then the handler, and everything put back. With page
    // table isolation on (`pti.rs`), the first thing after the registers are saved (on a
    // stack the shadow tables have) is the full tables, if it came from a shadow (CR3's bit
    // 12), and the last before going back to an app is its shadow. All of this is in
    // `.text.theos_entry`, the code an app's shadow tables hold.
    global_asm!(
        ".section .text.theos_entry, \"ax\"",
        ".balign 16",
        ".global theos_vectors",
        "theos_vectors:",
        ".set v, 0",
        ".rept 256",
        ".balign 16",
        ".if (v == 8) || ((v >= 10) && (v <= 14)) || (v == 17) || (v == 21) || (v == 29) || (v == 30)",
        ".else",
        "push 0",
        ".endif",
        ".byte 0x68",
        ".long v",
        "jmp theos_interrupt_in",
        ".set v, v + 1",
        ".endr",
        ".balign 16",
        "theos_interrupt_in:",
        "cld",
        "push r15",
        "push r14",
        "push r13",
        "push r12",
        "push r11",
        "push r10",
        "push r9",
        "push r8",
        "push rbp",
        "push rdi",
        "push rsi",
        "push rdx",
        "push rcx",
        "push rbx",
        "push rax",
        "cmp byte ptr [rip + theos_pti_on], 0",
        "je .Ltheos_full",
        "mov rax, cr3",
        "btr rax, 12",
        "jnc .Ltheos_full",
        "mov cr3, rax",
        ".Ltheos_full:",
        "mov rbp, rsp",
        "sub rsp, 512",
        "and rsp, -16",
        "fxsave64 [rsp]",
        "ldmxcsr dword ptr [rip + theos_float_settings]",
        "mov rdi, rbp",
        "mov rsi, rsp",
        "call theos_interrupt",
        "fxrstor64 [rsp]",
        "mov rsp, rbp",
        // (Back to an app: its shadow. The saved code segment's low bits say ring 3.)
        "cmp byte ptr [rip + theos_pti_on], 0",
        "je .Ltheos_back",
        "test byte ptr [rsp + 144], 3",
        "jz .Ltheos_back",
        "mov rax, cr3",
        "bts rax, 12",
        "mov cr3, rax",
        ".Ltheos_back:",
        "pop rax",
        "pop rbx",
        "pop rcx",
        "pop rdx",
        "pop rsi",
        "pop rdi",
        "pop rbp",
        "pop r8",
        "pop r9",
        "pop r10",
        "pop r11",
        "pop r12",
        "pop r13",
        "pop r14",
        "pop r15",
        "add rsp, 16",
        "iretq",
        // (`FLOAT_SETTINGS`, where `ldmxcsr` can read it: here and in `user.rs`.)
        ".section .rodata.theos_float_settings, \"a\"",
        ".balign 4",
        ".global theos_float_settings",
        "theos_float_settings:",
        ".long 0x1F80",
        ".text",
    );

    extern "C" {
        static theos_vectors: u8;
    }

    /// Where the processor goes for vector `v` (its stub).
    pub fn stub(v: u8) -> u64 {
        (&raw const theos_vectors) as u64 + 16 * v as u64
    }

    /// From the one way in: on to Theos's handlers.
    #[no_mangle]
    extern "C" fn theos_interrupt(frame: &mut Frame, float: &mut FloatState) {
        crate::interrupts::handle(frame, float);
    }

    /// The interrupt table every core shares (a page of its own: see `CoreTables`).
    #[repr(C, align(4096))]
    pub struct InterruptTable(pub [Gate; 256]);

    impl InterruptTable {
        /// Every vector to its stub (the double fault's on the task state's own stack),
        /// and then `others` put in their places: (vector, where to go, whether an app may
        /// ask for it).
        pub fn new(others: &[(u8, u64, bool)]) -> InterruptTable {
            let mut t = InterruptTable([Gate::new(0, 0, false); 256]);
            for v in 0..=255u8 {
                t.0[v as usize] = Gate::new(stub(v), (v == 8) as u8, false);
            }
            for &(v, to, from_app) in others {
                t.0[v as usize] = Gate::new(to, 0, from_app);
            }
            t
        }
    }

    /// What `lgdt` and `lidt` are given: how long a table is (less one) and where.
    #[repr(C, packed)]
    struct TablePointer {
        limit: u16,
        base: u64,
    }

    /// Use this interrupt table from now on, on this core.
    pub fn load_interrupts(t: &'static InterruptTable) {
        let p = TablePointer { limit: (core::mem::size_of::<InterruptTable>() - 1) as u16, base: t as *const _ as u64 };
        unsafe { asm!("lidt [{}]", in(reg) &p, options(readonly, nostack, preserves_flags)) };
    }

    /// No interrupt table at all: the next interrupt or fault restarts the computer (the
    /// last way to restart one that offers no other).
    ///
    /// # Safety
    /// Nothing works after this.
    pub unsafe fn no_interrupts_at_all() {
        let p = TablePointer { limit: 0, base: 0 };
        unsafe { asm!("lidt [{}]", in(reg) &p, options(readonly, nostack, preserves_flags)) };
    }

    impl CoreTables {
        pub fn new(rsp0: u64, double_fault_stack: u64) -> CoreTables {
            CoreTables { segments: [0; 7], task_state: TaskState::new(rsp0, double_fault_stack) }
        }

        /// Use these tables from now on, on this core: the segment table (written again
        /// first, which also marks the task state as not in use, as it has to be to be
        /// loaded), every segment register, and the task state.
        pub fn load(&'static mut self) {
            self.segments = super::segments(&raw const self.task_state as u64);
            let p = TablePointer { limit: (core::mem::size_of_val(&self.segments) - 1) as u16, base: self.segments.as_ptr() as u64 };
            unsafe {
                asm!("lgdt [{}]", in(reg) &p, options(readonly, nostack, preserves_flags));
                // (The code segment can only be changed by going somewhere: a far return
                // to the next line.)
                asm!(
                    "push {code}",
                    "lea {tmp}, [rip + 2f]",
                    "push {tmp}",
                    "retfq",
                    "2:",
                    code = in(reg) super::KERNEL_CODE as u64,
                    tmp = out(reg) _,
                    options(preserves_flags),
                );
                asm!(
                    "mov ss, {0:x}",
                    "mov ds, {0:x}",
                    "mov es, {0:x}",
                    in(reg) super::KERNEL_DATA,
                    options(nostack, preserves_flags),
                );
                asm!("ltr {0:x}", in(reg) super::TASK_STATE, options(nostack, preserves_flags));
            }
        }
    }

    // ---- interrupts on and off ----------------------------------------------------------------

    /// Stop until the next interrupt.
    #[inline]
    pub fn hlt() {
        unsafe { asm!("hlt", options(nomem, nostack, preserves_flags)) };
    }

    pub mod irq {
        use core::arch::asm;

        #[inline]
        pub fn enable() {
            unsafe { asm!("sti", options(nomem, nostack)) };
        }
        #[inline]
        pub fn disable() {
            unsafe { asm!("cli", options(nomem, nostack)) };
        }
        /// Let interrupts in and stop until one comes, with no moment between the two in
        /// which one could come and be missed (the processor lets none in until the
        /// instruction after `sti` has begun).
        #[inline]
        pub fn enable_and_hlt() {
            unsafe { asm!("sti", "hlt", options(nomem, nostack)) };
        }
        /// Whether interrupts are let in at this moment.
        #[inline]
        pub fn enabled() -> bool {
            let flags: u64;
            unsafe { asm!("pushfq", "pop {}", out(reg) flags, options(nomem, preserves_flags)) };
            flags & 1 << 9 != 0
        }
    }

    /// Run `f` with interrupts held off (as they were, afterwards).
    #[inline]
    pub fn without_interrupts<R>(f: impl FnOnce() -> R) -> R {
        let were = irq::enabled();
        if were {
            irq::disable();
        }
        let r = f();
        if were {
            irq::enable();
        }
        r
    }

    /// An interrupt asked for by the program itself (for trying what an unexpected one
    /// does).
    ///
    /// # Safety
    /// Whatever handles vector `N` runs.
    pub unsafe fn interrupt<const N: u8>() {
        unsafe { asm!("int {n}", n = const N, options(nomem, nostack)) };
    }

    // ---- registers ------------------------------------------------------------------------------

    /// One of the processor's model-specific registers.
    ///
    /// # Safety
    /// One this processor hasn't got is a fault (`interrupts::rdmsr_safe` for those).
    #[inline]
    pub unsafe fn rdmsr(register: u32) -> u64 {
        let (lo, hi): (u32, u32);
        unsafe { asm!("rdmsr", in("ecx") register, out("eax") lo, out("edx") hi, options(nomem, nostack, preserves_flags)) };
        (hi as u64) << 32 | lo as u64
    }

    /// # Safety
    /// As `rdmsr`; and these registers change how the processor behaves.
    #[inline]
    pub unsafe fn wrmsr(register: u32, value: u64) {
        unsafe { asm!("wrmsr", in("ecx") register, in("eax") value as u32, in("edx") (value >> 32) as u32, options(nomem, nostack, preserves_flags)) };
    }

    /// The same register by its number, kept (`Msr::new(0x1B).read()`).
    pub struct Msr(u32);

    impl Msr {
        pub const fn new(register: u32) -> Msr {
            Msr(register)
        }
        /// # Safety
        /// As `rdmsr`.
        #[inline]
        pub unsafe fn read(&self) -> u64 {
            unsafe { rdmsr(self.0) }
        }
        /// # Safety
        /// As `wrmsr`.
        #[inline]
        pub unsafe fn write(&mut self, value: u64) {
            unsafe { wrmsr(self.0, value) }
        }
    }

    /// The address a page fault was about.
    #[inline]
    pub fn fault_address() -> u64 {
        let v: u64;
        unsafe { asm!("mov {}, cr2", out(reg) v, options(nomem, nostack, preserves_flags)) };
        v
    }

    /// Where the page tables in use start (a physical address).
    #[inline]
    pub fn page_tables() -> u64 {
        let v: u64;
        unsafe { asm!("mov {}, cr3", out(reg) v, options(nomem, nostack, preserves_flags)) };
        v & super::page::ADDRESS
    }

    /// Forget everything the processor remembers about the page tables (it's been changed
    /// under it).
    #[inline]
    pub fn forget_pages() {
        unsafe { asm!("mov {0}, cr3", "mov cr3, {0}", out(reg) _, options(nostack, preserves_flags)) };
    }

    /// Forget what it remembers about one address.
    #[inline]
    pub fn forget_page(virt: u64) {
        unsafe { asm!("invlpg [{}]", in(reg) virt, options(nostack, preserves_flags)) };
    }

    // ---- ports --------------------------------------------------------------------------------

    /// What can be read from and written to a port: a byte, two, or four.
    pub trait PortValue: Copy {
        /// # Safety
        /// A port is a device's.
        unsafe fn read(port: u16) -> Self;
        /// # Safety
        /// A port is a device's.
        unsafe fn write(port: u16, value: Self);
    }

    impl PortValue for u8 {
        #[inline]
        unsafe fn read(port: u16) -> u8 {
            let v: u8;
            unsafe { asm!("in al, dx", in("dx") port, out("al") v, options(nomem, nostack, preserves_flags)) };
            v
        }
        #[inline]
        unsafe fn write(port: u16, value: u8) {
            unsafe { asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack, preserves_flags)) };
        }
    }

    impl PortValue for u16 {
        #[inline]
        unsafe fn read(port: u16) -> u16 {
            let v: u16;
            unsafe { asm!("in ax, dx", in("dx") port, out("ax") v, options(nomem, nostack, preserves_flags)) };
            v
        }
        #[inline]
        unsafe fn write(port: u16, value: u16) {
            unsafe { asm!("out dx, ax", in("dx") port, in("ax") value, options(nomem, nostack, preserves_flags)) };
        }
    }

    impl PortValue for u32 {
        #[inline]
        unsafe fn read(port: u16) -> u32 {
            let v: u32;
            unsafe { asm!("in eax, dx", in("dx") port, out("eax") v, options(nomem, nostack, preserves_flags)) };
            v
        }
        #[inline]
        unsafe fn write(port: u16, value: u32) {
            unsafe { asm!("out dx, eax", in("dx") port, in("eax") value, options(nomem, nostack, preserves_flags)) };
        }
    }

    /// One of the PC's ports (`port.rs`).
    pub struct Port<T>(u16, PhantomData<T>);

    impl<T: PortValue> Port<T> {
        pub const fn new(port: u16) -> Port<T> {
            Port(port, PhantomData)
        }
        /// # Safety
        /// A port is a device's: reading one can change what the device does.
        #[inline]
        pub unsafe fn read(&mut self) -> T {
            unsafe { T::read(self.0) }
        }
        /// # Safety
        /// A port is a device's.
        #[inline]
        pub unsafe fn write(&mut self, value: T) {
            unsafe { T::write(self.0, value) }
        }
    }
}
