//! Work shared out over the processor's cores.
//!
//! Only work that only works values out (`pure.rs`), so that nothing can tell which core
//! did it, or when: a question asked of a list, whose items are each worked on by
//! themselves. The list is cut into pieces; each core takes the next piece that's left,
//! runs the question's own instructions (`code::Share`) on each of its items with a
//! machine of its own, and puts what it found in the piece's place; the pieces are put
//! together in the list's order. A program says nothing of any of this and can't see it.
//!
//! What keeps it right:
//!
//! - Everything a core reads of the program's (the list, what the question reads of the
//!   function's variables, the `let`s outside functions, the texts written in the program)
//!   is marked first as seen by several cores (`share.rs`), so they can all count it.
//! - A core's machine has no host: it shows nothing and asks nothing, and nothing that
//!   only works values out wants to. It's given a round's worth of work at a time; between
//!   rounds whoever runs the program is asked about memory and whether to carry on, as
//!   always, so a window stays awake and Stop works.
//! - If anything goes wrong on any core (a sum that stops the program, no memory, an item
//!   that takes more than a round by itself), the cores' work is thrown away and the
//!   question is asked the ordinary way, on this core, where what's wrong is said as it
//!   always is, about the item that comes first. Working it out twice changes nothing.

use alloc::vec::Vec;
use core::cell::Cell;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

use super::code::{Arg, Expr, Place, Share, TextPiece};
use super::run::{by_key, stop, Entries, Frame, Host, Items, Key, Machine, Res, Task, Value, HEAD, VALUE};
use super::share::{Counted, Places, Row};
use crate::math::par;

/// The fewest items worth looking at for sharing out, and how much there has to be to work
/// out in all (items times how much is written for each: `pure::weight`) before waking the
/// other cores is worth it.
pub const LEAST: usize = 32;
const WORTH: u64 = 150_000;
/// About how many steps a core does in a round (between rounds whoever runs the program is
/// asked whether to carry on), and how many rounds' worth one piece may take before it's
/// given up on.
const ROUND: u32 = 200_000;
const TOO_LONG: u32 = 40;
/// How many steps a core's machine does between looking up from its work.
const LOOK_UP: u32 = 1_000;
/// How many steps of each task under `together` are done here before the cores are woken.
const FIRST: u64 = 3_000;
/// The most a core may make in a round, in bytes.
const ROOM: usize = 64 * 1024 * 1024;

/// What a core's machine has for a host: nothing to show on or ask, a count of how often
/// it's been asked whether to carry on (which is how its work is measured), and of how
/// much it has made.
struct Quiet<'a> {
    asked: &'a Cell<u32>,
    made: &'a Cell<usize>,
    wrong: &'a Cell<bool>,
    /// The most often it may be asked before its piece is given up on, and the most it
    /// may make.
    most: u32,
    room: usize,
}

impl Host for Quiet<'_> {
    fn show(&mut self, _line: &str) {
        // (Nothing that only works values out shows anything: if it did, start again.)
        self.wrong.set(true);
    }
    fn carry_on(&mut self) -> bool {
        self.asked.set(self.asked.get().saturating_add(1));
        self.asked.get() < self.most
    }
    fn room(&mut self, bytes: usize) -> bool {
        self.made.set(self.made.get().saturating_add(bytes));
        self.made.get() <= self.room
    }
}

/// A value marked, with everything in it, as seen by several cores.
pub(super) fn show(v: &Value) {
    let mut pile: Vec<&Value> = alloc::vec![v];
    while let Some(v) = pile.pop() {
        match v {
            Value::Text(t) => {
                Counted::show(t);
            }
            Value::Bytes(b) => {
                Counted::show(b);
            }
            Value::Int16s(b) => {
                Counted::show(b);
            }
            Value::Int32s(b) => {
                Counted::show(b);
            }
            // (Something marked already has everything in it marked: `share.rs`.)
            Value::List(items) => {
                if Counted::show(items) {
                    pile.extend(items.iter());
                }
            }
            Value::Record(_, row) | Value::Case(_, _, Some(row)) => {
                if Row::show(row) {
                    pile.extend(row.iter());
                }
            }
            Value::Table(t) => {
                if Counted::show(t) {
                    show_entries(t, &mut pile);
                }
            }
            _ => {}
        }
    }
}

fn show_entries<'v>(t: &'v Entries, pile: &mut Vec<&'v Value>) {
    for (k, v) in t.iter() {
        if let Key::Text(words) = k {
            Counted::show(words);
        }
        pile.push(v);
    }
}

/// The texts written in a tree, marked.
fn show_tree(e: &Expr) {
    let args = |a: &[Arg]| {
        for a in a {
            match a {
                Arg::Value(e) => show_tree(e),
                Arg::Change(p) => show_place(p),
            }
        }
    };
    match e {
        Expr::Text(t) => {
            Counted::show(t);
        }
        Expr::Whole(_) | Expr::Number(_) | Expr::Truth(_) | Expr::Nothing | Expr::Local(_) | Expr::Take(_) | Expr::Constant(_) | Expr::Colour(_) => {}
        Expr::Call(_, a, _) | Expr::Builtin(_, a, _) => args(a),
        Expr::Kit(_, _, a, _) | Expr::Record(_, a) | Expr::Case(_, _, a) | Expr::List(a) => a.iter().for_each(show_tree),
        Expr::From(q) => {
            show_tree(&q.over);
            [&q.filter, &q.sort, &q.select].into_iter().flatten().for_each(show_tree);
        }
        Expr::Field(inner, _) | Expr::Not(inner) | Expr::Neg(inner, ..) | Expr::Kept(inner, ..) => show_tree(inner),
        Expr::Item(a, b, _) | Expr::Entry(a, b) | Expr::And(a, b) | Expr::Or(a, b) | Expr::OrElse(a, b) | Expr::Binary(_, a, b, _) | Expr::Try(a, b, _) => {
            show_tree(a);
            show_tree(b);
        }
        Expr::Table(pairs) => pairs.iter().for_each(|(k, v)| {
            show_tree(k);
            show_tree(v);
        }),
        Expr::Pieces(pieces) => pieces.iter().for_each(|p| {
            if let TextPiece::Code(e) = p {
                show_tree(e);
            }
        }),
    }
}

fn show_place(p: &Place) {
    match p {
        Place::Local(_) => {}
        Place::Field(inner, _) => show_place(inner),
        Place::Item(inner, e, _) | Place::Entry(inner, e) => {
            show_place(inner);
            show_tree(e);
        }
    }
}

/// A task being done on the cores: still going (and where it's got to), done (and what it
/// gave back), or gone wrong.
enum Doing {
    Going(Task),
    Done(Value),
    Wrong,
}

/// A task carried on by a machine of its own, with no host, for so many steps.
fn carry_on(code: &super::code::Code, constants: &[Value], limits: super::run::Limits, task: Task, steps: u64, most: u32, room: usize, made: &AtomicUsize) -> Doing {
    let (asked, bytes, bad) = (Cell::new(0u32), Cell::new(0usize), Cell::new(false));
    let mut quiet = Quiet { asked: &asked, made: &bytes, wrong: &bad, most, room };
    let mut m = Machine::new(code, &mut quiet, limits);
    m.constants = constants.to_vec();
    m.pick_up(task);
    m.pause_at = steps.max(1);
    let done = match m.run_some() {
        Ok(Some(v)) => Doing::Done(v),
        Ok(None) => Doing::Going(m.put_down()),
        Err(_) => Doing::Wrong,
    };
    drop(m);
    made.fetch_add(bytes.get(), Relaxed);
    if bad.get() { Doing::Wrong } else { done }
}

impl Machine<'_> {
    /// The tasks this one has just started (`together`), if they all only work values out:
    /// done on the cores, each on a core of its own while there are cores for them, their
    /// answers put where they go. If they're not such tasks, or something goes wrong on a
    /// core, nothing is changed and they're left to take their turns here as tasks do.
    pub(super) fn share_tasks(&mut self, line: u32) -> Res<()> {
        let threads = par::threads();
        let n = self.now.children as usize;
        if threads < 2 || n < 2 || self.queue.len() < n {
            return Ok(());
        }
        let code = self.code;
        // They're the last ones in the row, not yet begun, each a function that only works
        // values out.
        let first = self.queue.len() - n;
        let fresh = self.queue.iter().skip(first).all(|t| {
            t.parent == self.now.id && t.children == 0 && matches!(t.frames.as_slice(), [f] if f.pc == 0 && code.pure.get(f.chunk as usize).copied().unwrap_or(false))
        });
        if !fresh {
            return Ok(());
        }
        if !self.shown {
            self.shown = true;
            self.constants.iter().for_each(show);
            for c in &code.chunks {
                c.exprs.iter().for_each(show_tree);
                c.places.iter().for_each(show_place);
            }
        }
        let tasks: Vec<Task> = self.queue.drain(first..).collect();
        // What each was handed is marked for the cores, and kept: if anything goes wrong
        // they start again here, from the beginning.
        let begun: Vec<(Frame, Vec<Value>, u32, usize)> = tasks.iter().map(|t| (t.frames[0], t.stack.to_vec(), t.parent, t.into)).collect();
        tasks.iter().for_each(|t| t.stack.iter().for_each(show));
        let constants = &self.constants;
        // (A core's machine looks up from its work more often than this one does, so it
        // knows soon when its share is done.)
        let limits = super::run::Limits { ask_every: self.limits.ask_every.clamp(1, LOOK_UP), ..self.limits };
        let most = (ROUND / limits.ask_every).max(1).saturating_mul(TOO_LONG);
        let made = AtomicUsize::new(0);
        // A little of each here first: what's quickly done isn't worth waking a core for.
        let mut doing: Vec<Doing> = tasks.into_iter().map(|t| carry_on(code, constants, limits, t, FIRST, most, ROOM / 512, &made)).collect();
        let mut told = false;
        let all_right = loop {
            if doing.iter().any(|d| matches!(d, Doing::Wrong)) {
                break false;
            }
            let going = doing.iter().filter(|d| matches!(d, Doing::Going(_))).count();
            if going == 0 {
                break true;
            }
            self.room.takes(made.swap(0, Relaxed))?;
            if !self.room.host.carry_on() {
                return stop(line, "stopped");
            }
            let Some(room) = [ROOM, ROOM / 8, ROOM / 64, ROOM / 512].into_iter().find(|r| self.room.host.room(r.saturating_mul(threads))) else { break false };
            if going == 1 {
                // (One left: this core does it.)
                doing = doing
                    .into_iter()
                    .map(|d| match d {
                        Doing::Going(t) => carry_on(code, constants, limits, t, ROUND as u64, most, room, &made),
                        other => other,
                    })
                    .collect();
                continue;
            }
            if !told {
                told = true;
                self.room.host.shared(going, threads);
            }
            // A round: each core takes the next task that's still going, and does a
            // round's worth of it.
            let row = Places::full(doing);
            let after: Places<Doing> = Places::new(n);
            let next = AtomicUsize::new(0);
            let work = |_core: usize| loop {
                let k = next.fetch_add(1, Relaxed);
                if k >= n {
                    break;
                }
                match row.take(k) {
                    Some(Doing::Going(t)) => after.put(k, carry_on(code, constants, limits, t, ROUND as u64, most, room, &made)),
                    Some(other) => after.put(k, other),
                    None => false,
                };
            };
            par::run(threads.min(going), &work);
            drop(row);
            doing = after.into_all().into_iter().map(|d| d.unwrap_or(Doing::Wrong)).collect();
        };
        self.room.takes(made.swap(0, Relaxed))?;
        if !all_right {
            // As they were when they were started, to take their turns here.
            drop(doing);
            for (frame, stack, parent, into) in begun {
                let id = self.next_task_id();
                let mut task = Task::default();
                task.stack = stack.into();
                task.frames = alloc::vec![frame];
                task.parent = parent;
                task.into = into;
                self.queue.push_back(Machine::numbered(task, id));
            }
            return Ok(());
        }
        // Each one's answer where it goes: there's nothing left to wait for.
        for (d, (_, _, _, into)) in doing.into_iter().zip(begun) {
            if let (Doing::Done(v), true) = (d, into != usize::MAX) {
                match self.stack.get_mut(into) {
                    Some(place) => *place = v,
                    None => return super::run::broken(),
                }
            }
        }
        self.now.children = 0;
        self.awake = self.awake.saturating_sub(n as u32);
        Ok(())
    }

    /// A question asked of a list, shared out over the cores: the answer, or `None` if it
    /// isn't worth sharing (or went wrong on a core) and is to be asked the ordinary way.
    pub(super) fn share_question(&mut self, share: &Share, base: usize, items: &Counted<Items>, line: u32) -> Res<Option<Value>> {
        let threads = par::threads();
        let n = items.len();
        if threads < 2 || (share.weight as u64).saturating_mul(n as u64) < WORTH {
            return Ok(None);
        }
        let code = self.code;
        let Some(chunk) = code.chunks.get(share.chunk as usize) else { return Ok(None) };
        // Everything the cores will read, marked first: the program's own values (once),
        // the list, and what the question reads of this function's variables.
        if !self.shown {
            self.shown = true;
            self.constants.iter().for_each(show);
            for c in &code.chunks {
                c.exprs.iter().for_each(show_tree);
                c.places.iter().for_each(show_place);
            }
        }
        if Counted::show(items) {
            items.iter().for_each(show);
        }
        let reads: Vec<(usize, Value)> = share.reads.iter().map(|s| (*s as usize, self.stack[base + *s as usize].clone())).collect();
        reads.iter().for_each(|r| show(&r.1));
        let constants = &self.constants;
        let (slots, item_at, key_at) = (chunk.slots as usize, share.slot as usize, chunk.locals as usize);
        let next = AtomicUsize::new(0);
        let wrong = AtomicBool::new(false);
        let made = AtomicUsize::new(0);
        // (A core's machine looks up from its work more often than this one does, so it
        // knows soon when its share is done.)
        let limits = super::run::Limits { ask_every: self.limits.ask_every.clamp(1, LOOK_UP), ..self.limits };
        let most = (ROUND / limits.ask_every).max(1).saturating_mul(TOO_LONG);
        // What each core found, a run of the list's items at a time, with where the run began.
        let mut gathered: Vec<(usize, Vec<(Value, Value)>)> = Vec::new();
        self.room.host.shared(n, threads);
        loop {
            // The room a core may take this round: as much as whoever runs the program has
            // to spare for them all (none: the question is asked the ordinary way).
            let Some(room) = [ROOM, ROOM / 8, ROOM / 64, ROOM / 512].into_iter().find(|r| self.room.host.room(r.saturating_mul(threads))) else { return Ok(None) };
            let found: Places<Vec<(usize, Vec<(Value, Value)>)>> = Places::new(threads);
            let work = |core: usize| {
                let (asked, bytes, bad) = (Cell::new(0u32), Cell::new(0usize), Cell::new(false));
                let mut quiet = Quiet { asked: &asked, made: &bytes, wrong: &bad, most, room };
                let mut m = Machine::new(code, &mut quiet, limits);
                m.constants = constants.to_vec();
                let mut mine = Vec::new();
                // A few items first, to see how much work one is; then about a sixteenth
                // of a round's worth at a time.
                let mut take = 4usize;
                // (A round's worth, and the rest when whoever runs the program has been asked.)
                while m.worked() < ROUND as u64 && !wrong.load(Relaxed) {
                    let from = next.fetch_add(take, Relaxed);
                    if from >= n {
                        break;
                    }
                    let to = n.min(from.saturating_add(take));
                    let before = m.worked();
                    // A frame as the function's is, with what the question reads of it.
                    m.stack.let_go_down_to(0);
                    m.stack.places(slots);
                    for (slot, v) in &reads {
                        m.stack[*slot] = v.clone();
                    }
                    let mut out = Vec::new();
                    for item in &items[from..to] {
                        // (The working places as a fresh frame's are: nothing in them.)
                        for place in &mut m.stack[key_at..] {
                            *place = Value::Nothing;
                        }
                        m.stack[item_at] = item.clone();
                        match m.go(share.chunk) {
                            Ok(Value::Truth(true)) => {
                                let key = core::mem::replace(&mut m.stack[key_at], Value::Nothing);
                                let value = core::mem::replace(&mut m.stack[key_at + 1], Value::Nothing);
                                out.push((key, value));
                                if m.room.takes(2 * VALUE).is_err() {
                                    bad.set(true);
                                }
                            }
                            Ok(_) => {}
                            Err(_) => bad.set(true),
                        }
                        if bad.get() {
                            wrong.store(true, Relaxed);
                            return;
                        }
                    }
                    mine.push((from, out));
                    let each = (m.worked() - before) / (to - from).max(1) as u64;
                    take = ((ROUND as u64 / 16) / each.max(1)).clamp(1, 4096) as usize;
                }
                made.fetch_add(bytes.get(), Relaxed);
                drop(m);
                found.put(core, mine);
            };
            par::run(threads, &work);
            if wrong.load(Relaxed) {
                return Ok(None);
            }
            gathered.extend(found.into_all().into_iter().flatten().flatten());
            self.room.takes(made.swap(0, Relaxed))?;
            if next.load(Relaxed) >= n {
                break;
            }
            if !self.room.host.carry_on() {
                return stop(line, "stopped");
            }
        }
        // What was found, in the list's order (and then in the order asked for).
        gathered.sort_by_key(|run| run.0);
        let mut all: Vec<(Value, Value)> = Vec::new();
        for (_, mut run) in gathered {
            all.append(&mut run);
        }
        self.room.takes(all.len() * VALUE * 3 + HEAD)?;
        if share.sorted {
            all.sort_by(|x, y| by_key(&x.0, &y.0));
        }
        Ok(Some(Value::List(Counted::new(Items(all.into_iter().map(|found| found.1).collect())))))
    }
}
