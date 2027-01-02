//! Bravo: the language Theos apps are to be written in (docs/language.md).
//!
//! A program's text goes through four parts, each its own file:
//!
//! - `lex` and `parse` read it into a tree that still has everything the writer wrote
//!   (`ast`: comments, blank lines, numbers as they were spelt);
//! - `fmt` writes that tree out again in Bravo's one standard form;
//! - `check` makes sure it means something (every name known, every type fitting, every case
//!   covered, nothing changed that may not be) and turns it into `code`: the same program
//!   with every name looked up and every operation settled, ready to be carried out;
//! - `run` carries `code` out, a step at a time.
//!
//! `kit` is the sub-languages: the words for one kind of work each (`use graphics`).
//!
//! Nothing here uses the kernel: only `alloc` and `real`, so it builds for Theos, for its
//! apps, and for `tools/bravotest` on another computer, which checks all of it.

use alloc::string::String;

pub mod code;
pub mod cores;
pub mod image;
pub mod keep;
pub mod kit;
pub mod lex;
pub mod native;
pub mod play;
pub mod run;
pub mod share;
pub mod step;
pub mod ui;

// The compiler in Rust, and what stands on it. Theos's kernel hasn't any of this: the parts of
// it that are in Bravo are made ready when it's built, and what's built on the computer it runs
// on (`build`) is made by the compiler in Bravo, one of those parts (`src/own.rs`). The apps
// still have it (a person's own programs, shaders, a spreadsheet's formulas), and so do the
// tools, which hold the one in Bravo to it.
#[cfg(not(theos_kernel))]
pub mod alone;
#[cfg(not(theos_kernel))]
pub mod arm64;
#[cfg(not(theos_kernel))]
pub mod ast;
#[cfg(not(theos_kernel))]
pub mod check;
#[cfg(not(theos_kernel))]
pub mod compile;
#[cfg(not(theos_kernel))]
pub mod fmt;
#[cfg(not(theos_kernel))]
pub mod lower;
#[cfg(not(theos_kernel))]
pub mod maker;
#[cfg(not(theos_kernel))]
pub mod parse;
#[cfg(not(theos_kernel))]
pub mod pure;
#[cfg(not(theos_kernel))]
pub mod shade;
#[cfg(not(theos_kernel))]
pub mod x64;

#[cfg(not(theos_kernel))]
pub use compile::*;

/// What's asked for a compiler in a file the kernel shares with the apps, and doesn't use (a
/// spreadsheet's formulas): there's none.
#[cfg(theos_kernel)]
pub fn compile_for(_: &str, _: &str, _: &mut dyn FnMut(&str) -> Result<String, String>, _: bool) -> Result<code::Code, alloc::vec::Vec<Problem>> {
    Err(alloc::vec![Problem::new(1, 1, "the kernel has no compiler in Rust")])
}

/// A program can be in several files (`use "shapes"`). Every line's number says which file
/// it's in as well: its low bits are the line, the rest which file (0: the program itself;
/// `Code::files` has the others' names). Whatever is handed out of here has them apart
/// again (`Problem::file`, `Stopped::file`).
pub const LINE_BITS: u32 = 22;

/// Which of a program's files a line's number is in.
pub fn file_of(line: u32) -> usize {
    (line >> LINE_BITS) as usize
}

/// The line itself, in its file.
pub fn line_of(line: u32) -> u32 {
    line & ((1 << LINE_BITS) - 1)
}

/// Something wrong with a program's text, and where: said in plain words.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub line: u32,
    pub col: u32,
    pub message: String,
    /// The file it's in, if that's one the program uses and not the program itself.
    pub file: Option<String>,
}

impl Problem {
    pub fn new(line: u32, col: u32, message: impl Into<String>) -> Problem {
        Problem { line, col, message: message.into(), file: None }
    }
}

impl core::fmt::Display for Problem {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match &self.file {
            Some(file) => write!(f, "{}, line {}: {}", file, self.line, self.message),
            None => write!(f, "line {}: {}", self.line, self.message),
        }
    }
}
