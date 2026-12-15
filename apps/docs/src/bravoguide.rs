//! Bravo's guide, shown in Bravo itself (the Help button, F1).
//!
//! The words are `docs/bravo-guide.md`, the same file the project's documents have, built
//! into the program: headings, paragraphs, lists and programs, which is all of Markdown the
//! guide uses. `tools/bravotest` holds every program in it to the checker and every word of
//! the language to being in it, so what's read here is true of the Bravo it's read in.
//!
//! It's read with the wheel; a click on a line of its contents goes to that part, a click
//! on a program copies it (to be put into one's own with Ctrl+V), and F1 in the program
//! goes to the word the caret is on.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::docshell::{DIM, INK};
use crate::gfx::{mono_width, rgb, Canvas, Rect, Size};

const TEXT: &str = include_str!("../../../docs/bravo-guide.md");

const LINK: u32 = rgb(36, 112, 196);
const CODE_BG: u32 = rgb(240, 243, 248);
const FOUND_BG: u32 = rgb(255, 244, 200);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Title,
    Heading,
    Text,
    Bullet,
    /// A line of a program (which program: for copying all of it).
    Code(usize),
    /// A line of the contents: the heading it goes to.
    Link(usize),
    Gap,
}

/// A piece of the guide as it's written: a heading, a paragraph, a list's item, a program's
/// line.
struct Block {
    kind: Kind,
    text: String,
}

/// A row as it's drawn: which block it's from, its words, and where it is down the guide.
struct Row {
    block: usize,
    kind: Kind,
    text: String,
    y: i32,
    h: i32,
}

pub struct Guide {
    blocks: Vec<Block>,
    /// Each program in the guide, whole.
    programs: Vec<String>,
    /// How far down it's scrolled, in dots.
    top: i32,
    /// The block last looked up (shown on a pale ground).
    found: Option<usize>,
    /// The rows at the width last drawn at, and how tall they are in all.
    laid: RefCell<Option<(i32, Vec<Row>, i32)>>,
}

/// A line's words without the marks Markdown puts round code and strong words.
fn plain(s: &str) -> String {
    s.replace('`', "").replace("**", "")
}

impl Guide {
    pub fn new() -> Guide {
        let mut blocks: Vec<Block> = Vec::new();
        let mut programs: Vec<String> = Vec::new();
        let mut para = String::new();
        let mut in_code = false;
        let flush = |para: &mut String, blocks: &mut Vec<Block>| {
            if !para.is_empty() {
                let (kind, text) = match para.strip_prefix("- ") {
                    Some(item) => (Kind::Bullet, plain(item)),
                    None => (Kind::Text, plain(para)),
                };
                blocks.push(Block { kind, text });
                para.clear();
            }
        };
        for line in TEXT.lines() {
            if line.trim_start().starts_with("```") {
                flush(&mut para, &mut blocks);
                if !in_code {
                    programs.push(String::new());
                } else {
                    blocks.push(Block { kind: Kind::Gap, text: String::new() });
                }
                in_code = !in_code;
                continue;
            }
            if in_code {
                let n = programs.len() - 1;
                programs[n].push_str(line);
                programs[n].push('\n');
                blocks.push(Block { kind: Kind::Code(n), text: String::from(line) });
                continue;
            }
            if let Some(title) = line.strip_prefix("# ") {
                flush(&mut para, &mut blocks);
                blocks.push(Block { kind: Kind::Title, text: plain(title) });
            } else if let Some(heading) = line.strip_prefix("## ") {
                flush(&mut para, &mut blocks);
                blocks.push(Block { kind: Kind::Heading, text: plain(heading) });
            } else if line.trim().is_empty() {
                flush(&mut para, &mut blocks);
            } else if line.starts_with("- ") {
                flush(&mut para, &mut blocks);
                para.push_str(line);
            } else {
                // (A paragraph's or an item's next line.)
                if !para.is_empty() {
                    para.push(' ');
                }
                para.push_str(line.trim());
            }
        }
        flush(&mut para, &mut blocks);
        // The contents, after the title's first paragraph: every heading, to click on.
        let headings: Vec<(usize, String)> = blocks.iter().enumerate().filter(|(_, b)| b.kind == Kind::Heading).map(|(k, b)| (k, b.text.clone())).collect();
        let at = blocks.iter().position(|b| b.kind == Kind::Heading).unwrap_or(blocks.len());
        let mut contents: Vec<Block> = Vec::new();
        for (k, text) in &headings {
            contents.push(Block { kind: Kind::Link(k + headings.len() + 1), text: text.clone() });
        }
        contents.push(Block { kind: Kind::Gap, text: String::new() });
        blocks.splice(at..at, contents);
        Guide { blocks, programs, top: 0, found: None, laid: RefCell::new(None) }
    }

    /// The rows at this width (worked out once for each width).
    fn rows<R>(&self, wide: i32, with: impl FnOnce(&[Row], i32) -> R) -> R {
        let mut laid = self.laid.borrow_mut();
        if laid.as_ref().is_none_or(|l| l.0 != wide) {
            let mut rows: Vec<Row> = Vec::new();
            let mut y = 0;
            for (k, b) in self.blocks.iter().enumerate() {
                match b.kind {
                    Kind::Title => {
                        rows.push(Row { block: k, kind: b.kind, text: b.text.clone(), y, h: 34 });
                        y += 34;
                    }
                    Kind::Heading => {
                        y += 14;
                        rows.push(Row { block: k, kind: b.kind, text: b.text.clone(), y, h: 28 });
                        y += 28;
                    }
                    Kind::Text | Kind::Bullet => {
                        let indent = if b.kind == Kind::Bullet { 18 } else { 0 };
                        for (n, line) in theos_app::text::wrap_lines(&b.text, (wide - indent).max(80), 60).into_iter().enumerate() {
                            // (Only an item's first row has its dot.)
                            let kind = if n == 0 { b.kind } else { Kind::Text };
                            let text = if b.kind == Kind::Bullet && n > 0 { format!("\u{1}{}", line) } else { line };
                            rows.push(Row { block: k, kind, text, y, h: 22 });
                            y += 22;
                        }
                        y += if b.kind == Kind::Bullet { 2 } else { 8 };
                    }
                    Kind::Code(_) => {
                        rows.push(Row { block: k, kind: b.kind, text: b.text.clone(), y, h: 20 });
                        y += 20;
                    }
                    Kind::Link(_) => {
                        rows.push(Row { block: k, kind: b.kind, text: b.text.clone(), y, h: 22 });
                        y += 22;
                    }
                    Kind::Gap => y += 10,
                }
            }
            *laid = Some((wide, rows, y + 20));
        }
        let (_, rows, tall) = laid.as_ref().unwrap();
        with(rows, *tall)
    }

    pub fn draw(&self, c: &mut Canvas, r: Rect) {
        let wide = wide(r);
        let top = self.top;
        let found = self.found;
        self.rows(wide, |rows, tall| {
            for row in rows {
                let y = r.y + row.y - top;
                if y + row.h < r.y || y > r.y + r.h {
                    continue;
                }
                if found == Some(row.block) {
                    c.fill_rect(r.x - 4, y - 1, wide + 8, row.h, FOUND_BG);
                }
                match row.kind {
                    Kind::Title => {
                        c.text(r.x, y + 2, &row.text, Size::Medium, true, INK);
                    }
                    Kind::Heading => {
                        c.text(r.x, y + 2, &row.text, Size::Small, true, LINK);
                        c.fill_rect(r.x, y + 25, wide, 1, rgb(214, 219, 228));
                    }
                    Kind::Text => {
                        // (A list item's later rows stand in under its first.)
                        match row.text.strip_prefix('\u{1}') {
                            Some(rest) => c.text(r.x + 18, y, rest, Size::Small, false, INK),
                            None => c.text(r.x, y, &row.text, Size::Small, false, INK),
                        };
                    }
                    Kind::Bullet => {
                        c.circle(r.x + 6, y + 11, 2, DIM);
                        c.text(r.x + 18, y, &row.text, Size::Small, false, INK);
                    }
                    Kind::Code(_) => {
                        if found != Some(row.block) {
                            c.fill_rect(r.x, y, wide, row.h, CODE_BG);
                        }
                        let cw = mono_width(16);
                        for (i, ch) in row.text.chars().enumerate() {
                            if ch != ' ' && (i as i32 + 1) * cw < wide {
                                c.mono_char(r.x + 8 + i as i32 * cw, y + 1, ch, 16, INK);
                            }
                        }
                    }
                    Kind::Link(_) => {
                        c.text(r.x + 10, y, &row.text, Size::Small, false, LINK);
                    }
                    Kind::Gap => {}
                }
            }
            // How far down it is, at the right.
            if tall > r.h {
                let bar = (r.h * r.h / tall).max(24);
                let at = (r.h - bar) * top / (tall - r.h).max(1);
                c.round_rect(r.x + r.w - 6, r.y + at, 5, bar, 2, rgb(190, 196, 208));
            }
        });
    }

    fn scroll_to(&mut self, y: i32, tall: i32, room: i32) {
        self.top = y.clamp(0, (tall - room).max(0));
    }

    pub fn on_wheel(&mut self, delta: i8, r: Rect) {
        let tall = self.rows(wide(r), |_, tall| tall);
        // (Towards the person: further down the guide.)
        let to = self.top + if delta < 0 { -66 } else { 66 };
        self.scroll_to(to, tall, r.h);
    }

    /// A press at (x, y): a line of the contents goes to its part; a program is given back
    /// whole, to be copied.
    pub fn on_press(&mut self, x: i32, y: i32, r: Rect) -> Option<String> {
        if !r.contains(x, y) {
            return None;
        }
        let at = y - r.y + self.top;
        let hit = self.rows(wide(r), |rows, tall| rows.iter().find(|row| at >= row.y && at < row.y + row.h).map(|row| (row.kind, tall)));
        match hit {
            Some((Kind::Link(block), tall)) => {
                let to = self.rows(wide(r), |rows, _| rows.iter().find(|row| row.block == block).map(|row| row.y));
                if let Some(to) = to {
                    self.scroll_to(to - 6, tall, r.h);
                    self.found = None;
                }
                None
            }
            Some((Kind::Code(n), _)) => self.programs.get(n).cloned(),
            _ => None,
        }
    }

    /// Go to what the guide says about a word (the one the caret is on). False: it says
    /// nothing of it.
    pub fn look_up(&mut self, word: &str, r: Rect) -> bool {
        let word = word.trim();
        if word.is_empty() {
            return false;
        }
        // The words that are in no list of their own: the part of the guide each is in.
        const PARTS: [(&str, &str); 35] = [
            ("let", "Names and values"),
            ("var", "Names and values"),
            ("if", "Deciding and repeating"),
            ("then", "Deciding and repeating"),
            ("else", "Deciding and repeating"),
            ("while", "Deciding and repeating"),
            ("repeat", "Deciding and repeating"),
            ("times", "Deciding and repeating"),
            ("for", "Deciding and repeating"),
            ("each", "Deciding and repeating"),
            ("step", "Deciding and repeating"),
            ("leave", "Deciding and repeating"),
            ("skip", "Deciding and repeating"),
            ("end", "Start here"),
            ("list", "Lists and tables"),
            ("table", "Lists and tables"),
            ("change", "Lists and tables"),
            ("have", "Something that might be nothing"),
            ("maybe", "Something that might be nothing"),
            ("nothing", "Something that might be nothing"),
            ("record", "Records and choices"),
            ("choice", "Records and choices"),
            ("when", "Records and choices"),
            ("function", "Functions"),
            ("return", "Functions"),
            ("returns", "Functions"),
            ("fail", "Functions"),
            ("try", "Functions"),
            ("any", "Functions"),
            ("from", "Questions asked of lists"),
            ("where", "Questions asked of lists"),
            ("select", "Questions asked of lists"),
            ("use", "Sub-languages"),
            ("app", "Apps"),
            ("together", "Several things at once"),
        ];
        // A word's own line in the lists of every word first ("circle(x, y, radius): ...":
        // the names before the colon are what the line is about); then its part.
        let about = |b: &Block| {
            let head = b.text.split(": ").next().unwrap_or("");
            b.kind == Kind::Bullet && head.split([',', ' ']).any(|name| name == word || name.strip_prefix(word).is_some_and(|rest| rest.starts_with('(')))
        };
        let part = PARTS.iter().find(|p| p.0 == word).map(|p| p.1);
        let lower = word.to_lowercase();
        let found = match part {
            Some(part) => self.blocks.iter().position(|b| b.kind == Kind::Heading && b.text == part),
            None => self.blocks.iter().position(about).or_else(|| self.blocks.iter().position(|b| b.kind == Kind::Heading && b.text.to_lowercase().split(' ').any(|w| w == lower))),
        };
        let Some(block) = found else { return false };
        let (to, tall) = self.rows(wide(r), |rows, tall| (rows.iter().find(|row| row.block == block).map_or(0, |row| row.y), tall));
        self.scroll_to(to - 40, tall, r.h);
        self.found = Some(block);
        true
    }
}

/// How wide the guide's words run in a place: not so wide that a line is hard to follow.
fn wide(r: Rect) -> i32 {
    (r.w - 16).clamp(120, 880)
}
