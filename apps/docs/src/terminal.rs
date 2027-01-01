//! Terminal: commands typed a line at a time, to look through folders, move files about
//! and run Bravo programs. The way computers were worked before windows, for those who
//! liked it and those who write programs.
//!
//! Its commands are plain words (`list`, `go`, `show`, `copy ... to ...`), and the words
//! people know from DOS and from Unix do the same (`dir`, `cd`, `type`, `ls`, `cat`, `cp`).
//! A line that isn't a command is worked out as Bravo, so `2 + 3 * 4` answers 14.
//!
//! It works in Theos storage and looks through USB drives (which it can copy from, not write
//! to). `delete` puts things in the Recycle bin, and `undo` takes the last one out again.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;

use crate::bravorun::Runner;
use crate::fs::{DirEntry, Pending};
use crate::gfx::{mono_width, rgb, Canvas, Rect};
use crate::keys::{self, Key, Keys};
use crate::library::Storage;
use crate::usb::Usb;

const BG: u32 = rgb(22, 24, 29);
const INK: u32 = rgb(222, 226, 232);
const DIM: u32 = rgb(134, 142, 156);
const FOLDER: u32 = rgb(124, 180, 255);
const BAD: u32 = rgb(255, 132, 118);
const GOOD: u32 = rgb(132, 216, 150);
const PAD: i32 = 12;

/// Lines kept to scroll back through.
const KEPT: usize = 5000;
/// The most of a text file `show` shows, and of a program `run` reads.
const SHOWN: usize = 256 * 1024;
const PROGRAM: u64 = 1024 * 1024;
/// A copy goes this much at a step.
const STEP: usize = 512 * 1024;

/// Theos storage and the USB drives, as the window has them.
pub struct Io<'a> {
    pub storage: &'a mut Storage,
    pub usb: &'a mut Usb,
}

#[derive(Clone, PartialEq)]
enum Drive {
    Theos,
    Usb { drive: u32, vol: usize, label: String },
}

impl Drive {
    fn name(&self) -> String {
        match self {
            Drive::Theos => String::from("Theos"),
            Drive::Usb { label, .. } if label.is_empty() => String::from("USB drive"),
            Drive::Usb { label, .. } => label.clone(),
        }
    }
}

/// Something a path leads to: the drive, the folders down to it (the first is the drive's
/// top), and the file, if the path ends at one.
struct Found {
    drive: Drive,
    way: Vec<DirEntry>,
    file: Option<DirEntry>,
}

/// Something that takes more than a moment, done a little each frame.
enum Job {
    /// (A program; or, `true`, one line typed here to be worked out.)
    Run(Runner, bool),
    Copy { from: Drive, file: DirEntry, to: Pending, at: u64, name: String },
    /// (`top`: the folder it starts in is its drive's top.)
    Find { words: Vec<String>, todo: Vec<(String, DirEntry)>, drive: Drive, top: bool, seen: usize, found: usize },
    /// `build sources`; and `build`, made once its words have been drawn.
    Fetch(crate::build::Fetch),
    Build(crate::build::Build, u8),
    /// `history`, likewise.
    History(crate::history::Asked, u8),
    /// `test`: which of the tests it's on, that test's program running, the most stack so
    /// far; the tests still to come, and how many lines of `ok` and of `FAIL` so far.
    Test { at: usize, runner: Option<Runner>, worst: usize, todo: alloc::collections::VecDeque<usize>, good: u32, bad: u32 },
}

pub struct Terminal {
    lines: Vec<(String, u32)>,
    input: Vec<char>,
    cur: usize,
    history: Vec<String>,
    /// Which earlier command is shown (and what was being typed before going back).
    back: Option<(usize, String)>,
    drive: Drive,
    way: Vec<DirEntry>,
    /// Rows scrolled back from the newest.
    scroll: usize,
    job: Option<Job>,
    /// A running program is asking something: the question (its last line), which the
    /// answer is typed after.
    asking: Option<String>,
    /// The last thing deleted: its name in the Recycle bin.
    binned: Option<String>,
    /// `selftest`'s second half: what the program being tried has shown so far, and what it
    /// showed the first time round (with machine code).
    test_lines: Vec<String>,
    test_first: Option<Vec<String>>,
    keys: Keys,
    px: u8,
    view: Cell<(usize, usize)>,
    wants_close: bool,
}

/// What `selftest` runs: a name, a program, and what it must be stopped for.
const SELFTEST: [(&str, &str, &str); 6] = [
    ("a call as a statement", "function f(n: whole)\n    f(n + 1)\nend\nfunction main()\n    f(1)\nend\n", "no room for more"),
    ("a call under nots", "function f(n: whole) returns truth\n    return not not not not not not not not f(n + 1)\nend\nfunction main()\n    show f(1)\nend\n", "no room for more"),
    ("a call in one of Theos's own", "function f(n: whole) returns whole\n    return abs(min(f(n + 1), 2))\nend\nfunction main()\n    show f(1)\nend\n", "no room for more"),
    ("a call in blocks in blocks", "function f(n: whole)\n    if n > 0 then\n        while true\n            for i from 1 to 2\n                repeat 2 times\n                    when n\n                        is 0\n                            show 0\n                        else\n                            f(n + 1)\n                    end\n                end\n            end\n        end\n    end\nend\nfunction main()\n    f(1)\nend\n", "no room for more"),
    ("a call in a text", "function f(n: whole) returns text\n    return \"a{f(n + 1)}b\"\nend\nfunction main()\n    show f(1)\nend\n", "no room for more"),
    ("a list added to for ever", "function main()\n    var a = [1]\n    while true\n        add(change a, 1)\n    end\nend\n", "no memory left"),
];

/// (And programs made of what machine code is made for: the same ones `tools/bravotest`
/// holds against the interpreter off Theos.)
const MACHINE_CODE_TEST: [(&str, &str); 43] = [
    ("sums, loops, lists and records", include_str!("../../../tools/bravotest/tests/run/native_sums.bravo")),
    ("functions calling functions", include_str!("../../../tools/bravotest/tests/run/native_calls.bravo")),
    ("texts, lists and records handed about", include_str!("../../../tools/bravotest/tests/run/native_held.bravo")),
    ("lists changed item by item", include_str!("../../../tools/bravotest/tests/run/native_change.bravo")),
    ("a whole number too big", include_str!("../../../tools/bravotest/tests/run/native_past.bravo")),
    ("an item that isn't there", include_str!("../../../tools/bravotest/tests/run/native_item.bravo")),
    ("dividing by nothing", include_str!("../../../tools/bravotest/tests/run/native_zero.bravo")),
    ("bits, fields of fields, items added", include_str!("../../../tools/bravotest/tests/run/native_bits.bravo")),
    ("lists added to, counted and set in a record", include_str!("../../../tools/bravotest/tests/run/native_lists.bravo")),
    ("small functions written into their callers", include_str!("../../../tools/bravotest/tests/run/written_in.bravo")),
    ("whole numbers kept in registers", include_str!("../../../tools/bravotest/tests/run/native_kept.bravo")),
    ("a loop's own values kept from round to round", include_str!("../../../tools/bravotest/tests/run/native_loops.bravo")),
    ("sums and bits on kept registers, numbers written out", include_str!("../../../tools/bravotest/tests/run/native_ops.bravo")),
    ("lists of bytes, a byte each", include_str!("../../../tools/bravotest/tests/run/bytes.bravo")),
    ("lists of 16- and 32-bit numbers", include_str!("../../../tools/bravotest/tests/run/ints.bravo")),
    ("records, lists and cases made, given back and added to lists", include_str!("../../../tools/bravotest/tests/run/native_made.bravo")),
    ("calls handing names over to be changed, and choices", include_str!("../../../tools/bravotest/tests/run/native_handed.bravo")),
    ("64-bit sums, comparisons and shifts", include_str!("../../../tools/bravotest/tests/run/native_machine64.bravo")),
    ("lists in records added to", include_str!("../../../tools/bravotest/tests/run/native_field_lists.bravo")),
    ("texts joined, last items taken off and read", include_str!("../../../tools/bravotest/tests/run/native_lists_more.bravo")),
    ("`try` begun and ended, failures caught from calls down", include_str!("../../../tools/bravotest/tests/run/native_try.bravo")),
    ("tables read, texts compared and made, bytes' words, questions", include_str!("../../../tools/bravotest/tests/run/native_trees.bravo")),
    ("lists and records held twice changed, `maybe` given back", include_str!("../../../tools/bravotest/tests/run/native_plain.bravo")),
    ("frames that cost what they use", include_str!("../../../tools/bravotest/tests/run/native_frames.bravo")),
    ("places read again said exactly, changing loops cut short", include_str!("../../../tools/bravotest/tests/run/native_read_again.bravo")),
    ("bits counted and found, checksums, dividing in 32 bits and in 64", include_str!("../../../tools/bravotest/tests/run/native_bit_words.bravo")),
    ("a map of bits searched a bit at a time and a byte at a time", include_str!("../../../tools/bravotest/tests/run/native_bit_search.bravo")),
    ("lists of bytes kept in registers round a loop, numbers read out of bytes", include_str!("../../../tools/bravotest/tests/run/native_byte_lists.bravo")),
    ("a number read out of bytes that aren't there", include_str!("../../../tools/bravotest/tests/run/native_bytes_past.bravo")),
    ("a number read out of bytes before the first", include_str!("../../../tools/bravotest/tests/run/native_bytes_before.bravo")),
    ("numbers rounded to 32 bits", include_str!("../../../tools/bravotest/tests/run/native_single.bravo")),
    ("`maths`'s words of numbers, called straight", include_str!("../../../tools/bravotest/tests/run/native_maths.bravo")),
    ("lists emptied where they are", include_str!("../../../tools/bravotest/tests/run/empty_in_place.bravo")),
    ("a pile's top taken off", include_str!("../../../tools/bravotest/tests/run/remove_at_place.bravo")),
    ("dividing by powers of two written out", include_str!("../../../tools/bravotest/tests/run/div_mod_powers.bravo")),
    ("texts compared, with texts written out and with each other", include_str!("../../../tools/bravotest/tests/run/native_texts.bravo")),
    ("texts and lists joined, onto a name's own value and held twice", include_str!("../../../tools/bravotest/tests/run/native_joins.bravo")),
    ("three hundred texts written out", include_str!("../../../tools/bravotest/tests/run/native_many_texts.bravo")),
    ("numbers without their signs and with them turned over", include_str!("../../../tools/bravotest/tests/run/native_signs.bravo")),
    ("numbers with a sign read out of bytes", include_str!("../../../tools/bravotest/tests/run/native_signed.bravo")),
    ("empty lists made where there was none", include_str!("../../../tools/bravotest/tests/run/native_empty_made.bravo")),
    ("numbers read out of bytes, how many not written out", include_str!("../../../tools/bravotest/tests/run/native_read_many.bravo")),
    ("texts made of a list's bytes", include_str!("../../../tools/bravotest/tests/run/native_text_at.bravo")),
];

/// The Bravo program that puts the tests in groups, lists them, finds them and picks the
/// ones to run (`Terminal::tests`). It's kept with the language's own tests, where
/// `run/terminal_tests.bravo` holds it to what it should say.
const TESTS_FINDER: [(&str, &str); 1] = [("terminal_tests", include_str!("../../../tools/bravotest/tests/used/terminal_tests.bravo"))];

/// The commands: every name each goes by (the first is the one `help` shows), what follows
/// it, and what it does.
const COMMANDS: [(&[&str], &str, &str); 29] = [
    (&["help", "?"], "", "this list"),
    (&["list", "dir", "ls"], "[folder]", "what's in this folder, or in another"),
    (&["go", "cd"], "folder", "into a folder (`go ..` back out, `go /` to the drive's top)"),
    (&["up"], "", "back out of this folder"),
    (&["home"], "", "to the top of Theos storage"),
    (&["where", "pwd"], "", "where this is"),
    (&["drives"], "", "Theos storage and the USB drives plugged in"),
    (&["drive"], "name or number", "over to another drive"),
    (&["show", "type", "cat"], "file", "a text file's words"),
    (&["open", "start"], "file", "open it in its app"),
    (&["edit"], "file", "write or change a text file or a Bravo program"),
    (&["run"], "program", "run a Bravo program"),
    (&["launch"], "program", "run a Bravo program in a window of its own"),
    (&["check"], "program", "what's wrong with a Bravo program, if anything"),
    (&["tidy"], "program", "put a Bravo program in its standard form"),
    (&["copy", "cp"], "file to place", "a copy, in another folder or under another name"),
    (&["move", "mv"], "file to folder", "into another folder"),
    (&["rename", "ren"], "file to name", "another name"),
    (&["delete", "del", "rm", "erase"], "file", "into the Recycle bin (`undo` takes it out again)"),
    (&["undo"], "", "take the last thing deleted out of the Recycle bin"),
    (&["folder", "mkdir", "md"], "name", "make a folder"),
    (&["find"], "words", "files and folders with these words in their names, here and below"),
    (&["space", "free", "df"], "", "how much room is left in Theos storage"),
    (&["date", "time"], "", "today's date and the time"),
    (&["tests"], "[group or words]", "the tests Theos runs on itself, in groups (`tests find words`)"),
    (&["test"], "what", "run tests: `test all`, a group, a number, or words in their names"),
    (&["build"], "[sources, check, test...]", "parts of Theos itself, changed and built here (`build help`)"),
    (&["history"], "[save, changes, back...]", "what you've changed in Theos's sources, kept state by state (`history help`)"),
    (&["clear", "cls"], "", "wipe the screen"),
];

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The words of what follows a command: split at spaces, but not inside "quotes".
fn words(rest: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in rest.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            ' ' if !quoted => {
                if any || !word.is_empty() {
                    out.push(core::mem::take(&mut word));
                }
                any = false;
            }
            c => word.push(c),
        }
    }
    if any || !word.is_empty() {
        out.push(word);
    }
    out
}

/// One name: everything after the command, spaces and all (quotes round it taken off).
fn one(rest: &str) -> String {
    let rest = rest.trim();
    match rest.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        Some(inner) if !inner.contains('"') => String::from(inner),
        _ => String::from(rest),
    }
}

/// Two names: `this to that`, or two words (with "quotes" round one that has spaces).
fn two(rest: &str) -> Option<(String, String)> {
    let rest = rest.trim();
    if !rest.contains('"') {
        if let Some(at) = rest.rfind(" to ") {
            let (a, b) = (rest[..at].trim(), rest[at + 4..].trim());
            if !a.is_empty() && !b.is_empty() {
                return Some((String::from(a), String::from(b)));
            }
        }
    }
    let mut w = words(rest);
    w.retain(|x| !x.is_empty());
    match w.len() {
        2 => Some((w.remove(0), w.remove(0))),
        3 if w[1] == "to" => Some((w.remove(0), w.remove(1))),
        _ => None,
    }
}

/// The app a file opens in, for `edit`.
fn editor_for(name: &str) -> &'static str {
    if crate::docshell::has_ext(name, &["bravo"]) {
        "Bravo"
    } else {
        "Text Editor"
    }
}

fn message(e: crate::fs::FsError) -> String {
    String::from(e.message())
}

/// What's in a folder (`top`: it's its drive's top, where Theos keeps files of its own
/// that stay out of sight here as they do in Files).
fn list_in(io: &mut Io, drive: &Drive, dir: &DirEntry, top: bool) -> Result<Vec<DirEntry>, String> {
    let mut found = match drive {
        Drive::Theos => {
            let mut all = io.storage.list(io.usb, dir).map_err(message)?;
            if top {
                all.retain(|e| !io.storage.is_own(&e.name));
            }
            all
        }
        Drive::Usb { drive, vol, .. } => io.usb.list(*drive, *vol, dir).map_err(message)?,
    };
    // Folders first, each lot in the order people expect (2 before 10).
    found.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| crate::fs::natural_cmp(&a.name, &b.name)));
    Ok(found)
}

/// The folder Tests at the top of Theos storage, and the Bravo programs in it: a person's
/// own tests, which `tests` lists with the Terminal's.
fn own_tests(io: &mut Io) -> Option<(DirEntry, Vec<DirEntry>)> {
    let top = top_of(io, &Drive::Theos).ok()?;
    let dir = list_in(io, &Drive::Theos, &top, true).ok()?.into_iter().find(|e| e.is_dir && e.name.eq_ignore_ascii_case("tests"))?;
    let inside = list_in(io, &Drive::Theos, &dir, false).ok()?;
    Some((dir, inside.into_iter().filter(|e| !e.is_dir && e.name.len() > 6 && e.name.to_lowercase().ends_with(".bravo")).collect()))
}

fn top_of(io: &mut Io, drive: &Drive) -> Result<DirEntry, String> {
    match drive {
        Drive::Theos => io.storage.root(io.usb).map_err(|_| String::from("Theos storage isn't set up on this computer yet (Files sets it up)")),
        Drive::Usb { drive, vol, .. } => io.usb.source_root(*drive, *vol).ok_or_else(|| String::from("that drive isn't there any more")),
    }
}

fn read_part(io: &mut Io, drive: &Drive, file: &DirEntry, at: u64, len: usize) -> Result<Vec<u8>, String> {
    match drive {
        Drive::Theos => io.storage.read_part(io.usb, file, at, len).map_err(message),
        Drive::Usb { drive, vol, .. } => io.usb.read_span(*drive, *vol, file, at, len).map_err(message),
    }
}

impl Terminal {
    pub fn new(io: &mut Io) -> Terminal {
        let mut t = Terminal {
            lines: Vec::new(),
            input: Vec::new(),
            cur: 0,
            history: Vec::new(),
            back: None,
            drive: Drive::Theos,
            way: Vec::new(),
            scroll: 0,
            job: None,
            asking: None,
            binned: None,
            test_lines: Vec::new(),
            test_first: None,
            keys: Keys::default(),
            px: 16,
            view: Cell::new((24, 80)),
            wants_close: false,
        };
        t.say("Theos Terminal. Type a command and press Enter; `help` lists them.", DIM);
        match top_of(io, &Drive::Theos) {
            Ok(top) => t.way = vec![top],
            Err(why) => t.say(&why, BAD),
        }
        t
    }

    /// The window is to close (`close` was typed).
    pub fn wants_close(&self) -> bool {
        self.wants_close
    }

    fn say(&mut self, text: &str, colour: u32) {
        for line in text.split('\n') {
            self.lines.push((String::from(line), colour));
        }
        if self.lines.len() > KEPT {
            let over = self.lines.len() - KEPT;
            self.lines.drain(..over);
        }
        self.scroll = 0;
    }

    fn here(&self) -> String {
        let mut s = self.drive.name();
        for d in self.way.iter().skip(1) {
            s.push('/');
            s.push_str(&d.name);
        }
        s
    }

    /// What's typed is typed after this: where this is, or a running program's question.
    fn prompt(&self) -> String {
        match &self.asking {
            Some(question) => question.clone(),
            None => format!("{}> ", self.here()),
        }
    }

    // ---- finding things -------------------------------------------------------------------

    /// What a path as typed leads to, from here.
    fn find(&self, io: &mut Io, path: &str) -> Result<Found, String> {
        let path = path.trim();
        let mut found = Found { drive: self.drive.clone(), way: self.way.clone(), file: None };
        if found.way.is_empty() {
            found.way.push(top_of(io, &found.drive)?);
        }
        if path.starts_with('/') || path.starts_with('\\') {
            found.way.truncate(1);
        }
        let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".").collect();
        for (k, part) in parts.iter().enumerate() {
            if *part == ".." {
                if found.way.len() > 1 {
                    found.way.pop();
                }
                continue;
            }
            let dir = found.way.last().cloned().ok_or("there's nowhere to look")?;
            let inside = list_in(io, &found.drive, &dir, found.way.len() == 1)?;
            let lower = part.to_lowercase();
            // The name as typed (capitals don't matter); or the one name that starts with it.
            let hit = inside.iter().find(|e| e.name.to_lowercase() == lower).or_else(|| {
                let mut starts = inside.iter().filter(|e| e.name.to_lowercase().starts_with(&lower));
                match (starts.next(), starts.next()) {
                    (Some(only), None) => Some(only),
                    _ => None,
                }
            });
            let Some(hit) = hit else {
                let close: Vec<&str> = inside.iter().filter(|e| e.name.to_lowercase().starts_with(&lower)).map(|e| e.name.as_str()).take(6).collect();
                let place = if found.way.len() > 1 { dir.name.clone() } else { found.drive.name() };
                return Err(if close.is_empty() { format!("there's no `{}` in {}", part, place) } else { format!("`{}` could be any of: {}", part, close.join(", ")) });
            };
            if hit.is_dir {
                found.way.push(hit.clone());
            } else if k + 1 == parts.len() {
                found.file = Some(hit.clone());
            } else {
                return Err(format!("`{}` is a file, not a folder", hit.name));
            }
        }
        Ok(found)
    }

    /// A file, by its path.
    fn file(&self, io: &mut Io, path: &str, what: &str) -> Result<(Found, DirEntry), String> {
        if path.trim().is_empty() {
            return Err(format!("which file? (`{} name`)", what));
        }
        let found = self.find(io, path)?;
        match found.file.clone() {
            Some(f) => Ok((found, f)),
            None => Err(format!("`{}` is a folder (`list` shows what's in it)", found.way.last().map_or("", |d| d.name.as_str()))),
        }
    }

    /// A place for something new: the folder a path's beginning leads to, and its last part
    /// as the new thing's name.
    fn new_place(&self, io: &mut Io, path: &str) -> Result<(Found, String), String> {
        let path = path.trim().trim_end_matches(['/', '\\']);
        let (folder, name) = match path.rfind(['/', '\\']) {
            Some(at) => (&path[..at + 1], &path[at + 1..]),
            None => ("", path),
        };
        if name.is_empty() || name == "." || name == ".." {
            return Err(String::from("that needs a name"));
        }
        if name.chars().any(|c| "\"*:<>?|".contains(c) || (c as u32) < 32) {
            return Err(String::from("a name can't have any of \" * : < > ? | in it"));
        }
        let found = self.find(io, folder)?;
        if found.file.is_some() {
            return Err(String::from("that's a file, not a folder"));
        }
        Ok((found, String::from(name)))
    }

    /// Only Theos storage is written to from here.
    fn writable(drive: &Drive) -> Result<(), String> {
        match drive {
            Drive::Theos => Ok(()),
            Drive::Usb { .. } => Err(String::from("the Terminal looks through USB drives and copies from them, but doesn't change them (Files copies onto them)")),
        }
    }

    // ---- commands -------------------------------------------------------------------------

    fn run_line(&mut self, line: &str, io: &mut Io) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        let (first, rest) = match line.find(' ') {
            Some(at) => (&line[..at], line[at + 1..].trim()),
            None => (line, ""),
        };
        let lower = first.to_lowercase();
        let known = COMMANDS.iter().find(|c| c.0.contains(&lower.as_str())).map(|c| c.0[0]);
        // (`cd..`, as DOS allowed.)
        let (known, rest) = match (known, lower.as_str()) {
            (None, "cd..") => (Some("up"), ""),
            (None, "exit" | "quit" | "close") => {
                self.wants_close = true;
                return;
            }
            (None, "say" | "echo") => {
                self.say(rest, INK);
                return;
            }
            // (The older way to ask: `selftest` is `test all`, `selftest shade` the shaders.)
            (None, "selftest") => (Some("test"), if rest.eq_ignore_ascii_case("shade") { "shaders" } else { "all" }),
            (k, _) => (k, rest),
        };
        let done = match known {
            Some(command) => self.command(command, rest, io),
            None => self.bravo(line),
        };
        if let Err(why) = done {
            self.say(&why, BAD);
        }
    }

    fn command(&mut self, command: &str, rest: &str, io: &mut Io) -> Result<(), String> {
        match command {
            "help" => self.help(rest),
            "tests" | "test" => self.tests(&format!("{} {}", command, rest), io)?,
            "list" => {
                let found = self.find(io, &one(rest))?;
                if let Some(f) = &found.file {
                    self.say(&entry_line(f), INK);
                    return Ok(());
                }
                let dir = found.way.last().cloned().ok_or("there's nowhere to look")?;
                let inside = list_in(io, &found.drive, &dir, found.way.len() == 1)?;
                let (mut folders, mut files, mut bytes) = (0, 0, 0u64);
                for e in &inside {
                    self.say(&entry_line(e), if e.is_dir { FOLDER } else { INK });
                    if e.is_dir {
                        folders += 1;
                    } else {
                        files += 1;
                        bytes += e.size;
                    }
                }
                let count = |n: usize, one: &str| if n == 1 { format!("1 {}", one) } else { format!("{} {}s", n, one) };
                let sum = if inside.is_empty() { String::from("(nothing here)") } else { format!("{}, {} ({})", count(folders, "folder"), count(files, "file"), crate::disk::human(bytes)) };
                self.say(&sum, DIM);
            }
            "go" => {
                if rest.is_empty() {
                    let here = self.here();
                    self.say(&here, INK);
                    return Ok(());
                }
                let found = self.find(io, &one(rest))?;
                if let Some(f) = found.file {
                    return Err(format!("`{}` is a file (`show` shows it, `open` opens it)", f.name));
                }
                self.drive = found.drive;
                self.way = found.way;
            }
            "up" => {
                if self.way.len() > 1 {
                    self.way.pop();
                } else {
                    return Err(String::from("this is the drive's top (`drives` lists the drives)"));
                }
            }
            "home" => {
                self.way = vec![top_of(io, &Drive::Theos)?];
                self.drive = Drive::Theos;
            }
            "where" => {
                let here = self.here();
                self.say(&here, INK);
            }
            "drives" => {
                let room = io.storage.library.is_some().then(|| format!("  {} free of {}", crate::disk::human(io.storage.free_bytes()), crate::disk::human(io.storage.size()))).unwrap_or_else(|| String::from("  (not set up yet)"));
                self.say(&format!("  1  Theos{}", room), if self.drive == Drive::Theos { GOOD } else { INK });
                for (k, s) in io.usb.sources().iter().enumerate() {
                    let kind = if s.phone { "a phone" } else if s.disc { "a disc" } else { "a USB drive" };
                    let d = Drive::Usb { drive: s.drive, vol: s.vol, label: s.label.clone() };
                    self.say(&format!("  {}  {}  ({})", k + 2, d.name(), kind), if self.drive == d { GOOD } else { INK });
                }
                self.say("`drive 2` (or its name) goes over to one.", DIM);
            }
            "drive" => {
                let want = one(rest).to_lowercase();
                let want = want.trim_end_matches(':');
                if want.is_empty() {
                    return Err(String::from("which drive? (`drives` lists them)"));
                }
                let sources = io.usb.sources();
                let to = if want == "1" || want == "theos" {
                    Drive::Theos
                } else {
                    let by_number = want.parse::<usize>().ok().and_then(|n| n.checked_sub(2)).and_then(|k| sources.get(k));
                    let Some(s) = by_number.or_else(|| sources.iter().find(|s| s.label.to_lowercase() == want)).or_else(|| sources.iter().find(|s| s.label.to_lowercase().starts_with(want))) else {
                        return Err(format!("there's no drive `{}` (`drives` lists them)", want));
                    };
                    Drive::Usb { drive: s.drive, vol: s.vol, label: s.label.clone() }
                };
                self.way = vec![top_of(io, &to)?];
                self.drive = to;
            }
            "show" => {
                let (found, f) = self.file(io, &one(rest), "show")?;
                let bytes = read_part(io, &found.drive, &f, 0, (f.size as usize).min(SHOWN))?;
                if bytes.iter().take(4096).filter(|b| **b == 0).count() > 8 {
                    return Err(format!("`{}` isn't text (`open {}` opens it in its app)", f.name, f.name));
                }
                let (text, _) = crate::textedit::decode_text(&bytes);
                self.say(text.trim_end_matches(['\r', '\n']), INK);
                if f.size as usize > SHOWN {
                    self.say(&format!("... (the first {} of {})", crate::disk::human(SHOWN as u64), crate::disk::human(f.size)), DIM);
                }
            }
            "open" => {
                let (found, f) = self.file(io, &one(rest), "open")?;
                let dir = found.way.last().map_or(0, |d| d.first_cluster);
                theos_app::open_file(f.first_cluster, dir);
            }
            "edit" => {
                let path = one(rest);
                if path.is_empty() {
                    return Err(String::from("which file? (`edit name`; a new name starts a new file)"));
                }
                // A file that's there; or a new one, made empty first.
                let (dir, f) = match self.find(io, &path) {
                    Ok(Found { way, file: Some(f), .. }) => (way.last().map_or(0, |d| d.first_cluster), f),
                    Ok(_) => return Err(String::from("that's a folder")),
                    Err(_) => {
                        let (place, name) = self.new_place(io, &path)?;
                        Self::writable(&place.drive)?;
                        let name = if name.contains('.') { name } else { format!("{}.bravo", name) };
                        let dir = place.way.last().cloned().ok_or("there's nowhere to put it")?;
                        let starter: &[u8] = if crate::docshell::has_ext(&name, &["bravo"]) { crate::bravoedit::STARTER.as_bytes() } else { b"" };
                        let f = io.storage.create_in(io.usb, &dir, &name, starter).map_err(message)?;
                        self.say(&format!("made {}", name), DIM);
                        (dir.first_cluster, f)
                    }
                };
                theos_app::open_in(editor_for(&f.name), f.first_cluster, dir);
            }
            // (In a window of its own, as the Applications menu starts the person's programs.)
            "launch" => {
                let (found, f) = self.program(io, &one(rest), command)?;
                let dir = found.way.last().map_or(0, |d| d.first_cluster);
                theos_app::open_in("Program", f.first_cluster, dir);
            }
            "run" | "check" | "tidy" => {
                let (found, f) = self.program(io, &one(rest), command)?;
                if f.size > PROGRAM {
                    return Err(format!("`{}` is too big to be a program", f.name));
                }
                let bytes = read_part(io, &found.drive, &f, 0, f.size as usize)?;
                let source = String::from_utf8(bytes).map_err(|_| format!("`{}` isn't a Bravo program (it isn't even text)", f.name))?;
                match command {
                    "tidy" => {
                        Self::writable(&found.drive)?;
                        let tidy = crate::bravo::format(&source).map_err(|p| format!("{}: {}", f.name, p))?;
                        if tidy == source {
                            self.say(&format!("{} is in the standard form already", f.name), DIM);
                        } else {
                            let dir = found.way.last().cloned().ok_or("there's nowhere to put it")?;
                            io.storage.save_file(io.usb, &dir, Some(&f), &f.name, tidy.as_bytes()).map_err(message)?;
                            self.say(&format!("{} is in the standard form now", f.name), GOOD);
                        }
                    }
                    _ => {
                        // (The program's other files are beside it.)
                        let beside = match (&found.drive, found.way.last()) {
                            (Drive::Theos, Some(dir)) => crate::bravorun::Beside::Folder(dir.clone()),
                            (Drive::Usb { drive, vol, .. }, Some(dir)) => crate::bravorun::Beside::Drive(*drive, *vol, dir.clone()),
                            _ => crate::bravorun::Beside::Nowhere("its folder couldn't be looked in"),
                        };
                        let made = if command == "check" { crate::bravorun::compile(&source, &f.name, &beside) } else { crate::bravorun::made_ready(&source, &f.name, &beside, false) };
                        match made {
                        Err(problems) => {
                            for p in &problems {
                                match &p.file {
                                    Some(_) => self.say(&format!("{}", p), BAD),
                                    None => self.say(&format!("{}, {}", f.name, p), BAD),
                                }
                            }
                        }
                        Ok(_) if command == "check" => self.say(&format!("nothing wrong with {}", f.name), GOOD),
                        Ok(code) => self.job = Some(Job::Run(Runner::new(code, &f.name), false)),
                        }
                    }
                }
            }
            "copy" => {
                let Some((from, to)) = two(rest) else { return Err(String::from("copy what to where? (`copy notes.txt to Documents`)")) };
                let (found, f) = self.file(io, &from, "copy")?;
                // Into a folder that's there, under its own name; or to a new name.
                let (place, name) = match self.find(io, &to) {
                    Ok(Found { file: Some(there), .. }) => return Err(format!("there's a `{}` there already (`delete` it first, or give another name)", there.name)),
                    Ok(place) => (place, f.name.clone()),
                    Err(_) => self.new_place(io, &to)?,
                };
                Self::writable(&place.drive)?;
                let dir = place.way.last().cloned().ok_or("there's nowhere to put it")?;
                if list_in(io, &place.drive, &dir, place.way.len() == 1)?.iter().any(|e| e.name.eq_ignore_ascii_case(&name)) {
                    return Err(format!("there's a `{}` there already (`delete` it first, or give another name)", name));
                }
                let to = io.storage.begin_file(io.usb, &dir, &name, f.size).map_err(message)?;
                self.say(&format!("copying {} ...", f.name), DIM);
                self.job = Some(Job::Copy { from: found.drive, file: f, to, at: 0, name });
            }
            "move" => {
                let Some((from, to)) = two(rest) else { return Err(String::from("move what to where? (`move notes.txt to Documents`)")) };
                let found = self.find(io, &from)?;
                Self::writable(&found.drive)?;
                let moved = match found.file.clone() {
                    Some(f) => f,
                    None if found.way.len() > 1 => found.way.last().cloned().ok_or("what?")?,
                    None => return Err(String::from("a drive's top can't be moved")),
                };
                let place = self.find(io, &to)?;
                if place.file.is_some() {
                    return Err(String::from("`move` takes something into a folder (`rename` gives it another name)"));
                }
                Self::writable(&place.drive)?;
                let dest = place.way.last().cloned().ok_or("there's nowhere to put it")?;
                io.storage.move_to(io.usb, &moved, &dest).map_err(message)?;
                self.say(&format!("{} is in {} now", moved.name, if place.way.len() > 1 { dest.name.as_str() } else { "Theos storage's top" }), GOOD);
                self.look_again(io);
            }
            "rename" => {
                let Some((from, to)) = two(rest) else { return Err(String::from("rename what to what? (`rename notes.txt to plans.txt`)")) };
                let found = self.find(io, &from)?;
                Self::writable(&found.drive)?;
                let (named, parent) = match found.file.clone() {
                    Some(f) => (f, found.way.last().cloned()),
                    None if found.way.len() > 1 => (found.way[found.way.len() - 1].clone(), found.way.get(found.way.len() - 2).cloned()),
                    None => return Err(String::from("a drive's top can't be renamed")),
                };
                let parent = parent.ok_or("what?")?;
                if to.contains(['/', '\\']) {
                    return Err(String::from("`rename` gives another name where it is (`move` takes it elsewhere)"));
                }
                let (_, name) = self.new_place(io, &to)?;
                io.storage.rename(io.usb, &named, &parent, &name).map_err(message)?;
                self.say(&format!("{} is {} now", named.name, name), GOOD);
                self.look_again(io);
            }
            "delete" => {
                let path = one(rest);
                if path.is_empty() {
                    return Err(String::from("delete what? (`delete name`)"));
                }
                let found = self.find(io, &path)?;
                Self::writable(&found.drive)?;
                let (gone, parent) = match found.file.clone() {
                    Some(f) => (f, found.way.last().cloned()),
                    None if found.way.len() > 1 => (found.way[found.way.len() - 1].clone(), found.way.get(found.way.len() - 2).cloned()),
                    None => return Err(String::from("a drive's top can't be deleted")),
                };
                let parent = parent.ok_or("what?")?;
                let bin = io.storage.recycle_in(io.usb, &parent, &gone).map_err(message)?;
                self.binned = Some(bin);
                self.say(&format!("{} is in the Recycle bin (`undo` takes it out again)", gone.name), GOOD);
                self.look_again(io);
            }
            "undo" => {
                let Some(bin) = self.binned.take() else { return Err(String::from("nothing has been deleted here to take back")) };
                let back = io.storage.unrecycle(io.usb, &bin).map_err(message)?;
                self.say(&format!("{} is back", back), GOOD);
            }
            "folder" => {
                let (place, name) = self.new_place(io, &one(rest))?;
                Self::writable(&place.drive)?;
                let dir = place.way.last().cloned().ok_or("there's nowhere to put it")?;
                io.storage.mkdir_in(io.usb, &dir, &name).map_err(message)?;
                self.say(&format!("made the folder {}", name), GOOD);
            }
            "find" => {
                let words: Vec<String> = rest.to_lowercase().split_whitespace().map(|w| w.trim_matches('"').to_string()).filter(|w| !w.is_empty()).collect();
                if words.is_empty() {
                    return Err(String::from("find what? (`find holiday` finds names with holiday in them)"));
                }
                let dir = self.way.last().cloned().ok_or("there's nowhere to look")?;
                self.job = Some(Job::Find { words, todo: vec![(String::new(), dir)], drive: self.drive.clone(), top: self.way.len() == 1, seen: 0, found: 0 });
            }
            "space" => {
                if io.storage.library.is_none() {
                    return Err(String::from("Theos storage isn't set up on this computer yet (Files sets it up)"));
                }
                self.say(&format!("{} free of {}", crate::disk::human(io.storage.free_bytes()), crate::disk::human(io.storage.size())), INK);
            }
            "date" => {
                let (y, m, d) = crate::rtc::date();
                let (h, min, _) = crate::rtc::time();
                const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
                self.say(&format!("{} {} {}, {:02}:{:02}", d, MONTHS[(m as usize).clamp(1, 12) - 1], y, h, min), INK);
            }
            "build" => self.build(one(rest).to_lowercase().as_str(), io)?,
            "history" => self.sources_history(rest, io)?,
            "clear" => {
                self.lines.clear();
                self.scroll = 0;
            }
            _ => return Err(format!("there's no command called `{}`", command)),
        }
        Ok(())
    }

    /// `build` and what follows it (`build.rs`).
    fn build(&mut self, what: &str, io: &mut Io) -> Result<(), String> {
        match what {
            "" | "anyway" => {
                let b = crate::build::Build::new(io, what == "anyway")?;
                for n in &b.notes {
                    self.say(n, DIM);
                }
                let words = if b.names.is_empty() { format!("nothing in {} is changed: every part as Theos has it ...", crate::build::FOLDER) } else { format!("building what uses {} ...", b.names.join(", ")) };
                self.say(&words, DIM);
                self.job = Some(Job::Build(b, 2));
            }
            "sources" | "source" => {
                let f = crate::build::Fetch::new(io)?;
                self.say("fetching Theos's sources ...", DIM);
                self.job = Some(Job::Fetch(f));
            }
            "state" => self.say(&crate::build::state()?, INK),
            "check" => {
                self.say("making every part of Theos again from its source ...", DIM);
                self.job = Some(Job::Build(crate::build::Build::check(), 2));
            }
            "test" => {
                self.say("asking every part of Theos what it was asked before, and making the language's tests ...", DIM);
                self.job = Some(Job::Build(crate::build::Build::test(), 2));
            }
            "allow" => {
                crate::build::allow()?;
                self.say("Theos asks you itself, in its own window (if it isn't allowed already).", DIM);
            }
            "off" => {
                crate::build::off()?;
                self.say("every part is the one Theos came with again, and none built here is used", GOOD);
            }
            "help" => {
                self.say("Theos is made of parts, and many are Bravo programs you can read and change.", INK);
                self.say(&format!("  build sources   puts their sources into the folder {} (`go {}`)", crate::build::FOLDER, crate::build::FOLDER), INK);
                self.say("  build allow     Theos asks whether parts built here may be used on this computer", INK);
                self.say("  build           builds what you changed there, and uses it now and from the next start", INK);
                self.say("                  (each is tried first; `build anyway` uses it whatever comes of that)", INK);
                self.say("  build state     which parts are your own, and whether they're kept", INK);
                self.say("  build check     makes every part again here, and Theos's compiler, and sees that they're the same", INK);
                self.say("  build test      asks every part in use what it was asked before, and makes Bravo's own tests", INK);
                self.say("  build off       every part back to the one Theos came with", INK);
                self.say("If Theos doesn't start with one of yours, it starts without it the next time; Esc as it", DIM);
                self.say("says it's making them ready does the same. A part of yours that stops is put back at once.", DIM);
            }
            _ => return Err(format!("`build {}` isn't anything (`build help`)", what)),
        }
        Ok(())
    }

    /// `history` and what follows it (`history.rs`).
    fn sources_history(&mut self, rest: &str, io: &mut Io) -> Result<(), String> {
        let rest = rest.trim();
        let (what, after) = rest.split_once(' ').unwrap_or((rest, ""));
        let what = what.to_lowercase();
        let mut given: Vec<String> = words(after);
        let mut file = Vec::new();
        let doing = match what.as_str() {
            "help" => {
                self.say(&format!("The states of Theos's sources in the folder {}, kept as you change them:", crate::build::FOLDER), INK);
                self.say("  history                 the states that are saved, newest first, and what isn't saved", INK);
                self.say("  history save WORDS      saves the folder as it is, with a few words on what you changed", INK);
                self.say("  history changes         what isn't saved, line by line; `history changes 2`: what state 2", INK);
                self.say("                          changed; `history changes 5 2`: what's different from 5 to 2", INK);
                self.say("  history back 3          the folder as it was in state 3 (with a file's name: that file alone)", INK);
                self.say("  history take FILE       another computer's history, put together with this one's", INK);
                self.say("  history update          a newer Theos's own sources, put together with what you changed", INK);
                self.say(&format!("It's all in one file there, {}. Copy it onto a USB stick with Files, and `history take`", crate::history::KEPT), DIM);
                self.say("on another computer with Theos finds it there. Git reads it too: `git fetch FILE main:theos`.", DIM);
                return Ok(());
            }
            "" => "reading the history ...",
            "save" => {
                // (The words as they were typed.)
                given = vec![String::from(after.trim().trim_matches('"'))];
                "saving ..."
            }
            "changes" => "looking for what's different ...",
            "back" => "putting the folder back ...",
            "update" => "putting Theos's newer sources together with yours ...",
            "take" => {
                let (from, f) = if after.trim().is_empty() { self.carried_history(io)? } else { self.file(io, &one(after), "history take").map(|(found, f)| (found.drive, f))? };
                if f.size > crate::history::LARGEST {
                    return Err(format!("`{}` is too big to be a history", f.name));
                }
                file = read_part(io, &from, &f, 0, f.size as usize)?;
                self.say(&format!("{} on {}", f.name, from.name()), DIM);
                "taking it in ..."
            }
            _ => return Err(format!("`history {}` isn't anything (`history help`)", what)),
        };
        self.say(doing, DIM);
        self.job = Some(Job::History(crate::history::Asked::new(&what, given, file), 2));
        Ok(())
    }

    /// The history on a drive that's plugged in: at its top, or in its folder Theos source (a
    /// stick with a Theos of its own on it).
    fn carried_history(&self, io: &mut Io) -> Result<(Drive, DirEntry), String> {
        let named = |l: Vec<DirEntry>, name: &str, folder: bool| l.into_iter().find(|e| e.is_dir == folder && e.name.eq_ignore_ascii_case(name));
        let mut found = Vec::new();
        for s in io.usb.sources().iter() {
            let d = Drive::Usb { drive: s.drive, vol: s.vol, label: s.label.clone() };
            let Ok(top) = top_of(io, &d) else { continue };
            let Ok(inside) = list_in(io, &d, &top, true) else { continue };
            if let Some(f) = named(inside.clone(), crate::history::KEPT, false) {
                found.push((d.clone(), f));
            }
            if let Some(f) = named(inside, crate::build::FOLDER, true).and_then(|dir| list_in(io, &d, &dir, false).ok()).and_then(|l| named(l, crate::history::KEPT, false)) {
                found.push((d, f));
            }
        }
        match found.len() {
            0 => Err(format!("there's no {} on a USB drive that's plugged in (`history take FILE` takes any file)", crate::history::KEPT)),
            1 => Ok(found.remove(0)),
            _ => Err(format!("there's more than one {} on the drives that are plugged in: say which (`drive`, then `history take FILE`)", crate::history::KEPT)),
        }
    }

    /// A Bravo program by its path (`.bravo` may be left off).
    fn program(&self, io: &mut Io, path: &str, what: &str) -> Result<(Found, DirEntry), String> {
        if path.is_empty() {
            return Err(format!("which program? (`{} name`)", what));
        }
        match self.file(io, path, what) {
            Ok(found) => Ok(found),
            Err(why) => self.file(io, &format!("{}.bravo", path), what).map_err(|_| why),
        }
    }

    fn help(&mut self, about: &str) {
        let about = about.trim().to_lowercase();
        if !about.is_empty() {
            match COMMANDS.iter().find(|c| c.0.contains(&about.as_str())) {
                Some((names, takes, does)) => {
                    self.say(&format!("{} {}", names[0], takes), INK);
                    self.say(&format!("    {}", does), DIM);
                    if names.len() > 1 {
                        self.say(&format!("    also: {}", names[1..].join(", ")), DIM);
                    }
                }
                None => self.say(&format!("there's no command called `{}`", about), BAD),
            }
            return;
        }
        for (names, takes, does) in COMMANDS.iter() {
            let left = format!("{} {}", names[0], takes);
            let also = if names.len() > 1 { format!("  ({})", names[1..].join(", ")) } else { String::new() };
            self.say(&format!("  {:<24}{}{}", left, does, also), INK);
        }
        self.say("  close                   close the Terminal  (exit, quit)", INK);
        self.say("", INK);
        self.say("Anything else is worked out as Bravo:   2 + 3 * 4    upper(\"hello\")    sqrt(2)", DIM);
        self.say("A name with spaces needs nothing special after one-name commands (`go My Photos`);", DIM);
        self.say("between two names write `to` (`copy My notes.txt to Documents`).", DIM);
        self.say("Up and Down bring back earlier commands, Tab finishes a name, Esc stops a program.", DIM);
        self.say("Bravo's guide (the language, every word of it, examples) is in Bravo: the Help button, or F1.", DIM);
        self.say("Theos's tests of itself: `tests` lists them in groups, `tests find words` looks for some,", DIM);
        self.say("`test all` runs them. Bravo programs of your own in a folder called Tests are listed too.", DIM);
    }

    /// `tests` and `test`: the tests listed, found and picked by a Bravo program the Terminal
    /// carries (`TESTS_FINDER`). This hands it the names of the tests there are, of the
    /// person's own programs (the folder Tests at the top of Theos storage) and the line as
    /// typed; shows what it shows; and runs what it picks.
    fn tests(&mut self, typed: &str, io: &mut Io) -> Result<(), String> {
        let quoted = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('{', "\\{"));
        let carried: Vec<String> = SELFTEST.iter().map(|t| format!("limits|{}", t.0)).chain(MACHINE_CODE_TEST.iter().map(|t| format!("machine|{}", t.0))).chain([String::from("shaders|the lit shader drawn with, against Rust's")]).map(|n| quoted(&n)).collect();
        let own = own_tests(io);
        let stem = |e: &DirEntry| String::from(&e.name[..e.name.len() - ".bravo".len()]);
        let mine: Vec<String> = own.iter().flat_map(|o| o.1.iter()).map(|e| quoted(&stem(e))).collect();
        let source = format!(
            "use \"terminal_tests\"\n\nfunction main()\n    let carried: list of text = [{}]\n    let own: list of text = [{}]\n    answer(carried, own, {})\nend\n",
            carried.join(", "),
            mine.join(", "),
            quoted(typed.trim())
        );
        let code = crate::bravorun::compile(&source, "", &crate::bravorun::Beside::Carried(&TESTS_FINDER)).map_err(|p| p.first().map_or_else(|| String::from("the tests couldn't be listed"), |p| p.message.clone()))?;
        let mut finder = Runner::with(code, "", crate::bravo::run::Limits { native: false, ..crate::bravorun::LIMITS }, false);
        let mut shown = Vec::new();
        for _ in 0..500 {
            let going = finder.turn(20);
            shown.append(&mut finder.take().1);
            if !going {
                break;
            }
        }
        if let Some(Err(s)) = finder.ended() {
            return Err(format!("the tests couldn't be listed: {}", s.message));
        }
        for line in shown {
            if let Some(name) = line.strip_prefix("run own ") {
                // One of the person's own: run as `run` runs a program, its other files beside it.
                let (dir, files) = own.as_ref().ok_or("the folder Tests isn't there any more")?;
                let f = files.iter().find(|e| stem(e) == name).ok_or_else(|| format!("there's no `{}` in the folder Tests", name))?;
                if f.size > PROGRAM {
                    return Err(format!("`{}` is too big to be a program", f.name));
                }
                let bytes = read_part(io, &Drive::Theos, f, 0, f.size as usize)?;
                let source = String::from_utf8(bytes).map_err(|_| format!("`{}` isn't a Bravo program (it isn't even text)", f.name))?;
                match crate::bravorun::made_ready(&source, &f.name, &crate::bravorun::Beside::Folder(dir.clone()), false) {
                    Ok(code) => self.job = Some(Job::Run(Runner::new(code, &f.name), false)),
                    Err(problems) => problems.iter().for_each(|p| self.say(&format!("{}, {}", f.name, p), BAD)),
                }
            } else if let Some(numbers) = line.strip_prefix("run ") {
                let mut todo: alloc::collections::VecDeque<usize> = numbers.split(' ').filter_map(|n| n.parse::<usize>().ok()).filter(|n| (1..=carried.len()).contains(n)).map(|n| n - 1).collect();
                if let Some(at) = todo.pop_front() {
                    self.test_lines.clear();
                    self.test_first = None;
                    self.job = Some(Job::Test { at, runner: None, worst: 0, todo, good: 0, bad: 0 });
                }
            } else if let Some(faint) = line.strip_prefix('~') {
                self.say(faint, DIM);
            } else {
                self.say(&line, INK);
            }
        }
        Ok(())
    }

    /// A line that isn't a command: worked out as Bravo, and its value shown.
    fn bravo(&mut self, line: &str) -> Result<(), String> {
        let source = format!("function main()\n    show {}\nend\n", line);
        match crate::bravo::compile(&source) {
            Ok(code) => {
                self.job = Some(Job::Run(Runner::new(code, ""), true));
                Ok(())
            }
            Err(problems) => {
                // One plain word (or words that aren't sums): a command that doesn't exist.
                let first: String = line.chars().take_while(|c| is_word(*c)).collect();
                let plain = !first.is_empty() && line.chars().all(|c| is_word(c) || c == ' ' || c == '.' || c == '/' || c == '\\' || c == '-');
                if plain {
                    Err(format!("there's no command called `{}` (`help` lists them)", first))
                } else {
                    Err(problems.first().map_or_else(|| String::from("that isn't a command or a sum"), |p| p.message.clone()))
                }
            }
        }
    }

    /// The folders this is in, found again (after something was moved or renamed).
    fn look_again(&mut self, io: &mut Io) {
        let names: Vec<String> = self.way.iter().skip(1).map(|d| d.name.clone()).collect();
        let Ok(top) = top_of(io, &self.drive) else {
            self.drive = Drive::Theos;
            self.way = top_of(io, &Drive::Theos).map(|t| vec![t]).unwrap_or_default();
            return;
        };
        let mut way = vec![top];
        for name in names {
            let Some(dir) = way.last() else { break };
            match list_in(io, &self.drive, dir, way.len() == 1).ok().and_then(|l| l.into_iter().find(|e| e.is_dir && e.name == name)) {
                Some(next) => way.push(next),
                None => break,
            }
        }
        self.way = way;
    }

    /// Drives came or went, or files changed.
    pub fn changed(&mut self, io: &mut Io) {
        let was = self.here();
        self.look_again(io);
        if self.here() != was && self.job.is_none() {
            let now = self.here();
            self.say(&format!("({} has gone: this is {} now)", was, now), DIM);
        }
    }

    // ---- what takes a while ---------------------------------------------------------------

    /// A little more of what's going on. True: the picture changed.
    pub fn tick(&mut self, io: &mut Io) -> bool {
        let Some(mut job) = self.job.take() else { return false };
        let mut keep = true;
        // (How many ticks until the next turn is wanted; none, for a program that waits
        // for its answer. And whether there's anything new to draw: a program that's
        // working, waiting or playing a tune has nothing new most frames.)
        let mut next = 1;
        let mut changed = true;
        // A copy that's over: None if all of it went across, or why it didn't.
        let mut copied: Option<Option<String>> = None;
        match &mut job {
            Job::Run(runner, typed) => {
                let running = runner.turn(10);
                let (lost, lines) = runner.take();
                changed = !running || lost > 0 || !lines.is_empty() || runner.asking().is_some() != self.asking.is_some();
                if lost > 0 {
                    self.say(&format!("... ({} lines went by)", lost), DIM);
                }
                for l in lines {
                    self.say(&l, INK);
                }
                // It's asking something: all of the question but its last line is said, and
                // the last is what the answer is typed after.
                match (runner.asking(), self.asking.is_some()) {
                    (Some(q), false) => {
                        let mut parts: Vec<&str> = q.split('\n').collect();
                        let last = parts.pop().unwrap_or("");
                        for p in parts {
                            self.say(p, INK);
                        }
                        self.asking = Some(if last.is_empty() || last.ends_with(' ') { String::from(last) } else { format!("{} ", last) });
                        self.input.clear();
                        self.cur = 0;
                        self.scroll = 0;
                    }
                    (None, true) => self.asking = None,
                    _ => {}
                }
                next = runner.next_in();
                if !running {
                    self.asking = None;
                    // (There's no picture in a terminal.)
                    if runner.paper().is_some() {
                        self.say("(it drew a picture: `edit` opens a program in Bravo, where Run shows what it draws)", DIM);
                    }
                    if let Some(Err(stopped)) = runner.ended() {
                        let why = if stopped.message == "stopped" { String::from("stopped") } else if stopped.line > 0 && !*typed { format!("stopped at {}: {}", crate::bravorun::place(&stopped.file, stopped.line), stopped.message) } else { stopped.message.clone() };
                        self.say(&why, BAD);
                    }
                    keep = false;
                }
            }
            Job::Copy { from, file, to, at, .. } => {
                let start = theos_app::cpu::now_us();
                let mut failed = None;
                while *at < file.size && theos_app::cpu::now_us() - start < 12_000 {
                    let n = ((file.size - *at) as usize).min(STEP);
                    let done = read_part(io, from, file, *at, n).and_then(|bytes| if bytes.len() == n { io.storage.write_part(io.usb, to, *at, &bytes).map_err(message) } else { Err(String::from("the file couldn't all be read")) });
                    match done {
                        Ok(()) => *at += n as u64,
                        Err(why) => {
                            failed = Some(why);
                            break;
                        }
                    }
                }
                let percent = if file.size == 0 { 100 } else { *at * 100 / file.size };
                if let Some(last) = self.lines.last_mut() {
                    last.0 = format!("copying {} ... {}%", file.name, percent);
                }
                if failed.is_some() || *at >= file.size {
                    copied = Some(failed);
                }
            }
            Job::Fetch(f) => match f.step(io) {
                Ok(false) => {
                    let words = format!("fetching Theos's sources ... {}%", f.percent());
                    if let Some(last) = self.lines.last_mut() {
                        last.0 = words;
                    }
                }
                done => {
                    self.lines.pop();
                    match done {
                        Ok(_) => f.said().iter().for_each(|l| self.say(l, GOOD)),
                        Err(why) => self.say(&why, BAD),
                    }
                    keep = false;
                }
            },
            // (Two turns first, for the words that say so to be seen: with one core a part may take
            // seconds, and everything waits for it.)
            Job::Build(b, wait) => {
                if *wait > 0 {
                    *wait -= 1;
                } else {
                    match b.make() {
                        Ok(crate::build::Going::On(how)) => {
                            let (percent, what) = how.split_once(' ').unwrap_or((how.as_str(), ""));
                            let words = format!("{} ... {}% ({})", b.doing, percent, what);
                            if let Some(last) = self.lines.last_mut() {
                                changed = last.0 != words;
                                last.0 = words;
                            }
                        }
                        Ok(crate::build::Going::Done(said)) => {
                            self.lines.pop();
                            if !said.is_empty() {
                                self.say(&said, if b.check { GOOD } else { INK });
                            }
                            if !b.check {
                                self.say(if b.names.is_empty() { "every part is the one Theos came with" } else { "in use now (`build state` says how it's kept for the next start)" }, GOOD);
                            }
                            keep = false;
                        }
                        Err(wrong) => {
                            self.lines.pop();
                            self.say(&wrong, BAD);
                            if !b.check {
                                self.say("nothing was changed: Theos goes on with the parts it has", DIM);
                            }
                            keep = false;
                        }
                    }
                }
            }
            Job::History(asked, wait) => {
                if *wait > 0 {
                    *wait -= 1;
                } else {
                    let done = asked.done(io);
                    self.lines.pop();
                    match done {
                        Ok(said) => {
                            for l in &said {
                                let colour = if l.starts_with("+ ") { GOOD } else if l.starts_with("- ") { BAD } else { INK };
                                self.say(if l.is_empty() { " " } else { l }, colour);
                            }
                        }
                        Err(why) => self.say(&why, BAD),
                    }
                    keep = false;
                }
            }
            Job::Test { at, runner, worst, todo, good, bad } => {
                let (was, said) = (*at, self.lines.len());
                keep = self.selftest_step(at, runner, worst);
                for l in self.lines.iter().skip(said.min(self.lines.len())) {
                    *good += l.0.starts_with("ok  ") as u32;
                    *bad += l.0.starts_with("FAIL") as u32;
                }
                // (One finished: on to the next of those asked for, or all said and done.)
                if *at != was || !keep {
                    match todo.pop_front() {
                        Some(next) => (*at, keep) = (next, true),
                        None => {
                            keep = false;
                            let verdict = if (*good, *bad) == (1, 0) { String::from("the one check as it should be") } else if *bad == 0 { format!("all {} checks as they should be", *good) } else { format!("{} of {} checks FAILED (the lines that begin FAIL)", *bad, *good + *bad) };
                            self.say(&verdict, if *bad == 0 { GOOD } else { BAD });
                            theos_app::log(&format!("bravo selftest: {}", verdict));
                        }
                    }
                }
            }
            Job::Find { words, todo, drive, top, seen, found } => {
                let start = theos_app::cpu::now_us();
                while let Some((path, dir)) = todo.pop() {
                    let Ok(inside) = list_in(io, drive, &dir, core::mem::take(top)) else { continue };
                    for e in inside {
                        *seen += 1;
                        let full = if path.is_empty() { e.name.clone() } else { format!("{}/{}", path, e.name) };
                        let lower = e.name.to_lowercase();
                        if words.iter().all(|w| lower.contains(w.as_str())) {
                            *found += 1;
                            self.lines.push((if e.is_dir { format!("{}/", full) } else { full.clone() }, if e.is_dir { FOLDER } else { INK }));
                        }
                        if e.is_dir {
                            todo.push((full, e));
                        }
                    }
                    if *seen > 50_000 || *found >= 500 || theos_app::cpu::now_us() - start > 12_000 {
                        break;
                    }
                }
                if todo.is_empty() || *seen > 50_000 || *found >= 500 {
                    let more = if todo.is_empty() { "" } else { " (and there's more: look from further in)" };
                    let said = match *found {
                        0 => format!("nothing found{}", more),
                        1 => format!("1 found{}", more),
                        n => format!("{} found{}", n, more),
                    };
                    self.say(&said, DIM);
                    keep = false;
                }
                self.scroll = 0;
            }
        }
        match (copied, job) {
            (Some(failed), Job::Copy { to, name, file, .. }) => match failed {
                Some(why) => {
                    let _ = io.storage.abort_file(io.usb, to);
                    self.say(&format!("couldn't copy {}: {}", file.name, why), BAD);
                }
                None => match io.storage.finish_file(io.usb, to) {
                    Ok(_) => self.say(&format!("copied to {}", name), GOOD),
                    Err(e) => self.say(&format!("couldn't copy {}: {}", file.name, e.message()), BAD),
                },
            },
            (_, job) if keep => self.job = Some(job),
            _ => {}
        }
        if self.job.is_some() && next > 0 {
            theos_app::frame_in(next);
        }
        changed
    }

    /// (For Theos's own testing, typed as `selftest`: programs that call themselves for
    /// ever in the shapes that cost the interpreter the most stack, and one that takes
    /// memory until it's stopped. Each must be stopped with a sentence; how much of the
    /// interpreter's stack the deepest took is said, for setting `bravorun::LIMITS`. Done a
    /// turn a frame, as any program is.)
    fn selftest_step(&mut self, at: &mut usize, runner: &mut Option<Runner>, worst: &mut usize) -> bool {
        if *at >= SELFTEST.len() {
            return self.machine_code_step(at, runner);
        }
        let Some((name, source, wanted)) = SELFTEST.get(*at) else { return false };
        let on = match runner {
            Some(r) => r,
            None => {
                let Ok(code) = crate::bravo::compile(source) else {
                    self.say(&format!("FAIL  {}: the checker turned it down", name), BAD);
                    *at += 1;
                    return true;
                };
                // (The host asked at every step while the stack is being measured, so the
                // stack's deepest point is seen; as usual for the one that fills memory.)
                let limits = if wanted.contains("memory") { crate::bravorun::LIMITS } else { crate::bravo::run::Limits { ask_every: 1, ..crate::bravorun::LIMITS } };
                runner.insert(Runner::with(code, "", limits, true))
            }
        };
        if on.turn(10) {
            on.take();
            return true;
        }
        let (deep, all) = on.deepest();
        *worst = (*worst).max(deep);
        match on.ended() {
            Some(Err(s)) if s.message.contains(wanted) && s.line > 0 => self.say(&format!("ok    {}: line {}, {} KiB of stack", name, s.line, deep / 1024), GOOD),
            Some(Err(s)) => self.say(&format!("FAIL  {}: line {}: {}", name, s.line, s.message), BAD),
            Some(Ok(())) => self.say(&format!("FAIL  {}: it ran to its end", name), BAD),
            None => self.say(&format!("FAIL  {}: still running", name), BAD),
        }
        *runner = None;
        *at += 1;
        if *at == SELFTEST.len() {
            let fits = *worst * 4 <= all;
            self.say(&format!("{}  the deepest took {} KiB of the interpreter's {} KiB (it should fit four times over)", if fits { "ok  " } else { "FAIL" }, *worst / 1024, all / 1024), if fits { GOOD } else { BAD });
            self.test_lines.clear();
            self.test_first = None;
        }
        true
    }

    /// (`selftest`'s second half: programs made of what machine code is made for, each run
    /// with its machine code and then by the interpreter alone. They must show the same,
    /// to the letter, on the processor this is running on.)
    fn machine_code_step(&mut self, at: &mut usize, runner: &mut Option<Runner>) -> bool {
        let Some((name, source)) = MACHINE_CODE_TEST.get(*at - SELFTEST.len()) else { return self.shader_step(at) };
        let with = self.test_first.is_none();
        let on = match runner {
            Some(r) => r,
            None => {
                let Ok(code) = crate::bravorun::compile(source, "", &crate::bravorun::Beside::Nowhere("")) else {
                    self.say(&format!("FAIL  machine code, {}: the checker turned it down", name), BAD);
                    *at += 1;
                    return true;
                };
                // (With machine code, made sure of: nothing left in the room past its frames.)
                let limits = crate::bravo::run::Limits { native: with, sure: with, ..crate::bravorun::LIMITS };
                let made = Runner::with(code, "", limits, false);
                if with && !made.has_machine_code() {
                    self.say(&format!("FAIL  machine code, {}: none was made", name), BAD);
                    theos_app::log(&format!("bravo selftest: machine code, {}: none was made", name));
                    *at += 1;
                    return true;
                }
                runner.insert(made)
            }
        };
        let going = on.turn(10);
        let (_, mut lines) = on.take();
        self.test_lines.append(&mut lines);
        if going {
            return true;
        }
        if let Some(Err(s)) = on.ended() {
            self.test_lines.push(format!("stopped at line {}: {}", s.line, s.message));
        }
        *runner = None;
        let said = core::mem::take(&mut self.test_lines);
        match self.test_first.take() {
            // (Now the same by the interpreter alone.)
            None => self.test_first = Some(said),
            Some(first) => {
                let same = first == said && !said.is_empty();
                let verdict = format!("{}  machine code, {}: {} lines, {}", if same { "ok  " } else { "FAIL" }, name, first.len(), if same { "the same as the interpreter alone shows" } else { "NOT what the interpreter alone shows" });
                self.say(&verdict, if same { GOOD } else { BAD });
                if !same {
                    for (a, b) in first.iter().zip(&said).filter(|(a, b)| a != b).take(3) {
                        self.say(&format!("      with: {}", a), BAD);
                        self.say(&format!("      without: {}", b), BAD);
                    }
                }
                theos_app::log(&format!("bravo selftest: {}", verdict));
                *at += 1;
            }
        }
        true
    }

    /// (`selftest`'s last part: the 3D core's lit shader written in Bravo, made into
    /// instructions here and drawn with, against the one written in Rust; and, where there's
    /// a code maker for this processor, drawn again by the processor's own code, which
    /// Theos puts where an app's code may be run. `shadecheck.rs`.)
    fn shader_step(&mut self, at: &mut usize) -> bool {
        if *at != SELFTEST.len() + MACHINE_CODE_TEST.len() {
            return false;
        }
        *at += 1;
        let (verdict, good) = match crate::shadecheck::check(Some(&mut |bytes| theos_app::code(bytes)), 1, 100, Some(&|| theos_app::cpu::now_us())) {
            Ok(said) => (format!("ok    shaders: {}", said), true),
            Err(why) => (format!("FAIL  shaders: {}", why), false),
        };
        self.say(&verdict, if good { GOOD } else { BAD });
        theos_app::log(&format!("bravo selftest: {}", verdict));
        true
    }

    /// Stop what's going on (Esc, Ctrl+C).
    fn stop(&mut self, io: &mut Io) {
        match self.job.take() {
            Some(Job::Run(mut runner, typed)) => {
                runner.stop();
                self.job = Some(Job::Run(runner, typed));
                theos_app::frame_in(1);
            }
            Some(Job::Copy { to, file, .. }) => {
                let _ = io.storage.abort_file(io.usb, to);
                self.say(&format!("stopped: {} wasn't copied", file.name), BAD);
            }
            Some(Job::Build(b, _)) => {
                b.stop();
                self.lines.pop();
                self.say("stopped: nothing was changed", BAD);
            }
            Some(Job::Find { .. }) | Some(Job::Test { .. }) | Some(Job::Fetch(_)) | Some(Job::History(..)) => self.say("stopped", BAD),
            None => {}
        }
    }

    pub fn closing(&mut self, io: &mut Io) {
        match self.job.take() {
            Some(Job::Copy { to, .. }) => {
                let _ = io.storage.abort_file(io.usb, to);
            }
            Some(Job::Build(b, _)) => b.stop(),
            _ => {}
        }
    }

    // ---- keys -----------------------------------------------------------------------------

    /// What Tab does: the name being typed, finished as far as there's only one way to.
    fn complete(&mut self, io: &mut Io) {
        let typed: String = self.input[..self.cur].iter().collect();
        // The name starts after the command word (or after ` to `), and may have spaces.
        let Some(space) = typed.find(' ') else { return };
        let start = typed.rfind(" to ").map_or(space + 1, |at| at + 4).max(space + 1);
        let partial = typed[start..].trim_start_matches('"');
        let (folder, begun) = match partial.rfind(['/', '\\']) {
            Some(at) => (&partial[..at + 1], &partial[at + 1..]),
            None => ("", partial),
        };
        let Ok(found) = self.find(io, folder) else { return };
        let Some(dir) = found.way.last() else { return };
        let Ok(inside) = list_in(io, &found.drive, dir, found.way.len() == 1) else { return };
        let lower = begun.to_lowercase();
        let fits: Vec<&DirEntry> = inside.iter().filter(|e| e.name.to_lowercase().starts_with(&lower)).collect();
        if fits.is_empty() {
            return;
        }
        // As far as they all agree.
        let first: Vec<char> = fits[0].name.chars().collect();
        let mut same = first.len();
        for e in &fits[1..] {
            let other: Vec<char> = e.name.chars().collect();
            same = same.min(first.iter().zip(other.iter()).take_while(|(a, b)| a.to_lowercase().eq(b.to_lowercase())).count());
        }
        let mut name: String = first[..same].iter().collect();
        if fits.len() == 1 && fits[0].is_dir {
            name.push('/');
        }
        if fits.len() > 1 && same <= begun.chars().count() {
            // Nothing more to add: show what there is to choose from.
            let names: Vec<String> = fits.iter().take(40).map(|e| if e.is_dir { format!("{}/", e.name) } else { e.name.clone() }).collect();
            self.say(&names.join("   "), DIM);
            return;
        }
        let keep = typed.chars().count() - begun.chars().count();
        let after: Vec<char> = self.input[self.cur..].to_vec();
        self.input.truncate(keep);
        self.input.extend(name.chars());
        self.cur = self.input.len();
        self.input.extend(after);
    }

    pub fn on_key(&mut self, sc: u8, io: &mut Io) -> Option<bool> {
        let key = self.keys.feed(sc)?;
        let rows = self.view.get().0.max(2);
        // While something's going on only stopping it and looking back are listened to;
        // unless it's a program asking something, when what's typed is its answer.
        if self.asking.is_some() {
            match key {
                Key::Enter => {
                    let answer: String = self.input.iter().collect();
                    let shown = format!("{}{}", self.asking.take().unwrap_or_default(), answer);
                    self.say(&shown, INK);
                    self.input.clear();
                    self.cur = 0;
                    self.scroll = 0;
                    if let Some(Job::Run(runner, _)) = &mut self.job {
                        runner.answer(&answer);
                    }
                    theos_app::frame_in(1);
                    return Some(true);
                }
                Key::Esc | Key::Ctrl('c') => {
                    self.input.clear();
                    self.cur = 0;
                    self.stop(io);
                    return Some(true);
                }
                Key::Up | Key::Down | Key::Tab | Key::Ctrl('l') => return Some(false),
                // (Anything else is typing, as at the prompt.)
                _ => {}
            }
        } else if self.job.is_some() {
            match key {
                Key::Esc | Key::Ctrl('c') => self.stop(io),
                Key::PageUp => self.scroll += rows - 1,
                Key::PageDown => self.scroll = self.scroll.saturating_sub(rows - 1),
                _ => return Some(false),
            }
            return Some(true);
        }
        match key {
            Key::Char(c) => {
                self.input.insert(self.cur, c);
                self.cur += 1;
                self.scroll = 0;
            }
            Key::Enter => {
                let line: String = self.input.iter().collect();
                let shown = format!("{}{}", self.prompt(), line);
                self.say(&shown, GOOD);
                self.input.clear();
                self.cur = 0;
                self.back = None;
                if !line.trim().is_empty() && self.history.last().map(String::as_str) != Some(line.as_str()) {
                    self.history.push(line.clone());
                    if self.history.len() > 200 {
                        self.history.remove(0);
                    }
                }
                self.run_line(&line, io);
                if self.job.is_some() {
                    theos_app::frame_in(1);
                }
            }
            Key::Backspace => {
                if self.cur > 0 {
                    self.cur -= 1;
                    self.input.remove(self.cur);
                }
            }
            Key::Delete => {
                if self.cur < self.input.len() {
                    self.input.remove(self.cur);
                }
            }
            Key::Left if self.keys.ctrl => {
                while self.cur > 0 && self.input[self.cur - 1] == ' ' {
                    self.cur -= 1;
                }
                while self.cur > 0 && self.input[self.cur - 1] != ' ' {
                    self.cur -= 1;
                }
            }
            Key::Right if self.keys.ctrl => {
                while self.cur < self.input.len() && self.input[self.cur] != ' ' {
                    self.cur += 1;
                }
                while self.cur < self.input.len() && self.input[self.cur] == ' ' {
                    self.cur += 1;
                }
            }
            Key::Left => self.cur = self.cur.saturating_sub(1),
            Key::Right => self.cur = (self.cur + 1).min(self.input.len()),
            Key::Home => self.cur = 0,
            Key::End => self.cur = self.input.len(),
            Key::Up => {
                if self.history.is_empty() {
                    return Some(false);
                }
                let (at, draft) = match self.back.take() {
                    Some((at, draft)) => (at.saturating_sub(1), draft),
                    None => (self.history.len() - 1, self.input.iter().collect()),
                };
                self.input = self.history[at].chars().collect();
                self.cur = self.input.len();
                self.back = Some((at, draft));
            }
            Key::Down => {
                let Some((at, draft)) = self.back.clone() else { return Some(false) };
                if at + 1 >= self.history.len() {
                    self.input = draft.chars().collect();
                    self.back = None;
                } else {
                    self.input = self.history[at + 1].chars().collect();
                    self.back = Some((at + 1, draft));
                }
                self.cur = self.input.len();
            }
            Key::Tab => self.complete(io),
            Key::PageUp => self.scroll += rows - 1,
            Key::PageDown => self.scroll = self.scroll.saturating_sub(rows - 1),
            Key::Esc | Key::Ctrl('c') => {
                self.input.clear();
                self.cur = 0;
                self.back = None;
            }
            Key::Ctrl('l') => {
                self.lines.clear();
                self.scroll = 0;
            }
            Key::Ctrl('v') => {
                let text = keys::paste();
                for c in text.chars().take_while(|c| *c != '\n' && *c != '\r').take(2000) {
                    self.input.insert(self.cur, if c == '\t' { ' ' } else { c });
                    self.cur += 1;
                }
            }
            Key::Ctrl('=') | Key::Ctrl('+') => self.px = if self.px == 16 { 20 } else { 32 },
            Key::Ctrl('-') => self.px = if self.px == 32 { 20 } else { 16 },
            _ => return None,
        }
        Some(true)
    }

    pub fn on_wheel(&mut self, delta: i8) -> bool {
        if delta < 0 {
            self.scroll += 3;
        } else {
            self.scroll = self.scroll.saturating_sub(3);
        }
        true
    }

    // ---- the picture ----------------------------------------------------------------------

    pub fn draw(&self, c: &mut Canvas, r: Rect) {
        c.fill_rect(r.x, r.y, r.w, r.h, BG);
        let cw = mono_width(self.px);
        let lh = self.px as i32 + 5;
        let cols = ((r.w - 2 * PAD) / cw).max(10) as usize;
        let rows = ((r.h - 2 * PAD) / lh).max(1) as usize;
        self.view.set((rows, cols));
        // Everything as rows of the window's width, the newest last: what's been said, then
        // the line being typed (or, while something's going on, a word about that).
        struct Row {
            chars: Vec<char>,
            colour: u32,
            /// How many of its first letters are the prompt.
            prompt: usize,
            cursor: Option<usize>,
        }
        let prompt = self.prompt();
        let typing = self.job.is_none() || self.asking.is_some();
        let last: Vec<char> = match &self.job {
            None => prompt.chars().chain(self.input.iter().copied()).collect(),
            Some(Job::Run(..)) => "running (Esc stops it)".chars().collect(),
            Some(Job::Copy { .. }) => "copying (Esc stops it)".chars().collect(),
            Some(Job::Find { .. }) => "looking (Esc stops it)".chars().collect(),
            Some(Job::Test { .. }) => "testing (Esc stops it)".chars().collect(),
            Some(Job::Fetch(_)) => "fetching (Esc stops it)".chars().collect(),
            Some(Job::History(..)) => "a moment".chars().collect(),
            Some(Job::Build(b, _)) => if b.check { "checking (Esc stops it)" } else { "building (Esc stops it)" }.chars().collect(),
        };
        let cursor = prompt.chars().count() + self.cur;
        // Gathered from the newest back until the window is full, after the rows scrolled past.
        let scrolled = self.scroll.min(self.rows_in_all(cols).saturating_sub(rows));
        let mut skip = scrolled;
        let mut shown: Vec<Row> = Vec::new();
        for k in (0..(last.len() + typing as usize).div_ceil(cols).max(1)).rev() {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            if shown.len() >= rows {
                break;
            }
            let from = k * cols;
            shown.push(Row {
                chars: last.iter().skip(from).take(cols).copied().collect(),
                colour: if typing { INK } else { DIM },
                prompt: if typing && k == 0 { prompt.chars().count() } else { 0 },
                cursor: (typing && cursor >= from && cursor < from + cols).then(|| cursor - from),
            });
        }
        'lines: for (text, colour) in self.lines.iter().rev() {
            let chars: Vec<char> = text.chars().collect();
            for k in (0..chars.len().div_ceil(cols).max(1)).rev() {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                if shown.len() >= rows {
                    break 'lines;
                }
                shown.push(Row { chars: chars.iter().skip(k * cols).take(cols).copied().collect(), colour: *colour, prompt: 0, cursor: None });
            }
        }
        c.set_clip(r);
        let mut y = r.y + PAD;
        for row in shown.iter().rev() {
            for (i, ch) in row.chars.iter().enumerate() {
                if *ch != ' ' {
                    c.mono_char(r.x + PAD + i as i32 * cw, y, *ch, self.px, if i < row.prompt { GOOD } else { row.colour });
                }
            }
            if let Some(at) = row.cursor {
                c.fill_rect(r.x + PAD + at as i32 * cw, y + self.px as i32 + 1, cw, 2, INK);
            }
            y += lh;
        }
        if scrolled > 0 {
            let note = format!(" {} rows back (Page Down) ", scrolled);
            let w = note.chars().count() as i32 * mono_width(16);
            c.fill_rect(r.x + r.w - w - PAD, r.y + 6, w, 22, rgb(52, 58, 70));
            for (i, ch) in note.chars().enumerate() {
                if ch != ' ' {
                    c.mono_char(r.x + r.w - w - PAD + i as i32 * mono_width(16), r.y + 9, ch, 16, INK);
                }
            }
        }
        c.reset_clip();
    }

    /// How many rows everything takes at this width.
    fn rows_in_all(&self, cols: usize) -> usize {
        let typing = if self.job.is_some() && self.asking.is_none() { 1 } else { (self.prompt().chars().count() + self.input.len() + 1).div_ceil(cols).max(1) };
        typing + self.lines.iter().map(|(t, _)| t.chars().count().div_ceil(cols).max(1)).sum::<usize>()
    }
}

/// A file or folder as `list` shows it: its name, its size, when it was last changed.
fn entry_line(e: &DirEntry) -> String {
    let name = if e.is_dir { format!("{}/", e.name) } else { e.name.clone() };
    let size = if e.is_dir { String::new() } else { crate::disk::human(e.size) };
    let when = if e.mtime == 0 { String::new() } else { crate::settings::when_text(e.mtime) };
    if name.chars().count() > 38 {
        format!("  {}  {}  {}", name, size, when)
    } else {
        format!("  {:<38} {:>10}  {}", name, size, when)
    }
}
