//! Dictation: what's said into the microphone, typed where the keys go.
//!
//! The listening is Bravo's: `parts/listen.bravo` (small networks read from files Theos
//! carries, worked out on the maths core's sums) and `parts/dictation.bravo` (the
//! microphone's sound made into what was said in one breath, and what's typed for the words
//! heard). Here is only what has to be the kernel's own: the files found and read, the
//! microphone switched on and off, the two parts asked (the networks' on another core, so
//! the desktop never waits for it), and the keys pressed.
//!
//! The files are "something.listen" in Theos storage's Voices folder or the stick's "voices"
//! folder (`tools/listentest/make-listening.py` makes them): one of each kind of network at
//! most is used, and which kind a file is, the listening part tells from the file's first
//! bytes. They're looked for ten seconds after start, and read the first time dictation is
//! switched on: nothing of them is in memory on a computer that's never spoken to. What's
//! said meanwhile waits for them.
//!
//! Where there are several of the second kind (the kind that writes the words), the biggest
//! gets the fewest words wrong and takes the most sums. Which is read is the listening
//! part's to say, by how long this computer takes over sums like a network's (they're tried
//! once, on another core, before any file is read), and by what memory there is to spare.
//!
//! The sound goes nowhere else: it isn't kept, and nothing of it leaves the computer.

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::bravo::share::Counted;
use crate::fs::DirEntry;
use crate::interrupts::HZ;
use crate::library::Storage;
use crate::parts::{self, Value};
use crate::sync::Mutex;
use crate::usb::Usb;

/// Where a file is.
#[derive(Clone)]
enum Place {
    Storage(DirEntry),
    Boot(DirEntry),
}

/// How the listening file stands.
#[derive(Clone, PartialEq)]
pub enum Status {
    /// Not looked for yet.
    Unknown,
    Missing,
    /// Found, not read: its name.
    Found(String),
    /// Being read (percent) or made ready.
    Loading(String, u32),
    Ready(String),
    Failed(String, String),
}

/// A sound heard instead of the microphone's (boot option "hear=NAME": for trying dictation
/// where there's no microphone, an emulator): as the sound card would give it, handed over
/// at the pace it would come, with quiet after it.
struct Test {
    sound: Vec<i16>,
    at: usize,
    last_us: u64,
}

impl Test {
    /// The frames that are due since the last were taken.
    fn due(&mut self) -> Vec<i16> {
        let now = crate::cpu::now_us();
        let frames = ((now.saturating_sub(self.last_us) * 48 / 1000) as usize).min(96_000);
        if frames == 0 {
            return Vec::new();
        }
        self.last_us = now;
        let from = self.at.min(self.sound.len());
        let to = (from + frames * 2).min(self.sound.len());
        let mut out = self.sound[from..to].to_vec();
        out.resize(frames * 2, 0);
        self.at += frames * 2;
        out
    }

    /// Three seconds of quiet have followed it.
    fn over(&self) -> bool {
        self.at >= self.sound.len() + 3 * 96_000
    }
}

struct State {
    status: Status,
    /// The listening files there are: the first of the first kind, and those of the second
    /// kind, the biggest first (where each is, how long).
    plain: Option<(Place, u64)>,
    writers: Vec<(Place, u64)>,
    /// Which of the second kind's is to be read, once that's known (0: the biggest).
    writer: Option<usize>,
    /// The files to read, in the order they're read.
    places: Vec<(Place, u64)>,
    /// Those read so far, whole, and what's read of the next.
    files: Vec<Vec<u8>>,
    data: Vec<u8>,
    /// What's listened with, as the listening part made it of the files (None while a core
    /// is listening with it).
    net: Option<Value>,
    /// What it hears comes with capitals and marks (a network of the second kind's does).
    marks: bool,
    /// A core is reading the network, or listening with it.
    busy: bool,
    on: bool,
    /// Something is being said just now.
    hearing: bool,
    /// The dictation part's ear (while on), and where its typing stands.
    ear: Option<Value>,
    writing: Option<Value>,
    /// Sayings that wait for the network (16,000 samples a second, two bytes each).
    waiting: VecDeque<Vec<u8>>,
    /// Letters still to type.
    typing: VecDeque<char>,
    /// The timer's tick the ear was last asked at whether it's tired, and letters last typed.
    asked: u64,
    typed_at: u64,
    test: Option<Test>,
}

static STATE: Mutex<State> = Mutex::new(State {
    status: Status::Unknown,
    plain: None,
    writers: Vec::new(),
    writer: None,
    places: Vec::new(),
    files: Vec::new(),
    data: Vec::new(),
    net: None,
    marks: false,
    busy: false,
    on: false,
    hearing: false,
    ear: None,
    writing: None,
    waiting: VecDeque::new(),
    typing: VecDeque::new(),
    asked: 0,
    typed_at: 0,
    test: None,
});

/// What's listened with, made of the files by another core, and whether what it hears comes
/// with capitals and marks; or why nothing could be made of them.
static READ: Mutex<Option<Result<(Value, bool), String>>> = Mutex::new(None);
/// What another core heard: the words, how many thousandths of a second of sound they were
/// in, how many it took, and of those how many each kind of sum took (`kit::nets_spent`).
static HEARD: Mutex<VecDeque<(String, u32, u32, [u64; 7])>> = Mutex::new(VecDeque::new());
/// How long sums like a network's took another core (thousandths of a second).
static TRIED: Mutex<Option<u32>> = Mutex::new(None);
/// Boot option "listen=exact" or "listen=quick": of several networks that write, the
/// biggest or the smallest whatever this computer's speed (1, 2; 0: by its speed).
static WANTED: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);
/// Boot option "hear=NAME": a sound in the stick's "voices" folder to hear in place of the
/// microphone, once the listening file is found (it's looked for in the Voices folders too).
static TEST_NAME: Mutex<Option<String>> = Mutex::new(None);

pub fn want(which: &str) {
    WANTED.store(if which == "exact" { 1 } else if which == "quick" { 2 } else { 0 }, core::sync::atomic::Ordering::Relaxed);
}

pub fn hear_test(name: &str) {
    *TEST_NAME.lock() = Some(String::from(name));
}

/// Dictation needs a core of its own to listen on.
fn possible() -> bool {
    crate::smp::threads() >= 2
}

/// There's a listening file and a core to listen on: the taskbar shows the microphone.
pub fn offered() -> bool {
    possible() && matches!(STATE.lock().status, Status::Found(_) | Status::Loading(..) | Status::Ready(_))
}

pub fn on() -> bool {
    STATE.lock().on
}

/// What an app is told (`appabi::speak::DICTATE`), and the taskbar draws by: bit 0, it's
/// offered; bit 1, it's on; bit 2, something is being said; bit 3, what was said is still
/// being worked out or typed; bit 4, the file is still being read.
pub fn state() -> u64 {
    let offered = offered();
    let s = STATE.lock();
    let working = s.busy && matches!(s.status, Status::Ready(_)) || !s.waiting.is_empty() || !s.typing.is_empty() || !HEARD.lock().is_empty();
    offered as u64 | (s.on as u64) << 1 | ((s.on && s.hearing) as u64) << 2 | (working as u64) << 3 | (matches!(s.status, Status::Loading(..)) as u64) << 4
}

fn name_of(status: &Status) -> String {
    match status {
        Status::Found(n) | Status::Loading(n, _) | Status::Ready(n) | Status::Failed(n, _) => n.clone(),
        _ => String::from("listening"),
    }
}

/// The files in Theos storage's Voices folder, and then those in the stick's "voices"
/// folder, that `wanted` says yes to (told each one's name in small letters): each folder's
/// by name, and of two of one name, storage's.
fn all_in_voices(storage: &mut Storage, usb: &mut Usb, wanted: &dyn Fn(&str) -> bool) -> Vec<Place> {
    let pick = |list: &[DirEntry]| -> Vec<DirEntry> {
        let mut files: Vec<DirEntry> = list.iter().filter(|e| !e.is_dir && wanted(&e.name.to_ascii_lowercase())).cloned().collect();
        files.sort_by(|a, b| a.name.cmp(&b.name));
        files
    };
    let mut found: Vec<Place> = Vec::new();
    if storage.library.is_some() {
        let there = (|| {
            let root = storage.root(usb).ok()?;
            let dir = storage.list(usb, &root).ok()?.into_iter().find(|e| e.is_dir && e.name.eq_ignore_ascii_case("Voices"))?;
            Some(pick(&storage.list(usb, &dir).ok()?))
        })();
        found.extend(there.unwrap_or_default().into_iter().map(Place::Storage));
    }
    let names: Vec<String> = found.iter().map(|p| name_at(p).to_ascii_lowercase()).collect();
    let boot = crate::display::boot_folder(storage, usb, "voices").map(|list| pick(&list)).unwrap_or_default();
    found.extend(boot.into_iter().filter(|e| !names.contains(&e.name.to_ascii_lowercase())).map(Place::Boot));
    found
}

fn name_at(place: &Place) -> &str {
    match place {
        Place::Storage(e) | Place::Boot(e) => &e.name,
    }
}

/// The first of them.
fn in_voices(storage: &mut Storage, usb: &mut Usb, wanted: &dyn Fn(&str) -> bool) -> Option<Place> {
    all_in_voices(storage, usb, wanted).into_iter().next()
}

/// The files' names without their ".listen", one after another: what they go by in the log.
fn names(places: &[(Place, u64)]) -> String {
    let each: Vec<&str> = places.iter().map(|p| &name_at(&p.0)[..name_at(&p.0).len().saturating_sub(7)]).collect();
    each.join(" + ")
}

/// Look for listening files: every "*.listen" (eight at most), each asked of the listening
/// part by its first bytes which kind it is.
fn find(storage: &mut Storage, usb: &mut Usb) -> Status {
    let mut all = all_in_voices(storage, usb, &|name| name.ends_with(".listen"));
    all.truncate(8);
    let (mut plain, mut writers): (Option<(Place, u64)>, Vec<(Place, u64)>) = (None, Vec::new());
    for place in all {
        let size = match &place {
            Place::Storage(e) | Place::Boot(e) => e.size,
        };
        let head = match &place {
            Place::Storage(e) => storage.read_part(usb, e, 0, size.min(64) as usize).ok(),
            Place::Boot(e) => crate::display::boot_read_part(storage, usb, e, 0, size.min(64) as usize),
        };
        let kind = head.and_then(|h| parts::ask_values("listen", "kind_of", vec![Value::of_bytes(h)])).map(Value::into_text).unwrap_or_default();
        match kind.as_str() {
            "1" if plain.is_none() => plain = Some((place, size)),
            "2" => writers.push((place, size)),
            "1" => {}
            _ => kprintln!("listen: \"{}\" isn't a listening file", name_at(&place)),
        }
    }
    writers.sort_by(|a, b| b.1.cmp(&a.1));
    let found: Vec<(Place, u64)> = plain.iter().chain(writers.iter()).cloned().collect();
    let mut s = STATE.lock();
    s.status = if found.is_empty() { Status::Missing } else { Status::Found(names(&found)) };
    s.plain = plain;
    s.writers = writers;
    s.writer = None;
    s.status.clone()
}

/// Whether this computer has the memory for these files just now. A file is in memory once
/// while it's read and twice over as the numbers made of it; and 128 MB are left for
/// everything else.
fn fits(places: &[(Place, u64)]) -> bool {
    let (heap, used) = crate::memory::heap_use();
    let room = (heap.saturating_sub(used) as u64).saturating_sub(128 << 20);
    places.iter().map(|p| p.1 * 3 + (8 << 20)).sum::<u64>() <= room
}

/// The files to read: the first kind's, and of the second kind's the one chosen, or the
/// next smaller that this computer has the memory for; the first kind's alone if none
/// does. None fit: nothing.
fn chosen(s: &State) -> Vec<(Place, u64)> {
    let plain: Vec<(Place, u64)> = s.plain.iter().cloned().collect();
    for w in s.writers.iter().skip(s.writer.unwrap_or(0)) {
        let mut both = plain.clone();
        both.push(w.clone());
        if fits(&both) {
            return both;
        }
        kprintln!("listen: \"{}\" is left out: this computer hasn't {} MB of memory to spare while it's read", name_at(&w.0), (w.1 * 3) >> 20);
    }
    if fits(&plain) { plain } else { Vec::new() }
}

/// The test's sound read whole (48,000 samples a second, left and right, two bytes each,
/// nothing before them), and dictation switched on with it.
fn begin_test(storage: &mut Storage, usb: &mut Usb, name: &str) {
    let small = name.to_ascii_lowercase();
    let sound = match in_voices(storage, usb, &|n| n == small) {
        Some(Place::Storage(e)) if e.size <= 64 << 20 => storage.read_part(usb, &e, 0, e.size as usize).ok(),
        Some(Place::Boot(e)) if e.size <= 64 << 20 => crate::display::boot_read_part(storage, usb, &e, 0, e.size as usize),
        _ => None,
    };
    let Some(sound) = sound else {
        kprintln!("listen: the test's sound \"{}\" isn't in a Voices folder", name);
        return;
    };
    kprintln!("listen: hearing \"{}\" in place of the microphone ({} ms of sound)", name, sound.len() / 192);
    STATE.lock().test = Some(Test { sound: sound.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect(), at: 0, last_us: crate::cpu::now_us() });
    if let Err(why) = start() {
        kprintln!("listen: the test couldn't begin: {}", why);
    }
}

/// From the main loop: look for the listening file (10 seconds after start); once dictation
/// has been switched on, read it a piece at a time (4 MB a call: a short pause each) and
/// have another core make the network of it. True when what the taskbar shows changed.
pub fn load_step(storage: &mut Storage, usb: &mut Usb, now: u64) -> bool {
    if !possible() {
        return false;
    }
    // Read (or not) by the other core.
    if let Some(r) = READ.lock().take() {
        let mut s = STATE.lock();
        s.busy = false;
        let name = name_of(&s.status);
        match r {
            Ok((net, marks)) => {
                // (The listener's second and fourth fields: it has a network of the first
                // kind, and one of the second.)
                let both = net.field(1).is_some_and(Value::truth) && net.field(3).is_some_and(Value::truth);
                kprintln!(
                    "listen: \"{}\" is ready to listen with{}",
                    name,
                    match (both, marks) {
                        (true, _) => " (two networks: the first says whether anything was said, the second writes it, capitals and marks and all)",
                        (false, true) => " (a network that writes capitals and marks)",
                        _ => "",
                    }
                );
                s.net = Some(net);
                s.marks = marks;
                s.status = Status::Ready(name);
            }
            Err(why) => {
                kprintln!("listen: \"{}\" can't be used: {}", name, why);
                s.status = Status::Failed(name, why);
                s.waiting.clear();
            }
        }
        return true;
    }
    let status = STATE.lock().status.clone();
    match status {
        Status::Unknown if now >= 10 * HZ => {
            let found = find(storage, usb);
            let (hears, writes) = {
                let s = STATE.lock();
                (s.plain.is_some() as usize, s.writers.len())
            };
            kprintln!("listen: {}", match &found {
                Status::Found(name) => format!("\"{}\" found ({} of the first kind of network, {} of the kind that writes): dictation is offered", name, hears, writes),
                _ => String::from("no listening file (one in the Voices folder would offer dictation)"),
            });
            matches!(found, Status::Found(_))
        }
        Status::Found(_) => {
            // (A test's sound: begun as soon as there's something to hear it with.)
            let test = TEST_NAME.lock().take();
            if let Some(name) = test {
                begin_test(storage, usb, &name);
                return true;
            }
            false
        }
        Status::Loading(name, _) => {
            let mut s = STATE.lock();
            if s.busy {
                return false;
            }
            // Which network that writes: by how long sums like a network's take here, tried
            // on another core.
            if s.writer.is_none() {
                let Some(took) = TRIED.lock().take() else {
                    s.busy = true;
                    drop(s);
                    let task: crate::smp::Task = Box::new(|| {
                        let t = crate::cpu::now_us();
                        let _ = parts::ask_values("listen", "sums_tried", Vec::new());
                        *TRIED.lock() = Some(((crate::cpu::now_us() - t) / 1000) as u32);
                        STATE.lock().busy = false;
                    });
                    if crate::smp::spawn(task).is_err() {
                        STATE.lock().busy = false;
                    }
                    return false;
                };
                let brisk = parts::ask_values("listen", "brisk_enough", vec![Value::Whole(took as i64)]).is_some_and(|b| b.truth());
                s.writer = Some(if brisk { 0 } else { s.writers.len().saturating_sub(1) });
                kprintln!("listen: sums like a network's take {} ms here: the {} of {} networks that write", took, if brisk { "biggest" } else { "smallest" }, s.writers.len());
            }
            // The files to read, the first time: those this computer has the memory for.
            // From here on they go by their own names.
            let name = if s.places.is_empty() {
                let places = chosen(&s);
                if places.is_empty() {
                    s.status = Status::Failed(name, String::from("this computer hasn't the memory to spare for it"));
                    s.waiting.clear();
                    return true;
                }
                let name = names(&places);
                s.places = places;
                s.status = Status::Loading(name.clone(), 0);
                name
            } else {
                name
            };
            if let Some((place, size)) = s.places.get(s.files.len()).cloned() {
                let at = s.data.len() as u64;
                if at >= size {
                    // This file is all read: the next one, the next call.
                    let whole = core::mem::take(&mut s.data);
                    s.files.push(whole);
                    return false;
                }
                let len = (size - at).min(4 << 20) as usize;
                drop(s);
                let part = match &place {
                    Place::Storage(e) => storage.read_part(usb, e, at, len).ok(),
                    Place::Boot(e) => crate::display::boot_read_part(storage, usb, e, at, len),
                };
                let mut s = STATE.lock();
                match part {
                    Some(p) if !p.is_empty() => {
                        s.data.extend_from_slice(&p);
                        let (read, all) = (s.files.iter().map(|f| f.len() as u64).sum::<u64>() + s.data.len() as u64, s.places.iter().map(|p| p.1).sum::<u64>());
                        s.status = Status::Loading(name, ((read * 100 / all.max(1)) as u32).min(99));
                    }
                    _ => {
                        s.status = Status::Failed(name, String::from("its file couldn't be read"));
                        s.data = Vec::new();
                        s.files = Vec::new();
                        s.waiting.clear();
                    }
                }
                return true;
            }
            // All read: what's listened with is made of them on another core. The task takes
            // the files' bytes when it starts, so if no core is free they stay for the next call.
            s.busy = true;
            drop(s);
            let task: crate::smp::Task = Box::new(|| {
                let files = core::mem::take(&mut STATE.lock().files);
                let t = crate::cpu::now_us();
                let r = match parts::ask_values("listen", "listener_of", vec![Value::of_items(files.into_iter().map(Value::of_bytes).collect())]) {
                    Some(net) => match net.field(0).map(|p| String::from(p.text())) {
                        Some(p) if p.is_empty() => {
                            let marks = parts::ask_values("listen", "writes_marks", vec![net.clone()]).is_some_and(|m| m.truth());
                            Ok((net, marks))
                        }
                        Some(p) => Err(p),
                        None => Err(String::from("the listening part gave nothing to listen with")),
                    },
                    None => Err(String::from("the listening part stopped while reading it")),
                };
                kprintln!("listen: the files were gone through in {} ms", (crate::cpu::now_us() - t) / 1000);
                *READ.lock() = Some(r);
            });
            if crate::smp::spawn(task).is_err() {
                STATE.lock().busy = false;
            }
            false
        }
        _ => false,
    }
}

/// Switch dictation on: the microphone, a new ear, typing from a sentence's start. Why not,
/// if it can't be.
pub fn start() -> Result<(), String> {
    if !possible() {
        return Err(String::from("this computer has one core, and listening needs a second"));
    }
    let mut s = STATE.lock();
    if s.on {
        return Ok(());
    }
    let name = match &s.status {
        Status::Found(n) | Status::Loading(n, _) | Status::Ready(n) => n.clone(),
        Status::Failed(_, why) => return Err(format!("the listening file can't be used: {}", why)),
        _ => return Err(String::from("there's no listening file in the Voices folder")),
    };
    // (Of several networks that write, the one a boot option asks for; with one, that one.
    // Otherwise it's chosen once sums have been tried: `load_step`.)
    if s.writer.is_none() {
        s.writer = match (WANTED.load(core::sync::atomic::Ordering::Relaxed), s.writers.len()) {
            (_, 0 | 1) | (1, _) => Some(0),
            (2, n) => Some(n - 1),
            _ => None,
        };
    }
    let ear = parts::ask_values("dictation", "new_ear", Vec::new());
    let writing = parts::ask_values("dictation", "new_writing", Vec::new());
    if ear.is_none() || writing.is_none() {
        return Err(String::from("the dictation part couldn't be asked"));
    }
    if s.test.is_none() {
        if crate::hda::recording() {
            return Err(String::from("the microphone is in use"));
        }
        match crate::hda::record_start(crate::hda::AUTO) {
            Ok(mic) => kprintln!("listen: on, by the {}", mic),
            Err(why) => return Err(String::from(why)),
        }
    }
    s.ear = ear;
    s.writing = writing;
    s.hearing = false;
    s.asked = crate::interrupts::TICKS.load(core::sync::atomic::Ordering::SeqCst);
    if matches!(s.status, Status::Found(_)) {
        s.status = Status::Loading(name, 0);
    }
    s.on = true;
    Ok(())
}

/// Switch dictation off. What was being said is still heard and typed.
pub fn stop() {
    let mut s = STATE.lock();
    if !s.on {
        return;
    }
    s.on = false;
    s.hearing = false;
    if s.test.take().is_none() {
        crate::hda::record_stop();
    }
    let mut ear = s.ear.take();
    while let Some(e) = ear.take() {
        let (said, e) = parts::change("dictation", "last_said", vec![e]);
        match said {
            Some(said) if !said.bytes().is_empty() => {
                s.waiting.push_back(said.bytes().to_vec());
                ear = e;
            }
            _ => {}
        }
    }
    kprintln!("listen: off");
}

/// On if it's off, off if it's on: why it couldn't be switched on, if it couldn't.
pub fn toggle() -> Option<String> {
    if on() {
        stop();
        return None;
    }
    start().err()
}

/// A letter typed as a keyboard's key would: the key that has it on an American keyboard,
/// marked to type what's on it whatever layout is in use (`keys::AS_LABELLED`, as the
/// on-screen keyboard's keys are).
fn press(c: char) {
    let key = |sc: u8| crate::ps2::inject(crate::ps2::Event::Key(sc));
    match c {
        '\n' => {
            key(0x1C);
            key(0x9C);
        }
        // (Backspace: a mark said by name takes the place of the one typed before it.)
        '\u{8}' => {
            key(0x0E);
            key(0x8E);
        }
        ' ' => {
            key(0x39);
            key(0xB9);
        }
        _ => {
            let Some((sc, shifted)) = crate::osk::scancode(c) else { return };
            if shifted {
                key(0x2A);
            }
            key(crate::keys::AS_LABELLED);
            key(sc);
            key(sc | 0x80);
            if shifted {
                key(0xAA);
            }
        }
    }
}

/// From the main loop: the microphone's sound to the ear; a saying that has ended to the
/// network, on another core; what it heard, typed a few letters a tick. True when what the
/// taskbar shows changed.
pub fn tick(now: u64) -> bool {
    let mut s = STATE.lock();
    let mut changed = false;
    if s.on {
        if matches!(s.status, Status::Failed(..) | Status::Missing | Status::Unknown) {
            drop(s);
            stop();
            return true;
        }
        let frames = match s.test.as_mut() {
            Some(t) => t.due(),
            None => crate::hda::record_take(),
        };
        if !frames.is_empty() {
            if let Some(ear) = s.ear.take() {
                let (said, ear) = parts::change("dictation", "fed", vec![ear, Value::of_bytes(frames.iter().flat_map(|v| v.to_le_bytes()).collect())]);
                s.ear = ear;
                if let Some(said) = said.filter(|v| !v.bytes().is_empty()) {
                    // (At most a few wait: the oldest gives way.)
                    if s.waiting.len() >= 4 {
                        s.waiting.pop_front();
                    }
                    s.waiting.push_back(said.bytes().to_vec());
                    changed = true;
                }
            }
            let hearing = s.ear.as_ref().and_then(|e| parts::ask_values("dictation", "hearing", vec![e.clone()])).is_some_and(|h| h.truth());
            changed |= hearing != s.hearing;
            s.hearing = hearing;
        }
        // The ear asked once a second whether it's waited long enough; a test's sound over.
        let mut done = s.ear.is_none() || s.test.as_ref().is_some_and(Test::over);
        if !done && now >= s.asked + HZ {
            s.asked = now;
            done = s.ear.as_ref().and_then(|e| parts::ask_values("dictation", "tired", vec![e.clone()])).is_none_or(|t| t.truth());
        }
        if done {
            drop(s);
            stop();
            return true;
        }
    }
    // A saying to the network, on another core: it takes the network and the saying when it
    // starts, and hands the network back with what it heard.
    if !s.busy && s.net.is_some() && !s.waiting.is_empty() {
        s.busy = true;
        drop(s);
        let task: crate::smp::Task = Box::new(|| {
            let (net, saying) = {
                let mut s = STATE.lock();
                (s.net.take(), s.waiting.pop_front())
            };
            if let (Some(net), Some(saying)) = (&net, saying) {
                let ms = (saying.len() / 32) as u32;
                let _ = crate::bravo::kit::nets_spent();
                let t = crate::cpu::now_us();
                let heard = parts::ask_values("listen", "heard_by", vec![net.clone(), Value::of_bytes(saying)]).map(Value::into_text).unwrap_or_default();
                HEARD.lock().push_back((heard, ms, ((crate::cpu::now_us() - t) / 1000) as u32, crate::bravo::kit::nets_spent()));
            }
            let mut s = STATE.lock();
            s.net = net;
            s.busy = false;
        });
        if crate::smp::spawn(task).is_err() {
            STATE.lock().busy = false;
        }
        s = STATE.lock();
        changed = true;
    }
    loop {
        let Some((heard, ms, took, sums)) = HEARD.lock().pop_front() else { break };
        kprintln!(
            "listen: heard \"{}\" ({} ms of sound, in {} ms: tables across {} ms, taps along {} ms, spectra {} ms, attention {} ms, stretches side by side {} ms, curves {} ms, the other sums {} ms)",
            heard,
            ms,
            took,
            sums[0] / 1000,
            sums[1] / 1000,
            sums[2] / 1000,
            sums[3] / 1000,
            sums[4] / 1000,
            sums[5] / 1000,
            sums[6] / 1000
        );
        if let Some(w) = s.writing.take() {
            // (What a network of the second kind heard is typed as it wrote it.)
            let how = if s.marks { "written_marked" } else { "written" };
            let (typed, w) = parts::change("dictation", how, vec![w, Value::Text(Counted::new(heard))]);
            s.writing = w;
            if let Some(typed) = typed {
                s.typing.extend(typed.text().chars());
            }
        }
        changed = true;
    }
    if !s.typing.is_empty() && now != s.typed_at {
        s.typed_at = now;
        for _ in 0..6 {
            let Some(c) = s.typing.pop_front() else { break };
            press(c);
        }
        changed |= s.typing.is_empty();
    }
    changed
}
