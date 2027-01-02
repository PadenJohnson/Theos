//! A world made up for a program in Bravo to be tried in: everything it shows, draws, says and
//! keeps is written down, a line each, and what's done to it comes from a script.
//!
//! Nothing here changes from one time to the next: the clock stands at the same Monday
//! afternoon and goes on by what the program itself waits, no key is held, the files are those
//! the script puts there and the program writes, and a frame is a fiftieth of a second. So a
//! program says the same each time, on any computer, and what it says can be held to what it
//! said when it was last known to be right.
//!
//! It's what the language's own tests are run in, and the programs Theos ships (`apps/bravo`),
//! each with what people do in it (`tools/bravotest/tests`): by `tools/bravotest` as Theos is
//! made, and on the computer Theos runs on by `build` (`own.rs`), before a program or a compiler
//! that was changed there is used. Shared by the two.
//!
//! A script is what's typed when the program asks, a line each time; or what's done in its
//! window, a line each: `press Add one`, `type Name: Ann`, `tick Paid`, `choose 2`, `slide
//! Speed: 7.5`, `at 10 20`, `drag 30 40`, `release 30 40`, `wheel 10 20 3`, `key enter`,
//! `wait 2.5`, `size 300 400`, `shut Help`, `open 3`, `close` (` #2` after a thing's words: the
//! second of those with the same). With no line left the window is closed. `open again` on a line
//! of its own opens the app once more, with its files as it left them (`away N` first: so many
//! seconds later; `away N restarted`: and Theos started again in them). Its first lines may say
//! that apps' states are kept here (`keeps state`) and put files in the program's folder (`file
//! NAME`, then its lines, each after `| `).

use alloc::collections::{BTreeMap, VecDeque};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::bravo::code::Code;
use crate::bravo::run::{self, Host, Items, Limits, Line, Stopped, Value};
use crate::bravo::share::Counted;
use crate::bravo::step::{Go, Stepper};
use crate::bravo::ui::{Event, Widget};

/// Whoever has a program run here: how long it may go on and how much it may take; and, for a
/// tool somebody sits at, what's shown as it's shown, what's typed, and the lines stepped through.
pub trait Around {
    /// The program is about to be run, or the app opened (again): it has its time from now.
    fn begins(&mut self) {}
    fn carry_on(&mut self) -> bool;
    fn room(&mut self, bytes: usize) -> bool;
    /// The program asked for something (each time it does).
    fn mark(&mut self) {}
    /// A line the program shows, or that's written down of it: true if it's been said already,
    /// and isn't to be kept.
    fn said(&mut self, _line: &str) -> bool {
        false
    }
    /// What's typed in answer to a question the script has no answer to. None: nobody's here.
    fn typed(&mut self, _question: &str) -> Option<String> {
        None
    }
    /// `Host::line`, with the lines written down so far.
    fn line(&mut self, _at: &Line, _lines: &mut Vec<String>) -> Result<(), String> {
        Ok(())
    }
}

pub struct Pretend<A> {
    pub around: A,
    /// What the program has shown, and what's written down of it.
    pub lines: Vec<String>,
    /// An app has switched dictation on (`sound`'s `dictate`): there's no microphone here,
    /// so it stays on until the app switches it off.
    dictating: bool,
    /// Stop the program after it has been asked this many more times whether to carry on.
    pub asks: Option<u32>,
    /// Frames a program that draws has asked for, and its paper's size.
    frames: u32,
    paper: (i64, i64),
    /// What the program will be told when it asks (a line each time), and the files it has
    /// kept, by their files' names.
    pub answers: VecDeque<String>,
    pub files: BTreeMap<String, String>,
    pub byte_files: BTreeMap<String, Vec<u8>>,
    /// A game's world: flat, and in space.
    world: crate::game::World,
    space: crate::game::space::Space,
    /// The pretend clock, in millionths of a second (a frame is a fiftieth of a second, and
    /// a wait takes as long as it says), and what each waiting task is waiting for: a
    /// time, or a frame.
    clock: u64,
    due: BTreeMap<u32, u64>,
    frame_due: BTreeMap<u32, u32>,
    /// How many pieces of work went to the cores.
    pub shared: u32,
    /// The clock when the app was opened last; how long it has been closed for in all
    /// (seconds); and, if Theos was started again meanwhile, both as they were then.
    opened: u64,
    away: u64,
    started_again: Option<(u64, u64)>,
    /// An app's window: how many canvases this description has drawn, when each of its
    /// `every`s next comes round, and how long a `wait` in the script has to go.
    pictures: u32,
    clock_due: Vec<Option<u64>>,
    waiting: Option<u64>,
    /// An app that says what closing its window does has been told it's closing.
    closing_told: bool,
    /// Whether apps' states are kept here (a script's first line: `keeps state`), and whether
    /// the app has said its state waits to be kept (the next look at the window answers
    /// that a moment has passed).
    keeps: bool,
    settle: bool,
    /// The room an app's window has for a canvas that fills it (a script's `size W H` line
    /// changes it); how tall letters are just now, for saying how wide words are; and the
    /// program's own paper's size, while a canvas is what's drawn on.
    room: (u32, u32),
    copied: String,
    letters: i64,
    paper_aside: Option<(i64, i64)>,
}

/// (What's said of whoever it is that has the program run is said of the world as well.)
impl<A> core::ops::Deref for Pretend<A> {
    type Target = A;
    fn deref(&self) -> &A {
        &self.around
    }
}

impl<A> core::ops::DerefMut for Pretend<A> {
    fn deref_mut(&mut self) -> &mut A {
        &mut self.around
    }
}

impl<A: Around> Pretend<A> {
    pub fn new(around: A) -> Pretend<A> {
        Pretend { around, lines: Vec::new(), dictating: false, asks: None, frames: 0, paper: (640, 400), answers: VecDeque::new(), files: BTreeMap::new(), byte_files: BTreeMap::new(), world: Default::default(), space: Default::default(), clock: 0, due: BTreeMap::new(), frame_due: BTreeMap::new(), shared: 0, opened: 0, away: 0, started_again: None, pictures: 0, clock_due: Vec::new(), waiting: None, closing_told: false, keeps: false, settle: false, room: (480, 320), copied: String::new(), letters: 16, paper_aside: None }
    }

    /// The app opened again, its files as it left them: what's done in it this time, less a
    /// first line that says how long it was closed for.
    fn opened_after<'a, 'b>(&mut self, run: &'a [&'b str]) -> &'a [&'b str] {
        (self.waiting, self.closing_told, self.settle) = (None, false, false);
        self.clock_due.clear();
        self.opened = self.clock;
        let Some(n) = run.first().and_then(|l| l.strip_prefix("away ")) else { return run };
        let (n, again) = n.strip_suffix(" restarted").map_or((n, false), |n| (n, true));
        self.away += n.parse::<u64>().unwrap_or(0);
        if again {
            self.started_again = Some((self.clock, self.away));
        }
        &run[1..]
    }

    /// The program run as its script says, once for each time it's opened: what it showed, and
    /// how each time ended, is put in `lines`' place after what was there (`each` is told how a
    /// run ended, if it stopped, and from which of the lines on it is; false: it isn't opened
    /// again).
    fn played(&mut self, code: &Code, script: &str, mut limits: Limits, each: &mut dyn FnMut(&[String], Option<Stopped>) -> bool) {
        // After `keeps state` may come `gives up after N` (an app that was opened as it was is
        // stopped at N steps in one go with nothing done in it, `Limits::trial`) and `closed
        // after K asks` (the first run is stopped from outside, as by its window being closed,
        // the K-th time it asks whether to carry on).
        let mut said: Vec<&str> = script.lines().collect();
        let mut closed_after = None;
        if said.first() == Some(&"keeps state") {
            self.keeps = true;
            said.remove(0);
            if let Some(n) = said.first().and_then(|l| l.strip_prefix("gives up after ")).and_then(|n| n.parse().ok()) {
                limits.trial = n;
                said.remove(0);
            }
            if let Some(k) = said.first().and_then(|l| l.strip_prefix("closed after ")).and_then(|l| l.strip_suffix(" asks")).and_then(|k| k.parse().ok()) {
                closed_after = Some(k);
                said.remove(0);
            }
        }
        while let Some(name) = said.first().and_then(|l| l.strip_prefix("file ")) {
            let name = String::from(name);
            said.remove(0);
            let mut words = String::new();
            while let Some(l) = said.first().and_then(|l| l.strip_prefix("| ").or((*l == "|").then_some(""))) {
                words.push_str(l);
                words.push('\n');
                said.remove(0);
            }
            self.files.insert(name, words);
        }
        let mut shown = self.lines.len();
        for (k, run) in said.split(|l| *l == "open again").enumerate() {
            if k > 0 {
                self.lines.push(String::from("[opened again]"));
            }
            let run = if k > 0 { self.opened_after(run) } else { run };
            self.answers = run.iter().map(|l| String::from(*l)).collect();
            self.around.begins();
            if self.keeps {
                self.asks = closed_after.take();
            }
            let stopped = run::run(code, self, limits).err();
            if !each(&self.lines[shown..], stopped) {
                break;
            }
            shown = self.lines.len();
        }
    }
}

/// A program run as its script says: everything it shows and does, a line each, and how it ended
/// (`lines`: with the line it stopped at), as a test of the language is held to.
pub fn told<A: Around>(code: &Code, script: &str, lines: bool, limits: Limits, world: &mut Pretend<A>) -> String {
    let mut text = String::new();
    world.played(code, script, limits, &mut |said, stopped| {
        for l in said {
            text.push_str(l);
            text.push('\n');
        }
        // (A stop ends that run; an app can be opened again after one.)
        if let Some(s) = stopped {
            text.push_str(&if lines { format!("(stopped at {}: {})\n", place(&s.file, s.line), s.message) } else { format!("(stopped: {})\n", s.message) });
        }
        true
    });
    text
}

/// An app run as its script says, told the short way: each thing done to it, and after it the
/// words the window has written that it hadn't the time before (an app that draws itself writes
/// everything again each time: only what's new says what happened). What it copies and writes in
/// its files, and how it ends, are told too.
pub fn told_short<A: Around>(code: &Code, script: &str, limits: Limits, world: &mut Pretend<A>) -> String {
    let mut ended = None;
    world.played(code, script, limits, &mut |_, stopped| {
        ended = stopped;
        ended.is_none()
    });
    let mut text = String::new();
    let (mut before, mut now): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    // (A game's world drawn: each thing it showed is told as words written are, so that only
    // what's new or has changed is.)
    let mut things = false;
    // (And a sum of everything drawn: where each line, colour and word is, which as words would
    // be a hundred lines a time. Told when it's another than it was.)
    let (mut drawn, mut drawn_before) = (EMPTY_SUM, EMPTY_SUM);
    for line in &world.lines {
        if line.starts_with("[graphics ") {
            drawn = line.bytes().fold(drawn, |s, b| (s ^ b as u64).wrapping_mul(0x100_0000_01b3));
        }
        if things && line.starts_with("    ") {
            now.push(String::from(line.trim()));
            continue;
        }
        things = line.starts_with("[game draw");
        if things {
            continue;
        }
        if let Some(rest) = line.strip_prefix("[graphics write(") {
            // (The words, without where they were written.)
            now.push(String::from(rest.rsplitn(3, ", ").nth(2).unwrap_or(rest)));
        } else if line.starts_with("[window ") {
            // (A description is over: what it wrote that the one before didn't. Counted: a
            // figure shown that's also a button's face is there once more.)
            let mut had = before.clone();
            for words in &now {
                match had.iter().position(|w| w == words) {
                    Some(k) => {
                        had.swap_remove(k);
                    }
                    None => text.push_str(&format!("    {}\n", words)),
                }
            }
            before = core::mem::take(&mut now);
            if drawn != drawn_before {
                text.push_str(&format!("{}{:016x})\n", DRAWN, drawn));
            }
            (drawn_before, drawn) = (drawn, EMPTY_SUM);
        } else if (line.starts_with('[') && !line.starts_with("[graphics ") && !line.starts_with("[canvas ") && !line.starts_with("[game ")) || line.starts_with("    | ") {
            // (And what's written in a file, a line at a time.)
            text.push_str(line);
            text.push('\n');
        }
    }
    if let Some(s) = ended {
        text.push_str(&format!("(stopped at {}: {})\n", place(&s.file, s.line), s.message));
    }
    text
}

/// A program stepped through as a script says: where it's to stop, and what's done each time it
/// has, a line each: `step`, `into`, `out`, `go` and `stop`; `see` and `see N` and `calls` to look;
/// `mark LINE` (`mark FILE LINE`: in a file it uses). It's stopped at its first line, unless the
/// script begins with `run` (after any `mark`s), and goes on to its end when the script runs out.
pub struct Steps {
    stepper: Stepper,
    script: VecDeque<String>,
    /// The names of the program's files (`Code::files`), for saying where it is.
    pub files: Vec<String>,
}

impl Steps {
    pub fn of(script: &str) -> Steps {
        let mut stepper = Stepper::new(Go::Into);
        let mut script: VecDeque<String> = script.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect();
        while let Some(first) = script.front() {
            match first.split_whitespace().collect::<Vec<_>>()[..] {
                ["mark", line] => {
                    stepper.mark(line.parse().unwrap_or(0));
                }
                ["run"] => stepper.go(Go::On),
                _ => break,
            }
            script.pop_front();
        }
        Steps { stepper, script, files: Vec::new() }
    }

    /// It has come to a line (`Host::line`): what's seen there is added to `lines`. `more`: what
    /// to do next once the script has run out (None: nothing, and it goes on to its end).
    pub fn line(&mut self, at: &Line, lines: &mut Vec<String>, more: &mut dyn FnMut(&mut Vec<String>) -> Option<String>) -> Result<(), String> {
        if !self.stepper.stops(at) {
            return Ok(());
        }
        let (file_of, line_of) = (crate::bravo::file_of, crate::bravo::line_of);
        let files = self.files.clone();
        let here = |line: u32| place(&files.get(file_of(line)).filter(|_| file_of(line) > 0).map(|f| format!("{}.bravo", f)), line_of(line));
        let calls = at.calls();
        let task = if at.task != 1 { format!(", task {}", at.task) } else { String::new() };
        lines.push(format!("[at {} in {}{}]", here(at.line), calls.first().map_or("?", |c| c.0.as_str()), task));
        loop {
            let Some(next) = self.script.pop_front().or_else(|| more(lines)) else {
                self.stepper.set_marks(&[]);
                self.stepper.go(Go::On);
                return Ok(());
            };
            let words: Vec<&str> = next.split_whitespace().collect();
            let values = |lines: &mut Vec<String>, values: Vec<(String, String)>| {
                if values.is_empty() {
                    lines.push(String::from("    (no names here yet)"));
                }
                lines.extend(values.into_iter().map(|(name, holds)| format!("    {} = {}", name, holds)));
            };
            match words[..] {
                [] => {}
                ["step"] => self.stepper.go(Go::Over),
                ["into"] => self.stepper.go(Go::Into),
                ["out"] => self.stepper.go(Go::Out),
                ["go"] => self.stepper.go(Go::On),
                ["stop"] => return Err(String::from("stopped")),
                ["see"] => values(lines, at.values()),
                ["see", up] => values(lines, at.values_of(up.parse().unwrap_or(0))),
                ["calls"] => lines.extend(calls.iter().map(|(name, line)| format!("    {}, {}", name, here(*line)))),
                ["mark", line] | ["mark", _, line] => {
                    // (`mark 7`: the program's own line; `mark shapes 7`: a file it uses.)
                    let in_file = if words.len() == 3 { self.files.iter().position(|f| f == words[1]).unwrap_or(0) as u32 } else { 0 };
                    let line: u32 = line.parse().unwrap_or(0);
                    let now = self.stepper.mark((in_file << crate::bravo::LINE_BITS) | line);
                    lines.push(format!("    (line {} {})", line, if now { "is marked" } else { "isn't marked any more" }));
                }
                _ => lines.push(format!("    (`{}`: step, into, out, go, stop, see, see N, calls, mark LINE)", next.trim())),
            }
            if matches!(words[..], ["step"] | ["into"] | ["out"] | ["go"]) {
                return Ok(());
            }
        }
    }
}

/// Why a program is stopped whose script says to do something its window hasn't got.
pub const NOT_THERE: &str = "there's no such thing in the window";

/// How a line begins that has the sum of what's drawn (`told_short`), and the sum of nothing.
const DRAWN: &str = "    (drawn: ";
const EMPTY_SUM: u64 = 0xcbf2_9ce4_8422_2325;

/// What a person is told of a program's account that isn't what it was: the first words that are
/// others; and if none are, after what it first draws otherwise.
pub fn otherwise(is: &str, was: &str) -> String {
    let words = |s: &str| s.lines().filter(|l| !l.starts_with(DRAWN)).map(|l| format!("{}\n", l)).collect::<String>();
    let (is_words, was_words) = (words(is), words(was));
    if is_words != was_words {
        let (is, was) = apart(&is_words, &was_words);
        return format!("it says `{}` where it said `{}`", crate::questions::short(is.trim()), crate::questions::short(was.trim()));
    }
    let same = is.lines().zip(was.lines()).take_while(|(x, y)| x == y).map(|(x, _)| x).filter(|l| l.starts_with('[') && !l.starts_with("[size ")).last();
    match same {
        Some(after) => format!("it says what it said, and draws otherwise than it did, first after {}", after),
        None => String::from("it says what it said, and draws otherwise than it did, from the beginning"),
    }
}

/// The first lines two accounts come apart at.
pub fn apart<'a>(is: &'a str, was: &'a str) -> (&'a str, &'a str) {
    let (mut a, mut b) = (is.lines(), was.lines());
    loop {
        match (a.next(), b.next()) {
            (Some(x), Some(y)) if x == y => {}
            (None, None) => return ("", ""),
            (x, y) => return (x.unwrap_or("nothing more"), y.unwrap_or("nothing more")),
        }
    }
}

/// Where something is, as it's said: a line, with its file if that's not the program itself.
pub fn place(file: &Option<String>, line: u32) -> String {
    match file {
        Some(file) => format!("{}, line {}", file, line),
        None => format!("line {}", line),
    }
}

/// From one corner to the next.
fn far(a: [f64; 2], b: [f64; 2]) -> f64 {
    real::sqrt((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1]))
}

impl<A: Around> Host for Pretend<A> {
    fn show(&mut self, line: &str) {
        self.around.mark();
        if !self.around.said(line) {
            self.lines.push(String::from(line));
        }
    }
    fn carry_on(&mut self) -> bool {
        self.around.mark();
        if let Some(asks) = &mut self.asks {
            if *asks == 0 {
                return false;
            }
            *asks -= 1;
        }
        self.around.carry_on()
    }
    fn room(&mut self, bytes: usize) -> bool {
        self.around.mark();
        self.around.room(bytes)
    }
    /// A sub-language's function that a host does (`graphics`): there's no picture here, so
    /// what was asked for is written down as a line among what the program shows, and
    /// answered as a still, empty world would (no key held, the pointer at the corner,
    /// time going by a fiftieth of a second a frame, two hundred frames and then "stopped").
    fn ask(&mut self, question: &str) -> Result<String, String> {
        self.around.mark();
        match self.answers.pop_front() {
            Some(answer) => {
                self.show(&format!("[asked {:?}, answered {:?}]", question, answer));
                Ok(answer)
            }
            None => self.around.typed(question).ok_or_else(|| String::from("the program asked something, and there's nobody here to answer")),
        }
    }
    /// An app's window: written down as it is, among what the program shows; what the
    /// person does next is the next line of the `.in` file (`press Add one`, `type Name:
    /// Ann`, `tick Paid`, `close`), and with no line left the window is closed.
    fn keeps_state(&mut self) -> bool {
        self.keeps
    }

    fn state_waits(&mut self) {
        self.settle = true;
    }

    fn window(&mut self, title: &str, size: (u32, u32), inside: &[Widget]) -> Result<Event, String> {
        // (The moment after which what the app remembers is kept: here, at once.)
        if core::mem::take(&mut self.settle) {
            self.show("[a moment passes]");
            return Ok(Event::Settled);
        }
        self.around.mark();
        self.show(&format!("[window {:?} {} by {}]", title, size.0, size.1));
        fn write<A: Around>(out: &mut Pretend<A>, things: &[Widget], level: usize) {
            let pad = "    ".repeat(level);
            for t in things {
                match t {
                    Widget::Column(inside) | Widget::Row(inside) => {
                        out.show(&format!("{}{}", pad, if matches!(t, Widget::Column(_)) { "column" } else { "row" }));
                        write(out, inside, level + 1);
                    }
                    Widget::Label(words) => out.show(&format!("{}label {:?}", pad, words.as_str())),
                    Widget::Button(words, _) => out.show(&format!("{}button {:?}", pad, words.as_str())),
                    Widget::Field(words, now, _, 1) => out.show(&format!("{}field {:?}: {:?}", pad, words.as_str(), now.as_str())),
                    Widget::Field(words, now, _, lines) => out.show(&format!("{}field {:?} ({} lines): {:?}", pad, words.as_str(), lines, now.as_str())),
                    Widget::Slider(words, least, most, now, whole, _) => out.show(&format!("{}slider {:?} from {} to {}{}: {}", pad, words.as_str(), least, most, if *whole { " (whole numbers)" } else { "" }, now)),
                    Widget::Tick(words, on, _) => out.show(&format!("{}tick {:?}: {}", pad, words.as_str(), if *on { "ticked" } else { "not ticked" })),
                    Widget::Space => out.show(&format!("{}space", pad)),
                    Widget::Pick(words, chosen, _) => {
                        out.show(&format!("{}pick (picked: {})", pad, if *chosen == 0 { String::from("none") } else { chosen.to_string() }));
                        for (k, w) in words.iter().enumerate() {
                            out.show(&format!("{}    {} {:?}", pad, if k as i64 + 1 == *chosen { ">" } else { " " }, w.as_str()));
                        }
                    }
                    Widget::Every(seconds, _) => out.show(&format!("{}every {} seconds", pad, seconds)),
                    Widget::Keys(_) => out.show(&format!("{}keys are heard", pad)),
                    Widget::Opened(_) => out.show(&format!("{}opening it at one of its things is heard", pad)),
                    Widget::Closing(_) => out.show(&format!("{}its closing is heard", pad)),
                    Widget::Canvas(wide, tall, picture, held) => out.show(&format!(
                        "{}canvas {} by {} (picture {}){}{}{}{}{}",
                        pad,
                        wide,
                        tall,
                        picture,
                        if held.fills { ", fills the window" } else { "" },
                        if held.pressed.is_some() { ", can be pressed" } else { "" },
                        if held.dragged.is_some() { ", follows the pointer held down" } else { "" },
                        if held.released.is_some() { ", is told when it's let go" } else { "" },
                        if held.scrolled.is_some() { ", is told of the wheel" } else { "" }
                    )),
                    Widget::Window(title, size, inside, ..) => {
                        out.show(&format!("{}window {:?} {} by {}", pad, title.as_str(), size.0, size.1));
                        write(out, inside, level + 1);
                    }
                    Widget::Dialog(title, inside) => {
                        out.show(&format!("{}dialog {:?}", pad, title.as_str()));
                        write(out, inside, level + 1);
                    }
                    Widget::Menu(name, items) => {
                        out.show(&format!("{}menu {:?}", pad, name.as_str()));
                        write(out, items, level + 1);
                    }
                }
            }
        }
        write(self, inside, 1);
        self.pictures = 0;
        // Everything that can be used, in the order it's on the screen. (With a dialog up,
        // only what's in the dialog; the clock goes on all the same.)
        fn usable<'a>(things: &'a [Widget], out: &mut Vec<&'a Widget>) {
            for t in things {
                match t {
                    Widget::Column(inside) | Widget::Row(inside) | Widget::Menu(_, inside) | Widget::Dialog(_, inside) => usable(inside, out),
                    // (Another window: itself, to be closed, and what's in it.)
                    Widget::Window(_, _, inside, ..) => {
                        out.push(t);
                        usable(inside, out);
                    }
                    Widget::Button(..) | Widget::Field(..) | Widget::Tick(..) | Widget::Pick(..) | Widget::Canvas(..) | Widget::Every(..) | Widget::Slider(..) | Widget::Keys(..) | Widget::Opened(..) | Widget::Closing(..) => out.push(t),
                    _ => {}
                }
            }
        }
        fn dialog(things: &[Widget]) -> Option<&[Widget]> {
            things.iter().find_map(|t| match t {
                Widget::Dialog(_, inside) => Some(&inside[..]),
                Widget::Column(inside) | Widget::Row(inside) => dialog(inside),
                _ => None,
            })
        }
        let mut everything = Vec::new();
        usable(inside, &mut everything);
        let mut all = Vec::new();
        usable(dialog(inside).unwrap_or(inside), &mut all);
        // The clocks: each `every` in the order they come, due so long after it was first
        // seen or last came round.
        let clocks: Vec<(f64, u32)> = everything.iter().filter_map(|t| if let Widget::Every(s, id) = t { Some((*s, *id)) } else { None }).collect();
        self.clock_due.resize(clocks.len(), None);
        for (k, (seconds, _)) in clocks.iter().enumerate() {
            if self.clock_due[k].is_none() {
                self.clock_due[k] = Some(self.clock + (seconds * 1e6) as u64);
            }
        }
        // (`wait 2.5` in the test's lines: time goes by, and whatever comes round in it
        // is done, the soonest first; the line is used up when the time is.)
        if self.waiting.is_none() {
            if let Some(seconds) = self.answers.front().and_then(|l| l.strip_prefix("wait ")).and_then(|s| s.trim().parse::<f64>().ok()) {
                let line = self.answers.pop_front().unwrap_or_default();
                self.show(&format!("[{}]", line));
                self.waiting = Some(self.clock + (seconds.clamp(0.0, 1e6) * 1e6) as u64);
            }
        }
        if let Some(until) = self.waiting {
            let soonest = clocks.iter().enumerate().filter_map(|(k, c)| self.clock_due[k].map(|due| (due, k, c))).min_by_key(|d| d.0);
            match soonest {
                Some((due, k, (seconds, id))) if due <= until => {
                    self.clock = self.clock.max(due);
                    self.clock_due[k] = Some(due + (seconds * 1e6).max(1.0) as u64);
                    self.show(&format!("[the clock comes round: every {} seconds]", seconds));
                    return Ok(Event::Tick(*id));
                }
                _ => {
                    self.clock = self.clock.max(until);
                    self.waiting = None;
                }
            }
        }
        // (Closed, by the script or at its end: an app that says what closing does is
        // told first, and closed the time after.)
        if self.answers.front().is_none_or(|l| l == "close") && !self.closing_told {
            if let Some(id) = everything.iter().find_map(|t| if let Widget::Closing(id) = t { Some(*id) } else { None }) {
                self.closing_told = true;
                self.show("[closing]");
                return Ok(Event::Closing(id));
            }
        }
        let Some(line) = self.answers.pop_front() else {
            self.show("[closed]");
            return Ok(Event::Closed);
        };
        self.show(&format!("[{}]", line));
        if line.starts_with("wait ") {
            // (Two waits in a row: the next time round takes it.)
            self.answers.push_front(line);
            return self.window(title, size, inside);
        }
        let (what, rest) = line.split_once(' ').unwrap_or((line.as_str(), ""));
        // (The nth with those words, if the line ends ` #n`: buttons in a list are alike.)
        let (rest, nth) = match rest.rsplit_once(" #") {
            Some((r, n)) if n.parse::<usize>().is_ok() => (r, n.parse::<usize>().unwrap_or(1)),
            _ => (rest, 1),
        };
        let found = match what {
            "press" => all.iter().filter(|t| matches!(t, Widget::Button(w, _) if w.as_str() == rest)).nth(nth - 1).map(|t| match t {
                Widget::Button(_, id) => Event::Pressed(*id),
                _ => Event::Closed,
            }),
            "type" => {
                let (words, typed) = rest.split_once(": ").unwrap_or((rest, ""));
                // (`\n` in what's typed: a new line, for a field of several lines.)
                all.iter().filter(|t| matches!(t, Widget::Field(w, ..) if w.as_str() == words)).nth(nth - 1).map(|t| match t {
                    Widget::Field(_, _, id, lines) => Event::Typed(*id, if *lines > 1 { typed.replace("\\n", "\n") } else { typed.to_string() }),
                    _ => Event::Closed,
                })
            }
            // `slide Speed: 7.5`: a slider's knob put there.
            "slide" => {
                let (words, to) = rest.split_once(": ").unwrap_or((rest, ""));
                to.trim().parse::<f64>().ok().and_then(|to| {
                    all.iter().filter(|t| matches!(t, Widget::Slider(w, ..) if w.as_str() == words)).nth(nth - 1).map(|t| match t {
                        Widget::Slider(.., id) => Event::Slid(*id, to),
                        _ => Event::Closed,
                    })
                })
            }
            // `shut Help`: one of the app's other windows closed.
            "shut" => all.iter().filter(|t| matches!(t, Widget::Window(w, ..) if w.as_str() == rest)).nth(nth - 1).map(|t| match t {
                Widget::Window(_, _, _, id, _) => Event::Shut(*id),
                _ => Event::Closed,
            }),
            "tick" => all.iter().filter(|t| matches!(t, Widget::Tick(w, _, _) if w.as_str() == rest)).nth(nth - 1).map(|t| match t {
                Widget::Tick(_, on, id) => Event::Ticked(*id, !*on),
                _ => Event::Closed,
            }),
            // `choose 2`: the second of a list's words (` #2`: of the second list).
            "choose" => rest.trim().parse::<i64>().ok().and_then(|which| {
                all.iter().filter(|t| matches!(t, Widget::Pick(..))).nth(nth - 1).map(|t| match t {
                    Widget::Pick(_, _, id) => Event::Picked(*id, which),
                    _ => Event::Closed,
                })
            }),
            // `at 10 20`: a canvas pressed there; `drag 30 40`: the pointer moved there with
            // the button down; `release 30 40`: the button let go there.
            "at" | "drag" | "release" => {
                let mut numbers = rest.split_whitespace().filter_map(|n| n.parse::<f64>().ok());
                let which = |held: &crate::bravo::ui::Held| match what {
                    "at" => held.pressed,
                    "drag" => held.dragged,
                    _ => held.released,
                };
                match (numbers.next(), numbers.next()) {
                    (Some(x), Some(y)) => all.iter().filter_map(|t| if let Widget::Canvas(_, _, _, held) = t { which(held) } else { None }).nth(nth - 1).map(|id| Event::PressedAt(id, x, y)),
                    _ => None,
                }
            }
            // `wheel 10 20 3`: the wheel turned three steps down the page with the pointer
            // there over a canvas (`-3`: up).
            "wheel" => {
                let mut numbers = rest.split_whitespace().filter_map(|n| n.parse::<f64>().ok());
                match (numbers.next(), numbers.next(), numbers.next()) {
                    (Some(x), Some(y), Some(steps)) => all.iter().filter_map(|t| if let Widget::Canvas(_, _, _, held) = t { held.scrolled } else { None }).nth(nth - 1).map(|id| Event::Scrolled(id, x, y, steps as i64)),
                    _ => None,
                }
            }
            // `open 3`: Theos opens the app at the third of its things (as the Applications
            // menu's search does).
            "open" => rest.trim().parse::<i64>().ok().and_then(|place| everything.iter().find_map(|t| if let Widget::Opened(id) = t { Some(Event::Opened(*id, place)) } else { None })),
            // `key 7`, `key enter`: a key pressed in the window, heard if it says what keys do.
            "key" => all.iter().find_map(|t| if let Widget::Keys(id) = t { Some(Event::Key(*id, rest.to_string())) } else { None }),
            // `size 300 400`: the room a canvas that fills the window has from now on.
            "size" => {
                let mut numbers = rest.split_whitespace().filter_map(|n| n.parse::<u32>().ok());
                match (numbers.next(), numbers.next()) {
                    (Some(w), Some(h)) => {
                        self.room = (w, h);
                        Some(Event::Sized)
                    }
                    _ => None,
                }
            }
            "close" => Some(Event::Closed),
            _ => None,
        };
        found.ok_or_else(|| format!("the test asked to `{}`, and {}", line, NOT_THERE))
    }
    fn canvas(&mut self, wide: u32, tall: u32) -> Result<u32, String> {
        self.pictures += 1;
        self.show(&format!("[canvas {}: {} by {}]", self.pictures, wide, tall));
        // (What's drawn goes on the canvas meanwhile: it's the paper, as far as the
        // program can tell.)
        self.paper_aside = Some(core::mem::replace(&mut self.paper, (wide as i64, tall as i64)));
        Ok(self.pictures)
    }
    fn canvas_done(&mut self) {
        self.show("[canvas done]");
        if let Some(paper) = self.paper_aside.take() {
            self.paper = paper;
        }
    }
    fn canvas_room(&mut self) -> (u32, u32) {
        self.room
    }
    /// (What's copied is written down, and is what `copied` gives until something else is.)
    fn copy(&mut self, words: &str) {
        self.show(&format!("[copy {:?}]", words));
        self.copied = words.to_string();
    }
    fn copied(&mut self) -> String {
        self.copied.clone()
    }
    fn kit(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        self.around.mark();
        // A game's world. There's nothing to draw on here, so `draw` writes down what there
        // is to see: each thing's kind, where it is (to a tenth of a dot) and how it's turned.
        if kit == "game" || kit == "game3d" {
            use crate::game::{space::Space, Form, Outline};
            let tenth = |v: f64| {
                let r = real::round(v * 10.0) / 10.0;
                if r == 0.0 { 0.0 } else { r }
            };
            if function != "draw" {
                return if kit == "game" { crate::bravo::play::flat(&mut self.world, function, args) } else { crate::bravo::play::space(&mut self.space, function, args) };
            }
            if kit == "game" {
                let (w, h) = (self.paper.0 as f64, self.paper.1 as f64);
                let draws = self.world.draws(w, h);
                self.show(&format!("[game draw: {} to see]", draws.len()));
                for d in draws {
                    let kind = self.world.thing(d.id).map(|t| t.kind.clone()).unwrap_or_default();
                    let caption = if d.caption.is_empty() { String::new() } else { format!(" {:?}", d.caption) };
                    // (And the picture shown on it, if it has one.)
                    let caption = if d.picture.is_empty() { caption } else { format!("{} picture {:?}", caption, d.picture) };
                    let line = match d.outline {
                        Outline::Line(from, to) => format!("    line from ({}, {}) to ({}, {})", tenth(from[0]), tenth(from[1]), tenth(to[0]), tenth(to[1])),
                        // (A hinge's mark: no thing of its own.)
                        Outline::Round(at, _, _) if d.id == 0 => format!("    hinge at ({}, {})", tenth(at[0]), tenth(at[1])),
                        Outline::Round(at, r, turned) => format!("    ball {:?} at ({}, {}) radius {} turned {} #{:06x}{}", kind, tenth(at[0]), tenth(at[1]), tenth(r), tenth(turned), d.colour, caption),
                        Outline::Corners(c) => {
                            let (wide, tall) = (far(c[0], c[1]), far(c[1], c[2]));
                            let turned = real::atan2(c[1][1] - c[0][1], c[1][0] - c[0][0]).to_degrees();
                            format!("    block {:?} at ({}, {}) {} by {} turned {} #{:06x}{}", kind, tenth(d.middle[0]), tenth(d.middle[1]), tenth(wide), tenth(tall), tenth(turned), d.colour, caption)
                        }
                    };
                    self.show(&line);
                }
            } else {
                let space: &Space = &self.space;
                let (eye, at) = space.view();
                let mut lines = alloc::vec![format!("[game3d draw: {} to see, from ({}, {}, {}) towards ({}, {}, {})]", space.draws().len(), tenth(eye[0]), tenth(eye[1]), tenth(eye[2]), tenth(at[0]), tenth(at[1]), tenth(at[2]))];
                for d in space.draws() {
                    let kind = space.thing(d.id).map(|t| t.kind.clone()).unwrap_or_default();
                    let what = match d.form {
                        Form::Ball { radius } => format!("ball {:?} radius {}", kind, tenth(radius)),
                        Form::Solid { wide, deep, tall } => format!("block {:?} {} by {} by {}", kind, tenth(wide), tenth(deep), tenth(tall)),
                        Form::Block { wide, tall } => format!("block {:?} {} by {}", kind, tenth(wide), tenth(tall)),
                    };
                    lines.push(format!("    {} at ({}, {}, {}) #{:06x}", what, tenth(d.at[0]), tenth(d.at[1]), tenth(d.at[2]), d.colour));
                }
                for l in lines {
                    self.show(&l);
                }
            }
            return Ok(Value::Nothing);
        }
        // Kept things and files: in memory here, and what's written shown as it's written.
        // (The names are files' names by now: Bravo has looked them over.)
        if kit == "store" {
            let text = |k: usize| match args.get(k) {
                Some(Value::Text(t)) => t.to_string(),
                _ => String::new(),
            };
            let name = text(0);
            return Ok(match function {
                "write_file" => {
                    self.show(&format!("[store write_file {:?}]", name));
                    for line in text(1).lines() {
                        self.show(&format!("    | {}", line));
                    }
                    self.files.insert(name, text(1));
                    Value::Nothing
                }
                "read_file" => self.files.get(&name).map_or(Value::Nothing, |t| Value::Text(Counted::new(t.clone()))),
                "forget" => {
                    // (An app's state set aside is said: no program can forget that file.)
                    if name == crate::bravo::keep::STATE_FILE {
                        self.show(&format!("[store forget {:?}]", name));
                    }
                    self.files.remove(&name);
                    Value::Nothing
                }
                // (Past the program's folder there are always the same few files here: two
                // photos, a film, a sound, a PDF of a web page and a list.)
                "files_of" => {
                    let names: &[&str] = match name.as_str() {
                        "pictures" => &["Apple pie.jpg", "Sunday roast.jpg"],
                        "films" => &["Rolling the pastry.mp4"],
                        "sounds" => &["Grandma tells it.wav"],
                        "documents" => &["Apple pie from the web.pdf", "Shopping list.txt"],
                        "pdfs" => &["Apple pie from the web.pdf"],
                        _ => return Err(format!("`files_of` knows \"pictures\", \"films\", \"sounds\", \"documents\" and \"pdfs\", not `{}`", name)),
                    };
                    Value::List(Counted::new(Items(names.iter().map(|n| Value::Text(Counted::new(n.to_string()))).collect())))
                }
                "open_file" => {
                    self.show(&format!("[store open_file {:?}]", name));
                    Value::Truth(!name.starts_with("missing"))
                }
                "pdf_words" => {
                    if name.ends_with(".pdf") && !name.starts_with("missing") {
                        Value::Text(Counted::new(WEB_PAGE.concat()))
                    } else {
                        Value::Nothing
                    }
                }
                _ => Value::List(Counted::new(Items(self.files.keys().map(|k| Value::Text(Counted::new(k.clone()))).collect()))),
            });
        }
        // The computer itself: files as bytes are kept with the others (a file written as
        // words reads back as those words' bytes); and what the computer says of itself
        // is always the same here: four cores, four thousand million bytes of memory with
        // three free, a battery at 87 in the hundred.
        if kit == "machine" {
            let name = match args.first() {
                Some(Value::Text(t)) => t.to_string(),
                _ => String::new(),
            };
            return match function {
                "write_bytes" => {
                    let bytes = crate::bravo::kit::bytes_in(args.get(1))?;
                    self.show(&format!("[machine write_bytes {:?}: {} bytes]", name, bytes.len()));
                    self.byte_files.insert(name, bytes);
                    Ok(Value::Nothing)
                }
                "read_bytes" => Ok(match (self.byte_files.get(&name), self.files.get(&name)) {
                    (Some(bytes), _) => crate::bravo::kit::bytes_out(bytes),
                    (None, Some(words)) => crate::bravo::kit::bytes_out(words.as_bytes()),
                    (None, None) => Value::Nothing,
                }),
                "cores" => Ok(Value::Whole(4)),
                "memory" => Ok(Value::Whole(4_000_000_000)),
                "memory_free" => Ok(Value::Whole(3_000_000_000)),
                "battery" => Ok(Value::Whole(87)),
                _ => Err(format!("Bravo itself went wrong here (`machine` has no `{}` for whoever runs the program)", function)),
            };
        }
        // The clock: always the same moment here (a Monday afternoon), on a 12-hour clock,
        // in a town where the sun rose at 7:59 and sets at 4:31 under a waxing moon. (An
        // alarm rung and an app said to be busy are written down, below.)
        if kit == "time" && !matches!(function, "wait" | "sound_alarm" | "busy") {
            // (Once a test has let time pass between two openings, `away`, the clock moves:
            // by that, and by what goes by in the app.)
            let at = 15 * 3600 + 4 * 60 + 5 + if self.away > 0 { self.away + self.clock / 1_000_000 } else { 0 };
            return Ok(match function {
                "year" => Value::Whole(2026),
                "month" => Value::Whole(12),
                "day" => Value::Whole(14 + (at / 86_400) as i64),
                "hour" => Value::Whole((at / 3600 % 24) as i64),
                "minute" => Value::Whole((at / 60 % 60) as i64),
                "second" => Value::Whole((at % 60) as i64),
                // (Theos had been running for a thousand seconds; or, started again since,
                // for twenty when the app was opened.)
                "uptime" => Value::Number(match self.started_again {
                    Some((at, away)) => 20.0 + (self.away - away) as f64 + (self.clock - at) as f64 / 1e6,
                    None => 1000.0 + self.away as f64 + self.clock as f64 / 1e6,
                }),
                "hours24" => Value::Truth(false),
                "sunrise" => Value::Whole(7 * 60 + 59),
                "sunset" => Value::Whole(16 * 60 + 31),
                "daylight" => Value::Whole(8 * 60 + 32),
                "moon" => Value::Text(Counted::new(String::from("Waxing crescent"))),
                "moon_lit" => Value::Whole(24),
                // (A few days with a holiday, the moon's changes on four days of every
                // month, and the same sun and moon in words every day.)
                "holiday_on" | "moon_change_on" | "sun_on" | "moon_on" => {
                    let w = |k: usize| if let Some(Value::Whole(w)) = args.get(k) { *w } else { 0 };
                    let text = |t: &str| Value::Text(Counted::new(String::from(t)));
                    match function {
                        "holiday_on" => text(match (w(1), w(2)) {
                            (1, 1) => "New Year's Day",
                            (12, 24) => "Christmas Eve",
                            (12, 25) => "Christmas Day",
                            _ => "",
                        }),
                        "moon_change_on" => Value::Whole(match w(2) {
                            9 => 0,
                            17 => 1,
                            24 => 2,
                            1 => 3,
                            _ => -1,
                        }),
                        "sun_on" => text("Sunrise 7:59 AM, sunset 4:31 PM"),
                        _ => text("Waxing crescent moon, 24% lit"),
                    }
                }
                _ => Value::Text(Counted::new(crate::bravo::kit::weekday(2026, 12, 14).to_string())),
            });
        }
        let said: Vec<String> = args
            .iter()
            .map(|a| match a {
                Value::Whole(w) => w.to_string(),
                Value::Number(n) => format!("{}", real::round(n * 1000.0) / 1000.0),
                Value::Truth(b) => b.to_string(),
                Value::Text(t) => format!("{:?}", t.as_str()),
                Value::Colour(c) => format!("#{:06x}", c),
                _ => String::from("?"),
            })
            .collect();
        self.show(&format!("[{} {}({})]", kit, function, said.join(", ")));
        Ok(match (function, args) {
            ("paper", [Value::Whole(w), Value::Whole(h)]) => {
                if *w < 1 || *h < 1 || *w > 4000 || *h > 4000 {
                    return Err(format!("a paper {} by {} was asked for (it can be from 1 to 4,000 each way)", w, h));
                }
                self.paper = (*w, *h);
                Value::Nothing
            }
            ("letters", [Value::Whole(tall)]) => {
                self.letters = (*tall).clamp(6, 400);
                Value::Nothing
            }
            // (There are no letters to measure here: each is taken to be half as wide as
            // it's tall.)
            ("written_wide", [Value::Text(words)]) => Value::Number(words.chars().count() as f64 * self.letters as f64 * 0.5),
            ("room_wide", _) => Value::Whole(self.room.0 as i64),
            ("room_tall", _) => Value::Whole(self.room.1 as i64),
            ("paper_wide", _) => Value::Whole(self.paper.0),
            ("paper_tall", _) => Value::Whole(self.paper.1),
            ("colour", [Value::Whole(r), Value::Whole(g), Value::Whole(b)]) => Value::Colour(((*r).clamp(0, 255) as u32) << 16 | ((*g).clamp(0, 255) as u32) << 8 | (*b).clamp(0, 255) as u32),
            ("seconds", _) => Value::Number((self.clock - self.opened) as f64 / 1e6),
            ("wait", [Value::Number(s)]) => {
                self.clock += (s.clamp(0.0, 1e9) * 1e6) as u64;
                Value::Nothing
            }
            // (Every picture here is 64 by 48, but one whose name begins "missing".)
            ("picture_wide" | "picture_tall", [Value::Text(name)]) => Value::Whole(if name.starts_with("missing") { 0 } else if function == "picture_wide" { 64 } else { 48 }),
            ("picture_filling", [Value::Text(name), ..]) => Value::Truth(!name.starts_with("missing")),
            ("picture" | "picture_sized", [Value::Text(name), ..]) if name.starts_with("missing") => return Err(format!("there's no picture called `{}` in the program's folder or beside the program", name)),
            ("key" | "pointer_down" | "sounding" | "saying", _) => Value::Truth(false),
            ("can_dictate", _) => Value::Truth(true),
            ("dictating", _) => Value::Truth(self.dictating),
            ("dictate" | "stop_dictating", _) => {
                self.dictating = function == "dictate";
                Value::Nothing
            }
            ("pointer_x" | "pointer_y", _) => Value::Number(0.0),
            ("next_frame", _) => {
                self.frames += 1;
                self.clock += 20_000;
                if self.frames > 200 {
                    return Err(String::from("stopped"));
                }
                Value::Nothing
            }
            _ => Value::Nothing,
        })
    }
    /// One task of several comes to a word that waits: it's told "not yet" until the
    /// pretend clock (which `idle` moves on when every task is waiting) says so.
    fn kit_soon(&mut self, task: u32, again: bool, kit: &str, function: &str, args: &[Value]) -> Result<Option<Value>, String> {
        self.around.mark();
        match (function, args) {
            ("wait", [Value::Number(s)]) => {
                if !again {
                    self.show(&format!("[time wait({})]", real::round(s * 1000.0) / 1000.0));
                    self.due.insert(task, self.clock + (s.clamp(0.0, 1e9) * 1e6) as u64);
                    return Ok(None);
                }
                if self.due.get(&task).is_none_or(|due| *due <= self.clock) {
                    self.due.remove(&task);
                    return Ok(Some(Value::Nothing));
                }
                Ok(None)
            }
            ("next_frame", _) => {
                if !again {
                    self.show("[graphics next_frame()]");
                    self.frame_due.insert(task, self.frames + 1);
                    return Ok(None);
                }
                if self.frame_due.get(&task).is_none_or(|due| *due <= self.frames) {
                    self.frame_due.remove(&task);
                    return Ok(Some(Value::Nothing));
                }
                Ok(None)
            }
            _ => self.kit(kit, function, args).map(Some),
        }
    }
    fn shared(&mut self, _things: usize, _cores: usize) {
        self.shared += 1;
    }
    /// Every task is waiting: the pretend clock goes on to the next thing any of them is
    /// waiting for (the next frame, or the soonest wait's end).
    fn idle(&mut self) -> bool {
        self.around.mark();
        let frame = if self.frame_due.is_empty() { u64::MAX } else { (self.frames as u64 + 1) * 20_000 };
        let wait = self.due.values().min().copied().unwrap_or(u64::MAX);
        if frame == u64::MAX && wait == u64::MAX {
            return false;
        }
        if frame <= wait {
            self.frames += 1;
            if self.frames > 200 {
                return false;
            }
        }
        self.clock = self.clock.max(frame.min(wait));
        self.carry_on()
    }
    /// A program that's stepped through has come to a line.
    fn line(&mut self, at: &Line) -> Result<(), String> {
        self.around.mark();
        self.around.line(at, &mut self.lines)
    }
}

/// What `pdf_words` says of the one PDF there is here: a small web page with a recipe on it,
/// as Chromium printed it and `src/pdf/pagewords.bravo` read it.
const WEB_PAGE: [&str; 29] = [
    "title\tGrandma's Apple Pie Recipe - Tasty Kitchen\n",
    "page\t1\n",
    "80\t240\t972\t12/26/26, 7:48 PM\n",
    "80\t2709\t4443\tGrandma's Apple Pie Recipe - Tasty Kitchen\n",
    "120\t360\t2000\tHome · Recipes · About · Contact\n",
    "255\t360\t2698\tGrandma's Apple Pie\n",
    "120\t360\t5758\tThis is the pie my grandmother made every autumn when the apples came in from the orchard behind the house,\n",
    "120\t360\t3256\tand the smell of it still takes me straight back to her kitchen.\n",
    "\n",
    "180\t487\t1364\tIngredients\n",
    "120\t787\t2338\t6 large apples, peeled and sliced\n",
    "120\t787\t1591\t200 g plain flour\n",
    "120\t787\t1604\t100 g cold butter\n",
    "120\t787\t1371\t½ cup sugar\n",
    "120\t787\t1521\t1 tsp cinnamon\n",
    "180\t487\t1418\tInstructions\n",
    "120\t667\t5488\t1. Heat the oven to 180°C. Rub the butter into the flour until it looks like breadcrumbs, then add just\n",
    "120\t787\t3260\tenough cold water to bring it together into a dough.\n",
    "120\t667\t3167\t2. Roll out half the pastry and line a pie dish with it.\n",
    "120\t667\t5528\t3. Toss the apples with the sugar and cinnamon, pile them into the dish, and cover with the rest of the\n",
    "120\t787\t1103\tpastry.\n",
    "120\t667\t2401\t4. Bake for 40 minutes until golden.\n",
    "180\t487\t917\tNotes\n",
    "120\t487\t2923\tBramley apples are best. Serve warm with custard.\n",
    "\n",
    "120\t360\t1417\t© 2026 Tasty Kitchen\n",
    "\n",
    "80\t240\t1711\thttps://tastykitchen.example/grandmas-apple-pie\n",
    "80\t5751\t5880\t1/1\n",
];
