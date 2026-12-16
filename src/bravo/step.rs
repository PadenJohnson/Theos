//! Going through a program a line at a time: where it's to stop.
//!
//! A program made to be stepped through (`compile_for`) tells whoever runs it at every
//! line, before the line is done (`Host::line`). A `Stepper` keeps what was asked for last
//! (the next line, the next line here, out of this function, on) and the lines marked to
//! stop at, and says at each line whether the program stops there. What stopping is (a
//! window that waits for a button, a test's next line) is whoever runs the program's; the
//! editor and the tests share this, so that a step means the same thing in both.

use super::code::{Code, Ins};
use super::run::Line;
use alloc::collections::BTreeSet;
use alloc::vec::Vec;

/// The lines a program made to be stepped through can stop at (as `Line::line` has them:
/// the file with the line), lowest first. (A line of `end`, a note, an empty line or a
/// function's first line isn't one: nothing is done there.)
pub fn lines(code: &Code) -> Vec<u32> {
    let mut all = BTreeSet::new();
    for chunk in &code.chunks {
        for (ins, line) in chunk.ops.iter().zip(&chunk.lines) {
            if matches!(ins, Ins::Line) {
                all.insert(*line);
            }
        }
    }
    all.into_iter().collect()
}

/// Where a mark put beside `line` holds: that line, if the program can stop there, or
/// else the next line of the same file where it can (`lines`: as the function above
/// gives them). None: there's no such line after it.
pub fn holds_at(lines: &[u32], line: u32) -> Option<u32> {
    let at = lines.partition_point(|l| *l < line);
    lines.get(at).copied().filter(|l| super::file_of(*l) == super::file_of(line))
}

/// How a stopped program goes on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Go {
    /// To the very next line, wherever that is: inside a function this line calls, if it
    /// calls one.
    Into,
    /// To the next line here: a function this line calls is carried out whole. (At a
    /// function's last line, that's the line after the call.)
    Over,
    /// Until the function it's in has given its answer: the line after the call.
    Out,
    /// Until a marked line, or the program's end.
    On,
}

/// What was asked for last, and the lines marked.
pub struct Stepper {
    go: Go,
    /// Where it stopped last: which of the program's tasks, and how many calls deep.
    task: u32,
    depth: u32,
    /// The lines marked to stop at (as `Line::line` has them: the file with the line).
    marks: BTreeSet<u32>,
}

impl Default for Stepper {
    fn default() -> Stepper {
        Stepper::new(Go::Into)
    }
}

impl Stepper {
    /// For a program not started yet: `Go::Into` stops it at its first line, `Go::On` at
    /// the first marked line it comes to.
    pub fn new(go: Go) -> Stepper {
        Stepper { go, task: 0, depth: 0, marks: BTreeSet::new() }
    }

    /// The program has come to a line: whether it stops there. (If it does, that's where
    /// the next `go` counts from.)
    pub fn stops(&mut self, at: &Line) -> bool {
        // (The task it was in is done: whatever comes next is where it went on.)
        let same = at.task == self.task || !at.going(self.task);
        let stop = self.marks.contains(&at.line)
            || match self.go {
                Go::Into => true,
                Go::Over => same && (at.task != self.task || at.depth <= self.depth),
                Go::Out => same && (at.task != self.task || at.depth < self.depth),
                Go::On => false,
            };
        if stop {
            (self.task, self.depth) = (at.task, at.depth);
        }
        stop
    }

    /// How it goes on from where it stopped. (Said of a program that's going: `Go::Into`
    /// stops it at the next line it comes to, wherever it is.)
    pub fn go(&mut self, how: Go) {
        self.go = how;
    }

    /// Mark a line to stop at, or take its mark away. Whether it's marked now.
    pub fn mark(&mut self, line: u32) -> bool {
        if !self.marks.remove(&line) {
            self.marks.insert(line);
            return true;
        }
        false
    }

    pub fn marked(&self, line: u32) -> bool {
        self.marks.contains(&line)
    }

    /// The marked lines, lowest first.
    pub fn marks(&self) -> Vec<u32> {
        self.marks.iter().copied().collect()
    }

    /// The marks are these and no others.
    pub fn set_marks(&mut self, lines: &[u32]) {
        self.marks = lines.iter().copied().collect();
    }
}
