//! The kernel's parts written in Bravo (`src/parts/*.bravo`), Theos's own language: made
//! ready ahead of time when the kernel is built (`build.rs` runs `bravoc`, from
//! `tools/bravotest`: read, checked, made instructions and machine code for this processor),
//! and carried in the kernel: each program's bytes (`bravo/image.rs`) among its data, and
//! its machine code among its own code, where code may run. A part is read back the first
//! time it's needed, and its functions are called as Rust's are (`bravo::run::call`), one
//! call at a time. The kernel has no Bravo compiler: only what runs a program made ready.
//!
//! Machine code made for values laid out other than they are here isn't used (the bytes say
//! which layout it was made for); the part then runs as instructions, said once in the log.
//!
//! The first is the EDID reader (`edid.bravo`): what a monitor says about itself, which
//! `edid.rs` asks of it, keeping its Rust reader for when the part can't answer.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::bravo::code::Code;
use crate::bravo::run::{self, Host, Limits, Value};
use crate::bravo::share::Counted;
use crate::sync::Mutex;

// Each part's machine code, among the kernel's code (`.text`), on a sixteen-byte boundary.
core::arch::global_asm!(concat!(
    ".pushsection .text.theos_parts, \"ax\"\n",
    ".balign 16\n",
    ".globl theos_part_edid\n",
    "theos_part_edid:\n",
    ".incbin \"",
    env!("THEOS_PARTS"),
    "/edid.code\"\n",
    ".globl theos_part_edid_end\n",
    "theos_part_edid_end:\n",
    ".popsection\n",
));

extern "C" {
    static theos_part_edid: u8;
    static theos_part_edid_end: u8;
}

/// A part: its name, the program made ready (as bytes), its machine code where it is in the
/// kernel's code, and the program once it's been read back (None: not yet, or it couldn't be).
struct Part {
    name: &'static str,
    made: &'static [u8],
    code: fn() -> &'static [u8],
    ready: Mutex<Option<Option<Code>>>,
}

fn edid_code() -> &'static [u8] {
    // SAFETY: the two marks are the ends of the bytes `global_asm!` put in the kernel's code
    // above, which are never written.
    unsafe {
        let (a, b) = (&raw const theos_part_edid, &raw const theos_part_edid_end);
        core::slice::from_raw_parts(a, b as usize - a as usize)
    }
}

static EDID: Part = Part { name: "edid", made: include_bytes!(concat!(env!("THEOS_PARTS"), "/edid.bravo-made")), code: edid_code, ready: Mutex::new(None) };

/// What a part may ask of the kernel: nothing but showing a line (in the log). A part does
/// its work in Bravo and its `machine` words; it has no screen, files or sound.
struct Kernel;

impl Host for Kernel {
    fn show(&mut self, line: &str) {
        kprintln!("parts: {}", line);
    }
}

/// One of a part's functions called with what it's given: what it gives back, or why it
/// couldn't (it's logged once). The program is read back the first time.
fn call(part: &Part, function: &str, args: Vec<Value>) -> Option<Value> {
    let mut ready = part.ready.lock();
    if ready.is_none() {
        let t = crate::cpu::now_us();
        let machine = (part.code)();
        let code = crate::bravo::image::from_bytes(part.made, &mut |m| (m == machine).then(|| machine.as_ptr() as usize));
        match &code {
            Some(c) if c.enter != 0 => kprintln!("parts: {} ready in {} us, with {} bytes of machine code", part.name, crate::cpu::now_us() - t, machine.len()),
            Some(_) => kprintln!("parts: {} ready in {} us, as instructions (its machine code was made for values laid out otherwise)", part.name, crate::cpu::now_us() - t),
            None => kprintln!("parts: {} couldn't be read back (its bytes aren't this kernel's Bravo's)", part.name),
        }
        *ready = Some(code);
    }
    let code = ready.as_ref()?.as_ref()?;
    match run::call(code, function, args, &mut Kernel, Limits { share: false, ..Limits::default() }) {
        Ok(v) => Some(v),
        Err(s) => {
            kprintln!("parts: {}'s `{}` stopped at line {}: {}", part.name, function, s.line, s.message);
            None
        }
    }
}

fn bytes(b: &[u8]) -> Value {
    Value::Bytes(Counted::new(crate::bravo::run::Packed(b.to_vec())))
}

/// The EDID reader in Bravo, for `edid.rs` (`edid::set_reader`, as Theos starts).
pub static EDID_READER: crate::edid::Reader = crate::edid::Reader { timings: edid_timings, is_hdmi: |e| edid_truth(e, "is_hdmi"), range_selectable: |e| edid_truth(e, "range_selectable") };

/// Every timing the monitor offers (`edid::timings`). None: the part couldn't answer.
fn edid_timings(e: &[u8]) -> Option<Vec<crate::edid::Timing>> {
    let Value::List(items) = call(&EDID, "timings", vec![bytes(e)])? else { return None };
    let mut out = Vec::with_capacity(items.len());
    for item in items.iter() {
        let Value::Record(_, f) = item else { return None };
        let n = |k: usize| match f.get(k) {
            Some(Value::Whole(w)) => u32::try_from(*w).ok(),
            _ => None,
        };
        let yes = |k: usize| matches!(f.get(k), Some(Value::Truth(true)));
        out.push(crate::edid::Timing { clock_khz: n(0)?, hact: n(1)?, hss: n(2)?, hse: n(3)?, htot: n(4)?, vact: n(5)?, vss: n(6)?, vse: n(7)?, vtot: n(8)?, hpos: yes(9), vpos: yes(10) });
    }
    Some(out)
}

/// Whether it's HDMI, or lets the range be said.
fn edid_truth(e: &[u8], function: &str) -> Option<bool> {
    call(&EDID, function, vec![bytes(e)]).map(|v| matches!(v, Value::Truth(true)))
}

/// Boot option "selftest=parts": each part held against the Rust it stands for, here, on
/// this computer (the EDID reader on monitors' EDIDs made as `tools/bravotest` makes them,
/// and on the monitors this computer has), and timed.
pub fn self_test(monitors: &[Vec<u8>]) -> Result<String, String> {
    let mut made: Vec<Vec<u8>> = crate::edid::examples().into_iter().map(|(_, e)| e).collect();
    made.extend(monitors.iter().cloned());
    let (mut same, mut bravo_us, mut rust_us) = (0, 0, 0);
    for e in &made {
        let t = crate::cpu::now_us();
        let b = (edid_timings(e), edid_truth(e, "is_hdmi"), edid_truth(e, "range_selectable"));
        bravo_us += crate::cpu::now_us() - t;
        let t = crate::cpu::now_us();
        let r = (crate::edid::timings_in_rust(e), crate::edid::is_hdmi_in_rust(e), crate::edid::range_selectable_in_rust(e));
        rust_us += crate::cpu::now_us() - t;
        if b == (Some(r.0), Some(r.1), Some(r.2)) {
            same += 1;
        }
    }
    let said = alloc::format!("{} of {} EDIDs read the same in Bravo as in Rust ({} us in Bravo, {} in Rust)", same, made.len(), bravo_us, rust_us);
    if same == made.len() { Ok(said) } else { Err(said) }
}
