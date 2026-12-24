//! How far the start has got: on the screen as it goes, and in a file on the boot drive.
//!
//! A firmware can stop for good inside any call the loader makes of it, and then all there is
//! to see is what was on the screen: nothing, before 23 December 2026, when a Dell Latitude
//! E6530 showed a black screen started by UEFI and nobody could tell why. So each step is
//! said before it's begun: a line of text while the firmware can still write one, and squares
//! in the lower left corner from when the screen is Theos's (one more for each step; the
//! kernel goes on with them until its own picture covers them, `bootscreen::reached`).
//!
//! The steps are also written into `boot/loader.txt`, when that file is there: only a drive
//! that's being tried has it (`tools/update-stick.sh` puts it beside a new loader), and
//! nothing is written to any other. It's written over in place and never grows: this start's
//! steps in its first half, the start's before in its second.

use alloc::format;
use core::ffi::c_void;

use crate::arch;
use crate::efi;
use crate::uefi::*;

/// Half of `boot/loader.txt`: one start's steps.
const HALF: usize = 2048;

struct Trail {
    file: *mut File,
    text: [u8; 2 * HALF],
    used: usize,
    /// The processor's count when the loader began, and in a millisecond.
    began: u64,
    per_ms: u64,
}

static mut TRAIL: Trail = Trail { file: core::ptr::null_mut(), text: [b' '; 2 * HALF], used: 0, began: 0, per_ms: 1 };

fn trail() -> &'static mut Trail {
    unsafe { &mut *core::ptr::addr_of_mut!(TRAIL) }
}

/// The loader has begun; `root` is the volume it came from.
pub fn begin(root: *mut File) {
    let t = trail();
    let a = arch::ticks();
    (efi().bs().stall)(5_000);
    t.per_ms = ((arch::ticks() - a) / 5).max(1);
    t.began = a;
    let name: alloc::vec::Vec<u16> = "boot\\loader.txt\0".encode_utf16().collect();
    let mut f: *mut File = core::ptr::null_mut();
    unsafe {
        // (Opened to read and to write, never made.)
        if ((*root).open)(root, &mut f, name.as_ptr(), 3, 0) != SUCCESS {
            return;
        }
        let mut old = [b' '; HALF];
        let mut len = HALF;
        // (Only a file as long as all that's written into it: it must never grow.)
        let mut info = [0u64; 64];
        let mut size = core::mem::size_of_val(&info);
        let long = ((*f).get_info)(f, &FILE_INFO, &mut size, info.as_mut_ptr() as *mut c_void) == SUCCESS && info[1] >= 2 * HALF as u64;
        if !long || ((*f).read)(f, &mut len, old.as_mut_ptr() as *mut c_void) != SUCCESS {
            ((*f).close)(f);
            return;
        }
        t.text[HALF..].copy_from_slice(&old);
        t.file = f;
    }
    note("Theos's boot loader began");
}

/// A step for the file alone.
pub fn note(words: &str) {
    let t = trail();
    if t.file.is_null() {
        return;
    }
    let ms = (arch::ticks() - t.began) / t.per_ms;
    let line = format!("{:>6} ms  {}\r\n", ms, words);
    let n = line.len().min(HALF - t.used);
    t.text[t.used..t.used + n].copy_from_slice(&line.as_bytes()[..n]);
    t.used += n;
    unsafe {
        let mut len = t.text.len();
        if ((*t.file).set_position)(t.file, 0) != SUCCESS || ((*t.file).write)(t.file, &mut len, t.text.as_ptr() as *const c_void) != SUCCESS || ((*t.file).flush)(t.file) != SUCCESS {
            // (A drive that can't be written to: no more of it.)
            t.file = core::ptr::null_mut();
        }
    }
}

/// A step that's about to begin: on the screen, always on the same line, and in the file.
pub fn step(words: &str) {
    say(words);
    note(words);
}

/// On the screen alone.
pub fn say(words: &str) {
    efi().print(&format!("\r  Starting Theos: {:<52}", words));
}

/// The file is closed: nothing more is written to the drive.
pub fn end() {
    let t = trail();
    if !t.file.is_null() {
        unsafe { ((*t.file).close)(t.file) };
        t.file = core::ptr::null_mut();
    }
}

/// The first screen's picture: where it is in memory, its pixels a row and its rows.
static mut PICTURE: (u64, u32, u32) = (0, 0, 0);

pub fn picture(at: u64, row: u32, rows: u32) {
    unsafe { *core::ptr::addr_of_mut!(PICTURE) = (at, row, rows) };
}

/// The squares, by how far it's got: the screen is Theos's, about to leave the firmware, and
/// out of it. (The kernel goes on: 4 it has begun, 5 its memory is ready, 6 it knows what
/// computer this is; then its own picture.)
pub const SCREEN: u32 = 1;
pub const LEAVING: u32 = 2;
pub const LEFT_FIRMWARE: u32 = 3;

/// `n` squares in the picture's lower left corner (red: the loader has made a mistake and
/// can't go on). Nothing of the firmware's is used.
pub fn squares(n: u32, red: bool) {
    let (at, row, rows) = unsafe { *core::ptr::addr_of!(PICTURE) };
    let side = rows / 60;
    if at == 0 || side == 0 || row < side * 2 * (n + 1) {
        return;
    }
    let colour = if red { 0x00d0_3030u32 } else { 0x0090_a0b0 };
    for k in 0..n {
        for y in 0..side {
            for x in 0..side {
                let i = (rows - side * 2 + y) as u64 * row as u64 + (side + k * side * 2 + x) as u64;
                unsafe { ((at + i * 4) as *mut u32).write_volatile(colour) };
            }
        }
    }
}
