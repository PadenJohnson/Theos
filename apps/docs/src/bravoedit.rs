//! Bravo: where Bravo programs are written, checked and run (`docs/language.md`).
//!
//! The Text Editor's own editing (`textedit.rs`) with what a program wants round it: its
//! words coloured by what they are, a mark beside each line the checker has something to say
//! about (found a moment after the typing stops), Run, Check and Tidy, and under the program
//! what it shows as it runs, or what's wrong with it.
//!
//! A program can be gone through a line at a time as well (Step; `src/bravo/step.rs`): it
//! stops before each line, the line is marked in the text, and beside what the program has
//! shown is what its names hold there and how it got there (`bravoseen.rs`). A press in the
//! margin beside a line marks it as one to stop at, and Run then runs as far as the first
//! such line the program comes to.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::bravo::step::Go;
use crate::docshell::{DocEditor, EdAction, Kind, DIM, INK};
use crate::gfx::{rgb, Canvas, Rect, Size};
use crate::print::Paper;
use crate::stage::{Stage, BAD, GOOD};
use crate::textedit::{Btn, TextEd};

const ACCENT: u32 = rgb(36, 112, 196);
const PANE_BG: u32 = rgb(248, 249, 251);

/// What a new program starts as.
pub const STARTER: &str = "-- A Bravo program. Run runs it (so does F5); Check says what's wrong with it, if anything.\n\nfunction main()\n    show \"Hello from Theos!\"\nend\n";

fn icon(c: &mut Canvas, x: i32, y: i32) {
    c.round_rect(x, y, 26, 28, 4, ACCENT);
    // (A B, drawn: the icon's own letter.)
    c.text_centered(x + 13, y + 5, "B", Size::Small, true, rgb(255, 255, 255));
}

pub static KIND: Kind = Kind {
    app: "Bravo",
    list_title: "Bravo programs",
    new_label: "New program",
    exts: crate::docapps::BRAVO,
    save_ext: "bravo",
    keeps: crate::docapps::BRAVO,
    accent: ACCENT,
    empty: ["No programs yet.", "Start one with New program: it opens with a few lines to try."],
    extra: &[],
    icon,
};

const BUTTONS: [(Btn, &str); 15] = [
    (Btn::Back, "< Files"),
    (Btn::Save, "Save"),
    (Btn::SaveAs, "Save as"),
    (Btn::Run, "Run"),
    (Btn::Step, "Step"),
    (Btn::Check, "Check"),
    (Btn::Tidy, "Tidy"),
    (Btn::Menu, "Menu"),
    (Btn::Undo, "Undo"),
    (Btn::Redo, "Redo"),
    (Btn::Find, "Find"),
    (Btn::Print, "Print"),
    (Btn::Smaller, "A-"),
    (Btn::Bigger, "A+"),
    (Btn::Help, "Help"),
];

/// The same while a program runs: Stop where Run was.
const BUTTONS_RUNNING: [(Btn, &str); 15] = [
    (Btn::Back, "< Files"),
    (Btn::Save, "Save"),
    (Btn::SaveAs, "Save as"),
    (Btn::Stop, "Stop"),
    (Btn::Step, "Step"),
    (Btn::Check, "Check"),
    (Btn::Tidy, "Tidy"),
    (Btn::Menu, "Menu"),
    (Btn::Undo, "Undo"),
    (Btn::Redo, "Redo"),
    (Btn::Find, "Find"),
    (Btn::Print, "Print"),
    (Btn::Smaller, "A-"),
    (Btn::Bigger, "A+"),
    (Btn::Help, "Help"),
];

/// And while one runs that's gone through a line at a time: how it goes on from where
/// it's stopped.
const BUTTONS_STEPPING: [(Btn, &str); 9] = [
    (Btn::Back, "< Files"),
    (Btn::Save, "Save"),
    (Btn::SaveAs, "Save as"),
    (Btn::Stop, "Stop"),
    (Btn::Step, "Step"),
    (Btn::StepIn, "Step in"),
    (Btn::StepOut, "Step out"),
    (Btn::GoOn, "Go on"),
    (Btn::Help, "Help"),
];

/// How far from where it was a marked line is looked for, after lines were put in or taken
/// out above it.
const STOP_LOOK: usize = 400;

const KEYWORD: u32 = rgb(24, 88, 196);
const TYPE: u32 = rgb(0, 118, 122);
const TEXT: u32 = rgb(168, 62, 22);
const NUMBER: u32 = rgb(124, 58, 160);
const COMMENT: u32 = rgb(44, 128, 64);

/// Words that mean something only in their own places, coloured as Bravo's own all the same.
const PLACED: [&str; 7] = ["from", "to", "step", "times", "list", "table", "can"];
const BUILT_IN_TYPES: [&str; 4] = ["whole", "number", "text", "truth"];

/// A line's letters, each given its colour by what it's part of.
fn paint(line: &[char], out: &mut Vec<u32>) {
    out.clear();
    out.resize(line.len(), INK);
    let mut i = 0;
    while i < line.len() {
        let c = line[i];
        if c == '-' && line.get(i + 1) == Some(&'-') {
            out[i..].fill(COMMENT);
            return;
        }
        if c == '"' {
            // A text, to its closing quote; what's in `{...}` is program again.
            let start = i;
            i += 1;
            let mut depth = 0;
            while i < line.len() {
                match line[i] {
                    '\\' if depth == 0 => i += 1,
                    '{' => depth += 1,
                    '}' if depth > 0 => depth -= 1,
                    '"' if depth == 0 => break,
                    _ => {}
                }
                if depth == 0 || line.get(i) == Some(&'{') {
                    if let Some(slot) = out.get_mut(i) {
                        *slot = TEXT;
                    }
                }
                i += 1;
            }
            out[start] = TEXT;
            if let Some(slot) = out.get_mut(i) {
                *slot = TEXT;
            }
            i += 1;
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            while i < line.len() && (line[i].is_alphanumeric() || line[i] == '_' || (line[i] == '.' && line.get(i + 1).is_some_and(|d| d.is_ascii_digit()))) {
                i += 1;
            }
            out[start..i].fill(NUMBER);
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < line.len() && (line[i].is_alphanumeric() || line[i] == '_') {
                i += 1;
            }
            let word: String = line[start..i].iter().collect();
            // (`together` is Bravo's own only alone on its line.)
            let alone = word == "together" && line[..start].iter().all(|c| *c == ' ') && line[i..].iter().all(|c| *c == ' ');
            let colour = if crate::bravo::lex::is_keyword(&word) || PLACED.contains(&word.as_str()) || alone {
                KEYWORD
            } else if c.is_uppercase() || BUILT_IN_TYPES.contains(&word.as_str()) {
                TYPE
            } else {
                INK
            };
            out[start..i].fill(colour);
            continue;
        }
        i += 1;
    }
}

/// Does this line open a block (so the next starts further in)?
fn opens(line: &[char]) -> bool {
    let text: String = line.iter().collect();
    let text = match text.find("--") {
        Some(at) if !text[..at].contains('"') => &text[..at],
        _ => text.as_str(),
    };
    let text = text.trim();
    let first = text.split(' ').next().unwrap_or("");
    matches!(first, "function" | "record" | "choice" | "while" | "repeat" | "for" | "when" | "is" | "else") || text.ends_with(" then") || text.ends_with(" else") || text == "together"
}

/// Is this line a block's closing word and nothing else?
fn closes(line: &[char]) -> bool {
    let text: String = line.iter().collect();
    matches!(text.trim(), "end" | "else")
}

pub struct BravoEd {
    ed: TextEd,
    /// What the program is called (its file's name; nothing until it's been saved).
    name: String,
    /// What's under the program, when something is: its title, and in the stage either
    /// the program last run (what it showed, what it drew) or what's wrong with it.
    pane: Option<String>,
    stage: Stage,
    /// The text's stamp when it was last checked, and when to check next (after a pause in
    /// the typing).
    checked: u64,
    check_at: Option<u64>,
    /// Bravo's guide, when it's what the pane shows (Help, F1).
    guide: Option<crate::bravoguide::Guide>,
    /// The folder the program's file is in (where its other files are looked for), once
    /// it's been looked for: none for a program that hasn't been saved.
    folder: Option<Option<crate::fs::DirEntry>>,
    /// The program that's running is gone through a line at a time (it was made for
    /// that); and what's to be seen of it where it's stopped.
    stepping: bool,
    seen: crate::bravoseen::Seen,
    /// The lines marked to stop at (counted from 0), each with the words on it when it
    /// was marked (a mark stays with its line when lines are put in above it); the text's
    /// stamp and how many lines it had when they were last put right.
    stops: Vec<(usize, String)>,
    stops_at: (u64, usize),
    /// The lines the program can stop at (counted from 1), as it last was when nothing
    /// was wrong with it.
    can_stop: Vec<u32>,
    /// The text's stamp when the program that's running was started.
    ran: u64,
    /// Where this was last drawn.
    last: core::cell::Cell<Rect>,
}

pub fn new_doc() -> BravoEd {
    make(crate::textedit::load("program.bravo", STARTER.as_bytes()).unwrap_or_else(|_| crate::textedit::new_doc()), "")
}

pub fn load(name: &str, b: &[u8]) -> Result<BravoEd, String> {
    if b.len() > 2 * 1024 * 1024 {
        return Err(String::from("it's too big to be a Bravo program (over 2 MB)"));
    }
    Ok(make(crate::textedit::load(name, b)?, name))
}

fn make(mut ed: TextEd, name: &str) -> BravoEd {
    ed.for_code(&BUTTONS, paint, opens, closes);
    let mut b = BravoEd { ed, name: String::from(name), pane: None, stage: Stage::new(), checked: u64::MAX, check_at: None, guide: None, folder: None, stepping: false, seen: crate::bravoseen::Seen::new(), stops: Vec::new(), stops_at: (0, 0), can_stop: Vec::new(), ran: 0, last: core::cell::Cell::new(Rect::new(0, 0, 0, 0)) };
    b.check_quietly();
    b.ed.in_menu = b.in_menu();
    b
}

/// What's wrong, as it's said: "Line 3: ...", or with its file if that's one the program
/// uses.
fn said(p: &crate::bravo::Problem) -> String {
    match &p.file {
        Some(file) => format!("{}, line {}: {}", file, p.line, p.message),
        None => format!("Line {}: {}", p.line, p.message),
    }
}

impl BravoEd {
    /// The editor's part of the window, and the pane's under it (most of the window when
    /// there's a picture to show).
    fn split(&self, r: Rect) -> (Rect, Option<Rect>) {
        if self.pane.is_none() {
            return (r, None);
        }
        let share = if self.stage.has_picture() || self.stage.has_window() || self.guide.is_some() {
            62
        } else if self.stepping {
            46
        } else {
            36
        };
        let h = (r.h * share / 100).clamp(120, 2000).min(r.h - 150).max(60);
        (Rect::new(r.x, r.y, r.w, r.h - h), Some(Rect::new(r.x, r.y + r.h - h, r.w, h)))
    }

    /// The stage's place in the pane (under the pane's title).
    fn inside(pr: Rect) -> Rect {
        Rect::new(pr.x + 14, pr.y + 32, pr.w - 28, pr.h - 38)
    }

    /// The pane's inside shared out: the stage's place, and, while the program is stopped
    /// at a line, the place at its right for what's to be seen of it there.
    fn places(&self, pr: Rect) -> (Rect, Option<Rect>) {
        let r = Self::inside(pr);
        if !self.stage.halted() {
            return (r, None);
        }
        let wide = (r.w * 42 / 100).clamp(240, 480).min(r.w - 120).max(60);
        (Rect::new(r.x, r.y, r.w - wide - 12, r.h), Some(Rect::new(r.x + r.w - wide, r.y - 4, wide, r.h + 8)))
    }

    /// The pane opened anew under this title, with nothing in it yet.
    fn say(&mut self, title: &str) {
        self.stage.forget();
        self.guide = None;
        self.pane = Some(String::from(title));
    }

    /// The program checked and made ready to run. A program that uses other files
    /// (`use "shapes"`) has them looked for in its own folder; one that hasn't been saved,
    /// anywhere in Theos storage by name.
    /// (`stepping`: made to be gone through a line at a time.)
    fn compiled(&mut self, stepping: bool) -> Result<crate::bravo::code::Code, Vec<crate::bravo::Problem>> {
        self.made(stepping, false)
    }

    /// The same, `to_run`: to be run as it is (not stepped through), so with machine code,
    /// and taken as it was if it was run before unchanged (`bravorun::made_ready`).
    fn made(&mut self, stepping: bool, to_run: bool) -> Result<crate::bravo::code::Code, Vec<crate::bravo::Problem>> {
        let source = self.ed.text();
        if to_run && !stepping {
            let beside = self.beside(&source);
            return crate::bravorun::made_ready(&source, &self.name, &beside, false);
        }
        if !source.contains("use \"") {
            return crate::bravo::compile_for(&source, "", &mut |_| Err(String::from("there's nowhere here to look for a program's other files")), stepping);
        }
        let beside = self.beside(&source);
        crate::bravorun::compile_for(&source, &self.name, &beside, stepping)
    }

    /// Where the program's other files are looked for.
    fn beside(&mut self, source: &str) -> crate::bravorun::Beside {
        if !source.contains("use \"") {
            return crate::bravorun::Beside::Nowhere("there's nowhere here to look for a program's other files");
        }
        if self.folder.is_none() {
            let found = if self.name.is_empty() {
                None
            } else {
                let lower = self.name.to_lowercase();
                let (mut storage, mut usb) = (crate::library::Storage::new(), crate::usb::Usb::new());
                storage.all_files(&mut usb, &|n| n.to_lowercase() == lower).into_iter().next().map(|(dir, _)| dir)
            };
            self.folder = Some(found);
        }
        match self.folder.clone().flatten() {
            Some(dir) => crate::bravorun::Beside::Folder(dir),
            None => crate::bravorun::Beside::Anywhere,
        }
    }

    /// Bravo's guide in the pane; with a word, at what it says about the word.
    fn help(&mut self, r: Rect) -> EdAction {
        let word = if core::mem::take(&mut self.ed.by_key) { self.ed.word_at_caret() } else { String::new() };
        // (Asked for again with nothing to look up: put away.)
        if self.guide.is_some() && word.is_empty() && !self.stage.live() {
            self.guide = None;
            self.pane = None;
            return EdAction::Redraw;
        }
        if self.stage.live() {
            return EdAction::Toast(String::from("The guide opens once the program has stopped (Esc stops it)"));
        }
        self.stage.forget();
        self.ed.set_buttons(&BUTTONS);
        self.pane = Some(String::from("Bravo's guide"));
        if self.guide.is_none() {
            self.guide = Some(crate::bravoguide::Guide::new());
        }
        if !word.is_empty() {
            let (_, under) = self.split(r);
            if let (Some(pr), Some(guide)) = (under, &mut self.guide) {
                if !guide.look_up(&word, Self::inside(pr)) {
                    return EdAction::Toast(format!("The guide has nothing of its own about `{}`", word));
                }
            }
        }
        EdAction::Redraw
    }

    /// The checker's marks beside the lines, without a word (after a pause in the typing).
    fn check_quietly(&mut self) {
        self.checked = self.ed.stamp();
        self.check_at = None;
        match self.compiled(true) {
            Ok(code) => {
                self.ed.marks.clear();
                self.ed.note = None;
                // (And the lines of its own it can be stopped at.)
                self.can_stop = crate::bravo::step::lines(&code).into_iter().filter(|l| crate::bravo::file_of(*l) == 0).collect();
            }
            Err(problems) => {
                // (Marks beside the program's own lines; what's wrong in a file it uses is
                // said with the file's name.)
                self.ed.marks = problems.iter().filter(|p| p.file.is_none()).map(|p| (p.line.saturating_sub(1) as usize, BAD)).collect();
                self.ed.note = problems.first().map(|p| said(p));
            }
        }
    }

    /// Check, and say what was found.
    fn check(&mut self, r: Rect) -> EdAction {
        // (Its other files read afresh: they may have been changed since.)
        self.folder = None;
        self.check_quietly();
        match self.compiled(false) {
            Ok(_) => {
                self.pane = None;
                self.guide = None;
                EdAction::Toast(String::from("Nothing wrong with it"))
            }
            Err(problems) => {
                self.forget();
                let first = problems.iter().find(|p| p.file.is_none()).map(|p| p.line);
                self.say(if problems.len() == 1 { "1 thing to put right" } else { "Things to put right" });
                for p in &problems {
                    self.stage.line(said(p), BAD, p.file.is_none().then_some(p.line));
                }
                if problems.len() >= 25 {
                    self.stage.line(String::from("(and perhaps more: these are the first)"), DIM, None);
                }
                if let Some(line) = first {
                    let (top, _) = self.split(r);
                    self.ed.go_to(line.saturating_sub(1) as usize, top);
                }
                EdAction::Redraw
            }
        }
    }

    /// The program last run, stopped if it's running, and put away with its picture.
    fn forget(&mut self) {
        self.stage.forget();
        self.ed.set_buttons(&BUTTONS);
        self.stepping = false;
        self.ed.here = None;
    }

    /// The program started. `first`: gone through a line at a time, stopped at its first
    /// line. Without that it runs as far as the first marked line it comes to, if any
    /// line is marked; and if none is, it simply runs (as fast as it can: such a program
    /// can't be stopped at a line afterwards).
    fn start(&mut self, r: Rect, first: Option<Go>) -> EdAction {
        self.folder = None;
        self.keep_stops();
        let stepping = first.is_some() || !self.stops.is_empty();
        match self.made(stepping, true) {
            Err(_) => self.check(r),
            Ok(code) => {
                self.forget();
                self.check_quietly();
                self.say("What it shows");
                if stepping {
                    // (A mark beside a line where nothing's done holds at the next line
                    // where something is.)
                    self.can_stop = crate::bravo::step::lines(&code).into_iter().filter(|l| crate::bravo::file_of(*l) == 0).collect();
                    self.settle_stops();
                }
                self.stage.start(code, &self.name);
                if stepping {
                    self.stage.step(first.unwrap_or(Go::On), &self.marked());
                }
                self.stepping = stepping;
                self.ran = self.ed.stamp();
                self.seen.reset();
                self.ed.set_buttons(if stepping { &BUTTONS_STEPPING } else { &BUTTONS_RUNNING });
                EdAction::Redraw
            }
        }
    }

    // ---- a line at a time ---------------------------------------------------------------------

    /// The marked lines as the program knows them (counted from 1).
    fn marked(&self) -> Vec<u32> {
        self.stops.iter().map(|s| s.0 as u32 + 1).collect()
    }

    /// The editor's margin shows the marks as they are now.
    fn show_stops(&mut self) {
        self.ed.stops = self.stops.iter().map(|s| s.0).collect();
        self.stops_at = (self.ed.stamp(), self.ed.line_count());
    }

    /// The marks after the text has changed: where lines were put in or taken out, each
    /// mark goes with its line's words (looked for near where it was); a line changed
    /// where it stands keeps its mark.
    fn keep_stops(&mut self) {
        if self.ed.stamp() == self.stops_at.0 {
            return;
        }
        let count = self.ed.line_count();
        let words = |l: usize| self.ed.line_text(l).map(|t| String::from(t.trim()));
        let moved = count != self.stops_at.1;
        let mut kept: Vec<(usize, String)> = Vec::new();
        for (l, was) in &self.stops {
            let found = if moved { (0..=STOP_LOOK).flat_map(|d| [l.checked_sub(d), l.checked_add(d)]).flatten().find(|k| words(*k).as_deref() == Some(was.as_str())) } else { None };
            let at = found.or((*l < count).then_some(*l));
            if let Some(k) = at.filter(|k| !kept.iter().any(|s| s.0 == *k)) {
                kept.push((k, words(k).unwrap_or_default()));
            }
        }
        self.stops = kept;
        self.show_stops();
    }

    /// Each mark put where it holds: on its line if the program can stop there, else on
    /// the next line where it can (none after it: the mark is let go).
    fn settle_stops(&mut self) {
        let mut kept: Vec<(usize, String)> = Vec::new();
        for (l, _) in &self.stops {
            if let Some(at) = crate::bravo::step::holds_at(&self.can_stop, *l as u32 + 1) {
                let k = at as usize - 1;
                if !kept.iter().any(|s| s.0 == k) {
                    kept.push((k, self.ed.line_text(k).map(|t| String::from(t.trim())).unwrap_or_default()));
                }
            }
        }
        self.stops = kept;
        self.show_stops();
    }

    /// The mark beside a line (the one whose margin was pressed, or the caret's): put
    /// there, or taken away.
    fn mark(&mut self) -> EdAction {
        self.keep_stops();
        let mut l = self.ed.asked_line;
        // (Where the program can stop is known as long as the text is as it was when it
        // was last checked and found right.)
        let known = self.ed.stamp() == self.checked && !self.can_stop.is_empty() && self.ed.marks.is_empty();
        let mut said = None;
        if !self.stops.iter().any(|s| s.0 == l) && known {
            match crate::bravo::step::holds_at(&self.can_stop, l as u32 + 1) {
                Some(at) if at as usize - 1 != l => {
                    l = at as usize - 1;
                    said = Some(format!("Nothing's done on that line: the mark is at line {}, the next one where something is", l + 1));
                }
                Some(_) => {}
                None => return EdAction::Toast(String::from("Nothing's done on that line or after it: there's nothing there to stop at")),
            }
        }
        match self.stops.iter().position(|s| s.0 == l) {
            Some(k) if said.is_none() => {
                self.stops.remove(k);
            }
            Some(_) => {}
            None => self.stops.push((l, self.ed.line_text(l).map(|t| String::from(t.trim())).unwrap_or_default())),
        }
        self.show_stops();
        if self.stepping && self.stage.live() {
            self.stage.set_marks(&self.marked());
        }
        match said {
            Some(words) => EdAction::Toast(words),
            None => EdAction::Redraw,
        }
    }

    /// Step, Step in, Step out or Go on. With no program running, the first three start
    /// it, stopped at its first line.
    fn step(&mut self, how: Go, r: Rect) -> EdAction {
        if !self.stage.live() {
            return if how == Go::On { self.start(r, None) } else { self.start(r, Some(Go::Into)) };
        }
        if !self.stepping {
            return EdAction::Toast(String::from("It's running at full speed: stop it (Esc), then Step runs it a line at a time"));
        }
        if self.stage.halted() {
            self.stage.go(how);
        } else if how != Go::On {
            // (Going: it stops at the next line it comes to.)
            self.stage.go(Go::Into);
        }
        EdAction::Redraw
    }

    /// The program has just stopped at a line: the line is marked in the text and brought
    /// into view, if it's one of the program's own.
    fn stopped_here(&mut self) {
        self.seen.reset();
        let own = self.stage.with_halt(|h| h.file.is_none().then_some(h.line as usize)).flatten();
        self.ed.here = own.map(|l| l.saturating_sub(1));
        if let Some(l) = self.ed.here {
            let (top, _) = self.split(self.last.get());
            self.ed.go_to(l, top);
        }
    }

    fn stop(&mut self) -> EdAction {
        self.stage.stop();
        EdAction::Redraw
    }

    fn tidy(&mut self, r: Rect) -> EdAction {
        match crate::bravo::format(&self.ed.text()) {
            Ok(tidy) => {
                if tidy.trim_end() == self.ed.text().replace('\r', "").trim_end() {
                    return EdAction::Toast(String::from("It's in the standard form already"));
                }
                self.ed.set_text(&tidy);
                self.check_quietly();
                EdAction::Redraw
            }
            // (It can't be read as it stands: say why.)
            Err(_) => self.check(r),
        }
    }

    /// Whether the program is one of those in the Applications menu.
    fn in_menu(&self) -> bool {
        !self.name.is_empty() && crate::player::menu_programs().iter().any(|n| n.eq_ignore_ascii_case(&self.name))
    }

    /// The program put into the Applications menu (under My programs), where a click runs
    /// it in a window of its own; or taken out again. The menu knows a program by its
    /// file's name, and runs it as it was last saved.
    fn menu(&mut self) -> EdAction {
        use crate::player::{menu_programs, shown_name, MENU_FILE};
        if self.name.is_empty() {
            return EdAction::Toast(String::from("Save the program first: the menu knows a program by its name"));
        }
        let mut list = menu_programs();
        let had = list.iter().position(|n| n.eq_ignore_ascii_case(&self.name));
        match had {
            Some(k) => {
                list.remove(k);
            }
            None if list.len() >= 100 => return EdAction::Toast(String::from("The menu has a hundred programs already: take one out first")),
            None => list.push(self.name.clone()),
        }
        let mut text = list.join("\n");
        text.push('\n');
        if !theos_app::write_own(MENU_FILE, text.as_bytes()) {
            return EdAction::Toast(String::from("The menu couldn't be changed (it's kept in Theos storage)"));
        }
        self.ed.in_menu = had.is_none();
        let name = shown_name(&self.name);
        EdAction::Toast(if had.is_none() { format!("{} is in the Applications menu now, under My programs", name) } else { format!("{} is out of the Applications menu", name) })
    }

    /// What a button of this editor's own, or its key, asked for.
    fn asked(&mut self, r: Rect) -> Option<EdAction> {
        Some(match self.ed.asked.take()? {
            // (F5 with the program stopped at a line: on to the next mark.)
            Btn::Run if self.stepping && self.stage.live() => self.step(Go::On, r),
            Btn::Run => self.start(r, None),
            Btn::Step => self.step(Go::Over, r),
            Btn::StepIn => self.step(Go::Into, r),
            Btn::StepOut => self.step(Go::Out, r),
            Btn::GoOn => self.step(Go::On, r),
            Btn::Mark => self.mark(),
            // (Esc too: with nothing running it closes the program, as it does any document.)
            Btn::Stop if !self.stage.live() => EdAction::Close,
            Btn::Stop => self.stop(),
            Btn::Check => self.check(r),
            Btn::Tidy => self.tidy(r),
            Btn::Menu => self.menu(),
            Btn::Help => self.help(r),
            _ => EdAction::Redraw,
        })
    }

    /// After anything that may have changed the text: a check is due once the typing pauses.
    fn typed(&mut self) {
        self.keep_stops();
        if self.ed.stamp() != self.checked {
            if self.check_at.is_none() {
                theos_app::frame_in(30);
            }
            self.check_at = Some(theos_app::cpu::now_us() + 500_000);
        }
    }
}

impl DocEditor for BravoEd {
    fn draw(&self, c: &mut Canvas, r: Rect) {
        self.last.set(r);
        let (top, under) = self.split(r);
        self.ed.draw(c, top);
        let (Some(pr), Some(title)) = (under, &self.pane) else { return };
        c.set_clip(pr);
        c.fill_rect(pr.x, pr.y, pr.w, pr.h, PANE_BG);
        c.fill_rect(pr.x, pr.y, pr.w, 1, rgb(206, 211, 220));
        let live = self.stage.live();
        // (Stopped at a line: where, and the keys that take it on.)
        let halted = self.stage.with_halt(|h| {
            let said = if self.ed.stamp() != self.ran { "The text has changed since it started: the lines are as they were then." } else { "F10: Step. F11: Step in. Shift+F11: Step out. F5: Go on." };
            format!("Stopped at {}, in {}.   {}", crate::bravorun::place(&h.file, h.line), h.calls.first().map_or("the program", |c| c.name.as_str()), said)
        });
        let title = match (live, self.stage.asking(), self.stage.has_picture()) {
            _ if self.stage.halted() && halted.is_some() => halted.unwrap_or_default(),
            (true, true, _) => String::from("It's asking (type the answer, then Enter; Esc stops it)"),
            (true, false, _) if self.stage.has_window() => String::from("Its window (open: the keys are the app's, Esc closes it)"),
            (false, _, _) if self.stage.has_window() => String::from("Its window, as it was when it closed"),
            (true, false, true) => String::from("What it draws (running: its keys are the program's, Esc stops it)"),
            (true, false, false) if self.stepping => format!("{} (running to the next marked line; Step stops it where it is)", title),
            (true, false, false) => format!("{} (running)", title),
            (false, _, true) => String::from("What it drew"),
            (false, _, false) => title.clone(),
        };
        // (No further than the pane's Close.)
        c.set_clip(Rect::new(pr.x, pr.y, pr.w - 44, 30));
        c.text(pr.x + 14, pr.y + 7, &title, Size::Small, true, if live { GOOD } else { DIM });
        c.set_clip(pr);
        // Close, at the right.
        let x = Rect::new(pr.x + pr.w - 34, pr.y + 4, 24, 24);
        c.round_rect(x.x, x.y, x.w, x.h, 6, rgb(232, 235, 240));
        c.text_centered(x.x + x.w / 2, x.y + 3, "x", Size::Small, true, DIM);
        let (place, beside) = self.places(pr);
        match &self.guide {
            Some(guide) => guide.draw(c, Self::inside(pr)),
            None => self.stage.draw(c, place),
        }
        // (What's to be seen of a program stopped at a line.)
        if let Some(at) = beside {
            self.stage.with_halt(|h| self.seen.draw(c, at, h));
        }
        c.reset_clip();
    }

    fn on_press(&mut self, x: i32, y: i32, r: Rect, now: u64) -> EdAction {
        let (top, under) = self.split(r);
        if let Some(pr) = under.filter(|pr| pr.contains(x, y)) {
            if Rect::new(pr.x + pr.w - 34, pr.y + 4, 24, 24).contains(x, y) {
                self.forget();
                self.pane = None;
                self.guide = None;
                return EdAction::Redraw;
            }
            // The guide: its contents go to their parts, and a program in it is copied.
            if let Some(guide) = &mut self.guide {
                return match guide.on_press(x, y, Self::inside(pr)) {
                    Some(program) => {
                        crate::keys::copy(&program);
                        EdAction::Toast(String::from("That program is copied: Ctrl+V puts it where the caret is"))
                    }
                    None => EdAction::Redraw,
                };
            }
            // A program stopped at a line: a press on one of the functions it's in shows
            // that one's names, and goes to its line.
            let (place, beside) = self.places(pr);
            if let Some(at) = beside.filter(|at| at.contains(x, y)) {
                let seen = &mut self.seen;
                let line = self.stage.with_halt(|h| seen.on_press(x, y, at, h).and_then(|k| h.calls.get(k)).filter(|c| c.file.is_none()).map(|c| c.line)).flatten();
                if let Some(line) = line {
                    self.ed.go_to(line.saturating_sub(1) as usize, top);
                }
                return EdAction::Redraw;
            }
            // A click on a line that's about a line of the program goes there.
            if let Some(line) = self.stage.on_press(x, y, place) {
                self.ed.go_to(line.saturating_sub(1) as usize, top);
                return EdAction::Redraw;
            }
            return EdAction::None;
        }
        let a = self.ed.on_press(x, y, top, now);
        let a = self.asked(r).unwrap_or(a);
        self.typed();
        a
    }

    fn on_right_press(&mut self, x: i32, y: i32, r: Rect) -> EdAction {
        let (top, _) = self.split(r);
        self.ed.on_right_press(x, y, top)
    }

    fn on_drag(&mut self, x: i32, y: i32, r: Rect) -> bool {
        let (top, under) = self.split(r);
        if under.is_some_and(|pr| self.stage.on_drag(x, y, self.places(pr).0)) {
            return false;
        }
        self.ed.on_drag(x, y, top)
    }

    fn on_release(&mut self) -> bool {
        self.stage.on_release();
        self.ed.on_release()
    }

    fn on_hover(&mut self, x: i32, y: i32, r: Rect) -> bool {
        if let (_, Some(pr)) = self.split(r) {
            self.stage.on_hover(x, y, self.places(pr).0);
        }
        false
    }

    fn on_wheel(&mut self, delta: i8, r: Rect) -> bool {
        let (top, _) = self.split(r);
        self.ed.on_wheel(delta, top)
    }

    fn on_wheel_at(&mut self, delta: i8, x: i32, y: i32, r: Rect) -> bool {
        let (top, under) = self.split(r);
        match under.filter(|pr| pr.contains(x, y)) {
            Some(pr) => {
                let beside = self.places(pr).1.filter(|at| at.contains(x, y));
                match (&mut self.guide, beside) {
                    (Some(guide), _) => guide.on_wheel(delta, Self::inside(pr)),
                    (None, Some(at)) => {
                        let seen = &mut self.seen;
                        self.stage.with_halt(|h| seen.on_wheel(delta, at, h));
                    }
                    (None, None) => {
                        // (A canvas of the app's that listens for the wheel hears of it.)
                        let place = self.places(pr).0;
                        if !self.stage.wheel_on_canvas(delta, place) {
                            self.stage.on_wheel(delta);
                        }
                    }
                }
                true
            }
            None => self.ed.on_wheel(delta, top),
        }
    }

    fn on_key(&mut self, sc: u8, r: Rect) -> EdAction {
        // (While a program that draws is running, or one waits for an answer, the keys are
        // its own, and the program's text is left alone.)
        if self.stage.wants_keys() {
            let key = self.ed.note_key(sc);
            // (One that's gone through a line at a time: F10 and F11 stop it at the line
            // it's at, whatever it does with its keys.)
            if self.stepping && matches!(key, Some(crate::keys::Key::F(10 | 11))) {
                return self.step(Go::Into, r);
            }
            return if self.stage.on_key(sc, key) { EdAction::Redraw } else { EdAction::None };
        }
        let (top, _) = self.split(r);
        let a = self.ed.on_key(sc, top);
        let a = self.asked(r).unwrap_or(a);
        self.typed();
        a
    }

    /// Something happened in another window of the app that's running under the text.
    fn on_leaf(&mut self, window: u8, kind: u32, a: i32, b: i32, c: i32) -> bool {
        let key = if kind == theos_app::abi::event::KEY { self.ed.note_key(a as u8) } else { None };
        self.stage.leaf(window, kind, a, b, c, key)
    }

    fn tick(&mut self) -> bool {
        let was = self.stage.live();
        let turn = self.stage.tick();
        let mut redraw = turn.redraw;
        if turn.halted {
            self.stopped_here();
            redraw = true;
        } else if self.ed.here.is_some() && !self.stage.halted() {
            // (It has gone on.)
            self.ed.here = None;
            redraw = true;
        }
        if was && !self.stage.live() {
            self.stepping = false;
            self.ed.here = None;
            // Where it stopped is marked beside its line.
            if let Some(Err(s)) = &turn.ended {
                if s.line > 0 && s.message != "stopped" {
                    self.ed.marks.push((s.line as usize - 1, BAD));
                }
            }
            self.ed.set_buttons(&BUTTONS);
            redraw = true;
        }
        if let Some(at) = self.check_at {
            if theos_app::cpu::now_us() >= at {
                if !self.stage.live() {
                    self.check_quietly();
                    redraw = true;
                } else {
                    self.check_at = None;
                }
            } else {
                theos_app::frame_in(10);
            }
        }
        redraw
    }

    fn dirty(&self) -> bool {
        self.ed.dirty()
    }

    fn mark_saved(&mut self) {
        self.ed.mark_saved()
    }

    fn renamed(&mut self, name: &str) {
        self.name = String::from(name);
        self.folder = None;
        self.ed.in_menu = self.in_menu();
    }

    fn encode(&mut self, ext: &str) -> Result<Vec<u8>, String> {
        self.ed.encode(ext)
    }

    fn print_pages(&mut self, paper: Paper) -> Vec<Canvas> {
        self.ed.print_pages(paper)
    }

    fn scroll_info(&self, r: Rect) -> Option<(Rect, i32, i32)> {
        let (top, _) = self.split(r);
        self.ed.scroll_info(top)
    }

    fn set_scroll(&mut self, v: i32, r: Rect) {
        self.ed.set_scroll(v, r)
    }
}
