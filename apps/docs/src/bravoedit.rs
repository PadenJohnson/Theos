//! Bravo: where Bravo programs are written, checked and run (`docs/language.md`).
//!
//! The Text Editor's own editing (`textedit.rs`) with what a program wants round it: its
//! words coloured by what they are, a mark beside each line the checker has something to say
//! about (found a moment after the typing stops), Run, Check and Tidy, and under the program
//! what it shows as it runs, or what's wrong with it.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::bravorun::Runner;
use crate::docshell::{DocEditor, EdAction, Kind, DIM, INK};
use crate::gfx::{mono_width, rgb, Canvas, Rect, Size};
use crate::print::Paper;
use crate::textedit::{Btn, TextEd};

const ACCENT: u32 = rgb(36, 112, 196);
const BAD: u32 = rgb(196, 48, 40);
const GOOD: u32 = rgb(30, 130, 76);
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

const BUTTONS: [(Btn, &str); 12] = [
    (Btn::Back, "< Files"),
    (Btn::Save, "Save"),
    (Btn::SaveAs, "Save as"),
    (Btn::Run, "Run"),
    (Btn::Check, "Check"),
    (Btn::Tidy, "Tidy"),
    (Btn::Undo, "Undo"),
    (Btn::Redo, "Redo"),
    (Btn::Find, "Find"),
    (Btn::Print, "Print"),
    (Btn::Smaller, "A-"),
    (Btn::Bigger, "A+"),
];

/// The same while a program runs: Stop where Run was.
const BUTTONS_RUNNING: [(Btn, &str); 12] = [
    (Btn::Back, "< Files"),
    (Btn::Save, "Save"),
    (Btn::SaveAs, "Save as"),
    (Btn::Stop, "Stop"),
    (Btn::Check, "Check"),
    (Btn::Tidy, "Tidy"),
    (Btn::Undo, "Undo"),
    (Btn::Redo, "Redo"),
    (Btn::Find, "Find"),
    (Btn::Print, "Print"),
    (Btn::Smaller, "A-"),
    (Btn::Bigger, "A+"),
];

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
            let colour = if crate::bravo::lex::is_keyword(&word) || PLACED.contains(&word.as_str()) {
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
    matches!(first, "function" | "record" | "choice" | "while" | "repeat" | "for" | "when" | "is" | "else") || text.ends_with(" then") || text.ends_with(" else")
}

/// Is this line a block's closing word and nothing else?
fn closes(line: &[char]) -> bool {
    let text: String = line.iter().collect();
    matches!(text.trim(), "end" | "else")
}

/// What's under the program: what it showed, or what's wrong with it.
struct Pane {
    title: String,
    /// Each line, its colour, and the program's line it's about (a click goes there).
    lines: Vec<(String, u32, Option<u32>)>,
    /// Rows scrolled back from the newest.
    back: usize,
}

const PANE_KEPT: usize = 5000;

pub struct BravoEd {
    ed: TextEd,
    pane: Option<Pane>,
    /// The program last run: running still (`live`), or kept for the picture it drew.
    run: Option<Runner>,
    live: bool,
    /// The keys a running program that draws has been told are down: each key's own
    /// number, and the name the program knows it by.
    held: Vec<((bool, u8), String)>,
    /// (The last key's number began with the mark of the keys added to keyboards later:
    /// the arrows among them.)
    extended: bool,
    /// The text's stamp when it was last checked, and when to check next (after a pause in
    /// the typing).
    checked: u64,
    check_at: Option<u64>,
}

pub fn new_doc() -> BravoEd {
    make(crate::textedit::load("program.bravo", STARTER.as_bytes()).unwrap_or_else(|_| crate::textedit::new_doc()))
}

pub fn load(name: &str, b: &[u8]) -> Result<BravoEd, String> {
    if b.len() > 2 * 1024 * 1024 {
        return Err(String::from("it's too big to be a Bravo program (over 2 MB)"));
    }
    Ok(make(crate::textedit::load(name, b)?))
}

fn make(mut ed: TextEd) -> BravoEd {
    ed.for_code(&BUTTONS, paint, opens, closes);
    let mut b = BravoEd { ed, pane: None, run: None, live: false, held: Vec::new(), extended: false, checked: u64::MAX, check_at: None };
    b.check_quietly();
    b
}

/// A picture's dots made to fit a place: whole times bigger where there's the room (so
/// small pictures stay crisp), smaller where there isn't (each dot shown the average of
/// those it stands for).
fn fitted(px: &[u32], w: usize, h: usize, wide: usize, tall: usize) -> (Vec<u32>, usize, usize) {
    if w == 0 || h == 0 || wide == 0 || tall == 0 {
        return (Vec::new(), 0, 0);
    }
    let times = (wide / w).min(tall / h).min(4);
    if times >= 1 {
        let (sw, sh) = (w * times, h * times);
        let mut out = Vec::with_capacity(sw * sh);
        for y in 0..sh {
            let row = &px[(y / times) * w..][..w];
            for x in 0..sw {
                out.push(row[x / times]);
            }
        }
        return (out, sw, sh);
    }
    // Smaller: as much smaller as the tighter of the two ways needs.
    let (sw, sh) = if w * tall > h * wide { (wide, (h * wide / w).max(1)) } else { ((w * tall / h).max(1), tall) };
    let mut out = Vec::with_capacity(sw * sh);
    for y in 0..sh {
        let (y0, y1) = (y * h / sh, ((y + 1) * h / sh).max(y * h / sh + 1).min(h));
        for x in 0..sw {
            let (x0, x1) = (x * w / sw, ((x + 1) * w / sw).max(x * w / sw + 1).min(w));
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for row in y0..y1 {
                for p in &px[row * w + x0..row * w + x1] {
                    r += (p >> 16) & 255;
                    g += (p >> 8) & 255;
                    b += p & 255;
                    n += 1;
                }
            }
            out.push((r / n) << 16 | (g / n) << 8 | (b / n));
        }
    }
    (out, sw, sh)
}

impl BravoEd {
    fn has_picture(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.paper().is_some())
    }

    /// The editor's part of the window, and the pane's under it (most of the window when
    /// there's a picture to show).
    fn split(&self, r: Rect) -> (Rect, Option<Rect>) {
        if self.pane.is_none() {
            return (r, None);
        }
        let share = if self.has_picture() { 62 } else { 36 };
        let h = (r.h * share / 100).clamp(120, 2000).min(r.h - 150).max(60);
        (Rect::new(r.x, r.y, r.w, r.h - h), Some(Rect::new(r.x, r.y + r.h - h, r.w, h)))
    }

    /// Where in the pane the words go, and (if the program draws) where the picture can.
    fn parts(&self, pr: Rect) -> (Rect, Option<Rect>) {
        let inside = Rect::new(pr.x + 14, pr.y + 32, pr.w - 28, pr.h - 38);
        if !self.has_picture() {
            return (inside, None);
        }
        // (No words yet: the picture has the pane to itself.)
        if self.pane.as_ref().is_none_or(|p| p.lines.is_empty()) {
            return (Rect::new(inside.x, inside.y, 0, 0), Some(inside));
        }
        let words = (inside.w * 32 / 100).clamp(220, 420).min(inside.w / 2);
        (Rect::new(inside.x + inside.w - words, inside.y, words, inside.h), Some(Rect::new(inside.x, inside.y, inside.w - words - 12, inside.h)))
    }

    /// Where the picture is shown in its place (centred, fitted), and its own size.
    fn shown(&self, place: Rect) -> Option<(Rect, usize, usize)> {
        let (w, h) = self.run.as_ref()?.paper()?;
        let (wide, tall) = (place.w.max(1) as usize, place.h.max(1) as usize);
        let times = (wide / w).min(tall / h).min(4);
        let (sw, sh) = if times >= 1 {
            (w * times, h * times)
        } else if w * tall > h * wide {
            (wide, (h * wide / w).max(1))
        } else {
            ((w * tall / h).max(1), tall)
        };
        Some((Rect::new(place.x + (place.w - sw as i32) / 2, place.y + (place.h - sh as i32) / 2, sw as i32, sh as i32), w, h))
    }

    /// The pointer at (x, y) of the window, told to a program that draws (in its paper's
    /// own dots). True if the pointer is on the picture.
    fn point(&mut self, x: i32, y: i32, r: Rect, down: Option<bool>) -> bool {
        let (_, under) = self.split(r);
        let Some(pr) = under else { return false };
        let (_, Some(place)) = self.parts(pr) else { return false };
        let Some((at, w, h)) = self.shown(place) else { return false };
        let inside = at.contains(x, y);
        if let Some(run) = &mut self.run {
            let px = ((x - at.x) as f64 + 0.5) * w as f64 / at.w.max(1) as f64;
            let py = ((y - at.y) as f64 + 0.5) * h as f64 / at.h.max(1) as f64;
            run.pointer(px, py, down.unwrap_or(false) && inside);
        }
        inside
    }

    fn say(&mut self, title: &str) -> &mut Pane {
        self.pane = Some(Pane { title: String::from(title), lines: Vec::new(), back: 0 });
        self.pane.as_mut().unwrap()
    }

    /// The checker's marks beside the lines, without a word (after a pause in the typing).
    fn check_quietly(&mut self) {
        self.checked = self.ed.stamp();
        self.check_at = None;
        match crate::bravo::compile(&self.ed.text()) {
            Ok(_) => {
                self.ed.marks.clear();
                self.ed.note = None;
            }
            Err(problems) => {
                self.ed.marks = problems.iter().map(|p| (p.line.saturating_sub(1) as usize, BAD)).collect();
                self.ed.note = problems.first().map(|p| format!("Line {}: {}", p.line, p.message));
            }
        }
    }

    /// Check, and say what was found.
    fn check(&mut self, r: Rect) -> EdAction {
        self.check_quietly();
        match crate::bravo::compile(&self.ed.text()) {
            Ok(_) => {
                self.pane = None;
                EdAction::Toast(String::from("Nothing wrong with it"))
            }
            Err(problems) => {
                self.forget();
                let first = problems.first().map(|p| p.line);
                let pane = self.say(if problems.len() == 1 { "1 thing to put right" } else { "Things to put right" });
                for p in &problems {
                    pane.lines.push((format!("Line {}: {}", p.line, p.message), BAD, Some(p.line)));
                }
                if problems.len() >= 25 {
                    pane.lines.push((String::from("(and perhaps more: these are the first)"), DIM, None));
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
        if let Some(mut old) = self.run.take() {
            if self.live {
                old.finish();
            }
        }
        self.live = false;
        self.held.clear();
        self.ed.set_buttons(&BUTTONS);
    }

    fn start(&mut self, r: Rect) -> EdAction {
        match crate::bravo::compile(&self.ed.text()) {
            Err(_) => self.check(r),
            Ok(code) => {
                self.forget();
                self.check_quietly();
                self.say("What it shows");
                self.run = Some(Runner::new(code));
                self.live = true;
                self.ed.set_buttons(&BUTTONS_RUNNING);
                theos_app::frame_in(1);
                EdAction::Redraw
            }
        }
    }

    fn stop(&mut self) -> EdAction {
        if let Some(run) = &mut self.run {
            run.stop();
        }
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

    /// What a button of this editor's own, or its key, asked for.
    fn asked(&mut self, r: Rect) -> Option<EdAction> {
        Some(match self.ed.asked.take()? {
            Btn::Run => self.start(r),
            // (Esc too: with nothing running it closes the program, as it does any document.)
            Btn::Stop if !self.live => EdAction::Close,
            Btn::Stop => self.stop(),
            Btn::Check => self.check(r),
            Btn::Tidy => self.tidy(r),
            _ => EdAction::Redraw,
        })
    }

    /// After anything that may have changed the text: a check is due once the typing pauses.
    fn typed(&mut self) {
        if self.ed.stamp() != self.checked {
            if self.check_at.is_none() {
                theos_app::frame_in(30);
            }
            self.check_at = Some(theos_app::cpu::now_us() + 500_000);
        }
    }

    fn pane_rows(words: Rect) -> usize {
        (words.h / 20).max(1) as usize
    }

    /// A key while a program that draws is running: the program is told which are down
    /// (the keys it can ask about: the arrows, Space, Enter, letters and digits), and the
    /// program's text is left alone. Esc stops the program.
    fn steer(&mut self, sc: u8) -> EdAction {
        use crate::keys::Key;
        if sc == 0xE0 {
            self.extended = true;
            self.ed.note_key(sc);
            return EdAction::None;
        }
        let which = (core::mem::take(&mut self.extended), sc & 0x7F);
        let key = self.ed.note_key(sc);
        if sc & 0x80 != 0 {
            // Up again.
            if let Some(k) = self.held.iter().position(|h| h.0 == which) {
                let (_, name) = self.held.remove(k);
                if let Some(run) = &mut self.run {
                    run.key(&name, false);
                }
            }
            return EdAction::None;
        }
        let name = match key {
            Some(Key::Esc) => return self.stop(),
            Some(Key::Left) => String::from("left"),
            Some(Key::Right) => String::from("right"),
            Some(Key::Up) => String::from("up"),
            Some(Key::Down) => String::from("down"),
            Some(Key::Enter) => String::from("enter"),
            Some(Key::Tab) => String::from("tab"),
            Some(Key::Char(' ')) => String::from("space"),
            Some(Key::Char(c)) => c.to_lowercase().collect(),
            _ => return EdAction::None,
        };
        if let Some(run) = &mut self.run {
            run.key(&name, true);
        }
        self.held.retain(|h| h.0 != which);
        self.held.push((which, name));
        EdAction::None
    }
}

impl DocEditor for BravoEd {
    fn draw(&self, c: &mut Canvas, r: Rect) {
        let (top, under) = self.split(r);
        self.ed.draw(c, top);
        let (Some(pr), Some(pane)) = (under, &self.pane) else { return };
        c.set_clip(pr);
        c.fill_rect(pr.x, pr.y, pr.w, pr.h, PANE_BG);
        c.fill_rect(pr.x, pr.y, pr.w, 1, rgb(206, 211, 220));
        let (words, picture) = self.parts(pr);
        let title = match (self.live, picture.is_some()) {
            (true, true) => String::from("What it draws (running: its keys are the program's, Esc stops it)"),
            (true, false) => format!("{} (running)", pane.title),
            (false, true) => String::from("What it drew"),
            (false, false) => pane.title.clone(),
        };
        c.text(pr.x + 14, pr.y + 7, &title, Size::Small, true, if self.live { GOOD } else { DIM });
        // Close, at the right.
        let x = Rect::new(pr.x + pr.w - 34, pr.y + 4, 24, 24);
        c.round_rect(x.x, x.y, x.w, x.h, 6, rgb(232, 235, 240));
        c.text_centered(x.x + x.w / 2, x.y + 3, "x", Size::Small, true, DIM);
        // The picture, fitted to its place, with a thin line round it.
        if let (Some(place), Some(run)) = (picture, &self.run) {
            if let Some((at, _, _)) = self.shown(place) {
                let fit = run.with_paper(|px, w, h| fitted(px, w, h, place.w.max(1) as usize, place.h.max(1) as usize));
                if let Some((px, sw, sh)) = fit {
                    c.fill_rect(at.x - 1, at.y - 1, at.w + 2, at.h + 2, rgb(196, 202, 212));
                    c.put_pixels(&px, sw, sh, at.x, at.y);
                }
            }
        }
        if words.w <= 0 {
            c.reset_clip();
            return;
        }
        let rows = Self::pane_rows(words);
        let cw = mono_width(16);
        let cols = (words.w / cw).max(10) as usize;
        // The newest at the bottom; long lines carry on underneath themselves.
        let mut shown: Vec<(Vec<char>, u32)> = Vec::new();
        let mut skip = pane.back;
        'lines: for (text, colour, _) in pane.lines.iter().rev() {
            let chars: Vec<char> = text.chars().collect();
            let parts = chars.len().div_ceil(cols).max(1);
            for k in (0..parts).rev() {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                if shown.len() >= rows {
                    break 'lines;
                }
                shown.push((chars.iter().skip(k * cols).take(cols).copied().collect(), *colour));
            }
        }
        let mut y = words.y;
        for (chars, colour) in shown.iter().rev() {
            for (i, ch) in chars.iter().enumerate() {
                if *ch != ' ' {
                    c.mono_char(words.x + i as i32 * cw, y, *ch, 16, *colour);
                }
            }
            y += 20;
        }
        c.reset_clip();
    }

    fn on_press(&mut self, x: i32, y: i32, r: Rect, now: u64) -> EdAction {
        let (top, under) = self.split(r);
        if let Some(pr) = under.filter(|pr| pr.contains(x, y)) {
            if Rect::new(pr.x + pr.w - 34, pr.y + 4, 24, 24).contains(x, y) {
                self.forget();
                self.pane = None;
                return EdAction::Redraw;
            }
            if self.point(x, y, r, Some(true)) {
                return EdAction::None;
            }
            // A click on a line that's about a line of the program goes there. (Rows are
            // counted as they're drawn: the newest at the bottom.)
            let (words, _) = self.parts(pr);
            let rows = Self::pane_rows(words);
            let cols = (words.w / mono_width(16)).max(10) as usize;
            let Some(pane) = &self.pane else { return EdAction::None };
            let mut drawn: Vec<Option<u32>> = Vec::new();
            let mut skip = pane.back;
            'lines: for (text, _, about) in pane.lines.iter().rev() {
                for _ in 0..text.chars().count().div_ceil(cols).max(1) {
                    if skip > 0 {
                        skip -= 1;
                        continue;
                    }
                    if drawn.len() >= rows {
                        break 'lines;
                    }
                    drawn.push(*about);
                }
            }
            drawn.reverse();
            let row = (y - words.y).div_euclid(20);
            if let Some(Some(line)) = drawn.get(row.max(0) as usize).filter(|_| row >= 0 && words.contains(x, y)) {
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
        if self.live && self.has_picture() && self.point(x, y, r, Some(true)) {
            return false;
        }
        let (top, _) = self.split(r);
        self.ed.on_drag(x, y, top)
    }

    fn on_release(&mut self) -> bool {
        if let Some(run) = &mut self.run {
            run.pointer_up();
        }
        self.ed.on_release()
    }

    fn on_hover(&mut self, x: i32, y: i32, r: Rect) -> bool {
        if self.live && self.has_picture() {
            self.point(x, y, r, None);
        }
        false
    }

    fn on_wheel(&mut self, delta: i8, r: Rect) -> bool {
        let (top, _) = self.split(r);
        self.ed.on_wheel(delta, top)
    }

    fn on_wheel_at(&mut self, delta: i8, x: i32, y: i32, r: Rect) -> bool {
        let (top, under) = self.split(r);
        match (under.filter(|pr| pr.contains(x, y)), &mut self.pane) {
            (Some(_), Some(pane)) => {
                pane.back = if delta < 0 { (pane.back + 3).min(pane.lines.len().saturating_sub(1)) } else { pane.back.saturating_sub(3) };
                true
            }
            _ => self.ed.on_wheel(delta, top),
        }
    }

    fn on_key(&mut self, sc: u8, r: Rect) -> EdAction {
        // (While a program that draws is running, the keys are its own.)
        if self.live && self.has_picture() {
            return self.steer(sc);
        }
        let (top, _) = self.split(r);
        let a = self.ed.on_key(sc, top);
        let a = self.asked(r).unwrap_or(a);
        self.typed();
        a
    }

    fn tick(&mut self) -> bool {
        let mut redraw = false;
        if let (true, Some(run)) = (self.live, &mut self.run) {
            let running = run.turn(10);
            let (lost, lines) = run.take();
            let ended = if running { None } else { run.ended() };
            let drew = run.take_fresh();
            let said = lost > 0 || !lines.is_empty() || ended.is_some();
            let has_picture = run.paper().is_some();
            if let Some(pane) = &mut self.pane {
                if lost > 0 {
                    pane.lines.push((format!("... ({} lines went by)", lost), DIM, None));
                }
                for l in lines {
                    pane.lines.push((l, INK, None));
                }
                match &ended {
                    Some(Ok(())) if !has_picture || !pane.lines.is_empty() => pane.lines.push((String::from("(it ran to its end)"), DIM, None)),
                    Some(Ok(())) => {}
                    Some(Err(s)) if s.message == "stopped" => pane.lines.push((String::from("Stopped."), BAD, None)),
                    Some(Err(s)) if s.line > 0 => pane.lines.push((format!("Stopped at line {}: {}", s.line, s.message), BAD, Some(s.line))),
                    Some(Err(s)) => pane.lines.push((format!("Stopped: {}", s.message), BAD, None)),
                    None => {}
                }
                if pane.lines.len() > PANE_KEPT {
                    let over = pane.lines.len() - PANE_KEPT;
                    pane.lines.drain(..over);
                }
                if said {
                    pane.back = 0;
                }
            }
            if !running {
                // Where it stopped is marked beside its line. (The program is kept, for the
                // picture it drew.)
                if let Some(Err(s)) = &ended {
                    if s.line > 0 && s.message != "stopped" {
                        self.ed.marks.push((s.line as usize - 1, BAD));
                    }
                }
                self.live = false;
                self.held.clear();
                self.ed.set_buttons(&BUTTONS);
                redraw = true;
            } else {
                theos_app::frame_in(1);
            }
            redraw |= said || drew;
        }
        if let Some(at) = self.check_at {
            if theos_app::cpu::now_us() >= at {
                if !self.live {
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
