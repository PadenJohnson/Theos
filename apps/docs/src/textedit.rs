//! Text Editor: plain text files (.txt, notes, settings files, web pages, code). Keeps each
//! file's encoding and line endings; word wrap, find and replace, undo, bigger text, print.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::docshell::{button, DocEditor, EdAction, Kind, DIM, INK};
use crate::gfx::{mono_width, rgb, text_width, Canvas, Rect, Size};
use crate::keys::{self, Key, Keys};
use crate::print::Paper;

const ACCENT: u32 = rgb(80, 92, 112);
const BAR_H: i32 = 52;
const STATUS_H: i32 = 30;
const FIND_H: i32 = 50;

fn icon(c: &mut Canvas, x: i32, y: i32) {
    c.round_rect(x, y, 26, 28, 4, ACCENT);
    for k in 0..4 {
        c.fill_rect(x + 5, y + 7 + k * 5, if k == 3 { 10 } else { 16 }, 2, rgb(255, 255, 255));
    }
}

pub static KIND: Kind = Kind {
    app: "Text Editor",
    list_title: "Text files",
    new_label: "New text file",
    exts: crate::docapps::TEXT,
    save_ext: "txt",
    keeps: crate::docapps::TEXT,
    accent: ACCENT,
    empty: ["No text files yet.", "Start one with New text file, or plug in a USB drive that has .txt files."],
    extra: &[],
    icon,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Enc {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Latin1,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditKind {
    None,
    Type,
    Delete,
}

#[derive(Clone)]
struct Snapshot {
    lines: Vec<Vec<char>>,
    cur: (usize, usize),
}

/// The toolbar's buttons. (The last four aren't the Text Editor's own: an editor built on
/// this one for a programming language puts them in its toolbar and answers them, `asked`.)
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    Read,
    Back,
    Save,
    SaveAs,
    Print,
    Undo,
    Redo,
    Find,
    Wrap,
    Spell,
    Smaller,
    Bigger,
    Run,
    Stop,
    Check,
    Tidy,
    /// (Bravo's: the program into the Applications menu, or out of it.)
    Menu,
    /// (Bravo's: its guide.)
    Help,
    /// (Bravo's: the program a line at a time. The next line here; into a function the
    /// line calls; out of the function it's in; on to the next marked line. And the mark
    /// beside a line, where a program stops: put there, or taken away.)
    Step,
    StepIn,
    StepOut,
    GoOn,
    Mark,
}

/// The room in a program's margin for the marks where it stops, left of the lines' numbers.
const STOP_ROOM: i32 = 24;
const STOP: u32 = rgb(204, 52, 44);
const HERE: u32 = rgb(255, 240, 178);
const HERE_MARK: u32 = rgb(214, 148, 0);

const BUTTONS: [(Btn, &str); 12] = [
    (Btn::Back, "< Files"),
    (Btn::Save, "Save"),
    (Btn::SaveAs, "Save as"),
    (Btn::Print, "Print"),
    (Btn::Read, "Read aloud"),
    (Btn::Undo, "Undo"),
    (Btn::Redo, "Redo"),
    (Btn::Find, "Find"),
    (Btn::Wrap, "Wrap"),
    (Btn::Spell, "Spelling"),
    (Btn::Smaller, "A-"),
    (Btn::Bigger, "A+"),
];

struct Find {
    what: String,
    with: String,
    /// Typing goes into the replace box.
    in_with: bool,
}

pub struct TextEd {
    lines: Vec<Vec<char>>,
    cur: (usize, usize),
    anchor: Option<(usize, usize)>,
    /// First visible row, and how far it's scrolled sideways (no-wrap mode), in characters.
    top: usize,
    left: usize,
    wrap: bool,
    px: u8,
    enc: Enc,
    crlf: bool,
    dirty: bool,
    keys: Keys,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last_edit: EditKind,
    find: Option<Find>,
    dragging: bool,
    last_click: Option<((usize, usize), u64)>,
    /// Remembered column for up/down.
    want_col: Option<usize>,
    /// Size of the text area last drawn (rows, columns), for paging and wrapping.
    view: core::cell::Cell<(usize, usize)>,
    /// Check spelling (on for prose: .txt, .md...; off for code and settings files).
    spell_on: bool,
    /// Spelling suggestions open for the word (line, start, end).
    spell: Option<(crate::spell::Popup, (usize, usize, usize))>,
    /// The toolbar.
    buttons: &'static [(Btn, &'static str)],
    /// For a programming language (`for_code`): a line's letters' colours, and whether a
    /// line opens a block (the next then starts further in).
    paint: Option<fn(&[char], &mut Vec<u32>)>,
    opens: Option<fn(&[char]) -> bool>,
    /// And whether a line closes one (`end`): typed where the block's inside was, it steps
    /// back out. The line that just did, in case more is typed and it isn't that word after
    /// all (`endless = 5`): then it steps back in.
    closes: Option<fn(&[char]) -> bool>,
    stepped: Option<usize>,
    /// Lines marked in the margin (the line counted from 0, the colour), and words for the
    /// status bar in place of the usual.
    pub marks: Vec<(usize, u32)>,
    pub note: Option<String>,
    /// (A program's.) The lines with a mark to stop at (a dot in the margin), the line a
    /// stopped program is at (a band across it), and the line whose margin was pressed
    /// (or the caret's, by the key): `asked` is `Btn::Mark` then.
    pub stops: Vec<usize>,
    pub here: Option<usize>,
    pub asked_line: usize,
    /// A button that isn't this editor's own to answer was pressed (or its key).
    pub asked: Option<Btn>,
    /// (What was asked was asked with its key, not its button.)
    pub by_key: bool,
    /// (Bravo's: the program is in the Applications menu, so its Menu button shows as on.)
    pub in_menu: bool,
    /// Goes up with every change to the text.
    stamp: u64,
}

/// Files that are mostly prose, where spelling starts on.
const PROSE: [&str; 6] = ["txt", "text", "md", "srt", "nfo", ""];

pub fn new_doc() -> TextEd {
    TextEd {
        lines: vec![Vec::new()],
        cur: (0, 0),
        anchor: None,
        top: 0,
        left: 0,
        wrap: true,
        px: 20,
        enc: Enc::Utf8,
        crlf: true,
        dirty: false,
        keys: Keys::default(),
        undo: Vec::new(),
        redo: Vec::new(),
        last_edit: EditKind::None,
        find: None,
        dragging: false,
        last_click: None,
        want_col: None,
        view: core::cell::Cell::new((30, 80)),
        spell_on: true,
        spell: None,
        buttons: &BUTTONS,
        paint: None,
        opens: None,
        closes: None,
        stepped: None,
        marks: Vec::new(),
        note: None,
        asked: None,
        stops: Vec::new(),
        here: None,
        asked_line: 0,
        in_menu: false,
        by_key: false,
        stamp: 0,
    }
}

/// Windows-1252 bytes 0x80..0x9F.
const CP1252: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
];

pub fn decode_text(b: &[u8]) -> (String, &'static str) {
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return (String::from_utf8_lossy(&b[3..]).into_owned(), "utf8bom");
    }
    if b.len() >= 2 && (b[..2] == [0xFF, 0xFE] || b[..2] == [0xFE, 0xFF]) {
        let le = b[0] == 0xFF;
        let units: Vec<u16> = b[2..].chunks_exact(2).map(|p| if le { u16::from_le_bytes([p[0], p[1]]) } else { u16::from_be_bytes([p[0], p[1]]) }).collect();
        return (char::decode_utf16(units).map(|r| r.unwrap_or('\u{FFFD}')).collect(), if le { "utf16le" } else { "utf16be" });
    }
    match core::str::from_utf8(b) {
        Ok(s) => (String::from(s), "utf8"),
        Err(_) => (b.iter().map(|&x| if (0x80..0xA0).contains(&x) { char::from_u32(CP1252[(x - 0x80) as usize] as u32).unwrap_or('?') } else { x as char }).collect(), "latin1"),
    }
}

pub fn load(name: &str, b: &[u8]) -> Result<TextEd, String> {
    if b.len() > 20 * 1024 * 1024 {
        return Err(String::from("it's too big for the Text Editor (over 20 MB)"));
    }
    let (text, enc) = decode_text(b);
    let mut ed = new_doc();
    ed.spell_on = PROSE.contains(&crate::docshell::ext_of(name).as_str());
    ed.enc = match enc {
        "utf8bom" => Enc::Utf8Bom,
        "utf16le" => Enc::Utf16Le,
        "utf16be" => Enc::Utf16Be,
        "latin1" => Enc::Latin1,
        _ => Enc::Utf8,
    };
    ed.crlf = text.contains("\r\n") || !text.contains('\n');
    ed.lines = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).chars().collect()).collect();
    if ed.lines.is_empty() {
        ed.lines.push(Vec::new());
    }
    Ok(ed)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl TextEd {
    /// Make this an editor for a programming language: its own toolbar, its letters coloured
    /// by `paint`, the line after one that `opens` a block started further in, lines as long
    /// as they're written, no spelling.
    pub fn for_code(&mut self, buttons: &'static [(Btn, &'static str)], paint: fn(&[char], &mut Vec<u32>), opens: fn(&[char]) -> bool, closes: fn(&[char]) -> bool) {
        self.buttons = buttons;
        self.paint = Some(paint);
        self.opens = Some(opens);
        self.closes = Some(closes);
        self.wrap = false;
        self.spell_on = false;
    }

    /// After a letter was typed: a line that has just become a block's closing word, still
    /// standing where the block's inside is, steps back out to where the block began (and
    /// back in, if more is typed and it's another word after all).
    fn step_out(&mut self) {
        let (Some(opens), Some(closes)) = (self.opens, self.closes) else { return };
        let l = self.cur.0;
        let lead = |line: &[char]| line.iter().take_while(|c| **c == ' ').count();
        if self.stepped.take() == Some(l) && !closes(&self.lines[l]) {
            self.lines[l].splice(0..0, [' '; 4]);
            self.cur.1 += 4;
            return;
        }
        if self.cur.1 != self.lines[l].len() || !closes(&self.lines[l]) {
            return;
        }
        let Some(before) = self.lines[..l].iter().rev().find(|p| p.iter().any(|c| !c.is_whitespace())) else { return };
        let inside = lead(before) + if opens(before) { 4 } else { 0 };
        if lead(&self.lines[l]) == inside && inside >= 4 {
            self.lines[l].drain(..4);
            self.cur.1 -= 4;
            self.stepped = Some(l);
        }
    }

    /// A key that's somebody else's just now (a running program's): what key it is, with
    /// nothing done about it here but Shift and the like kept track of.
    pub fn note_key(&mut self, sc: u8) -> Option<Key> {
        self.keys.feed(sc)
    }

    /// The word the caret is on or just after (letters, digits and `_`), if it's on one.
    pub fn word_at_caret(&self) -> String {
        let Some(line) = self.lines.get(self.cur.0) else { return String::new() };
        let part = |c: &char| c.is_alphanumeric() || *c == '_';
        let at = self.cur.1.min(line.len());
        let from = (0..at).rev().take_while(|k| part(&line[*k])).last().unwrap_or(at);
        let to = (at..line.len()).take_while(|k| part(&line[*k])).last().map_or(at, |k| k + 1);
        line[from..to].iter().collect()
    }

    pub fn set_buttons(&mut self, buttons: &'static [(Btn, &'static str)]) {
        self.buttons = buttons;
    }

    /// How many lines there are, what's on one of them (counted from 0), and whether
    /// Shift is held.
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }
    pub fn line_text(&self, line: usize) -> Option<String> {
        self.lines.get(line).map(|l| l.iter().collect())
    }
    pub fn shift_held(&self) -> bool {
        self.keys.shift
    }

    /// A number that's different after every change to the text.
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// All of the text put in place of what's there (one step for Undo).
    pub fn set_text(&mut self, text: &str) {
        self.snapshot(EditKind::None);
        self.lines = text.trim_end_matches('\n').split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).chars().collect()).collect();
        if self.lines.is_empty() {
            self.lines.push(Vec::new());
        }
        let l = self.cur.0.min(self.lines.len() - 1);
        self.cur = (l, self.cur.1.min(self.lines[l].len()));
        self.anchor = None;
        self.top = self.top.min(self.lines.len() - 1);
    }

    /// The cursor to the start of a line (counted from 0), and that line into view.
    pub fn go_to(&mut self, line: usize, r: Rect) {
        let l = line.min(self.lines.len() - 1);
        let indent = self.lines[l].iter().take_while(|c| c.is_whitespace()).count();
        self.cur = (l, indent);
        self.anchor = None;
        self.want_col = None;
        // (With a few lines above it and below it, where there are any.)
        self.cur.0 = (l + 3).min(self.lines.len() - 1);
        self.scroll_to_cursor(r);
        self.cur.0 = l.saturating_sub(3);
        self.scroll_to_cursor(r);
        self.cur.0 = l;
        self.scroll_to_cursor(r);
    }

    pub fn text(&self) -> String {
        let nl = if self.crlf { "\r\n" } else { "\n" };
        let mut s = String::new();
        for (i, l) in self.lines.iter().enumerate() {
            if i > 0 {
                s.push_str(nl);
            }
            s.extend(l.iter());
        }
        s
    }

    // ---- geometry -------------------------------------------------------------------

    fn bar(r: Rect) -> Rect {
        Rect::new(r.x, r.y, r.w, BAR_H)
    }
    fn button_rects(&self, r: Rect) -> Vec<(Btn, &'static str, Rect)> {
        // (A wider gap after each group.)
        let wide = |b: Btn| if self.paint.is_some() { matches!(b, Btn::SaveAs | Btn::Menu | Btn::Redo | Btn::Print | Btn::Bigger | Btn::GoOn) } else { matches!(b, Btn::Read | Btn::Redo | Btn::Spell) };
        // More buttons than fit as they are: each is a little narrower, and then the gaps
        // between them are, so that the last one is still in the window.
        let count = self.buttons.len() as i32;
        let groups = self.buttons.iter().filter(|b| wide(b.0)).count() as i32;
        let words: i32 = self.buttons.iter().map(|b| text_width(b.1, Size::Small, true)).sum();
        let over = words + count * 26 + (count - 1) * 6 + groups * 12 - (r.w - 24);
        let pad = if over > 0 { (26 - (over + count - 1) / count.max(1)).max(14) } else { 26 };
        let (gap, group) = if over > (26 - pad) * count { (4, 4) } else { (6, 12) };
        let mut x = r.x + 12;
        self.buttons
            .iter()
            .map(|&(b, label)| {
                let w = text_width(label, Size::Small, true) + pad;
                let rect = Rect::new(x, r.y + 9, w, 34);
                x += w + gap + if wide(b) { group } else { 0 };
                (b, label, rect)
            })
            .collect()
    }
    fn gutter(&self) -> i32 {
        let digits = format!("{}", self.lines.len()).len().max(2) as i32;
        // (A program's margin has room for the marks where it stops.)
        digits * mono_width(self.px) + 20 + if self.paint.is_some() { STOP_ROOM } else { 0 }
    }
    fn area(&self, r: Rect) -> Rect {
        let top = r.y + BAR_H + if self.find.is_some() { FIND_H } else { 0 };
        Rect::new(r.x, top, r.w, r.y + r.h - STATUS_H - top)
    }
    fn line_h(&self) -> i32 {
        self.px as i32 + 4
    }
    fn cols(&self, r: Rect) -> usize {
        let a = self.area(r);
        ((a.w - self.gutter() - 16) / mono_width(self.px)).max(8) as usize
    }

    /// Display column of character `i` in a line (tabs count as 4).
    fn vcol(line: &[char], i: usize) -> usize {
        line[..i.min(line.len())].iter().map(|&c| if c == '\t' { 4 } else { 1 }).sum()
    }
    fn index_at_vcol(line: &[char], v: usize) -> usize {
        let mut col = 0;
        for (i, &c) in line.iter().enumerate() {
            let w = if c == '\t' { 4 } else { 1 };
            if col + w > v {
                return if v - col > w / 2 { i + 1 } else { i };
            }
            col += w;
        }
        line.len()
    }

    /// Visual rows: (line, first char, end char).
    fn rows(&self, cols: usize) -> Vec<(usize, usize, usize)> {
        let mut out = Vec::with_capacity(self.lines.len());
        for (li, l) in self.lines.iter().enumerate() {
            if !self.wrap || Self::vcol(l, l.len()) <= cols {
                out.push((li, 0, l.len()));
                continue;
            }
            let mut start = 0;
            while start < l.len() {
                // Fill up to `cols` display columns, breaking after a space if there is one.
                let mut end = start;
                let mut w = 0;
                while end < l.len() {
                    let cw = if l[end] == '\t' { 4 } else { 1 };
                    if w + cw > cols {
                        break;
                    }
                    w += cw;
                    end += 1;
                }
                if end < l.len() {
                    if let Some(sp) = (start + 1..end).rev().find(|&k| l[k - 1] == ' ') {
                        end = sp;
                    }
                }
                out.push((li, start, end));
                start = end;
            }
        }
        out
    }

    fn row_of(&self, rows: &[(usize, usize, usize)], p: (usize, usize)) -> usize {
        let mut best = 0;
        for (i, &(l, s, e)) in rows.iter().enumerate() {
            if l == p.0 && p.1 >= s && (p.1 < e || (p.1 == e && (i + 1 >= rows.len() || rows[i + 1].0 != l))) {
                return i;
            }
            if l == p.0 && p.1 >= s {
                best = i;
            }
        }
        best
    }

    fn selection(&self) -> Option<((usize, usize), (usize, usize))> {
        let a = self.anchor?;
        if a == self.cur {
            return None;
        }
        Some(if a < self.cur { (a, self.cur) } else { (self.cur, a) })
    }

    fn selected_text(&self) -> String {
        let Some((a, b)) = self.selection() else { return String::new() };
        let mut s = String::new();
        for l in a.0..=b.0 {
            let line = &self.lines[l];
            let from = if l == a.0 { a.1 } else { 0 };
            let to = if l == b.0 { b.1 } else { line.len() };
            s.extend(line[from..to].iter());
            if l != b.0 {
                s.push('\n');
            }
        }
        s
    }

    // ---- editing --------------------------------------------------------------------

    fn snapshot(&mut self, kind: EditKind) {
        if kind == EditKind::None || kind != self.last_edit {
            self.undo.push(Snapshot { lines: self.lines.clone(), cur: self.cur });
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.last_edit = kind;
        self.dirty = true;
        self.stamp += 1;
    }

    fn delete_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection() else { return false };
        let tail: Vec<char> = self.lines[b.0][b.1..].to_vec();
        self.lines[a.0].truncate(a.1);
        self.lines[a.0].extend(tail);
        self.lines.drain(a.0 + 1..=b.0);
        self.cur = a;
        self.anchor = None;
        true
    }

    fn insert_str(&mut self, s: &str) {
        self.delete_selection();
        // (Nothing is selected after it. A click leaves the place a selection would start
        // from: left there, Enter's new line was taken for a selection by what Enter puts
        // in next, and taken out again.)
        self.anchor = None;
        let mut parts = s.split('\n');
        let first: Vec<char> = parts.next().unwrap_or("").chars().filter(|&c| c != '\r').collect();
        let (l, c) = self.cur;
        let tail: Vec<char> = self.lines[l].split_off(c);
        let n = first.len();
        self.lines[l].extend(first);
        self.cur = (l, c + n);
        for p in parts {
            let line: Vec<char> = p.chars().filter(|&c| c != '\r').collect();
            let k = line.len();
            self.lines.insert(self.cur.0 + 1, line);
            self.cur = (self.cur.0 + 1, k);
        }
        self.lines[self.cur.0].extend(tail);
    }

    fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }
        let (l, c) = self.cur;
        if c > 0 {
            self.lines[l].remove(c - 1);
            self.cur.1 -= 1;
        } else if l > 0 {
            let line = self.lines.remove(l);
            let k = self.lines[l - 1].len();
            self.lines[l - 1].extend(line);
            self.cur = (l - 1, k);
        }
    }

    fn delete(&mut self) {
        if self.delete_selection() {
            return;
        }
        let (l, c) = self.cur;
        if c < self.lines[l].len() {
            self.lines[l].remove(c);
        } else if l + 1 < self.lines.len() {
            let next = self.lines.remove(l + 1);
            self.lines[l].extend(next);
        }
    }

    fn select_word(&mut self) {
        let (l, c) = self.cur;
        let line = &self.lines[l];
        let mut a = c.min(line.len());
        let mut b = a;
        while a > 0 && is_word(line[a - 1]) {
            a -= 1;
        }
        while b < line.len() && is_word(line[b]) {
            b += 1;
        }
        self.anchor = Some((l, a));
        self.cur = (l, b);
    }

    fn find_next(&mut self, forward: bool) -> bool {
        let Some(f) = &self.find else { return false };
        let what: Vec<char> = f.what.to_lowercase().chars().collect();
        if what.is_empty() {
            return false;
        }
        let n = self.lines.len();
        let start = if forward { self.selection().map(|(_, b)| b).unwrap_or(self.cur) } else { self.selection().map(|(a, _)| a).unwrap_or(self.cur) };
        let matches_at = |line: &[char], i: usize| i + what.len() <= line.len() && line[i..i + what.len()].iter().zip(&what).all(|(a, b)| a.to_lowercase().next() == Some(*b));
        for step in 0..=n {
            let l = if forward { (start.0 + step) % n } else { (start.0 + n - step % n) % n };
            let line = &self.lines[l];
            let hit = if forward {
                let from = if step == 0 { start.1 } else { 0 };
                (from..line.len()).find(|&i| matches_at(line, i))
            } else {
                let to = if step == 0 { start.1 } else { line.len() };
                (0..to).rev().find(|&i| matches_at(line, i))
            };
            if let Some(i) = hit {
                self.anchor = Some((l, i));
                self.cur = (l, i + what.len());
                return true;
            }
        }
        false
    }

    fn replace_one(&mut self) -> bool {
        let Some(f) = &self.find else { return false };
        let (what, with) = (f.what.to_lowercase(), f.with.clone());
        if self.selected_text().to_lowercase() == what && !what.is_empty() {
            self.snapshot(EditKind::None);
            self.insert_str(&with);
        }
        self.find_next(true)
    }

    fn replace_all(&mut self) -> usize {
        let Some(f) = &self.find else { return 0 };
        if f.what.is_empty() {
            return 0;
        }
        let with = f.with.clone();
        self.snapshot(EditKind::None);
        self.cur = (0, 0);
        self.anchor = None;
        let mut n = 0;
        let mut done_to = (0, 0);
        while n < 100_000 && self.find_next(true) {
            let start = self.selection().map(|(a, _)| a).unwrap_or(self.cur);
            // The search wrapped around to the top: everything's replaced.
            if start < done_to {
                break;
            }
            self.insert_str(&with);
            done_to = self.cur;
            n += 1;
        }
        self.anchor = None;
        n
    }

    fn scroll_to_cursor(&mut self, r: Rect) {
        let cols = self.cols(r);
        let rows = self.rows(cols);
        let row = self.row_of(&rows, self.cur);
        let visible = (self.area(r).h / self.line_h()).max(1) as usize;
        if row < self.top {
            self.top = row;
        } else if row >= self.top + visible {
            self.top = row + 1 - visible;
        }
        if !self.wrap {
            let v = Self::vcol(&self.lines[self.cur.0], self.cur.1);
            if v < self.left {
                self.left = v.saturating_sub(8);
            } else if v >= self.left + cols {
                self.left = v + 8 - cols;
            }
        } else {
            self.left = 0;
        }
    }

    fn move_vert(&mut self, r: Rect, delta: i32) {
        let cols = self.cols(r);
        let rows = self.rows(cols);
        let row = self.row_of(&rows, self.cur);
        let (l, s, _) = rows[row];
        let want = self.want_col.unwrap_or_else(|| Self::vcol(&self.lines[l], self.cur.1) - Self::vcol(&self.lines[l], s));
        let nr = (row as i32 + delta).clamp(0, rows.len() as i32 - 1) as usize;
        let (nl, ns, ne) = rows[nr];
        let line = &self.lines[nl];
        let base = Self::vcol(line, ns);
        let i = Self::index_at_vcol(line, base + want).clamp(ns, ne);
        self.cur = (nl, i);
        self.want_col = Some(want);
    }

    fn pos_at(&self, x: i32, y: i32, r: Rect) -> (usize, usize) {
        let a = self.area(r);
        let cols = self.cols(r);
        let rows = self.rows(cols);
        let row = (self.top as i32 + ((y - a.y - 6).max(0) / self.line_h())).clamp(0, rows.len() as i32 - 1) as usize;
        let (l, s, e) = rows[row];
        let line = &self.lines[l];
        let cw = mono_width(self.px);
        let v = ((x - a.x - self.gutter() + cw / 2).max(0) / cw) as usize + self.left;
        let i = Self::index_at_vcol(line, Self::vcol(line, s) + v).clamp(s, e);
        (l, i)
    }

    fn press_button(&mut self, b: Btn, r: Rect) -> EdAction {
        match b {
            Btn::Back => EdAction::Close,
            Btn::Save => EdAction::Save,
            Btn::SaveAs => EdAction::SaveAs,
            Btn::Print => EdAction::Print,
            Btn::Read => {
                // What's selected, else all of it.
                let sel = self.selected_text();
                EdAction::ReadAloud(if sel.trim().is_empty() { self.lines.iter().map(|l| l.iter().collect::<String>()).collect::<Vec<_>>().join("\n") } else { sel })
            }
            Btn::Undo => {
                self.do_undo();
                EdAction::Redraw
            }
            Btn::Redo => {
                self.do_redo();
                EdAction::Redraw
            }
            Btn::Find => {
                self.toggle_find();
                EdAction::Redraw
            }
            Btn::Wrap => {
                self.wrap = !self.wrap;
                self.scroll_to_cursor(r);
                EdAction::Redraw
            }
            Btn::Spell => {
                if !crate::spell::enabled() {
                    return EdAction::Toast(String::from("Spelling is turned off in Settings"));
                }
                self.spell_on = !self.spell_on;
                EdAction::Redraw
            }
            Btn::Smaller => {
                self.px = match self.px {
                    32 => 20,
                    _ => 16,
                };
                self.scroll_to_cursor(r);
                EdAction::Redraw
            }
            Btn::Bigger => {
                self.px = match self.px {
                    16 => 20,
                    _ => 32,
                };
                self.scroll_to_cursor(r);
                EdAction::Redraw
            }
            // (Whoever put these in the toolbar answers them.)
            Btn::Run | Btn::Stop | Btn::Check | Btn::Tidy | Btn::Menu | Btn::Help | Btn::Step | Btn::StepIn | Btn::StepOut | Btn::GoOn | Btn::Mark => {
                self.asked_line = self.cur.0;
                self.asked = Some(b);
                EdAction::Redraw
            }
        }
    }

    fn toggle_find(&mut self) {
        if self.find.is_some() {
            self.find = None;
        } else {
            let what = if self.selection().is_some_and(|(a, b)| a.0 == b.0) { self.selected_text() } else { String::new() };
            self.find = Some(Find { what, with: String::new(), in_with: false });
        }
    }

    fn do_undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.redo.push(Snapshot { lines: core::mem::take(&mut self.lines), cur: self.cur });
            self.lines = s.lines;
            self.cur = s.cur;
            self.anchor = None;
            self.dirty = true;
            self.stamp += 1;
            self.last_edit = EditKind::None;
        }
    }

    fn do_redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(Snapshot { lines: core::mem::take(&mut self.lines), cur: self.cur });
            self.lines = s.lines;
            self.cur = s.cur;
            self.anchor = None;
            self.dirty = true;
            self.stamp += 1;
            self.last_edit = EditKind::None;
        }
    }

    fn find_rects(&self, r: Rect) -> [Rect; 6] {
        let y = r.y + BAR_H + 8;
        let w = ((r.w - 560) / 2).clamp(140, 320);
        let x0 = r.x + 60;
        let x1 = x0 + w + 110;
        [
            Rect::new(x0, y, w, 34),
            Rect::new(x1, y, w, 34),
            Rect::new(x1 + w + 12, y, 70, 34),
            Rect::new(x1 + w + 88, y, 84, 34),
            Rect::new(x1 + w + 178, y, 104, 34),
            Rect::new(x1 + w + 288, y, 40, 34),
        ]
    }
}

impl DocEditor for TextEd {
    fn scroll_info(&self, r: Rect) -> Option<(Rect, i32, i32)> {
        let a = self.area(r);
        let lh = self.line_h();
        let rows = self.rows(self.cols(r)).len() as i32;
        let visible = (a.h / lh).max(1);
        Some((a, (rows - visible).max(0) * lh, self.top as i32 * lh))
    }

    fn set_scroll(&mut self, v: i32, _r: Rect) {
        self.top = (v.max(0) / self.line_h()) as usize;
    }

    fn draw(&self, c: &mut Canvas, r: Rect) {
        // Toolbar.
        c.fill_rect(r.x, r.y, r.w, r.h, rgb(255, 255, 255));
        let bar = Self::bar(r);
        c.fill_rect(bar.x, bar.y, bar.w, bar.h, rgb(244, 246, 249));
        c.fill_rect(bar.x, bar.y + bar.h - 1, bar.w, 1, rgb(222, 226, 232));
        for (b, label, rect) in self.button_rects(r) {
            let on = (b == Btn::Wrap && self.wrap) || (b == Btn::Find && self.find.is_some()) || (b == Btn::Spell && self.spell_on && crate::spell::enabled()) || (b == Btn::Menu && self.in_menu);
            let primary = (b == Btn::Save && self.dirty) || b == Btn::Run || b == Btn::Stop;
            if on {
                c.round_rect(rect.x, rect.y, rect.w, rect.h, 8, rgb(214, 224, 240));
                c.text_centered(rect.x + rect.w / 2, rect.y + 8, label, Size::Small, true, INK);
            } else {
                button(c, rect, label, primary, ACCENT);
            }
        }
        // Find bar.
        if let Some(f) = &self.find {
            let fr = self.find_rects(r);
            let y = r.y + BAR_H;
            c.fill_rect(r.x, y, r.w, FIND_H, rgb(248, 249, 251));
            c.fill_rect(r.x, y + FIND_H - 1, r.w, 1, rgb(222, 226, 232));
            c.text(r.x + 14, fr[0].y + 9, "Find", Size::Small, true, DIM);
            c.text(fr[1].x - 100, fr[1].y + 9, "Replace with", Size::Small, true, DIM);
            for (k, (t, active)) in [(&f.what, !f.in_with), (&f.with, f.in_with)].iter().enumerate() {
                let b = fr[k];
                c.round_rect(b.x - 1, b.y - 1, b.w + 2, b.h + 2, 7, if *active { ACCENT } else { rgb(210, 214, 222) });
                c.round_rect(b.x, b.y, b.w, b.h, 6, rgb(255, 255, 255));
                let shown = crate::photos::ellipsize_left(t, b.w - 20, Size::Small, false);
                let tw = c.text(b.x + 8, b.y + 9, &shown, Size::Small, false, INK);
                if *active {
                    c.fill_rect(b.x + 9 + tw, b.y + 8, 2, 18, ACCENT);
                }
            }
            button(c, fr[2], "Next", true, ACCENT);
            button(c, fr[3], "Replace", false, ACCENT);
            button(c, fr[4], "Replace all", false, ACCENT);
            button(c, fr[5], "X", false, ACCENT);
        }
        // Text.
        let a = self.area(r);
        let cols = self.cols(r);
        let rows = self.rows(cols);
        let lh = self.line_h();
        let visible = (a.h / lh).max(1) as usize + 1;
        self.view.set((visible.saturating_sub(1).max(1), cols));
        let g = self.gutter();
        let cw = mono_width(self.px);
        c.fill_rect(a.x, a.y, g - 8, a.h, rgb(246, 247, 250));
        c.set_clip(a);
        let sel = self.selection();
        let check = self.spell_on && crate::spell::enabled();
        let mut spelling: Option<(usize, Vec<(usize, usize)>)> = None;
        // (A program's letters by what they're part of: worked out a line at a time.)
        let mut painted: (usize, Vec<u32>) = (usize::MAX, Vec::new());
        for (k, &(l, s, e)) in rows.iter().enumerate().skip(self.top).take(visible) {
            let y = a.y + 6 + (k - self.top) as i32 * lh;
            // (The line a stopped program is at: a band across it.)
            if self.here == Some(l) {
                c.fill_rect(a.x + g - 8, y, a.w - g + 8, lh, HERE);
            }
            if s == 0 {
                let mark = self.marks.iter().find(|m| m.0 == l).map(|m| m.1);
                if let Some(colour) = mark {
                    c.fill_rect(a.x, y, 5, lh, colour);
                }
                // (Where the program stops: a dot; where it's stopped: an arrowhead
                // beside that.)
                if self.stops.contains(&l) {
                    c.circle(a.x + 12, y + lh / 2, 5, STOP);
                }
                if self.here == Some(l) {
                    for dy in -6..=6i32 {
                        c.fill_rect(a.x + 20, y + lh / 2 + dy, 10 - dy.abs() * 10 / 6, 1, HERE_MARK);
                    }
                }
                let num = format!("{}", l + 1);
                let nx = a.x + g - 14 - num.len() as i32 * mono_width(16);
                for (i, ch) in num.chars().enumerate() {
                    c.mono_char(nx + i as i32 * mono_width(16), y + (lh - 16) / 2, ch, 16, mark.unwrap_or(rgb(160, 166, 176)));
                }
            }
            let line = &self.lines[l];
            if let (Some(paint), true) = (self.paint, painted.0 != l) {
                paint(line, &mut painted.1);
                painted.0 = l;
            }
            let base = Self::vcol(line, s);
            let mut v = base;
            for i in s..e {
                let ch = line[i];
                let w = if ch == '\t' { 4 } else { 1 };
                let x = a.x + g + (v as i32 - base as i32 - self.left as i32) * cw;
                if x > a.x + a.w {
                    break;
                }
                let in_sel = sel.is_some_and(|(p, q)| (l, i) >= p && (l, i) < q);
                if in_sel {
                    c.fill_rect(x, y, cw * w as i32, lh, rgb(196, 216, 246));
                }
                if x >= a.x + g - cw && ch != '\t' && ch != ' ' {
                    let ink = if self.paint.is_some() { painted.1.get(i).copied().unwrap_or(INK) } else { INK };
                    c.mono_char(x, y + 2, ch, self.px, ink);
                }
                v += w;
            }
            if check {
                if spelling.as_ref().is_none_or(|(sl, _)| *sl != l) {
                    let caret = (sel.is_none() && self.cur.0 == l).then_some(self.cur.1);
                    spelling = Some((l, crate::spell::misspelled(line, caret)));
                }
                for &(ws, we) in &spelling.as_ref().unwrap().1 {
                    let (ws, we) = (ws.max(s), we.min(e));
                    if ws < we {
                        let x0 = a.x + g + (Self::vcol(line, ws) as i32 - base as i32 - self.left as i32) * cw;
                        let x1 = a.x + g + (Self::vcol(line, we) as i32 - base as i32 - self.left as i32) * cw;
                        crate::spell::squiggle(c, x0.max(a.x + g), y + 2 + self.px as i32, x1 - x0.max(a.x + g));
                    }
                }
            }
            // Selected line ends show as a little block.
            if sel.is_some_and(|(p, q)| (l, e) >= p && (l, e) < q) && e == line.len() {
                let x = a.x + g + (v as i32 - base as i32 - self.left as i32) * cw;
                c.fill_rect(x, y, cw / 2, lh, rgb(196, 216, 246));
            }
        }
        // Cursor.
        let row = self.row_of(&rows, self.cur);
        if row >= self.top && row < self.top + visible {
            let (l, s, _) = rows[row];
            let line = &self.lines[l];
            let x = a.x + g + (Self::vcol(line, self.cur.1) as i32 - Self::vcol(line, s) as i32 - self.left as i32) * cw;
            let y = a.y + 6 + (row - self.top) as i32 * lh;
            c.fill_rect(x - 1, y, 2, lh, rgb(30, 90, 200));
        }
        c.reset_clip();
        c.set_clip(r);
        // Status bar.
        let sy = r.y + r.h - STATUS_H;
        c.fill_rect(r.x, sy, r.w, STATUS_H, rgb(244, 246, 249));
        c.fill_rect(r.x, sy, r.w, 1, rgb(222, 226, 232));
        let enc = match self.enc {
            Enc::Utf8 => "UTF-8",
            Enc::Utf8Bom => "UTF-8 (BOM)",
            Enc::Utf16Le | Enc::Utf16Be => "UTF-16",
            Enc::Latin1 => "Windows",
        };
        let status = format!("Line {}, column {}     {} lines     {}     {}", self.cur.0 + 1, self.cur.1 + 1, self.lines.len(), enc, if self.crlf { "Windows line endings" } else { "Unix line endings" });
        match &self.note {
            // (Something to say about the text: in place of the usual, in the mark's colour.)
            Some(note) => {
                let colour = self.marks.first().map_or(DIM, |m| m.1);
                c.text(r.x + 14, sy + 7, &crate::photos::ellipsize(note, r.w - 28, Size::Small, false), Size::Small, false, colour);
            }
            None => {
                c.text(r.x + 14, sy + 7, &status, Size::Small, false, DIM);
            }
        }
        if let Some((pop, _)) = &self.spell {
            pop.draw(c, r);
        }
    }

    fn on_right_press(&mut self, x: i32, y: i32, r: Rect) -> EdAction {
        self.spell = None;
        if self.area(r).contains(x, y) {
            let p = self.pos_at(x, y, r);
            self.open_spelling(r, p);
        }
        EdAction::Redraw
    }

    fn on_press(&mut self, x: i32, y: i32, r: Rect, now: u64) -> EdAction {
        if let Some((pop, word)) = self.spell.take() {
            match pop.press(x, y, r) {
                crate::spell::Pick::Chosen(ch) => self.apply_spelling(word, ch),
                crate::spell::Pick::Open => self.spell = Some((pop, word)),
                _ => {}
            }
            return EdAction::Redraw;
        }
        if let Some((b, _, _)) = self.button_rects(r).into_iter().find(|(_, _, rect)| rect.contains(x, y)) {
            return self.press_button(b, r);
        }
        if self.find.is_some() {
            let fr = self.find_rects(r);
            if fr[0].contains(x, y) || fr[1].contains(x, y) {
                if let Some(f) = &mut self.find {
                    f.in_with = fr[1].contains(x, y);
                }
                return EdAction::Redraw;
            }
            if fr[2].contains(x, y) {
                if !self.find_next(true) {
                    return EdAction::Toast(String::from("Not found"));
                }
                self.scroll_to_cursor(r);
                return EdAction::Redraw;
            }
            if fr[3].contains(x, y) {
                self.replace_one();
                self.scroll_to_cursor(r);
                return EdAction::Redraw;
            }
            if fr[4].contains(x, y) {
                let n = self.replace_all();
                self.scroll_to_cursor(r);
                return EdAction::Toast(format!("Replaced {} time{}", n, if n == 1 { "" } else { "s" }));
            }
            if fr[5].contains(x, y) {
                self.find = None;
                return EdAction::Redraw;
            }
        }
        let a = self.area(r);
        // (A program's margin: a press there marks the line as one to stop at, or takes
        // the mark away.)
        if self.paint.is_some() && a.contains(x, y) && x < a.x + self.gutter() - 8 {
            self.asked_line = self.pos_at(x, y, r).0;
            self.asked = Some(Btn::Mark);
            return EdAction::Redraw;
        }
        if a.contains(x, y) {
            let p = self.pos_at(x, y, r);
            let double = matches!(self.last_click, Some((q, t)) if q == p && crate::clicks::double(t, now));
            self.last_click = Some((p, now));
            self.cur = p;
            self.want_col = None;
            if double {
                self.select_word();
            } else if self.keys.shift {
                if self.anchor.is_none() {
                    self.anchor = Some(p);
                }
            } else {
                self.anchor = Some(p);
            }
            self.dragging = !double;
            return EdAction::Redraw;
        }
        EdAction::None
    }

    fn on_drag(&mut self, x: i32, y: i32, r: Rect) -> bool {
        if !self.dragging {
            return false;
        }
        let a = self.area(r);
        if y < a.y && self.top > 0 {
            self.top -= 1;
        } else if y > a.y + a.h {
            self.top += 1;
        }
        let p = self.pos_at(x, y.clamp(a.y, a.y + a.h - 1), r);
        if p != self.cur {
            self.cur = p;
            return true;
        }
        false
    }

    fn on_release(&mut self) -> bool {
        self.dragging = false;
        false
    }

    fn on_wheel(&mut self, delta: i8, r: Rect) -> bool {
        let rows = self.rows(self.cols(r)).len();
        let old = self.top;
        self.top = (self.top as i32 + delta as i32 * 3).clamp(0, rows.saturating_sub(1) as i32) as usize;
        old != self.top
    }

    fn on_key(&mut self, sc: u8, r: Rect) -> EdAction {
        let Some(key) = self.keys.feed(sc) else { return EdAction::None };
        if let Some((mut pop, word)) = self.spell.take() {
            match pop.key(&key) {
                crate::spell::Pick::Open => self.spell = Some((pop, word)),
                crate::spell::Pick::Close => {}
                crate::spell::Pick::Chosen(ch) => self.apply_spelling(word, ch),
                crate::spell::Pick::Pass => return self.on_key_inner(key, r),
            }
            return EdAction::Redraw;
        }
        if self.find.is_none() && crate::spell::is_suggest_key(&key, self.keys.shift) {
            self.open_spelling(r, self.cur);
            // F7 goes on to the next misspelled word.
            if self.spell.is_none() && key == Key::F(7) {
                if !self.spell_on || !crate::spell::enabled() {
                    return EdAction::Toast(String::from("Spelling is off (the Spelling button, or Settings)"));
                }
                let lines = &self.lines;
                match crate::spell::next_misspelled(lines.len(), |i| &lines[i], self.cur) {
                    Some((l, s, _)) => {
                        self.cur = (l, s);
                        self.anchor = None;
                        self.scroll_to_cursor(r);
                        self.open_spelling(r, self.cur);
                    }
                    None => return EdAction::Toast(String::from("No spelling mistakes found")),
                }
            }
            return EdAction::Redraw;
        }
        self.on_key_inner(key, r)
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn mark_saved(&mut self) {
        self.dirty = false;
    }

    fn encode(&mut self, _ext: &str) -> Result<Vec<u8>, String> {
        let s = self.text();
        Ok(match self.enc {
            Enc::Utf8 => s.into_bytes(),
            Enc::Utf8Bom => {
                let mut v = Vec::from([0xEF, 0xBB, 0xBF]);
                v.extend_from_slice(s.as_bytes());
                v
            }
            Enc::Utf16Le | Enc::Utf16Be => {
                let le = self.enc == Enc::Utf16Le;
                let mut v = if le { Vec::from([0xFF, 0xFE]) } else { Vec::from([0xFE, 0xFF]) };
                for u in s.encode_utf16() {
                    v.extend_from_slice(&if le { u.to_le_bytes() } else { u.to_be_bytes() });
                }
                v
            }
            Enc::Latin1 => s
                .chars()
                .map(|c| {
                    let u = c as u32;
                    if u < 0x80 || (0xA0..0x100).contains(&u) {
                        u as u8
                    } else {
                        CP1252.iter().position(|&x| x as u32 == u).map(|i| 0x80 + i as u8).unwrap_or(b'?')
                    }
                })
                .collect(),
        })
    }

    fn print_pages(&mut self, paper: Paper) -> Vec<Canvas> {
        let (pw, ph) = crate::print::page_pixels(paper, 100);
        let (pw, ph) = (pw as i32, ph as i32);
        let margin = 70;
        let px = 16u8;
        let cw = mono_width(px);
        let lh = 18;
        let cols = ((pw - 2 * margin) / cw).max(10) as usize;
        let per_page = ((ph - 2 * margin) / lh).max(5) as usize;
        let wrap = self.wrap;
        self.wrap = true;
        let rows = self.rows(cols);
        self.wrap = wrap;
        let mut pages = Vec::new();
        for chunk in rows.chunks(per_page) {
            let mut c = Canvas::new(pw as usize, ph as usize);
            c.px.fill(0xFF_FFFF);
            for (k, &(l, s, e)) in chunk.iter().enumerate() {
                let line = &self.lines[l];
                let mut v = 0;
                for &ch in &line[s..e] {
                    if ch != '\t' && ch != ' ' {
                        c.mono_char(margin + v * cw, margin + k as i32 * lh, ch, px, 0);
                    }
                    v += if ch == '\t' { 4 } else { 1 };
                }
            }
            pages.push(c);
        }
        if pages.len() > 1 {
            let n = pages.len();
            for (i, p) in pages.iter_mut().enumerate() {
                let t = format!("{} / {}", i + 1, n);
                p.text_centered(pw / 2, ph - margin / 2 - 8, &t, Size::Small, false, rgb(90, 90, 90));
            }
        }
        pages
    }
}

impl TextEd {
    /// Open spelling suggestions if the word at `p` is misspelled.
    fn open_spelling(&mut self, r: Rect, p: (usize, usize)) {
        if !self.spell_on {
            return;
        }
        let line = &self.lines[p.0];
        let Some((s, e)) = crate::spell::misspelled_at(line, p.1) else { return };
        let word: String = line[s..e].iter().collect();
        // Where the word starts on screen.
        let a = self.area(r);
        let rows = self.rows(self.cols(r));
        let row = self.row_of(&rows, (p.0, s));
        if row < self.top {
            return;
        }
        let (_, rs, _) = rows[row];
        let cw = mono_width(self.px);
        let x = a.x + self.gutter() + (Self::vcol(line, s) as i32 - Self::vcol(line, rs) as i32 - self.left as i32) * cw;
        let y = a.y + 6 + (row - self.top) as i32 * self.line_h();
        self.spell = Some((crate::spell::Popup::new(&word, x, y + self.line_h()), (p.0, s, e)));
    }

    fn apply_spelling(&mut self, (l, s, e): (usize, usize, usize), ch: crate::spell::Choice) {
        if self.lines.get(l).is_none_or(|line| e > line.len()) {
            return;
        }
        if matches!(ch, crate::spell::Choice::Replace(_)) {
            self.snapshot(EditKind::None);
            self.dirty = true;
            self.stamp += 1;
        }
        let mut line = core::mem::take(&mut self.lines[l]);
        let old = line.len();
        let end = crate::spell::apply(&mut line, (s, e), &ch);
        let grew = line.len() as isize - old as isize;
        self.lines[l] = line;
        if self.cur.0 == l && self.cur.1 >= e {
            self.cur.1 = (self.cur.1 as isize + grew) as usize;
        } else if self.cur.0 == l && self.cur.1 > s {
            self.cur.1 = end;
        }
        self.anchor = None;
    }

    fn on_key_inner(&mut self, key: Key, r: Rect) -> EdAction {
        // Typing into the find bar.
        if let Some(f) = &mut self.find {
            let field = if f.in_with { &mut f.with } else { &mut f.what };
            match key {
                Key::Char(ch) => {
                    field.push(ch);
                    return EdAction::Redraw;
                }
                Key::Backspace => {
                    field.pop();
                    return EdAction::Redraw;
                }
                Key::Tab => {
                    f.in_with = !f.in_with;
                    return EdAction::Redraw;
                }
                Key::Enter => {
                    let ok = if f.in_with { self.replace_one() } else { self.find_next(!self.keys.shift) };
                    self.scroll_to_cursor(r);
                    return if ok { EdAction::Redraw } else { EdAction::Toast(String::from("Not found")) };
                }
                Key::Esc => {
                    self.find = None;
                    return EdAction::Redraw;
                }
                Key::Ctrl('v') => {
                    field.push_str(&keys::paste().replace(['\r', '\n'], " "));
                    return EdAction::Redraw;
                }
                _ => {}
            }
        }
        let shift = self.keys.shift;
        let ctrl = self.keys.ctrl;
        let before = self.cur;
        let mut moved = false;
        let (rows_visible, _) = self.view.get();
        match key {
            Key::Char(ch) => {
                self.snapshot(if ch == ' ' { EditKind::None } else { EditKind::Type });
                let mut b = [0u8; 4];
                self.insert_str(ch.encode_utf8(&mut b));
                self.step_out();
            }
            Key::Tab => {
                self.snapshot(EditKind::None);
                self.insert_str("    ");
            }
            Key::Enter => {
                self.snapshot(EditKind::None);
                let indent: String = self.lines[self.cur.0].iter().take_while(|c| **c == ' ' || **c == '\t').collect();
                // (After a line that opens a block, a step further in.)
                let deeper = self.opens.is_some_and(|opens| opens(&self.lines[self.cur.0][..self.cur.1.min(self.lines[self.cur.0].len())]));
                self.insert_str("\n");
                self.insert_str(&indent);
                if deeper {
                    self.insert_str("    ");
                }
            }
            Key::Backspace => {
                self.snapshot(EditKind::Delete);
                // (In a program, among the spaces a line starts with: a step out at a time.)
                let (l, c) = self.cur;
                let in_lead = self.paint.is_some() && self.anchor.is_none_or(|a| a == self.cur) && c >= 4 && c % 4 == 0 && self.lines[l][..c].iter().all(|x| *x == ' ');
                for _ in 0..if in_lead { 4 } else { 1 } {
                    self.backspace();
                }
            }
            Key::Delete => {
                self.snapshot(EditKind::Delete);
                self.delete();
            }
            Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End | Key::PageUp | Key::PageDown => {
                moved = true;
                if !shift {
                    if let Some((a, b)) = self.selection() {
                        if matches!(key, Key::Left | Key::Right) {
                            self.cur = if key == Key::Left { a } else { b };
                            self.anchor = None;
                            self.scroll_to_cursor(r);
                            return EdAction::Redraw;
                        }
                    }
                }
                let (l, c) = self.cur;
                match key {
                    Key::Left if ctrl => {
                        let line = &self.lines[l];
                        let mut i = c;
                        while i > 0 && !is_word(line[i - 1]) {
                            i -= 1;
                        }
                        while i > 0 && is_word(line[i - 1]) {
                            i -= 1;
                        }
                        self.cur = if c == 0 && l > 0 { (l - 1, self.lines[l - 1].len()) } else { (l, i) };
                    }
                    Key::Right if ctrl => {
                        let line = &self.lines[l];
                        let mut i = c;
                        while i < line.len() && is_word(line[i]) {
                            i += 1;
                        }
                        while i < line.len() && !is_word(line[i]) {
                            i += 1;
                        }
                        self.cur = if c == line.len() && l + 1 < self.lines.len() { (l + 1, 0) } else { (l, i) };
                    }
                    Key::Left => self.cur = if c > 0 { (l, c - 1) } else if l > 0 { (l - 1, self.lines[l - 1].len()) } else { (l, c) },
                    Key::Right => self.cur = if c < self.lines[l].len() { (l, c + 1) } else if l + 1 < self.lines.len() { (l + 1, 0) } else { (l, c) },
                    Key::Up => self.move_vert(r, -1),
                    Key::Down => self.move_vert(r, 1),
                    Key::PageUp => self.move_vert(r, -(rows_visible as i32)),
                    Key::PageDown => self.move_vert(r, rows_visible as i32),
                    Key::Home if ctrl => self.cur = (0, 0),
                    Key::End if ctrl => self.cur = (self.lines.len() - 1, self.lines.last().unwrap().len()),
                    Key::Home => {
                        let indent = self.lines[l].iter().take_while(|c| c.is_whitespace()).count();
                        self.cur = (l, if c == indent { 0 } else { indent });
                    }
                    Key::End => self.cur = (l, self.lines[l].len()),
                    _ => {}
                }
                if !matches!(key, Key::Up | Key::Down | Key::PageUp | Key::PageDown) {
                    self.want_col = None;
                }
            }
            Key::Ctrl('s') => return EdAction::Save,
            Key::Ctrl('p') => return EdAction::Print,
            Key::Ctrl('f') | Key::Ctrl('h') => {
                self.toggle_find();
                return EdAction::Redraw;
            }
            Key::Ctrl('a') => {
                self.anchor = Some((0, 0));
                self.cur = (self.lines.len() - 1, self.lines.last().unwrap().len());
            }
            Key::Ctrl('c') | Key::Ctrl('x') => {
                let t = self.selected_text();
                if !t.is_empty() {
                    keys::copy(&t);
                    if key == Key::Ctrl('x') {
                        self.snapshot(EditKind::None);
                        self.delete_selection();
                    }
                }
            }
            Key::Ctrl('v') => {
                let t = keys::paste();
                if !t.is_empty() {
                    self.snapshot(EditKind::None);
                    self.insert_str(&t);
                }
            }
            Key::Ctrl('z') => self.do_undo(),
            Key::Ctrl('y') => self.do_redo(),
            Key::Ctrl('=') => return self.press_button(Btn::Bigger, r),
            Key::Ctrl('-') => return self.press_button(Btn::Smaller, r),
            // (A program's editor: Esc stops what's running before it closes anything, F5 runs.)
            Key::Esc if self.paint.is_some() => {
                self.asked = Some(Btn::Stop);
                return EdAction::Redraw;
            }
            Key::F(5) if self.paint.is_some() => {
                self.asked = Some(Btn::Run);
                return EdAction::Redraw;
            }
            // (And a line at a time: F10 the next line, F11 into what the line calls,
            // Shift+F11 out of the function it's in; F9 marks the caret's line to stop at.)
            Key::F(n @ 9..=11) if self.paint.is_some() => {
                self.asked_line = self.cur.0;
                self.asked = Some(match (n, shift) {
                    (9, _) => Btn::Mark,
                    (10, _) => Btn::Step,
                    (_, false) => Btn::StepIn,
                    (_, true) => Btn::StepOut,
                });
                return EdAction::Redraw;
            }
            Key::F(1) if self.paint.is_some() => {
                self.asked = Some(Btn::Help);
                self.by_key = true;
                return EdAction::Redraw;
            }
            Key::Esc => return EdAction::Close,
            Key::F(3) => {
                if self.find.is_none() {
                    self.toggle_find();
                }
                self.find_next(!shift);
            }
            _ => return EdAction::None,
        }
        if moved {
            if shift {
                if self.anchor.is_none() {
                    self.anchor = Some(before);
                }
            } else {
                self.anchor = None;
            }
        } else if !matches!(key, Key::Ctrl(_) | Key::F(_)) {
            self.anchor = None;
            self.want_col = None;
        }
        self.scroll_to_cursor(r);
        EdAction::Redraw
    }
}
