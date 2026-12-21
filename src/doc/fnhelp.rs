//! What each spreadsheet function is for and what it takes, shown while a formula is typed
//! (the names that start with what's been typed, and the arguments of the function the
//! cursor is in) and in the list of every function by kind. Every function the formula
//! engine knows has a line here, and every line is one it knows (checked by doctest).
//!
//! The table and the reading of what's typed are Bravo's (`sheet_help.bravo`, part of the
//! formula engine); here they're handed to the Spreadsheets window.

use alloc::string::String;
use alloc::vec::Vec;

use super::formula;

/// Kinds of function, as the list groups them.
pub fn kinds() -> &'static [&'static str] {
    match formula::help_table().0 {
        [] => &["Functions"],
        k => k,
    }
}

/// One function's help.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Help {
    pub name: &'static str,
    pub args: &'static str,
    pub what: &'static str,
    pub kind: usize,
}

fn parse(line: &'static str) -> Option<Help> {
    let mut p = line.split('|');
    let (name, args, what, kind) = (p.next()?, p.next()?, p.next()?, p.next()?.trim().parse().ok()?);
    Some(Help { name, args, what, kind })
}

/// Every function's help, in alphabetical order.
pub fn all() -> impl Iterator<Item = Help> {
    formula::help_table().1.lines().filter_map(parse)
}

pub fn get(name: &str) -> Option<Help> {
    all().nth(formula::help_at(name)?)
}

/// The functions whose names start with `prefix` (capitals don't matter), most-used first
/// among equals: SUM before SUMIF.
pub fn starting(prefix: &str) -> Vec<Help> {
    let every: Vec<Help> = all().collect();
    formula::help_starting(prefix).into_iter().filter_map(|k| every.get(k).copied()).collect()
}

/// What's being typed in a formula with the caret at `caret` (characters): the function
/// name being typed there (letters, digits and dots since the last operator), and the
/// function whose brackets the caret is inside with which of its arguments (from 0) it's in.
pub fn context(formula: &str, caret: usize) -> (Option<String>, Option<(String, usize)>) {
    formula::help_context(formula, caret)
}
