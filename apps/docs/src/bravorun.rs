//! A Bravo program run inside an app, a little at a time, so the app stays awake: its window
//! still draws, a Stop button still works, and what the program shows appears as it's shown.
//!
//! The interpreter (`src/bravo/run.rs`) runs on a stack of its own (`theos_app::side`). Every
//! few thousand steps it asks whether to carry on, and that's where it's paused when its
//! turn's time is up; the app's next frame gives it another turn.
//!
//! This is also where the words of the sub-languages that need Theos are done
//! (`src/bravo/kit.rs` says what they are):
//!
//! - `graphics`: a program's paper is a picture kept here, which whoever runs the program
//!   shows.
//! - `store`: files in a folder of the program's own, `Documents/Bravo/<its name>`. Bravo
//!   has looked the names over before they get here, so a program can't name its way out.
//! - `time`: Theos's clock.
//! - `sound`: a line of notes and sounds on top, made here and played as a game's sounds
//!   are (heard while the window is in front and no music or video is playing).
//!
//! A program that asks something (`ask`) waits, paused, until whoever runs it hands it what
//! was typed (`asking`, `answer`). An app (`src/bravo/ui.rs`) hands over what's in its
//! window each time it has described it, and waits the same way for what the person does
//! next (`with_window`, `did`).

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::bravo::code::Code;
use crate::bravo::run::{Host, Items, Limits, Line, Stopped, Value};
use crate::bravo::step::{Go, Stepper};
use crate::bravo::share::Counted;
use crate::bravo::ui::{Event, Widget};
use crate::fs::DirEntry;
use crate::library::Storage;
use crate::paper::Paper;
use crate::usb::Usb;
use theos_app::hda;
use theos_app::side::{self, Side};

/// The interpreter's stack. A program's own calls aren't on it (they're frames in the
/// program's memory: `LIMITS.depth` is how many may be inside each other); what is, is a
/// value being worked out, as deep as it's written, and whatever of Theos does the work
/// under a word. The Terminal's `selftest` measures how much the deepest takes.
const STACK: usize = 2 * 1024 * 1024;
pub const LIMITS: Limits = Limits { depth: 10_000, ask_every: 4000, share: true, native: true, sure: false, trial: crate::bravo::run::TRIAL };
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

/// A paper of the usual size, for the screen as it is now (`Paper`: at a larger size of
/// things, its picture has the screen's own pixels).
fn usual_paper() -> Paper {
    Paper::new(PAPER.0, PAPER.1, theos_app::scale())
}
const PAPER_MOST: i64 = 2000;
const FRAME_US: u64 = 20_000;
/// The most words in one of a program's files, and the most files in its folder.
const FILE_MOST: usize = 4 * 1024 * 1024;
/// The biggest file read as bytes (each byte is a value of its own to the program).
const BYTES_MOST: usize = 1_000_000;
/// Pictures from files (`picture`): the biggest file read, how many a program may have,
/// the dots they may have in all, and the most a side is kept at (a bigger one is made
/// smaller as it's read).
const PICTURE_FILE_MOST: u64 = 24 * 1024 * 1024;
const PICTURES_MOST: usize = 64;
const PICTURE_DOTS_MOST: usize = 24_000_000;
const PICTURE_SIDE_MOST: usize = 2000;
/// Pictures made to fill a box (`picture_filling`) are kept small, in two sizes: for a box up
/// to `FILL_SMALL` dots a side (a list's pictures) no bigger than that, for a bigger box no
/// bigger than `FILL_BIG` (both times the screen's scale). How many are kept and the dots
/// they may have in all: the ones drawn least lately make room for new ones.
const FILL_SMALL: usize = 200;
const FILL_BIG: usize = 720;
const FILLS_MOST: usize = 400;
const FILL_DOTS_MOST: usize = 10_000_000;
/// The most names `files_of` gives, and the biggest PDF `pdf_words` reads.
const FOUND_MOST: usize = 2000;
const PDF_MOST: u64 = 96 * 1024 * 1024;
/// The files `files_of` takes for films, sounds and documents (pictures are whatever Theos
/// shows as photos).
const FILM_ENDINGS: [&str; 12] = ["mp4", "m4v", "mov", "mkv", "webm", "avi", "mpg", "mpeg", "ts", "m2ts", "3gp", "ogv"];
const SOUND_ENDINGS: [&str; 12] = ["mp3", "m4a", "wav", "flac", "ogg", "oga", "opus", "aac", "aif", "aiff", "caf", "amr"];
const PAPER_ENDINGS: [&str; 13] = ["pdf", "txt", "odt", "docx", "doc", "rtf", "md", "epub", "ods", "xlsx", "xls", "csv", "html"];
const FILES_MOST: usize = 500;
/// The least time from one write to the next (microseconds).
const WRITE_EVERY_US: u64 = 100_000;
/// How long after the last thing the person did what an app remembers is kept: long enough
/// that typing a line is one writing, short enough that little is lost to a power cut.
const SETTLE_US: u64 = 2_000_000;
/// The folder under Documents where each program has a folder of its own.
const KEPT_IN: &str = "Bravo";

// ---- sound ----------------------------------------------------------------------------------

/// Sound's rate (frames a second), how far ahead of the speakers it's kept made (at the
/// least, and at the most: further on a computer whose frames come slowly), the most notes
/// that wait in line (a program with more to play waits itself) and the most sounds on top
/// at once.
const RATE: f64 = 48_000.0;
const AHEAD: u64 = 5760;
const AHEAD_MOST: u64 = 14_400;
const LINE_MOST: usize = 256;
const OVER_MOST: usize = 8;
const WAVE: usize = 1024;

/// One note or sound: how many times a second (0: a rest), how many frames of it are still
/// to play and how many it has in all, and where in its wave it is.
struct Voice {
    hertz: f32,
    left: u32,
    all: u32,
    phase: f32,
}

impl Voice {
    fn new(hertz: f64, seconds: f64) -> Voice {
        let hertz = if hertz.is_finite() && hertz >= 20.0 { hertz.min(12_000.0) as f32 } else { 0.0 };
        let seconds = if seconds.is_finite() { seconds.clamp(0.0, 30.0) } else { 0.0 };
        let all = (seconds * RATE) as u32;
        Voice { hertz, left: all, all, phase: 0.0 }
    }

    /// Its next frames added into `out` (stereo, from frame `from`), as loud as `loud`.
    /// How many frames it filled.
    fn add(&mut self, out: &mut [i16], from: usize, wave: &[f32], loud: f32) -> usize {
        let frames = (out.len() / 2 - from).min(self.left as usize);
        if self.hertz > 0.0 {
            let step = self.hertz * WAVE as f32 / RATE as f32;
            // (It comes in over a few thousandths of a second and goes out over a few more,
            // so that notes don't click; a little softer as it goes on.)
            let (rise, fall) = (192.min(self.all / 4).max(1), 1200.min(self.all / 3).max(1));
            for k in 0..frames {
                let at = self.all - self.left + k as u32;
                let edge = (at as f32 / rise as f32).min((self.all - at) as f32 / fall as f32).min(1.0);
                let level = edge * (1.0 - 0.35 * at as f32 / self.all as f32) * loud;
                let v = (wave[self.phase as usize % WAVE] * level) as i16;
                self.phase += step;
                if self.phase >= WAVE as f32 {
                    self.phase -= WAVE as f32;
                }
                let i = (from + k) * 2;
                out[i] = out[i].saturating_add(v);
                out[i + 1] = out[i + 1].saturating_add(v);
            }
        }
        self.left -= frames as u32;
        frames
    }
}

/// What a program's `sound` words play.
#[derive(Default)]
struct Tune {
    /// The notes in line, each played after the one before.
    line: VecDeque<Voice>,
    /// Sounds on top, all at once.
    over: Vec<Voice>,
    /// A note's shape, made the first time one is played.
    wave: Vec<f32>,
    /// The sound card is this program's now; and how many turns it has had nothing to play.
    on: bool,
    idle: u32,
    /// When the notes were last moved on while they couldn't be heard.
    unheard_at: u64,
    /// When the sound card was last fed, and how long the turns have been taking lately
    /// (microseconds: the longest of late, forgotten slowly).
    fed_at: u64,
    slow: u64,
}

impl Tune {
    fn sounding(&self) -> bool {
        !self.line.is_empty() || !self.over.is_empty()
    }

    fn quiet(&mut self) {
        self.line.clear();
        self.over.clear();
        if self.on {
            hda::stop(hda::GAMES);
            self.on = false;
        }
    }

    /// Frames made and thrown away, or made into `out`.
    fn make(&mut self, out: &mut [i16]) {
        let frames = out.len() / 2;
        let mut at = 0;
        while at < frames {
            let Some(note) = self.line.front_mut() else { break };
            at += note.add(out, at, &self.wave, 7000.0);
            if note.left == 0 {
                self.line.pop_front();
            }
        }
        for v in &mut self.over {
            v.add(out, 0, &self.wave, 5500.0);
        }
        self.over.retain(|v| v.left > 0);
    }

    /// Keep the sound card fed (every turn).
    fn pump(&mut self) {
        let now = theos_app::cpu::now_us();
        if !self.sounding() {
            self.unheard_at = now;
            if self.on {
                self.idle += 1;
                if self.idle > 60 {
                    hda::stop(hda::GAMES);
                    self.on = false;
                }
            }
            return;
        }
        self.idle = 0;
        if self.wave.is_empty() {
            // A plain wave with a little of the two above it: softer on the ear than a
            // square one, and still heard from a small speaker.
            self.wave = (0..WAVE)
                .map(|k| {
                    let x = k as f32 * core::f32::consts::TAU / WAVE as f32;
                    (real::sinf(x) + 0.28 * real::sinf(2.0 * x) + 0.12 * real::sinf(3.0 * x)) / 1.3
                })
                .collect();
        }
        // No sound card, or it's another's (music playing, or this window isn't in front):
        // the notes go by unheard, in their own time, so a program that waits for its tune
        // still carries on.
        if !hda::available() || hda::busy_for(hda::GAMES) {
            self.on = false;
            let frames = ((now.saturating_sub(self.unheard_at)) as f64 * RATE / 1_000_000.0) as usize;
            if frames >= 480 {
                self.unheard_at = now;
                let mut nowhere = alloc::vec![0i16; frames.min(48_000) * 2];
                self.make(&mut nowhere);
            }
            return;
        }
        self.unheard_at = now;
        if !self.on {
            hda::start(hda::GAMES);
            self.on = true;
            self.fed_at = now;
            self.slow = 0;
        }
        // Far enough ahead to last until the next turn and the one after, however long
        // turns are taking: a hundredth of a second each as a rule (and then a `beep` is
        // heard about a tenth of a second after it's asked for), a fifth where a window
        // takes that long to draw.
        self.slow = (self.slow * 15 / 16).max(now.saturating_sub(self.fed_at).min(400_000));
        self.fed_at = now;
        let lead = (self.slow * 48 / 1000 * 5 / 2).clamp(AHEAD, AHEAD_MOST);
        let ahead = hda::write_pos().saturating_sub(hda::played());
        let frames = (lead.saturating_sub(ahead) as usize).min(hda::wanted(hda::GAMES));
        if frames == 0 {
            return;
        }
        let mut out = alloc::vec![0i16; frames * 2];
        self.make(&mut out);
        hda::queue(hda::GAMES, &out);
    }
}

// ---- the link between the program and whoever runs it -------------------------------------------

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
    /// What the program is asking (it waits until it's answered), and the answer.
    asking: Option<String>,
    answer: Option<String>,
    /// The program is waiting until then (`wait`).
    wake_at: Option<u64>,
    /// A program doing several things at once (`together`): which of its tasks are waiting
    /// until when, which for the next frame (and whether the picture they drew has been
    /// shown), and which one is asking.
    waits: Vec<(u32, u64)>,
    frame_waits: Vec<u32>,
    frame_shown: bool,
    asker: Option<u32>,
    /// An app's window being described: the pictures its canvases have drawn so far, and,
    /// while one is being drawn, the program's own paper put aside (its drawing words go
    /// on the canvas meanwhile). And when each of the window's `every`s next comes round.
    canvases: Vec<Paper>,
    aside: Option<Option<Paper>>,
    clocks: Vec<u64>,
    tune: Tune,
    /// An app's window as it last described it, whether the app is waiting for something
    /// to be done to it, and what was done.
    window: Option<Window>,
    at_window: bool,
    did: Option<Event>,
    /// Whoever runs the program has somewhere to show a window (the Terminal hasn't).
    windows: bool,
    /// The app is being used, not tried out: what it remembers is kept as the person uses
    /// it and is there again when it's opened (`Host::keeps_state`). For one of Theos's
    /// own apps, in this file of the person's where Theos keeps its own, not in a folder
    /// of the program's. And when the state that waits to be kept is to be (a moment after
    /// the last thing the person did).
    keeps: bool,
    state_as: Option<String>,
    settle_at: Option<u64>,
    /// A game's world: flat, and in space; and what draws the one in space (made when
    /// it's first drawn).
    world: crate::game::World,
    space: crate::game::space::Space,
    view3: Option<crate::view3::View3>,
    /// The pictures read from files so far, by name (small letters): None for one that
    /// wasn't found or couldn't be read as a picture.
    pictures: Vec<(String, Option<Rc<crate::image::Image>>)>,
    /// The pictures made small to fill boxes (`picture_filling`): each one's name (small
    /// letters), whether it's the bigger of the two sizes, the picture (None: there's no
    /// such picture), and when it was last drawn, by `fill_clock`.
    fills: Vec<(String, bool, Option<Rc<crate::image::Image>>, u64)>,
    fill_clock: u64,
    /// The room a canvas that fills an app's window has now (whoever shows the window
    /// says: `Runner::set_room`).
    room: (u32, u32),
    /// A program that's stepped through: where it's to stop next; where it's stopped now
    /// (it waits there until it's told how to go on); how it's to go on, once that's
    /// been said; and how many times it has stopped so far. With the names of the files
    /// the program is made of, for saying where it is.
    stepper: Option<Stepper>,
    halt: Option<Halt>,
    go: Option<Go>,
    halts: u32,
    files: Vec<String>,
    /// One of Theos's own apps keeps these files where Theos keeps its own (the Clock's
    /// Clock.txt, which Theos reads too), not in a folder of the program's: each with its
    /// words as last read or written (None: to be read afresh, as after `files_changed`),
    /// and whether it's one each person has their own of (Notes.txt), not one for everyone
    /// (Clock.txt).
    theirs: Vec<(&'static str, Option<String>, bool)>,
    /// Whether the app last said it's at work (`busy`), so Theos is told only of a change.
    busy: bool,
    /// The month Theos last said the days of (`holiday_on` and the like): its year, month,
    /// and each day's holiday, moon's change, sun and moon (`theos_app::days`).
    days: Option<(u16, u8, Vec<(String, i8, String, String)>)>,
}

/// Where a program that's stepped through is stopped: the line it has come to and hasn't
/// done yet (in which file, if that's one the program uses and not the program itself),
/// which of the things it's doing at once is there (1: the program has only the one), and
/// how it got there: the function it's in first, then the one that called that, and so on
/// out to where it started.
pub struct Halt {
    pub line: u32,
    pub file: Option<String>,
    pub task: u32,
    pub calls: Vec<Call>,
    /// There are this many more calls further out than those (a function that has called
    /// itself very many times).
    pub more: usize,
}

/// One of the functions a stopped program is in: its name, the line it's at, and its names
/// that are in sight there with what each holds now, written as `show` would.
pub struct Call {
    pub name: String,
    pub line: u32,
    pub file: Option<String>,
    pub values: Vec<(String, String)>,
}

/// The most calls a stopped program's are looked at (the innermost).
const CALLS_SEEN: usize = 60;

/// An app's window: its title, the size it asks for, and what's in it.
pub struct Window {
    pub title: String,
    pub size: (u32, u32),
    pub inside: Vec<Widget>,
    /// The pictures its canvases drew, in the order they were drawn (a `Widget::Canvas`
    /// says which is its own).
    pub pictures: Vec<Paper>,
}

/// Where a program's other files (`use "shapes"`) are looked for.
pub enum Beside {
    /// In this folder of Theos storage: the program's own.
    Folder(DirEntry),
    /// In this folder of a drive.
    Drive(u32, usize, DirEntry),
    /// By name, anywhere in Theos storage (a program that hasn't been saved has no folder).
    Anywhere,
    /// Among the files Theos carries for one of its own apps (their names and texts).
    Carried(&'static [(&'static str, &'static str)]),
    /// Nowhere, and why.
    Nowhere(&'static str),
}

/// A program's text checked and made ready to run, the files it uses read from where
/// they're kept (`name`: the program's own file's).
pub fn compile(source: &str, name: &str, beside: &Beside) -> Result<Code, Vec<crate::bravo::Problem>> {
    compile_for(source, name, beside, false)
}

/// The same, and `stepping`: made to be stepped through a line at a time (`Runner::step`).
pub fn compile_for(source: &str, name: &str, beside: &Beside, stepping: bool) -> Result<Code, Vec<crate::bravo::Problem>> {
    compile_noting(source, name, beside, stepping, &mut Vec::new())
}

/// The same, noting each file the program uses and its text's hash.
fn compile_noting(source: &str, name: &str, beside: &Beside, stepping: bool, used: &mut Vec<(String, [u8; 32])>) -> Result<Code, Vec<crate::bravo::Problem>> {
    crate::bravo::compile_for(source, name, &mut |wanted| {
        // (A file beside the program first; then Theos's own of that name, if it has one.)
        let text = read_used(beside, wanted).or_else(|why| theos_own(wanted).map(String::from).ok_or(why))?;
        used.push((String::from(wanted), hash(&[text.as_bytes()])));
        Ok(text)
    }, stepping)
}

/// Files of Bravo that come with Theos, for any program to `use` by name: `space`, places,
/// directions and the maps between spaces (what Theos's own shaders are written with,
/// `src/g3d/shaders`).
fn theos_own(wanted: &str) -> Option<&'static str> {
    match wanted {
        "space" => Some(include_str!("../../../src/g3d/shaders/space.bravo")),
        _ => None,
    }
}

/// The text of a file a program uses (`use "shapes"`), from beside it.
fn read_used(beside: &Beside, wanted: &str) -> Result<String, String> {
    let (mut storage, mut usb) = (Storage::new(), Usb::new());
    let file = format!("{}.bravo", wanted);
    let said = |e: crate::fs::FsError| String::from(e.message());
    let missing = || format!("there's no `{}` beside the program", file);
    let bytes = match beside {
        Beside::Folder(dir) => {
            let entry = storage.list(&mut usb, dir).map_err(said)?.into_iter().find(|e| !e.is_dir && e.name.eq_ignore_ascii_case(&file)).ok_or_else(missing)?;
            storage.read_file(&mut usb, &entry).map_err(said)?
        }
        Beside::Drive(drive, vol, dir) => {
            let entry = usb.list(*drive, *vol, dir).map_err(said)?.into_iter().find(|e| !e.is_dir && e.name.eq_ignore_ascii_case(&file)).ok_or_else(missing)?;
            usb.read_file(*drive, *vol, &entry).map_err(said)?
        }
        Beside::Anywhere => {
            let lower = file.to_lowercase();
            let (_, entry) = storage.all_files(&mut usb, &|n| n.to_lowercase() == lower).into_iter().next().ok_or_else(|| format!("there's no `{}` in Theos storage", file))?;
            storage.read_file(&mut usb, &entry).map_err(said)?
        }
        Beside::Carried(files) => return files.iter().find(|f| f.0 == wanted).map(|f| String::from(f.1)).ok_or_else(missing),
        Beside::Nowhere(why) => return Err(String::from(*why)),
    };
    if bytes.len() > 2 * 1024 * 1024 {
        return Err(format!("`{}` is too big to be part of a program (over 2 MB)", file));
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(String::from(text.strip_prefix('\u{FEFF}').unwrap_or(&text)))
}

fn hash(parts: &[&[u8]]) -> [u8; 32] {
    let mut out = [0u8; 32];
    crate::math::blake2::blake2b(&mut out, parts);
    out
}

/// A program made ready since the app started: what it was made from (its text's hash with
/// how it was made, and each file it uses with its text's hash), the program made ready,
/// machine code and all, and when it was last asked for.
struct Made {
    key: [u8; 32],
    used: Vec<(String, [u8; 32])>,
    code: Code,
    asked: u64,
}

/// The programs made ready since the app started (the most recently asked for kept, up to
/// `MADE_MOST`). A program run again unchanged is taken from here: nothing read and checked
/// again, and no machine code made a second time, which also keeps the memory Theos lets
/// an app run machine code from (32 MB, never given back) from filling up with copies.
static MADE: crate::sync::Mutex<Vec<Made>> = crate::sync::Mutex::new(Vec::new());
const MADE_MOST: usize = 8;

/// How the last program was made ready: taken from those made ready already (true), and
/// how long it took (microseconds). For the log.
static LAST: crate::sync::Mutex<(bool, u64)> = crate::sync::Mutex::new((false, 0));

/// A program's text made ready to run: checked, as instructions, and with machine code for
/// this processor; or, if it was made ready since the app started and neither it nor any
/// file it uses has changed, that one again.
pub fn made_ready(source: &str, name: &str, beside: &Beside, stepping: bool) -> Result<Code, Vec<crate::bravo::Problem>> {
    let began = theos_app::cpu::now_us();
    let key = hash(&[source.as_bytes(), &[stepping as u8], name.as_bytes()]);
    let found = {
        let made = MADE.lock();
        made.iter().position(|m| m.key == key).map(|k| (k, made[k].used.clone()))
    };
    if let Some((k, used)) = found {
        // (Each file it uses read again: one changed beside it means making it again.)
        if used.iter().all(|(n, h)| read_used(beside, n).is_ok_and(|t| hash(&[t.as_bytes()]) == *h)) {
            let mut made = MADE.lock();
            if let Some(m) = made.get_mut(k).filter(|m| m.key == key) {
                m.asked = began;
                *LAST.lock() = (true, theos_app::cpu::now_us() - began);
                return Ok(m.code.clone());
            }
        }
    }
    // Kept by Theos from an earlier opening (since it started): read back, machine code and
    // all, if what it was made from is still the same.
    if let Some(code) = theos_app::kept(&key).and_then(|bytes| from_kept(&bytes, beside)) {
        remember(key, code.1, code.0.clone(), began);
        *LAST.lock() = (true, theos_app::cpu::now_us() - began);
        return Ok(code.0);
    }
    let mut used = Vec::new();
    let mut code = compile_noting(source, name, beside, stepping, &mut used)?;
    let mut machine = Vec::new();
    if LIMITS.native {
        crate::bravo::native::make(&mut code, &mut |bytes| {
            machine = bytes.to_vec();
            theos_app::code(bytes)
        });
    }
    // Theos keeps it for the next time it's opened: what it was made from, then the program.
    let mut kept = Vec::new();
    kept.extend_from_slice(&(used.len() as u32).to_le_bytes());
    for (n, h) in &used {
        kept.extend_from_slice(&(n.len() as u16).to_le_bytes());
        kept.extend_from_slice(n.as_bytes());
        kept.extend_from_slice(h);
    }
    kept.extend_from_slice(&crate::bravo::image::to_bytes(&code, (!machine.is_empty()).then_some(&machine[..])));
    theos_app::keep(&key, &kept);
    remember(key, used, code.clone(), began);
    *LAST.lock() = (false, theos_app::cpu::now_us() - began);
    Ok(code)
}

/// One of the programs Theos ships (by its file's name), as Theos hands it over: made ready, with
/// its machine code.
pub fn shipped(file: &str) -> Option<Code> {
    let began = theos_app::cpu::now_us();
    let image = theos_app::parts::built(file)?;
    let key = hash(&[&image]);
    let found = MADE.lock().iter_mut().find(|m| m.key == key).map(|m| {
        m.asked = began;
        m.code.clone()
    });
    let code = match found {
        Some(code) => code,
        None => {
            let code = crate::bravo::image::from_bytes(&image, &mut |m| theos_app::code(m))?;
            remember(key, Vec::new(), code.clone(), began);
            code
        }
    };
    *LAST.lock() = (true, theos_app::cpu::now_us() - began);
    Some(code)
}

/// A program kept by Theos (`made_ready`), read back if every file it uses is as it was:
/// the program, and those files.
fn from_kept(b: &[u8], beside: &Beside) -> Option<(Code, Vec<(String, [u8; 32])>)> {
    let n = u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize;
    let mut at = 4;
    let mut used = Vec::new();
    for _ in 0..n.min(64) {
        let len = u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize;
        let name = core::str::from_utf8(b.get(at + 2..at + 2 + len)?).ok()?;
        let mut h = [0u8; 32];
        h.copy_from_slice(b.get(at + 2 + len..at + 34 + len)?);
        used.push((String::from(name), h));
        at += 34 + len;
    }
    if !used.iter().all(|(n, h)| read_used(beside, n).is_ok_and(|t| hash(&[t.as_bytes()]) == *h)) {
        return None;
    }
    let code = crate::bravo::image::from_bytes(&b[at..], &mut |m| theos_app::code(m))?;
    Some((code, used))
}

/// A program made ready kept in the app's own list too (the most recently asked for).
fn remember(key: [u8; 32], used: Vec<(String, [u8; 32])>, code: Code, asked: u64) {
    let mut made = MADE.lock();
    made.retain(|m| m.key != key);
    if made.len() >= MADE_MOST {
        if let Some(oldest) = (0..made.len()).min_by_key(|&k| made[k].asked) {
            made.remove(oldest);
        }
    }
    made.push(Made { key, used, code, asked });
}

/// How the last program was made ready, in words: "made ready in 40 ms" or "taken as it was
/// made ready before, in 2.1 ms".
pub fn last_made() -> String {
    let (again, us) = *LAST.lock();
    if again {
        format!("taken as it was made ready, in {}.{} ms", us / 1000, us / 100 % 10)
    } else {
        format!("made ready in {} ms (read, checked, machine code)", us / 1000)
    }
}

/// Where something in a program is, as it's said: its line, with its file if that's one
/// the program uses and not the program itself.
pub fn place(file: &Option<String>, line: u32) -> String {
    match file {
        Some(file) => format!("line {} of {}", line, file),
        None => format!("line {}", line),
    }
}

/// The program's end of the link, how much of the heap was in use when it started, and
/// the name of its own folder.
struct Hand(Rc<RefCell<Link>>, usize, String, Written);

/// What the program has written in this run: each file's name with a sum of the words last
/// written to it, and when the last write was.
#[derive(Default)]
struct Written {
    files: Vec<(String, u64)>,
    at: u64,
}

/// A sum of some words (FNV-1a), to tell whether they've changed.
fn sum_of(words: &str) -> u64 {
    words.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01B3))
}

fn text_of(v: Option<&Value>) -> &str {
    match v {
        Some(Value::Text(t)) => t.as_str(),
        _ => "",
    }
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Hand {
    /// Between two things that take a while: the turn ends here if its time is up.
    fn breathe(&mut self) -> Result<(), String> {
        if theos_app::cpu::now_us() >= self.0.borrow().until {
            side::pause();
        }
        if self.0.borrow().stop {
            return Err(String::from("stopped"));
        }
        Ok(())
    }

    /// The program's own folder (`Documents/Bravo/<its name>`), made if it isn't there and
    /// `make` says so.
    fn folder(&self, storage: &mut Storage, usb: &mut Usb, make: bool) -> Result<Option<DirEntry>, String> {
        storage.refresh();
        if storage.library.is_none() {
            return Err(String::from("there's no Theos storage here to keep things in"));
        }
        let said = |e: crate::fs::FsError| String::from(e.message());
        let mut dir = storage.documents_dir(usb).map_err(said)?;
        for name in [KEPT_IN, self.2.as_str()] {
            let inside = storage.list(usb, &dir).map_err(said)?;
            dir = match inside.into_iter().find(|e| same_name(&e.name, name)) {
                Some(e) if e.is_dir => e,
                Some(_) => return Err(format!("there's a file called `{}` where this program's folder would be", name)),
                None if make => storage.mkdir_in(usb, &dir, name).map_err(said)?,
                None => return Ok(None),
            };
        }
        Ok(Some(dir))
    }

    /// A picture by its file's name: looked for in the program's own folder first, then
    /// anywhere in Theos storage (so a photo's name will do). Read and made into dots the
    /// first time, and kept for the rest of the run. None: there's no such picture.
    fn picture(&mut self, name: &str) -> Result<Option<Rc<crate::image::Image>>, String> {
        let wanted = name.trim().to_lowercase();
        if let Some((_, kept)) = self.0.borrow().pictures.iter().find(|p| p.0 == wanted) {
            return Ok(kept.clone());
        }
        if wanted.is_empty() || wanted.len() > 200 || wanted.contains(['/', '\\']) {
            return Err(format!("`{}` isn't a picture's name (a file's name, such as \"cat.png\")", name));
        }
        let (kept, dots) = {
            let l = self.0.borrow();
            (l.pictures.len(), l.pictures.iter().filter_map(|p| p.1.as_ref()).map(|i| i.w * i.h).sum::<usize>())
        };
        if kept >= PICTURES_MOST {
            return Err(format!("this program has asked for {} different pictures, which is the most it can have", PICTURES_MOST));
        }
        let (mut storage, mut usb) = (Storage::new(), Usb::new());
        let said = |e: crate::fs::FsError| String::from(e.message());
        let own = self.folder(&mut storage, &mut usb, false)?;
        let mut file = match &own {
            Some(dir) => storage.list(&mut usb, dir).map_err(said)?.into_iter().find(|e| !e.is_dir && same_name(&e.name, &wanted)),
            None => None,
        };
        if file.is_none() {
            file = storage.all_files(&mut usb, &|n| n.to_lowercase() == wanted).into_iter().next().map(|(_, f)| f);
        }
        self.breathe()?;
        let img = match file {
            Some(f) if f.size > PICTURE_FILE_MOST => return Err(format!("`{}` is too big a file to draw (over 24 MB)", f.name)),
            Some(f) => {
                let bytes = storage.read_file(&mut usb, &f).map_err(said)?;
                self.breathe()?;
                match crate::image::decode(&bytes) {
                    Ok(img) if img.w > PICTURE_SIDE_MOST || img.h > PICTURE_SIDE_MOST => Some(img.shrink_to_fit(PICTURE_SIDE_MOST, PICTURE_SIDE_MOST)),
                    Ok(img) => Some(img),
                    Err(why) => return Err(format!("`{}` couldn't be read as a picture ({})", f.name, why)),
                }
            }
            None => None,
        };
        if img.as_ref().is_some_and(|i| dots + i.w * i.h > PICTURE_DOTS_MOST) {
            return Err(format!("`{}` is one picture too many: this program's pictures would have more than 24 million dots between them", name));
        }
        let img = img.map(Rc::new);
        self.0.borrow_mut().pictures.push((wanted, img.clone()));
        self.breathe()?;
        Ok(img)
    }

    /// A file by its name: in the program's own folder first, then anywhere in Theos storage
    /// (its folder too, when it's found there). None: there's no such file (a name that
    /// can't be a file's is one of those: an app that keeps files' names in a file a person
    /// may change by hand mustn't be stopped by what's written there).
    fn named(&mut self, storage: &mut Storage, usb: &mut Usb, name: &str) -> Result<Option<(Option<DirEntry>, DirEntry)>, String> {
        let wanted = name.trim().to_lowercase();
        if wanted.is_empty() || wanted.len() > 255 || wanted.contains(['/', '\\']) {
            return Ok(None);
        }
        let said = |e: crate::fs::FsError| String::from(e.message());
        if let Some(dir) = self.folder(storage, usb, false)? {
            if let Some(f) = storage.list(usb, &dir).map_err(said)?.into_iter().find(|e| !e.is_dir && same_name(&e.name, &wanted)) {
                return Ok(Some((Some(dir), f)));
            }
        }
        Ok(storage.all_files(usb, &|n| n.to_lowercase() == wanted).into_iter().next().map(|(dir, f)| (Some(dir), f)))
    }

    /// A picture by its file's name, made small enough for a box so many dots a side
    /// (`picture_filling`): a camera's photo is read at a fraction of its size, which is a
    /// fraction of the work. Kept, in one of two sizes; when there are many, the ones drawn
    /// least lately make room. None: there's no such picture, or it can't be read as one.
    fn picture_small(&mut self, name: &str, side: f64) -> Result<Option<Rc<crate::image::Image>>, String> {
        let wanted = name.trim().to_lowercase();
        let big = side > FILL_SMALL as f64;
        let now = {
            let mut l = self.0.borrow_mut();
            l.fill_clock += 1;
            l.fill_clock
        };
        if let Some(f) = self.0.borrow_mut().fills.iter_mut().find(|f| f.0 == wanted && f.1 == big) {
            f.3 = now;
            return Ok(f.2.clone());
        }
        let (mut storage, mut usb) = (Storage::new(), Usb::new());
        let most = (if big { FILL_BIG } else { FILL_SMALL }) * theos_app::scale().max(2) as usize / 2;
        let img = match self.named(&mut storage, &mut usb, name)? {
            Some((_, f)) if f.size <= PICTURE_FILE_MOST && crate::image::is_photo_name(&f.name) => {
                self.breathe()?;
                let bytes = storage.read_file(&mut usb, &f).map_err(|e| String::from(e.message()))?;
                self.breathe()?;
                match crate::image::decode_preview(&bytes, most, most) {
                    Ok((img, _)) if img.w > most || img.h > most => Some(Rc::new(img.shrink_to_fit(most, most))),
                    Ok((img, _)) => Some(Rc::new(img)),
                    Err(_) => None,
                }
            }
            _ => None,
        };
        let dots = |f: &(String, bool, Option<Rc<crate::image::Image>>, u64)| f.2.as_ref().map_or(0, |i| i.w * i.h);
        let new = img.as_ref().map_or(0, |i| i.w * i.h);
        let mut l = self.0.borrow_mut();
        while !l.fills.is_empty() && (l.fills.len() >= FILLS_MOST || l.fills.iter().map(dots).sum::<usize>() + new > FILL_DOTS_MOST) {
            let oldest = l.fills.iter().enumerate().min_by_key(|(_, f)| f.3).map_or(0, |(k, _)| k);
            l.fills.remove(oldest);
        }
        l.fills.push((wanted, big, img.clone(), now));
        drop(l);
        self.breathe()?;
        Ok(img)
    }

    /// The `store` words that reach past the program's own folder: the names of the files of
    /// a kind anywhere in Theos storage, the newest first (`files_of`); a file opened in the
    /// app that opens such files, as a double click in Files does (`open_file`: whether there
    /// was such a file); and the words on a PDF's pages (`pdf_words`: the PDF reader's own
    /// program in Bravo reads them, `src/pdf/pagewords.bravo`).
    fn beyond(&mut self, function: &str, name: &str) -> Result<Value, String> {
        let (mut storage, mut usb) = (Storage::new(), Usb::new());
        storage.refresh();
        if storage.library.is_none() {
            return Ok(match function {
                "files_of" => Value::List(Counted::new(Items(Vec::new()))),
                "open_file" => Value::Truth(false),
                _ => Value::Nothing,
            });
        }
        match function {
            "files_of" => {
                let ending = |n: &str, endings: &[&str]| n.rsplit_once('.').is_some_and(|(_, e)| endings.iter().any(|x| e.eq_ignore_ascii_case(x)));
                let kind = name.trim().to_lowercase();
                let want: &dyn Fn(&str) -> bool = match kind.as_str() {
                    "pictures" => &|n| crate::image::is_photo_name(n),
                    "films" => &|n| ending(n, &FILM_ENDINGS),
                    "sounds" => &|n| ending(n, &SOUND_ENDINGS),
                    "documents" => &|n| ending(n, &PAPER_ENDINGS),
                    "pdfs" => &|n| ending(n, &["pdf"]),
                    _ => return Err(format!("`files_of` knows \"pictures\", \"films\", \"sounds\", \"documents\" and \"pdfs\", not `{}`", name)),
                };
                let mut found = storage.all_files(&mut usb, want);
                self.breathe()?;
                // (The newest first; a name that's in two folders once, as a name finds the
                // first of them.)
                found.sort_by(|a, b| b.1.mtime.cmp(&a.1.mtime));
                let mut seen = alloc::collections::BTreeSet::new();
                let names: Vec<Value> = found.into_iter().filter(|(_, f)| seen.insert(f.name.to_lowercase())).take(FOUND_MOST).map(|(_, f)| Value::Text(Counted::new(f.name))).collect();
                Ok(Value::List(Counted::new(Items(names))))
            }
            "open_file" => match self.named(&mut storage, &mut usb, name)? {
                Some((dir, f)) => {
                    theos_app::open_file(f.first_cluster, dir.map_or(0, |d| d.first_cluster));
                    Ok(Value::Truth(true))
                }
                None => Ok(Value::Truth(false)),
            },
            _ => {
                let Some((_, f)) = self.named(&mut storage, &mut usb, name)? else { return Ok(Value::Nothing) };
                if f.size > PDF_MOST {
                    return Ok(Value::Nothing);
                }
                self.breathe()?;
                let bytes = storage.read_file(&mut usb, &f).map_err(|e| String::from(e.message()))?;
                self.breathe()?;
                let read = crate::pdfpart::ask("lines_of_file", alloc::vec![Value::of_bytes(bytes)]);
                self.breathe()?;
                Ok(match read {
                    // (Its lines, where there's nothing against reading it.)
                    Some(r) if r.field(1).is_some_and(|p| p.text().is_empty()) => r.field(0).map_or(Value::Nothing, |lines| Value::Text(Counted::new(String::from(lines.text())))),
                    _ => Value::Nothing,
                })
            }
        }
    }

    /// The `store` sub-language: files of words in the program's folder. (`keep` and `kept`
    /// arrive as `write_file` and `read_file`: Bravo turns values into words and back.)
    fn store(&mut self, function: &str, args: &[Value]) -> Result<Value, String> {
        let name = text_of(args.first());
        if let "files_of" | "open_file" | "pdf_words" = function {
            return self.beyond(function, name);
        }
        // What one of Theos's own apps remembers: with the person's own files, where Theos
        // keeps its own.
        if same_name(name, crate::bravo::keep::STATE_FILE) {
            if let Some(file) = self.0.borrow().state_as.clone() {
                return Ok(match function {
                    "read_file" => match theos_app::read_own(&file) {
                        Some(bytes) => Value::Text(Counted::new(String::from_utf8_lossy(&bytes).into_owned())),
                        None => Value::Nothing,
                    },
                    "write_file" => {
                        let words = text_of(args.get(1));
                        if words.len() > FILE_MOST || !theos_app::write_own(&file, words.as_bytes()) {
                            return Err(String::from("it couldn't be kept"));
                        }
                        Value::Nothing
                    }
                    // (Nothing of Theos's own is put in the Recycle bin: a state that's set
                    // aside stays in its file, as the notes it was made, `Machine::
                    // state_aside`.)
                    _ => return Err(String::from("it stays where it is")),
                });
            }
        }
        let theirs = self.0.borrow().theirs.iter().position(|f| same_name(f.0, name));
        if let Some(k) = theirs {
            return self.theirs(k, function, args);
        }
        let (mut storage, mut usb) = (Storage::new(), Usb::new());
        let said = |e: crate::fs::FsError| String::from(e.message());
        // A drive only takes so much writing in its life, and a program may keep its score
        // every frame without a thought. So the same words written to the same file again
        // aren't written, and no more than ten writes are made in a second (the program
        // waits its turn).
        if function == "write_file" {
            let sum = sum_of(text_of(args.get(1)));
            if self.3.files.iter().any(|(n, s)| same_name(n, name) && *s == sum) {
                return Ok(Value::Nothing);
            }
            while theos_app::cpu::now_us() < self.3.at + WRITE_EVERY_US {
                side::pause();
                if self.0.borrow().stop {
                    return Err(String::from("stopped"));
                }
            }
        }
        let dir = self.folder(&mut storage, &mut usb, function == "write_file")?;
        let files = match &dir {
            Some(dir) => storage.list(&mut usb, dir).map_err(said)?,
            None => Vec::new(),
        };
        let there = files.iter().find(|e| same_name(&e.name, name));
        let done = match function {
            "file_names" => {
                let mut names: Vec<&str> = files.iter().filter(|e| !e.is_dir).map(|e| e.name.as_str()).collect();
                names.sort_by(|a, b| crate::fs::natural_cmp(a, b));
                Value::List(Counted::new(Items(names.into_iter().map(|n| Value::Text(Counted::new(String::from(n)))).collect())))
            }
            "read_file" => match there {
                Some(e) if e.is_dir => Value::Nothing,
                Some(e) if e.size as usize > FILE_MOST => return Err(format!("`{}` is too big to read (over 4 MB)", e.name)),
                Some(e) => {
                    let bytes = storage.read_file(&mut usb, e).map_err(said)?;
                    let words = String::from_utf8_lossy(&bytes);
                    Value::Text(Counted::new(String::from(words.strip_prefix('\u{FEFF}').unwrap_or(&words))))
                }
                None => Value::Nothing,
            },
            "write_file" => {
                let words = text_of(args.get(1));
                let Some(dir) = &dir else { return Err(String::from("the program's folder couldn't be made")) };
                if words.len() > FILE_MOST {
                    return Err(format!("that's too much to keep in one file ({} MB; up to 4 can be)", words.len() / (1024 * 1024)));
                }
                match there {
                    Some(e) if e.is_dir => return Err(format!("`{}` is a folder", e.name)),
                    None if files.len() >= FILES_MOST => return Err(format!("the program's folder is full ({} files): it must `forget` some first", files.len())),
                    _ => {}
                }
                storage.save_file(&mut usb, dir, there, name, words.as_bytes()).map_err(said)?;
                self.3.files.retain(|(n, _)| !same_name(n, name));
                self.3.files.push((String::from(name), sum_of(words)));
                self.3.at = theos_app::cpu::now_us();
                Value::Nothing
            }
            "forget" => {
                // (Into the Recycle bin, as anything deleted on Theos goes.)
                if let (Some(dir), Some(e)) = (&dir, there.filter(|e| !e.is_dir)) {
                    storage.recycle_in(&mut usb, dir, e).map_err(said)?;
                }
                self.3.files.retain(|(n, _)| !same_name(n, name));
                Value::Nothing
            }
            _ => return Err(format!("Bravo itself went wrong here (`store` has no `{}`)", function)),
        };
        self.breathe()?;
        Ok(done)
    }

    /// One of the files one of Theos's own apps keeps where Theos keeps its own (`theirs`,
    /// the k-th): read once and kept until Theos says it changed; written when the words are
    /// new, no more than ten times in a second, as any program's files are. (Writing it
    /// can't stop the app: what's kept is said not to have been, and the app goes on.)
    fn theirs(&mut self, k: usize, function: &str, args: &[Value]) -> Result<Value, String> {
        let name = self.0.borrow().theirs[k].0;
        let done = match function {
            "read_file" => {
                let known = self.0.borrow().theirs[k].1.clone();
                let own = self.0.borrow().theirs[k].2;
                let words = known.or_else(|| {
                    let bytes = if own { theos_app::read_own(name)? } else { theos_app::read_file(name)? };
                    let words = String::from_utf8_lossy(&bytes);
                    Some(String::from(words.strip_prefix('\u{FEFF}').unwrap_or(&words)))
                });
                self.0.borrow_mut().theirs[k].1 = words.clone();
                words.map_or(Value::Nothing, |w| Value::Text(Counted::new(w)))
            }
            "write_file" => {
                let words = text_of(args.get(1));
                if self.0.borrow().theirs[k].1.as_deref() == Some(words) {
                    return Ok(Value::Nothing);
                }
                while theos_app::cpu::now_us() < self.3.at + WRITE_EVERY_US {
                    side::pause();
                    if self.0.borrow().stop {
                        return Err(String::from("stopped"));
                    }
                }
                self.3.at = theos_app::cpu::now_us();
                let own = self.0.borrow().theirs[k].2;
                let written = if own { theos_app::write_own(name, words.as_bytes()) } else { theos_app::write_file(name, words.as_bytes()) };
                if words.len() > FILE_MOST || !written {
                    theos_app::notice(&format!("Couldn't save {}", name), 5);
                    self.0.borrow_mut().theirs[k].1 = None;
                } else {
                    self.0.borrow_mut().theirs[k].1 = Some(String::from(words));
                }
                Value::Nothing
            }
            // (Theos's own files aren't the program's to forget, nor listed with its own.)
            "forget" => Value::Nothing,
            _ => return Err(format!("Bravo itself went wrong here (`store` has no `{}`)", function)),
        };
        self.breathe()?;
        Ok(done)
    }

    /// The `machine` sub-language's words that aren't worked out in Bravo itself: a file as
    /// bytes (in the program's own folder, as `store` keeps files), and what the computer
    /// says of itself.
    fn machine(&mut self, function: &str, args: &[Value]) -> Result<Value, String> {
        use theos_app::abi::about;
        match function {
            "cores" => return Ok(Value::Whole(crate::math::par::threads().max(1) as i64)),
            "memory" => return Ok(Value::Whole(theos_app::about(about::MEMORY).unwrap_or(0) as i64)),
            "memory_free" => return Ok(Value::Whole(theos_app::about(about::MEMORY_FREE).unwrap_or(0) as i64)),
            "battery" => return Ok(theos_app::about(about::BATTERY).map_or(Value::Nothing, |p| Value::Whole(p.min(100) as i64))),
            "read_bytes" | "write_bytes" => {}
            _ => return Err(format!("Bravo itself went wrong here (`machine` has no `{}`)", function)),
        }
        let (mut storage, mut usb) = (Storage::new(), Usb::new());
        let said = |e: crate::fs::FsError| String::from(e.message());
        let name = text_of(args.first());
        let writing = function == "write_bytes";
        if writing {
            // (No more than ten writes in a second, as for files of words.)
            while theos_app::cpu::now_us() < self.3.at + WRITE_EVERY_US {
                side::pause();
                if self.0.borrow().stop {
                    return Err(String::from("stopped"));
                }
            }
        }
        let dir = self.folder(&mut storage, &mut usb, writing)?;
        let files = match &dir {
            Some(dir) => storage.list(&mut usb, dir).map_err(said)?,
            None => Vec::new(),
        };
        let there = files.iter().find(|e| same_name(&e.name, name));
        let done = if writing {
            let bytes = crate::bravo::kit::bytes_in(args.get(1))?;
            let Some(dir) = &dir else { return Err(String::from("the program's folder couldn't be made")) };
            if bytes.len() > FILE_MOST {
                return Err(format!("that's too much to keep in one file ({} MB; up to 4 can be)", bytes.len() / (1024 * 1024)));
            }
            match there {
                Some(e) if e.is_dir => return Err(format!("`{}` is a folder", e.name)),
                None if files.len() >= FILES_MOST => return Err(format!("the program's folder is full ({} files): it must `forget` some first", files.len())),
                _ => {}
            }
            storage.save_file(&mut usb, dir, there, name, &bytes).map_err(said)?;
            self.3.files.retain(|(n, _)| !same_name(n, name));
            self.3.at = theos_app::cpu::now_us();
            Value::Nothing
        } else {
            match there {
                Some(e) if e.is_dir => Value::Nothing,
                // (A value for each byte: a million bytes is as many as fit comfortably.)
                Some(e) if e.size as usize > BYTES_MOST => return Err(format!("`{}` is too big to read as bytes ({} of them; up to a million can be)", e.name, e.size)),
                Some(e) => {
                    let bytes = storage.read_file(&mut usb, e).map_err(said)?;
                    if !self.room(bytes.len() * 16 + 64) {
                        return Err(String::from("there's no memory left for the file's bytes"));
                    }
                    crate::bravo::kit::bytes_out(&bytes)
                }
                None => Value::Nothing,
            }
        };
        self.breathe()?;
        Ok(done)
    }

    /// The `game` and `game3d` sub-languages: the words are the world's (`bravo/play.rs`);
    /// `draw` puts the world on the paper.
    fn game(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        if function != "draw" {
            let done = {
                let mut l = self.0.borrow_mut();
                if kit == "game" { crate::bravo::play::flat(&mut l.world, function, args) } else { crate::bravo::play::space(&mut l.space, function, args) }
            };
            // (A step of the world, or a scene read, takes a while: the turn may end here.)
            if matches!(function, "advance" | "load_scene") {
                self.breathe()?;
            }
            return done;
        }
        // (A flat world's things that have pictures: the pictures found first, each read
        // the first time it's named. One that isn't to be found: the thing's plain shape.)
        let mut shown: Vec<(String, Rc<crate::image::Image>)> = Vec::new();
        if kit == "game" {
            let names: Vec<String> = self.0.borrow().world.all().iter().filter(|t| !t.picture.is_empty() && !t.hidden).map(|t| t.picture.clone()).collect();
            for name in names {
                if shown.iter().any(|s| s.0 == name) {
                    continue;
                }
                if let Ok(Some(img)) = self.picture(&name) {
                    shown.push((name, img));
                }
            }
        }
        {
            let mut l = self.0.borrow_mut();
            let Link { paper, world, space, view3, fresh, .. } = &mut *l;
            let paper = paper.get_or_insert_with(usual_paper);
            if kit == "game" {
                let (w, h) = paper.size();
                for d in world.draws(w as f64, h as f64) {
                    match shown.iter().find(|s| s.0 == d.picture) {
                        Some((_, img)) if !d.picture.is_empty() => paper.picture_turned(img, d.middle[0], d.middle[1], d.size[0], d.size[1], d.turned),
                        _ => paper.thing(&d),
                    }
                }
            } else {
                let view = view3.get_or_insert_with(crate::view3::View3::new);
                paper.whole(|px, w, h| view.draw(space, px, w, h));
            }
            *fresh = true;
            paper.take_drawn();
        }
        self.breathe()?;
        Ok(Value::Nothing)
    }

    /// The `time` sub-language.
    fn time(&mut self, function: &str, args: &[Value]) -> Result<Value, String> {
        let (year, month, day) = theos_app::rtc::date();
        let (hour, minute, second) = theos_app::rtc::time();
        Ok(Value::Whole(match function {
            "year" => year as i64,
            "month" => month as i64,
            "day" => day as i64,
            "hour" => hour as i64,
            "minute" => minute as i64,
            "second" => second as i64,
            "weekday" => return Ok(Value::Text(Counted::new(String::from(crate::bravo::kit::weekday(year as i64, month as i64, day as i64))))),
            "hours24" => return Ok(Value::Truth(theos_app::text::clock24())),
            "uptime" => return Ok(Value::Number(theos_app::cpu::now_us() as f64 / 1_000_000.0)),
            "sunrise" | "sunset" | "daylight" => {
                use theos_app::abi::about;
                let which = match function {
                    "sunrise" => about::SUNRISE,
                    "sunset" => about::SUNSET,
                    _ => about::DAYLIGHT,
                };
                return Ok(theos_app::about(which).map_or(Value::Nothing, |m| Value::Whole(m.min(1440) as i64)));
            }
            "moon" | "moon_lit" => {
                let said = theos_app::about(theos_app::abi::about::MOON).unwrap_or(0);
                if function == "moon_lit" {
                    return Ok(Value::Whole((said >> 16 & 0xFFFF).min(100) as i64));
                }
                // (Theos says which phase it is: its part in Bravo, `sky.bravo`, names them.)
                let names = ["New moon", "Waxing crescent", "First quarter", "Waxing gibbous", "Full moon", "Waning gibbous", "Last quarter", "Waning crescent"];
                return Ok(Value::Text(Counted::new(String::from(names[((said >> 32) as usize).min(7)]))));
            }
            "sound_alarm" => {
                let words = text_of(args.first()).trim();
                let words: String = words.chars().filter(|c| !c.is_control()).take(120).collect();
                theos_app::ring(if words.is_empty() { "Alarm" } else { &words });
                return Ok(Value::Nothing);
            }
            "holiday_on" | "moon_change_on" | "sun_on" | "moon_on" => {
                let whole = |k: usize| match args.get(k) {
                    Some(Value::Whole(w)) => *w,
                    _ => 0,
                };
                let (y, m, d) = (whole(0), whole(1), whole(2));
                let none = if function == "moon_change_on" { Value::Whole(-1) } else { Value::Text(Counted::new(String::new())) };
                if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
                    return Ok(none);
                }
                let (y, m) = (y as u16, m as u8);
                let mut l = self.0.borrow_mut();
                if !l.days.as_ref().is_some_and(|k| (k.0, k.1) == (y, m)) {
                    l.days = theos_app::days(y, m).map(|days| (y, m, days));
                }
                let Some(day) = l.days.as_ref().and_then(|k| k.2.get(d as usize - 1)) else { return Ok(none) };
                return Ok(match function {
                    "moon_change_on" => Value::Whole(if (0..4).contains(&day.1) { day.1 as i64 } else { -1 }),
                    "holiday_on" => Value::Text(Counted::new(day.0.clone())),
                    "sun_on" => Value::Text(Counted::new(day.2.clone())),
                    _ => Value::Text(Counted::new(day.3.clone())),
                });
            }
            "busy" => {
                let on = matches!(args.first(), Some(Value::Truth(true)));
                if core::mem::replace(&mut self.0.borrow_mut().busy, on) != on {
                    theos_app::status(on, false);
                }
                return Ok(Value::Nothing);
            }
            "wait" => {
                // (A day at the most: long enough for anything, and no sum goes wrong.)
                let seconds = match args.first() {
                    Some(Value::Number(n)) if n.is_finite() => n.clamp(0.0, 86_400.0),
                    Some(Value::Whole(w)) => (*w).clamp(0, 86_400) as f64,
                    _ => 0.0,
                };
                let until = theos_app::cpu::now_us() + (seconds * 1_000_000.0) as u64;
                loop {
                    if theos_app::cpu::now_us() >= until {
                        self.0.borrow_mut().wake_at = None;
                        return Ok(Value::Nothing);
                    }
                    self.0.borrow_mut().wake_at = Some(until);
                    side::pause();
                    if self.0.borrow().stop {
                        self.0.borrow_mut().wake_at = None;
                        return Err(String::from("stopped"));
                    }
                }
            }
            _ => return Err(format!("Bravo itself went wrong here (`time` has no `{}`)", function)),
        }))
    }

    /// The `sound` sub-language.
    fn sound(&mut self, function: &str, args: &[Value]) -> Result<Value, String> {
        let number = |k: usize| match args.get(k) {
            Some(Value::Number(n)) => *n,
            Some(Value::Whole(w)) => *w as f64,
            _ => 0.0,
        };
        match function {
            "note" | "tone" => {
                let hertz = if function == "note" { crate::bravo::kit::pitch(text_of(args.first())).unwrap_or(0.0) } else { number(0) };
                let voice = Voice::new(hertz, number(1));
                if voice.all == 0 {
                    return Ok(Value::Nothing);
                }
                // (The line is full: the program waits for a note to finish.)
                while self.0.borrow().tune.line.len() >= LINE_MOST {
                    side::pause();
                    if self.0.borrow().stop {
                        return Err(String::from("stopped"));
                    }
                }
                self.0.borrow_mut().tune.line.push_back(voice);
            }
            "beep" => {
                let voice = Voice::new(number(0), number(1));
                let mut l = self.0.borrow_mut();
                if voice.all > 0 && voice.hertz > 0.0 {
                    if l.tune.over.len() >= OVER_MOST {
                        l.tune.over.remove(0);
                    }
                    l.tune.over.push(voice);
                }
            }
            "quiet" => self.0.borrow_mut().tune.quiet(),
            "sounding" => return Ok(Value::Truth(self.0.borrow().tune.sounding())),
            // (Read aloud as a document is, so Read aloud elsewhere and this stop each other.)
            "say" => {
                let words = text_of(args.first());
                if !words.trim().is_empty() {
                    theos_app::speak::say(theos_app::speak::DOCUMENTS, words);
                }
            }
            "stop_saying" => {
                if theos_app::speak::reading_for(theos_app::speak::DOCUMENTS) {
                    theos_app::speak::stop();
                }
            }
            "saying" => return Ok(Value::Truth(theos_app::speak::reading_for(theos_app::speak::DOCUMENTS) && theos_app::speak::active())),
            "can_dictate" => return Ok(Value::Truth(theos_app::speak::dictate(2) & 1 != 0)),
            "dictate" => {
                theos_app::speak::dictate(1);
            }
            "stop_dictating" => {
                theos_app::speak::dictate(0);
            }
            "dictating" => return Ok(Value::Truth(theos_app::speak::dictate(2) & 2 != 0)),
            _ => return Err(format!("Bravo itself went wrong here (`sound` has no `{}`)", function)),
        }
        Ok(Value::Nothing)
    }
}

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
    /// A program that's stepped through has come to a line. If it's to stop here, what's
    /// to be seen is written down for whoever is looking, and it waits until it's told
    /// how to go on.
    fn line(&mut self, at: &Line) -> Result<(), String> {
        {
            let mut l = self.0.borrow_mut();
            let l = &mut *l;
            let Some(stepper) = &mut l.stepper else { return Ok(()) };
            if !stepper.stops(at) {
                return Ok(());
            }
            let file = |line: u32| l.files.get(crate::bravo::file_of(line)).filter(|_| crate::bravo::file_of(line) > 0).map(|f| format!("{}.bravo", f));
            let all = at.calls();
            let calls: Vec<Call> = all.iter().take(CALLS_SEEN).enumerate().map(|(up, (name, line))| Call { name: name.clone(), line: crate::bravo::line_of(*line), file: file(*line), values: if up == 0 { at.values() } else { at.values_of(up as u32) } }).collect();
            l.halt = Some(Halt { line: crate::bravo::line_of(at.line), file: file(at.line), task: at.task, more: all.len() - calls.len(), calls });
            l.halts += 1;
            l.go = None;
            // (No key is held down for the program while it's stopped.)
            l.keys.clear();
        }
        loop {
            side::pause();
            let mut l = self.0.borrow_mut();
            if l.stop {
                l.halt = None;
                return Err(String::from("stopped"));
            }
            if let Some(how) = l.go.take() {
                l.halt = None;
                if let Some(stepper) = &mut l.stepper {
                    stepper.go(how);
                }
                // (Its frames start again from now: the time it was stopped isn't made up.)
                l.frame_at = theos_app::cpu::now_us();
                return Ok(());
            }
        }
    }
    fn ask(&mut self, question: &str) -> Result<String, String> {
        {
            let mut l = self.0.borrow_mut();
            l.asking = Some(String::from(question));
            l.answer = None;
            // (No key is held down for the program while its answer is typed.)
            l.keys.clear();
        }
        loop {
            side::pause();
            let mut l = self.0.borrow_mut();
            if l.stop {
                l.asking = None;
                return Err(String::from("stopped"));
            }
            if let Some(answer) = l.answer.take() {
                l.asking = None;
                // (Its frames start again from now: the time spent answering isn't made up.)
                l.frame_at = theos_app::cpu::now_us();
                return Ok(answer);
            }
        }
    }
    /// One task of several comes to a word that waits. It isn't made to wait here (the
    /// others have their turn first): what it's waiting for is noted, and it's asked again.
    fn kit_soon(&mut self, task: u32, again: bool, kit: &str, function: &str, args: &[Value]) -> Result<Option<Value>, String> {
        let now = theos_app::cpu::now_us();
        match (kit, function) {
            ("time", "wait") => {
                let mut l = self.0.borrow_mut();
                if !again {
                    let seconds = match args.first() {
                        Some(Value::Number(n)) if n.is_finite() => n.clamp(0.0, 86_400.0),
                        Some(Value::Whole(w)) => (*w).clamp(0, 86_400) as f64,
                        _ => 0.0,
                    };
                    l.waits.retain(|w| w.0 != task);
                    l.waits.push((task, now + (seconds * 1_000_000.0) as u64));
                    return Ok(None);
                }
                match l.waits.iter().position(|w| w.0 == task) {
                    Some(k) if now < l.waits[k].1 => Ok(None),
                    Some(k) => {
                        l.waits.swap_remove(k);
                        Ok(Some(Value::Nothing))
                    }
                    None => Ok(Some(Value::Nothing)),
                }
            }
            // A frame: the picture is shown once every task has drawn its part (when none
            // of them can go on: `idle`), and they all go on when the next frame is due.
            ("graphics", "next_frame") => {
                let mut l = self.0.borrow_mut();
                if !again {
                    l.paper.get_or_insert_with(usual_paper);
                    if l.frame_waits.is_empty() {
                        l.frame_at = (l.frame_at + FRAME_US).max(now);
                        l.frame_shown = false;
                    }
                    if !l.frame_waits.contains(&task) {
                        l.frame_waits.push(task);
                    }
                    return Ok(None);
                }
                Ok(if l.frame_waits.contains(&task) { None } else { Some(Value::Nothing) })
            }
            // (A note, with the line of notes full: when one has finished.)
            ("sound", "note") if self.0.borrow().tune.line.len() >= LINE_MOST => Ok(None),
            _ => self.kit(kit, function, args).map(Some),
        }
    }
    /// One task of several asks something. The line an answer is typed on is one task's at
    /// a time: another that asks waits its turn.
    fn ask_soon(&mut self, task: u32, _again: bool, question: &str) -> Result<Option<String>, String> {
        let mut l = self.0.borrow_mut();
        match l.asker {
            None => {
                l.asking = Some(String::from(question));
                l.answer = None;
                l.keys.clear();
                l.asker = Some(task);
                Ok(None)
            }
            Some(asker) if asker == task => match l.answer.take() {
                Some(answer) => {
                    l.asking = None;
                    l.asker = None;
                    Ok(Some(answer))
                }
                None => Ok(None),
            },
            Some(_) => Ok(None),
        }
    }
    /// Every task is waiting: the picture is shown if any of them is waiting for a frame,
    /// and the program rests until the soonest thing any of them waits for.
    fn idle(&mut self) -> bool {
        {
            let mut l = self.0.borrow_mut();
            let mut soonest = l.waits.iter().map(|w| w.1).min();
            if !l.frame_waits.is_empty() {
                if !l.frame_shown {
                    l.frame_shown = true;
                    l.fresh = true;
                }
                soonest = Some(soonest.map_or(l.frame_at, |s| s.min(l.frame_at)));
            }
            l.wake_at = soonest;
        }
        side::pause();
        let mut l = self.0.borrow_mut();
        l.wake_at = None;
        if l.stop {
            return false;
        }
        if !l.frame_waits.is_empty() && theos_app::cpu::now_us() >= l.frame_at {
            l.frame_waits.clear();
        }
        true
    }
    /// A canvas of an app's window is about to be drawn: the program's drawing words go
    /// on a paper of its own until it's done.
    fn canvas(&mut self, wide: u32, tall: u32) -> Result<u32, String> {
        let mut l = self.0.borrow_mut();
        if !l.windows {
            return Err(String::from("this program is an app, and the Terminal has no window for it: `launch` and its name opens it in one"));
        }
        if l.aside.is_some() || l.canvases.len() >= 64 {
            return Err(String::from("a window can have 64 canvases at the most"));
        }
        let own = l.paper.take();
        l.aside = Some(own);
        l.paper = Some(Paper::new(wide.clamp(1, 2000) as usize, tall.clamp(1, 2000) as usize, theos_app::scale()));
        Ok(l.canvases.len() as u32)
    }
    fn canvas_done(&mut self) {
        let mut l = self.0.borrow_mut();
        if let Some(own) = l.aside.take() {
            if let Some(drawn) = core::mem::replace(&mut l.paper, own) {
                l.canvases.push(drawn);
            }
        }
    }
    fn canvas_room(&mut self) -> (u32, u32) {
        self.0.borrow().room
    }
    fn copy(&mut self, words: &str) {
        crate::keys::copy(words);
    }
    fn copied(&mut self) -> String {
        crate::keys::paste()
    }
    fn keeps_state(&mut self) -> bool {
        self.0.borrow().keeps
    }

    fn state_waits(&mut self) {
        self.0.borrow_mut().settle_at = Some(theos_app::cpu::now_us() + SETTLE_US);
    }

    fn window(&mut self, title: &str, size: (u32, u32), inside: &[Widget]) -> Result<Event, String> {
        // The window's clocks, in the order they come: how often each comes round.
        fn clocks(things: &[Widget], out: &mut Vec<(f64, u32)>) {
            for t in things {
                match t {
                    Widget::Column(inside) | Widget::Row(inside) | Widget::Dialog(_, inside) | Widget::Window(_, _, inside, ..) => clocks(inside, out),
                    Widget::Every(seconds, id) => out.push((*seconds, *id)),
                    _ => {}
                }
            }
        }
        let mut every = Vec::new();
        clocks(inside, &mut every);
        {
            let mut l = self.0.borrow_mut();
            if !l.windows {
                return Err(String::from("this program is an app, and the Terminal has no window for it: `launch` and its name opens it in one"));
            }
            // (A canvas left open by a description that was cut short.)
            if let Some(own) = l.aside.take() {
                l.paper = own;
            }
            let pictures = core::mem::take(&mut l.canvases);
            l.window = Some(Window { title: String::from(title), size, inside: inside.to_vec(), pictures });
            l.fresh = true;
            l.at_window = true;
            // (A clock that wasn't there before starts from now.)
            let now = theos_app::cpu::now_us();
            l.clocks.truncate(every.len());
            for (seconds, _) in every.iter().skip(l.clocks.len()) {
                let due = now + (seconds * 1_000_000.0) as u64;
                l.clocks.push(due);
            }
        }
        loop {
            {
                let mut l = self.0.borrow_mut();
                l.wake_at = l.clocks.iter().copied().chain(l.settle_at).min();
            }
            side::pause();
            let mut l = self.0.borrow_mut();
            if l.stop {
                l.at_window = false;
                l.wake_at = None;
                return Err(String::from("stopped"));
            }
            if let Some(event) = l.did.take() {
                l.at_window = false;
                l.wake_at = None;
                return Ok(event);
            }
            let now = theos_app::cpu::now_us();
            // A moment has passed since the person last did something: what the app
            // remembers is kept now.
            if l.settle_at.is_some_and(|at| at <= now) {
                l.settle_at = None;
                l.at_window = false;
                l.wake_at = None;
                return Ok(Event::Settled);
            }
            // A clock come round (the one longest due): it's next due its own time on
            // from when it was, or from now if that's already gone by.
            let due = l.clocks.iter().enumerate().filter(|c| *c.1 <= now).min_by_key(|c| *c.1).map(|c| c.0);
            if let Some(k) = due {
                let (seconds, id) = every[k];
                l.clocks[k] = (l.clocks[k] + (seconds * 1_000_000.0) as u64).max(now + 1000);
                l.at_window = false;
                l.wake_at = None;
                return Ok(Event::Tick(id));
            }
        }
    }
    fn kit(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        match kit {
            "graphics" => {}
            "game" | "game3d" => return self.game(kit, function, args),
            "store" => {
                let done = self.store(function, args);
                // (What an app remembered, said in the log when it's read to open the app
                // as it was and when it's set aside, `Machine::app_loop`: no program can
                // read or forget that file itself.)
                if same_name(text_of(args.first()), crate::bravo::keep::STATE_FILE) {
                    match (function, &done) {
                        ("read_file", Ok(Value::Text(words))) => theos_app::log(&format!("bravo: {}: what it remembered was read ({} bytes), to open as it was", self.2, words.len())),
                        ("forget", _) => theos_app::log(&format!("bravo: {}: it stopped as soon as it was opened as it was, so what it remembered is set aside", self.2)),
                        _ => {}
                    }
                }
                return done;
            }
            "machine" => return self.machine(function, args),
            "time" => return self.time(function, args),
            "sound" => return self.sound(function, args),
            _ => return Err(format!("the `{}` sub-language can't be used here yet", kit)),
        }
        // A frame: the picture as it is now is shown, and the program waits until the next
        // is due (stopping here if it's been asked to).
        if function == "next_frame" {
            {
                let mut l = self.0.borrow_mut();
                l.paper.get_or_insert_with(usual_paper);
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
        // A picture made to fill a box: kept small.
        if function == "picture_filling" {
            let found = self.picture_small(text_of(args.first()), number(3).max(number(4)))?;
            if let Some(img) = &found {
                let mut l = self.0.borrow_mut();
                let paper = l.paper.get_or_insert_with(usual_paper);
                paper.picture_filling(img, number(1), number(2), number(3), number(4));
                let drawn = paper.take_drawn();
                l.fresh = true;
                l.drawn += drawn;
                drop(l);
                self.breathe()?;
            }
            return Ok(Value::Truth(found.is_some()));
        }
        // A picture from a file: read the first time it's named, and kept.
        if let "picture" | "picture_sized" | "picture_wide" | "picture_tall" = function {
            let name = text_of(args.first());
            let found = self.picture(name)?;
            match (function, found) {
                ("picture_wide", found) => return Ok(Value::Whole(found.map_or(0, |p| p.w as i64))),
                ("picture_tall", found) => return Ok(Value::Whole(found.map_or(0, |p| p.h as i64))),
                (_, None) => return Err(format!("there's no picture called `{}` in this program's folder or anywhere else in Theos storage (`picture_wide` of a name is 0 when there's none, to ask first)", name)),
                (_, Some(img)) => {
                    let (wide, tall) = if function == "picture" { (img.w as f64, img.h as f64) } else { (number(3), number(4)) };
                    let mut l = self.0.borrow_mut();
                    let paper = l.paper.get_or_insert_with(usual_paper);
                    paper.picture(&img, number(1), number(2), wide, tall);
                    let drawn = paper.take_drawn();
                    l.fresh = true;
                    l.drawn += drawn;
                    drop(l);
                    self.breathe()?;
                    return Ok(Value::Nothing);
                }
            }
        }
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
                l.paper = Some(Paper::new(*w as usize, *h as usize, theos_app::scale()));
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
            "room_wide" => return Ok(Value::Whole(l.room.0 as i64)),
            "room_tall" => return Ok(Value::Whole(l.room.1 as i64)),
            _ => {}
        }
        // Everything else is about the paper (a program that draws without asking for one
        // gets one of the usual size).
        let paper = l.paper.get_or_insert_with(usual_paper);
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
            "round_box" => paper.round_box(number(0), number(1), number(2), number(3), number(4)),
            "bold" => paper.bold = matches!(args.first(), Some(Value::Truth(true))),
            "written_wide" => return Ok(Value::Number(paper.written_wide(text_of(args.first())))),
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
    /// Machine code was made for some of the program.
    machine_code: bool,
}

impl Runner {
    /// A checked program, ready to run: nothing of it happens until `turn`. `name`: what
    /// it's called (its file's name will do), which names the folder it keeps things in.
    pub fn new(code: Code, name: &str) -> Runner {
        Runner::with(code, name, LIMITS, false)
    }

    /// With limits of its own; `measured`: so that `deepest` can say how much stack it used.
    pub fn with(mut code: Code, name: &str, limits: Limits, measured: bool) -> Runner {
        // Machine code for the parts of it a processor can do directly, in memory Theos
        // lets this app run (if there's none to be had, the program is simply without).
        // Made here, when it's about to run, and not each time it's only checked.
        // (Not again for a program that has it: `made_ready`'s.)
        if limits.native && code.enter == 0 {
            crate::bravo::native::make(&mut code, &mut |bytes| theos_app::code(bytes));
        }
        let machine_code = code.enter != 0;
        // (The folder's name: the program's, without its ending; one that can't be a
        // folder's name shares a folder with the others like it.)
        let name = name.strip_suffix(".bravo").unwrap_or(name).trim();
        let name = match crate::bravo::kit::file_name(name) {
            Some(_) => String::from(name),
            None => String::from("Unnamed program"),
        };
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
            asking: None,
            answer: None,
            wake_at: None,
            waits: Vec::new(),
            frame_waits: Vec::new(),
            frame_shown: false,
            asker: None,
            canvases: Vec::new(),
            aside: None,
            clocks: Vec::new(),
            tune: Tune::default(),
            window: None,
            at_window: false,
            did: None,
            windows: false,
            keeps: false,
            state_as: None,
            settle_at: None,
            world: crate::game::World::new(),
            space: crate::game::space::Space::new(),
            view3: None,
            pictures: Vec::new(),
            fills: Vec::new(),
            fill_clock: 0,
            room: (480, 320),
            // (One made to be stepped through that nobody steps goes straight on.)
            stepper: None,
            halt: None,
            go: None,
            halts: 0,
            files: code.files.clone(),
            theirs: Vec::new(),
            busy: false,
            days: None,
        }));
        let theirs = link.clone();
        let work = Box::new(move || {
            let mut hand = Hand(theirs.clone(), theos_app::heap_use().1, name, Written::default());
            let ended = crate::bravo::run::run(&code, &mut hand, limits);
            theirs.borrow_mut().ended = Some(ended);
        });
        let side = if measured { Side::measured(STACK, work) } else { Side::new(STACK, work) };
        Runner { side, link, machine_code }
    }

    /// Was machine code made for some of the program?
    pub fn has_machine_code(&self) -> bool {
        self.machine_code
    }

    /// Run for about this long. True: it's still going (running, or its last notes are
    /// still playing).
    pub fn turn(&mut self, ms: u64) -> bool {
        self.link.borrow_mut().until = theos_app::cpu::now_us() + ms * 1000;
        let running = self.side.resume();
        let mut l = self.link.borrow_mut();
        l.tune.pump();
        // (An app that said it was at work and has ended isn't any more.)
        if !running && core::mem::take(&mut l.busy) {
            theos_app::status(false, false);
        }
        running || l.tune.sounding()
    }

    /// How many of Theos's ticks (a hundredth of a second) until it needs its next turn.
    /// 0: none until something's typed (it's waiting for an answer, in silence).
    pub fn next_in(&self) -> u64 {
        let l = self.link.borrow();
        if l.tune.sounding() || l.tune.on {
            return 1;
        }
        // (Stopped at a line: nothing until it's told how to go on.)
        if l.halt.is_some() && l.go.is_none() {
            return 0;
        }
        // (Waiting for the person, unless other tasks have a time or a frame to wait for, or
        // the window has something to do by the clock.)
        if (l.asking.is_some() || (l.at_window && l.did.is_none())) && l.waits.is_empty() && l.frame_waits.is_empty() && l.wake_at.is_none() {
            return 0;
        }
        match l.wake_at {
            Some(at) => (at.saturating_sub(theos_app::cpu::now_us()) / 10_000).clamp(1, 20),
            None => 1,
        }
    }

    /// There's somewhere to show an app's window (without this an app is stopped at once,
    /// with words about where it can be run).
    pub fn allow_windows(&mut self) {
        self.link.borrow_mut().windows = true;
    }

    /// The app is opened to be used (from the Applications menu, not tried out from where
    /// it's written): what it remembers is kept, and it starts as it was. `own`: for one of
    /// Theos's own apps, the file of the person's own it's kept in.
    pub fn keep_as_it_was(&mut self, own: Option<String>) {
        let mut l = self.link.borrow_mut();
        l.keeps = true;
        l.state_as = own;
    }

    /// One of Theos's own apps: these files of its are where Theos keeps its own
    /// (`store`'s `read_file` and `write_file` reach them there). A name written with `~`
    /// before it is one each person has their own of (`people::own_file`).
    pub fn keep_with_theos(&mut self, names: &'static [&'static str]) {
        self.link.borrow_mut().theirs = names.iter().map(|n| match n.strip_prefix('~') {
            Some(own) => (own, None, true),
            None => (*n, None, false),
        }).collect();
    }

    /// Those files may have been changed by someone else (Theos told the app): read
    /// afresh the next time they're asked for.
    pub fn files_changed(&mut self) {
        for f in self.link.borrow_mut().theirs.iter_mut() {
            f.1 = None;
        }
    }

    /// An app's window, as the app last described it.
    pub fn with_window<R>(&self, look: impl FnOnce(&Window) -> R) -> Option<R> {
        self.link.borrow().window.as_ref().map(look)
    }

    /// The app is waiting for something to be done to its window.
    pub fn at_window(&self) -> bool {
        let l = self.link.borrow();
        l.at_window && l.did.is_none()
    }

    /// What the person did to the window: the app carries on at its next turn. (Only
    /// while it waits at its window with nothing else to take in: what's done is done to
    /// the window as the app last described it.)
    pub fn did(&mut self, event: Event) {
        let mut l = self.link.borrow_mut();
        if l.at_window && l.did.is_none() {
            l.did = Some(event);
        }
    }

    // ---- a program that's stepped through ------------------------------------------------------

    /// The program (made with `compile_for(.., true)`, and not started yet) is to be
    /// stepped through: `Go::Into` stops it at its first line, `Go::On` at the first of
    /// the marked lines it comes to (`marks`: lines of the program's own file).
    pub fn step(&mut self, first: Go, marks: &[u32]) {
        let mut stepper = Stepper::new(first);
        stepper.set_marks(marks);
        self.link.borrow_mut().stepper = Some(stepper);
    }

    /// The lines it's to stop at are these from now on.
    pub fn set_marks(&mut self, marks: &[u32]) {
        if let Some(stepper) = &mut self.link.borrow_mut().stepper {
            stepper.set_marks(marks);
        }
    }

    /// It's stopped at a line, waiting to be told how to go on.
    pub fn halted(&self) -> bool {
        let l = self.link.borrow();
        l.halt.is_some() && l.go.is_none()
    }

    /// How many times it has stopped at a line so far.
    pub fn halts(&self) -> u32 {
        self.link.borrow().halts
    }

    /// Where it's stopped, and what's to be seen there.
    pub fn with_halt<R>(&self, look: impl FnOnce(&Halt) -> R) -> Option<R> {
        self.link.borrow().halt.as_ref().map(look)
    }

    /// How a stopped program goes on (at its next turn).
    pub fn go(&mut self, how: Go) {
        let mut l = self.link.borrow_mut();
        if l.halt.is_some() {
            l.go = Some(how);
        }
    }

    /// Said of a program that's going, and stepped through: from here on it goes this
    /// way (`Go::Into`: it stops at the next line it comes to).
    pub fn stop_soon(&mut self, how: Go) {
        let mut l = self.link.borrow_mut();
        let going = l.halt.is_none();
        if let (true, Some(stepper)) = (going, &mut l.stepper) {
            stepper.go(how);
        }
    }

    /// The room a canvas that fills the app's window has now. True: that's a change, and
    /// the window is to be described again (send it `Event::Sized`).
    pub fn set_room(&mut self, wide: u32, tall: u32) -> bool {
        let mut l = self.link.borrow_mut();
        let room = (wide.clamp(16, 2000), tall.clamp(16, 2000));
        core::mem::replace(&mut l.room, room) != room
    }

    /// What the program is asking, while it waits for the answer.
    pub fn asking(&self) -> Option<String> {
        self.link.borrow().asking.clone()
    }

    /// The answer to what it asked: it carries on at its next turn.
    pub fn answer(&mut self, words: &str) {
        let mut l = self.link.borrow_mut();
        if l.asking.is_some() {
            l.answer = Some(String::from(words));
        }
    }

    /// The lines shown since they were last taken (and how many went unseen before them).
    pub fn take(&mut self) -> (usize, Vec<String>) {
        let mut l = self.link.borrow_mut();
        (core::mem::take(&mut l.lost), l.out.drain(..).collect())
    }

    /// Ask the program to stop: it does within a turn or two, as if stopped by a mistake.
    pub fn stop(&mut self) {
        let mut l = self.link.borrow_mut();
        l.stop = true;
        l.tune.quiet();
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

    /// The paper's picture for whoever shows it: its pixels, a row after another, how many
    /// wide and tall, and how many halves of a pixel a dot of the program's is (`Paper`).
    pub fn with_paper<R>(&self, look: impl FnOnce(&[u32], usize, usize, u32) -> R) -> Option<R> {
        self.link.borrow().paper.as_ref().map(|p| look(&p.canvas.px, p.canvas.w, p.canvas.h, p.scale()))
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
        let mut l = self.link.borrow_mut();
        l.tune.quiet();
        if core::mem::take(&mut l.busy) {
            theos_app::status(false, false);
        }
    }
}
