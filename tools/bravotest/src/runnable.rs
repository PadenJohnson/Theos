//! Memory that may be run, for Bravo's machine code on the computer a tool runs on (Linux on
//! an ARM or x86 processor): `bravotest`'s, and acpitest's for the ACPI part as the kernel
//! runs it. Included by `#[path]`.

use std::path::Path;

/// Memory that may be run, for programs' machine code: one long stretch asked of Linux
/// the first time, handed out a piece after another and never taken back (the tool makes
/// machine code for tens of thousands of little programs, and ends).
static RUNNABLE: std::sync::Mutex<(usize, usize)> = std::sync::Mutex::new((0, 0));
const RUNNABLE_ALL: usize = 512 << 20;

#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64")))]
pub fn runnable(bytes: &[u8]) -> Option<usize> {
    let mut all = RUNNABLE.lock().ok()?;
    if all.0 == 0 {
        // mmap(nowhere in particular, so long, to read, write and run, its own and of no file)
        let at: isize;
        #[cfg(target_arch = "aarch64")]
        unsafe {
            std::arch::asm!("svc 0", in("x8") 222usize, inlateout("x0") 0usize => at, in("x1") RUNNABLE_ALL, in("x2") 7usize, in("x3") 0x4022usize, in("x4") -1isize, in("x5") 0usize);
        }
        #[cfg(target_arch = "x86_64")]
        unsafe {
            std::arch::asm!("syscall", inlateout("rax") 9isize => at, in("rdi") 0usize, in("rsi") RUNNABLE_ALL, in("rdx") 7usize, in("r10") 0x4022usize, in("r8") -1isize, in("r9") 0usize, out("rcx") _, out("r11") _);
        }
        if at <= 0 {
            return None;
        }
        *all = (at as usize, at as usize + RUNNABLE_ALL);
    }
    let at = (all.0 + 15) & !15;
    if at + bytes.len() > all.1 {
        return None;
    }
    all.0 = at + bytes.len();
    // (`BRAVO_DUMP=FOLDER`: each program's machine code also written there, named by where
    // it's put in memory, for a disassembler and a profiler's addresses.)
    if let Ok(folder) = std::env::var("BRAVO_DUMP") {
        let _ = std::fs::write(Path::new(&folder).join(format!("code-{:x}.bin", at)), bytes);
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
        // (An ARM processor keeps what it's about to run apart from what's been written:
        // it's told the two are to be made the same there.)
        #[cfg(target_arch = "aarch64")]
        {
            let (from, to) = (at & !15, at + bytes.len());
            let mut p = from;
            while p < to {
                std::arch::asm!("dc cvau, {0}", in(reg) p);
                p += 16;
            }
            std::arch::asm!("dsb ish");
            p = from;
            while p < to {
                std::arch::asm!("ic ivau, {0}", in(reg) p);
                p += 16;
            }
            std::arch::asm!("dsb ish", "isb");
        }
    }
    Some(at)
}

#[cfg(not(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64"))))]
pub fn runnable(_bytes: &[u8]) -> Option<usize> {
    None
}
