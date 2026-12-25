//! A program in Bravo carried ready made in another program's own code: the kernel's parts
//! (`parts.rs`), and the PDF reader's in the docs program (`apps/docs/src/pdfpart.rs`). It's made
//! ready when Theos is built (`build.rs` runs `bravoc`, from `tools/bravotest`: read, checked,
//! made instructions and machine code for this processor): its bytes (`bravo/image.rs`) are among
//! the data of what carries it, and its machine code (once: the bytes only say how long it is and
//! a sum of it) among its code, where code may run. It's read back the first time it's asked.

use alloc::string::String;

use crate::bravo::code::Code;
use crate::bravo::run;
use crate::sync::Mutex;

/// A program carried: its name, its bytes made ready, its machine code where it is in the code
/// of what carries it, and the program once it's been read back (None: not yet; then None if it
/// couldn't be), with its constants once they're worked out.
pub struct Part {
    pub name: &'static str,
    pub made: &'static [u8],
    pub code: fn() -> &'static [u8],
    pub ready: Mutex<Option<Option<(Code, run::Kept)>>>,
}

/// One carried: its program's bytes among the data here, and its machine code among the code
/// (`.text`), on a sixteen-byte boundary, between two marks.
macro_rules! part {
    ($part:ident, $name:literal, $start:ident, $end:ident) => {
        core::arch::global_asm!(concat!(
            ".pushsection .text.theos_parts, \"ax\"\n",
            ".balign 16\n",
            ".globl ", stringify!($start), "\n",
            stringify!($start), ":\n",
            ".incbin \"", env!("THEOS_PARTS"), "/", $name, ".code\"\n",
            ".globl ", stringify!($end), "\n",
            stringify!($end), ":\n",
            ".popsection\n",
        ));
        extern "C" {
            static $start: u8;
            static $end: u8;
        }
        static $part: $crate::partrun::Part = $crate::partrun::Part {
            name: $name,
            made: include_bytes!(concat!(env!("THEOS_PARTS"), "/", $name, ".bravo-made")),
            code: || {
                // SAFETY: the two marks are the ends of the bytes `global_asm!` put in the code
                // above, which are never written.
                unsafe {
                    let (a, b) = (&raw const $start, &raw const $end);
                    core::slice::from_raw_parts(a, b as usize - a as usize)
                }
            },
            ready: $crate::sync::Mutex::new(None),
        };
    };
}
pub(crate) use part;

/// With a program (read back the first time) and what's kept between its calls.
pub fn with<R>(part: &Part, f: impl FnOnce(&Code, &mut run::Kept) -> R) -> Option<R> {
    let mut ready = part.ready.lock();
    if ready.is_none() {
        // (A part asked before the processor's clock is measured, as the firmware's tables
        // are, isn't timed: measuring it then would wait for the timer.)
        let clock = crate::cpu::us_known();
        let t = if clock { crate::cpu::now_us() } else { 0 };
        let machine = (part.code)();
        let code = crate::bravo::image::from_bytes_apart(part.made, machine, &mut |m| Some(m.as_ptr() as usize));
        let took = if clock { alloc::format!("in {} us", crate::cpu::now_us() - t) } else { String::from("before the clock") };
        match &code {
            Some(c) if c.enter != 0 => kprintln!("parts: {} ready {}, with {} bytes of machine code", part.name, took, machine.len()),
            Some(_) => kprintln!("parts: {} ready {}, as instructions (its machine code was made for values laid out otherwise)", part.name, took),
            None => kprintln!("parts: {} couldn't be read back (its bytes aren't this Theos's Bravo's)", part.name),
        }
        *ready = Some(code.map(|c| (c, run::Kept::default())));
    }
    let (code, kept) = ready.as_mut()?.as_mut()?;
    Some(f(code, kept))
}
