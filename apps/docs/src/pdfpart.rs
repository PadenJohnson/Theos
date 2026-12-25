//! The PDF reader's program in Bravo (`src/pdf/pdf.bravo`), carried ready made in this program's
//! own code, and how `src/pdf/file.rs` asks it.

use alloc::vec::Vec;

use crate::bravo::run::{self, Host, Limits};
pub use crate::bravo::run::{Items, Value};
pub use crate::bravo::share::Counted;
use crate::partrun::{part, with};

part!(PDF, "pdf", theos_part_pdf, theos_part_pdf_end);

/// (It shows nothing but what might go in the log.)
struct Log;

impl Host for Log {
    fn show(&mut self, line: &str) {
        kprintln!("pdf: {}", line);
    }
}

/// One of its functions asked: what it gives (None: it stopped, which is logged).
pub fn ask(function: &str, args: Vec<Value>) -> Option<Value> {
    change(function, args).0
}

/// Where one of its choices is among them (for values made to hand it).
pub fn choice_of(name: &str) -> Option<u16> {
    with(&PDF, |code, _| code.choices.iter().position(|c| c.name == name).map(|k| k as u16)).flatten()
}

/// Where one of its records is among them (for values made to hand it).
pub fn record_of(name: &str) -> Option<u32> {
    with(&PDF, |code, _| code.records.iter().position(|r| r.name == name).map(|k| k as u32)).flatten()
}

/// The same for one whose first value is handed to it to change (an open file): what it gives,
/// and that after it. (All of it stays with this program's one thread, so nothing's made
/// anybody's alone, as a kernel part's answers are.)
pub fn change(function: &str, args: Vec<Value>) -> (Option<Value>, Option<Value>) {
    with(&PDF, |code, kept| {
        let (said, changed) = run::call_changing(code, function, args, &mut Log, Limits { share: false, ..Limits::default() }, kept);
        if let Err(s) = &said {
            kprintln!("pdf: `{}` stopped at line {}: {}", function, s.line, s.message);
        }
        (said.ok(), changed.into_iter().next())
    })
    .unwrap_or((None, None))
}
