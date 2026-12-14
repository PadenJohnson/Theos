//! A Bravo program run inside an app, a little at a time, so the app stays awake: its window
//! still draws, a Stop button still works, and what the program shows appears as it's shown.
//!
//! The interpreter (`src/bravo/run.rs`) runs on a stack of its own (`theos_app::side`). Every
//! few thousand steps it asks whether to carry on, and that's where it's paused when its
//! turn's time is up; the app's next frame gives it another turn.

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::bravo::code::Code;
use crate::bravo::run::{Host, Limits, Stopped};
use theos_app::side::{self, Side};

/// The interpreter's stack. What a program may have inside something else (`LIMITS.depth`)
/// is set so that the deepest fits it four times over: the Terminal's `selftest` measures
/// it (a function calling itself is stopped 300 to 600 calls deep, by how it's written).
const STACK: usize = 12 * 1024 * 1024;
pub const LIMITS: Limits = Limits { depth: 6000, ask_every: 4000 };
/// Lines shown and not yet taken by the app: past this the oldest go (a program can show
/// faster than anybody can read).
const WAITING: usize = 4000;
/// Memory left alone for the app itself, and the most a program may take for what it makes
/// (one that never stops making things is stopped there, not when Theos has none left).
const RESERVE: usize = 24 * 1024 * 1024;
const MOST: usize = 256 * 1024 * 1024;

struct Link {
    out: VecDeque<String>,
    /// Lines that went unseen.
    lost: usize,
    stop: bool,
    /// When this turn is over (microseconds).
    until: u64,
    ended: Option<Result<(), Stopped>>,
}

/// The program's end of the link, and how much of the heap was in use when it started.
struct Hand(Rc<RefCell<Link>>, usize);

impl Host for Hand {
    fn show(&mut self, line: &str) {
        let mut l = self.0.borrow_mut();
        for part in line.split('\n') {
            if l.out.len() >= WAITING {
                l.out.pop_front();
                l.lost += 1;
            }
            l.out.push_back(String::from(part));
        }
    }
    fn carry_on(&mut self) -> bool {
        if theos_app::cpu::now_us() >= self.0.borrow().until {
            side::pause();
        }
        !self.0.borrow().stop
    }
    fn room(&mut self, bytes: usize) -> bool {
        let (may, used) = theos_app::heap_use();
        used.saturating_sub(self.1).saturating_add(bytes) <= MOST && used.saturating_add(bytes).saturating_add(RESERVE) <= may
    }
}

pub struct Runner {
    side: Box<Side>,
    link: Rc<RefCell<Link>>,
}

impl Runner {
    /// A checked program, ready to run: nothing of it happens until `turn`.
    pub fn new(code: Code) -> Runner {
        Runner::with(code, LIMITS, false)
    }

    /// With limits of its own; `measured`: so that `deepest` can say how much stack it used.
    pub fn with(code: Code, limits: Limits, measured: bool) -> Runner {
        let link = Rc::new(RefCell::new(Link { out: VecDeque::new(), lost: 0, stop: false, until: 0, ended: None }));
        let theirs = link.clone();
        let work = Box::new(move || {
            let mut hand = Hand(theirs.clone(), theos_app::heap_use().1);
            let ended = crate::bravo::run::run(&code, &mut hand, limits);
            theirs.borrow_mut().ended = Some(ended);
        });
        let side = if measured { Side::measured(STACK, work) } else { Side::new(STACK, work) };
        Runner { side, link }
    }

    /// Run for about this long. True: it's still running.
    pub fn turn(&mut self, ms: u64) -> bool {
        self.link.borrow_mut().until = theos_app::cpu::now_us() + ms * 1000;
        self.side.resume()
    }

    /// The lines shown since they were last taken (and how many went unseen before them).
    pub fn take(&mut self) -> (usize, Vec<String>) {
        let mut l = self.link.borrow_mut();
        (core::mem::take(&mut l.lost), l.out.drain(..).collect())
    }

    /// Ask the program to stop: it does within a turn or two, as if stopped by a mistake.
    pub fn stop(&mut self) {
        self.link.borrow_mut().stop = true;
    }

    /// Stop it and see it out (so what it holds is given back).
    pub fn finish(&mut self) {
        self.stop();
        for _ in 0..200 {
            if !self.turn(20) {
                break;
            }
        }
    }

    pub fn running(&self) -> bool {
        !self.side.done()
    }

    /// How it ended, once it has: at its end, or stopped (the line, and why).
    pub fn ended(&self) -> Option<Result<(), Stopped>> {
        self.link.borrow().ended.clone()
    }

    /// The most of the interpreter's stack used so far, and how big that stack is.
    pub fn deepest(&self) -> (usize, usize) {
        (self.side.deepest(), self.side.stack_bytes())
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        if self.running() {
            self.finish();
        }
    }
}
