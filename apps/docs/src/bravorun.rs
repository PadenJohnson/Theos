//! A Bravo program run inside an app, a little at a time, so the app stays awake: its window
//! still draws, a Stop button still works, and what the program shows appears as it's shown.
//!
//! The interpreter (`src/bravo/run.rs`) runs on a stack of its own (`theos_app::side`). Every
//! few thousand steps it asks whether to carry on, and that's where it's paused when its
//! turn's time is up; the app's next frame gives it another turn.
//!
//! This is also where the `graphics` sub-language's words are done (`src/bravo/kit.rs` says
//! what they are): a program's paper is a picture kept here, drawn on with Theos's own
//! drawing, which whoever runs the program shows.

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::bravo::code::Code;
use crate::bravo::run::{Host, Limits, Stopped, Value};
use crate::paper::Paper;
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
/// A paper's size if the program doesn't say, the most it can be each way, and how long a
/// frame lasts (a fiftieth of a second).
const PAPER: (usize, usize) = (640, 400);
const PAPER_MOST: i64 = 2000;
const FRAME_US: u64 = 20_000;

struct Link {
    out: VecDeque<String>,
    /// Lines that went unseen.
    lost: usize,
    stop: bool,
    /// When this turn is over (microseconds).
    until: u64,
    ended: Option<Result<(), Stopped>>,
    paper: Option<Paper>,
    /// The picture has changed since it was last looked at.
    fresh: bool,
    /// When the next frame is due, and when the program started.
    frame_at: u64,
    started: u64,
    /// The keys held down (by name), and where the pointer is on the paper.
    keys: Vec<String>,
    pointer: (f64, f64, bool),
    /// Dots drawn since the clock was last looked at (drawing shares the time out too).
    drawn: usize,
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
    fn random(&mut self) -> Option<u64> {
        // (The clock's microseconds, stirred: different every run.)
        let mut x = theos_app::cpu::now_us() ^ 0x9E37_79B9_7F4A_7C15;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        Some(x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11)
    }
    fn kit(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        if kit != "graphics" {
            return Err(format!("the `{}` sub-language can't be used here yet", kit));
        }
        // A frame: the picture as it is now is shown, and the program waits until the next
        // is due (stopping here if it's been asked to).
        if function == "next_frame" {
            {
                let mut l = self.0.borrow_mut();
                l.paper.get_or_insert_with(|| Paper::new(PAPER.0, PAPER.1));
                l.fresh = true;
                l.frame_at = (l.frame_at + FRAME_US).max(theos_app::cpu::now_us());
            }
            loop {
                side::pause();
                let l = self.0.borrow();
                if l.stop {
                    return Err(String::from("stopped"));
                }
                if theos_app::cpu::now_us() >= l.frame_at {
                    return Ok(Value::Nothing);
                }
            }
        }
        let number = |k: usize| match args.get(k) {
            Some(Value::Number(n)) if n.is_finite() => *n,
            Some(Value::Whole(w)) => *w as f64,
            _ => 0.0,
        };
        let colour = |k: usize| match args.get(k) {
            Some(Value::Colour(c)) => *c & 0xFF_FFFF,
            _ => 0,
        };
        let mut l = self.0.borrow_mut();
        match function {
            "paper" => {
                let (Some(Value::Whole(w)), Some(Value::Whole(h))) = (args.first(), args.get(1)) else { return Err(String::from("a paper needs how wide and how tall")) };
                if *w < 1 || *h < 1 || *w > PAPER_MOST || *h > PAPER_MOST {
                    return Err(format!("a paper {} by {} was asked for (it can be from 1 to 2,000 each way)", w, h));
                }
                l.paper = Some(Paper::new(*w as usize, *h as usize));
                l.fresh = true;
                return Ok(Value::Nothing);
            }
            "colour" => {
                let part = |k: usize| (number(k).clamp(0.0, 255.0)) as u32;
                return Ok(Value::Colour(part(0) << 16 | part(1) << 8 | part(2)));
            }
            "seconds" => return Ok(Value::Number((theos_app::cpu::now_us() - l.started) as f64 / 1_000_000.0)),
            "key" => {
                let Some(Value::Text(name)) = args.first() else { return Ok(Value::Truth(false)) };
                let name = name.to_lowercase();
                return Ok(Value::Truth(l.keys.iter().any(|k| *k == name)));
            }
            "pointer_x" => return Ok(Value::Number(l.pointer.0)),
            "pointer_y" => return Ok(Value::Number(l.pointer.1)),
            "pointer_down" => return Ok(Value::Truth(l.pointer.2)),
            _ => {}
        }
        // Everything else is about the paper (a program that draws without asking for one
        // gets one of the usual size).
        let paper = l.paper.get_or_insert_with(|| Paper::new(PAPER.0, PAPER.1));
        let (w, h) = paper.size();
        match function {
            "paper_wide" => return Ok(Value::Whole(w as i64)),
            "paper_tall" => return Ok(Value::Whole(h as i64)),
            "background" => paper.background(colour(0)),
            "ink" => paper.ink = colour(0),
            "pen" => paper.pen = number(0).clamp(1.0, 400.0),
            "letters" => paper.letters = (number(0) as i64).clamp(6, 400) as u16,
            "dot" => paper.dot(number(0), number(1)),
            "line" => paper.line(number(0), number(1), number(2), number(3)),
            "box" => paper.rect(number(0), number(1), number(2), number(3), true),
            "outline" => paper.rect(number(0), number(1), number(2), number(3), false),
            "circle" => paper.circle(number(0), number(1), number(2)),
            "ring" => paper.ring(number(0), number(1), number(2)),
            "triangle" => paper.triangle([(number(0), number(1)), (number(2), number(3)), (number(4), number(5))]),
            "write" => {
                if let Some(Value::Text(words)) = args.first() {
                    paper.write(words, number(1), number(2));
                }
            }
            _ => return Err(format!("Bravo itself went wrong here (`graphics` has no `{}`)", function)),
        }
        // Drawing takes time too: after a few million dots the clock is looked at, as it is
        // every few thousand steps.
        let drawn = paper.take_drawn();
        l.fresh = true;
        l.drawn += drawn;
        if l.drawn > 3_000_000 {
            l.drawn = 0;
            let over = theos_app::cpu::now_us() >= l.until;
            drop(l);
            if over {
                side::pause();
            }
            if self.0.borrow().stop {
                return Err(String::from("stopped"));
            }
        }
        Ok(Value::Nothing)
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
        let now = theos_app::cpu::now_us();
        let link = Rc::new(RefCell::new(Link {
            out: VecDeque::new(),
            lost: 0,
            stop: false,
            until: 0,
            ended: None,
            paper: None,
            fresh: false,
            frame_at: now,
            started: now,
            keys: Vec::new(),
            pointer: (0.0, 0.0, false),
            drawn: 0,
        }));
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

    // ---- a program that draws ----------------------------------------------------------------

    /// Its paper's size, if it has drawn anything.
    pub fn paper(&self) -> Option<(usize, usize)> {
        self.link.borrow().paper.as_ref().map(|p| p.size())
    }

    /// The paper's dots, a row after another, for whoever shows it.
    pub fn with_paper<R>(&self, look: impl FnOnce(&[u32], usize, usize) -> R) -> Option<R> {
        self.link.borrow().paper.as_ref().map(|p| look(&p.canvas.px, p.canvas.w, p.canvas.h))
    }

    /// Whether the picture has changed since this was last asked.
    pub fn take_fresh(&mut self) -> bool {
        core::mem::take(&mut self.link.borrow_mut().fresh)
    }

    /// Where the pointer is on the paper, and whether its button is down.
    pub fn pointer(&mut self, x: f64, y: f64, down: bool) {
        self.link.borrow_mut().pointer = (x, y, down);
    }

    /// The pointer's button came up (wherever the pointer is).
    pub fn pointer_up(&mut self) {
        self.link.borrow_mut().pointer.2 = false;
    }

    /// A key (by its name: "left", "space", "a") went down or came up.
    pub fn key(&mut self, name: &str, down: bool) {
        let mut l = self.link.borrow_mut();
        l.keys.retain(|k| k != name);
        if down {
            l.keys.push(String::from(name));
        }
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        if self.running() {
            self.finish();
        }
    }
}
