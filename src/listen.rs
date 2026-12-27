//! Dictation: what's said into the microphone, typed where the keys go.
//!
//! The listening is Bravo's: `parts/listen.bravo` (a small network read from a file Theos
//! carries, worked out on the maths core's sums) and `parts/dictation.bravo` (the
//! microphone's sound made into what was said in one breath, and what's typed for the words
//! heard). Here is only what has to be the kernel's own: the file found and read, the
//! microphone switched on and off, the two parts asked (the network's on another core, so
//! the desktop never waits for it), and the keys pressed.
//!
//! The file is "something.listen" in Theos storage's Voices folder or the stick's "voices"
//! folder (`tools/listentest/make-listening.py` makes one). It's looked for ten seconds
//! after start, and read the first time dictation is switched on: nothing of it is in memory
//! on a computer that's never spoken to. What's said meanwhile waits for it.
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
    place: Option<Place>,
    size: u64,
    data: Vec<u8>,
    /// The network as the listening part read it (None while a core is listening with it).
    net: Option<Value>,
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
    place: None,
    size: 0,
    data: Vec::new(),
    net: None,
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

/// The network read by another core, or why it couldn't be.
static READ: Mutex<Option<Result<Value, String>>> = Mutex::new(None);
/// What another core heard: the words, how many thousandths of a second of sound they were
/// in, how many it took, and of those how many each kind of sum took (`kit::nets_spent`).
static HEARD: Mutex<VecDeque<(String, u32, u32, [u64; 4])>> = Mutex::new(VecDeque::new());
/// Boot option "hear=NAME": a sound in the stick's "voices" folder to hear in place of the
/// microphone, once the listening file is found (it's looked for in the Voices folders too).
static TEST_NAME: Mutex<Option<String>> = Mutex::new(None);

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

/// A file in Theos storage's Voices folder, or else in the stick's "voices" folder: the
/// first by name that `wanted` says yes to (told its name in small letters).
fn in_voices(storage: &mut Storage, usb: &mut Usb, wanted: &dyn Fn(&str) -> bool) -> Option<Place> {
    let pick = |list: &[DirEntry]| -> Option<DirEntry> {
        let mut files: Vec<&DirEntry> = list.iter().filter(|e| !e.is_dir && wanted(&e.name.to_ascii_lowercase())).collect();
        files.sort_by(|a, b| a.name.cmp(&b.name));
        files.first().map(|e| (*e).clone())
    };
    if storage.library.is_some() {
        let found = (|| {
            let root = storage.root(usb).ok()?;
            let dir = storage.list(usb, &root).ok()?.into_iter().find(|e| e.is_dir && e.name.eq_ignore_ascii_case("Voices"))?;
            pick(&storage.list(usb, &dir).ok()?)
        })();
        if let Some(e) = found {
            return Some(Place::Storage(e));
        }
    }
    crate::display::boot_folder(storage, usb, "voices").ok().and_then(|list| pick(&list)).map(Place::Boot)
}

/// Look for a listening file: the first "*.listen" by name.
fn find(storage: &mut Storage, usb: &mut Usb) -> Status {
    let place = in_voices(storage, usb, &|name| name.ends_with(".listen"));
    let mut s = STATE.lock();
    s.status = match &place {
        Some(Place::Storage(e)) | Some(Place::Boot(e)) => {
            s.size = e.size;
            Status::Found(String::from(&e.name[..e.name.len().saturating_sub(7)]))
        }
        None => Status::Missing,
    };
    s.place = place;
    s.status.clone()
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
            Ok(net) => {
                kprintln!("listen: \"{}\" is ready to listen with", name);
                s.net = Some(net);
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
            kprintln!("listen: {}", match &found {
                Status::Found(name) => format!("\"{}\" found: dictation is offered", name),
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
            let (place, size, at) = (s.place.clone(), s.size, s.data.len() as u64);
            if at < size {
                let len = (size - at).min(4 << 20) as usize;
                drop(s);
                let part = match &place {
                    Some(Place::Storage(e)) => storage.read_part(usb, e, at, len).ok(),
                    Some(Place::Boot(e)) => crate::display::boot_read_part(storage, usb, e, at, len),
                    None => None,
                };
                let mut s = STATE.lock();
                match part {
                    Some(p) if !p.is_empty() => {
                        s.data.extend_from_slice(&p);
                        let pct = (s.data.len() as u64 * 100 / size.max(1)) as u32;
                        s.status = Status::Loading(name, pct.min(99));
                    }
                    _ => {
                        s.status = Status::Failed(name, String::from("its file couldn't be read"));
                        s.data = Vec::new();
                        s.waiting.clear();
                    }
                }
                return true;
            }
            // All read: the network is made of it on another core. The task takes the file's
            // bytes when it starts, so if no core is free they stay for the next call.
            s.busy = true;
            drop(s);
            let task: crate::smp::Task = Box::new(|| {
                let data = core::mem::take(&mut STATE.lock().data);
                let t = crate::cpu::now_us();
                let r = match parts::ask_values("listen", "net_of", vec![Value::of_bytes(data)]) {
                    Some(net) => match net.field(0).map(|p| String::from(p.text())) {
                        Some(p) if p.is_empty() => Ok(net),
                        Some(p) => Err(p),
                        None => Err(String::from("the listening part gave no network")),
                    },
                    None => Err(String::from("the listening part stopped while reading it")),
                };
                kprintln!("listen: the file was gone through in {} ms", (crate::cpu::now_us() - t) / 1000);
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
                let heard = parts::ask_values("listen", "heard", vec![net.clone(), Value::of_bytes(saying)]).map(Value::into_text).unwrap_or_default();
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
        kprintln!("listen: heard \"{}\" ({} ms of sound, in {} ms: tables across {} ms, taps along {} ms, spectra {} ms, the other sums {} ms)", heard, ms, took, sums[0] / 1000, sums[1] / 1000, sums[2] / 1000, sums[3] / 1000);
        if let Some(w) = s.writing.take() {
            let (typed, w) = parts::change("dictation", "written", vec![w, Value::Text(Counted::new(heard))]);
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
