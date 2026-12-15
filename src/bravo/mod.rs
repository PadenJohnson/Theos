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
//! Nothing here uses the kernel: only `alloc` and `libm`, so it builds for Theos, for its
//! apps, and for `tools/bravotest` on another computer, which checks all of it.

use alloc::string::String;
use alloc::vec::Vec;

pub mod ast;
pub mod check;
pub mod code;
pub mod fmt;
pub mod keep;
pub mod kit;
pub mod lex;
pub mod parse;
pub mod run;
pub mod ui;

/// Something wrong with a program's text, and where: said in plain words.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub line: u32,
    pub col: u32,
    pub message: String,
}

impl Problem {
    pub fn new(line: u32, col: u32, message: impl Into<String>) -> Problem {
        Problem { line, col, message: message.into() }
    }
}

impl core::fmt::Display for Problem {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

/// A program's text read into its tree (the first thing wrong with how it's written, if
/// anything is).
pub fn read(source: &str) -> Result<ast::Program, Problem> {
    parse::program(lex::lex(source, 1, 1)?)
}

/// A program's text in the standard form.
pub fn format(source: &str) -> Result<String, Problem> {
    Ok(fmt::program(&read(source)?))
}

/// A program's text checked and made ready to run, or what was found wrong with it (the first
/// thing, if it can't be read; otherwise the first twenty-five).
pub fn compile(source: &str) -> Result<code::Code, Vec<Problem>> {
    let tree = read(source).map_err(|p| alloc::vec![p])?;
    check::check(&tree)
}
