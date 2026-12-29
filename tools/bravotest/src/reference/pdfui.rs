//! The PDF window's frame as the docs program's own Rust drew it and found presses on it until
//! 29 December 2026 (`apps/docs/src/pdfui.rs`: `buttons`, the frame's part of `draw`, the
//! signature's box, the first part of `on_press`, and of `press_button` what the window then
//! says of itself and what it goes on to do), kept to hold the part that does it now
//! (`apps/docs/src/pdfui.bravo`) to. The canvas only notes what's drawn on it, as the part's
//! strokes; where the window drew its pages, their small pictures and a signature being
//! written, the canvas notes that they go there.
//!
//! One thing here was never the window's: `wrapped`, which says where the buttons go when a
//! row is wider than the window (the Rust let them run out of it). It leaves a row that fits
//! exactly as it was.

use crate::pdfuicheck::wide;
use crate::pdfuifacts::Stroke;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Small,
    Medium,
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

/// How wide words are: made up, the same for the part (`crate::pdfuicheck`).
fn text_width(s: &str, _size: Size, bold: bool) -> i32 {
    wide(s, bold)
}

fn ellipsize(s: &str, max_px: i32, size: Size, bold: bool) -> String {
    if text_width(s, size, bold) <= max_px {
        return String::from(s);
    }
    let mut out = String::new();
    for ch in s.chars() {
        out.push(ch);
        if text_width(&out, size, bold) + text_width("...", size, bold) > max_px {
            out.pop();
            break;
        }
    }
    out + "..."
}

/// A canvas that only notes what's drawn on it.
#[derive(Default)]
pub struct Rec {
    pub strokes: Vec<Stroke>,
}

impl Rec {
    fn note(&mut self, kind: i64, n: [i32; 6], shade: u32, words: &str, big: bool, strong: bool) {
        self.strokes.push(Stroke { kind, a: n[0] as i64, b: n[1] as i64, c: n[2] as i64, d: n[3] as i64, e: n[4] as i64, f: n[5] as i64, shade: shade as i64, words: String::from(words), big, strong });
    }
    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, col: u32) {
        self.note(0, [x, y, w, h, 0, 0], col, "", false, false);
    }
    pub fn round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, col: u32) {
        self.note(1, [x, y, w, h, r, 0], col, "", false, false);
    }
    pub fn fill_rect_alpha(&mut self, x: i32, y: i32, w: i32, h: i32, col: u32, alpha: u32) {
        self.note(3, [x, y, w, h, alpha as i32, 0], col, "", false, false);
    }
    pub fn text(&mut self, x: i32, y: i32, s: &str, size: Size, bold: bool, col: u32) {
        self.note(7, [x, y, 0, 0, 0, 0], col, s, size == Size::Medium, bold);
    }
    pub fn text_centered(&mut self, x: i32, y: i32, s: &str, size: Size, bold: bool, col: u32) {
        self.note(8, [x, y, 0, 0, 0, 0], col, s, size == Size::Medium, bold);
    }
    pub fn set_clip(&mut self, r: Rect) {
        self.note(9, [r.x, r.y, r.w, r.h, 0, 0], 0, "", false, false);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn shadow(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, blur: i32, alpha: u32) {
        self.note(13, [x, y, w, h, r, blur], alpha, "", false, false);
    }
    pub fn reset_clip(&mut self) {
        self.note(14, [0; 6], 0, "", false, false);
    }
    /// What the window drew itself: the pages (30), their small pictures (31), a signature
    /// being written (32), each in its box.
    pub fn own(&mut self, kind: i64, r: Rect) {
        self.note(kind, [r.x, r.y, r.w, r.h, 0, 0], 0, "", false, false);
    }
}

pub const INK: u32 = rgb(32, 36, 44);
pub const DIM: u32 = rgb(106, 112, 124);
pub const BTN: u32 = rgb(234, 237, 242);
const ACCENT: u32 = rgb(200, 40, 40);
pub const TOOL_H: i32 = 96;
const STATUS_H: i32 = 28;
const SIDE_W: i32 = 150;
const COLORS: [u32; 5] = [rgb(20, 20, 20), rgb(30, 60, 170), rgb(200, 30, 30), rgb(20, 130, 60), rgb(255, 220, 0)];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Text,
    Draw,
    Highlight,
    Sign,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Btn {
    Back,
    Save,
    SaveAs,
    Print,
    ZoomOut,
    ZoomIn,
    Fit,
    Undo,
    Tool(Tool),
    Color(usize),
    TurnLeft,
    TurnRight,
    MoveUp,
    MoveDown,
    Delete,
    AddPage,
    AddPdf,
    AddPhotos,
}

/// What of the window the frame shows, and what its buttons go by.
#[derive(Clone)]
pub struct PdfEd {
    pub zoom: f32,
    pub fit: bool,
    pub current: usize,
    pub pages: usize,
    pub tool: Tool,
    pub color: usize,
    pub dirty: bool,
    pub pad: bool,
    pub note: Option<String>,
    /// A signature is kept; there's a line written in the signature's box.
    pub signature: bool,
    pub written: bool,
}

/// What the window went on to do about a press, beyond what it says of itself afterwards
/// (which `press` changes here as the window's Rust changed it): what was done to the
/// pages, the file, the signature being written, told and not done.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Did {
    /// Drawn again, and nothing more.
    Redraw,
    /// The press was looked into as one on the pages; as one on the strip of small pages.
    Pages,
    Side,
    Close,
    Save,
    SaveAs,
    Print,
    Undo,
    /// The pages bigger (true) or smaller, about where they're looked at.
    Zoom(bool),
    /// The pages' place held to what there is, now that they're fitted.
    Fit,
    /// A tool taken: nothing stays chosen.
    Tool,
    /// The ink given to what's chosen, too.
    Ink(usize),
    Turn(i32),
    Move(i32),
    Delete(String),
    /// A blank page put in at this place (from 0).
    AddPage(usize, String),
    AddPdf,
    AddPhotos,
    Message(String),
    Toast(String),
    /// Of a signature: a line begun at the press, what's written cleared, what's written
    /// taken as the signature.
    Write,
    Clear,
    Use,
}

/// What a press landed on, as far as the frame goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Landed {
    /// With the signature's box open: the place to write, Clear, Cancel, Use this, or
    /// nothing of the box's.
    Write,
    Clear,
    Cancel,
    Use,
    Beside,
    Button(Btn),
    /// The strip of small pages.
    Side,
    /// A page, or beside the pages: the window looked into it itself.
    Pages,
}

pub fn button(c: &mut Rec, b: Rect, label: &str, primary: bool, accent: u32) {
    c.round_rect(b.x, b.y, b.w, b.h, 9, if primary { accent } else { BTN });
    c.text_centered(b.x + b.w / 2, b.y + b.h / 2 - 9, label, Size::Small, true, if primary { rgb(255, 255, 255) } else { INK });
}

/// The buttons on as many lines as the window's width needs: each row goes along from the
/// left, and one that would pass the window's right edge (ten dots short of it) begins
/// another line, 45 dots lower, without the gap that set it apart. "-" and "+" stay on one
/// line (the size is written between them), and so do the five inks. The lower row begins
/// under the upper one's last line.
pub fn wrapped(all: Vec<(Btn, Rect, &'static str)>, r: Rect) -> Vec<(Btn, Rect, &'static str)> {
    let (left, edge) = (r.x + 10, r.x + r.w - 10);
    let mut out: Vec<(Btn, Rect, &'static str)> = Vec::new();
    let (mut x, mut y) = (left, r.y + 7);
    let mut row = r.y + 7;
    // (Where the button before this one ended in the Rust's row, with the space after it.)
    let mut was = left;
    for (k, &(b, br, label)) in all.iter().enumerate() {
        if br.y != row {
            (row, x, y, was) = (br.y, left, y + 45, left);
        }
        let gap = br.x - was;
        // (What has to fit on the line with it: to the end of what stays with it.)
        let last = match b {
            Btn::ZoomOut => k + 1,
            Btn::Color(0) => k + 4,
            _ => k,
        };
        let needs = all[last].1.x + all[last].1.w - br.x;
        let stays = matches!(b, Btn::ZoomIn) || matches!(b, Btn::Color(n) if n > 0);
        let mut at = x + gap;
        if !stays && x > left && at + needs > edge {
            y += 45;
            at = left;
        }
        out.push((b, Rect::new(at, y, br.w, br.h), label));
        // (The space after it; what more sets the next one's group apart is that one's gap.)
        let space = match b {
            Btn::Color(_) => 4,
            _ if br.y == r.y + 7 => 6,
            _ => 5,
        };
        x = at + br.w + space;
        was = br.x + br.w + space;
    }
    out
}

impl PdfEd {
    /// How tall the buttons' part of the window is, for buttons on these lines.
    pub fn tool_h(buttons: &[(Btn, Rect, &'static str)], r: Rect) -> i32 {
        buttons.last().map_or(TOOL_H, |b| b.1.y + 44 - r.y)
    }

    pub fn main_area(r: Rect, tool_h: i32) -> Rect {
        Rect::new(r.x + SIDE_W, r.y + tool_h, r.w - SIDE_W, r.h - tool_h - STATUS_H)
    }

    pub fn buttons(&self, r: Rect) -> Vec<(Btn, Rect, &'static str)> {
        let row1: [(Btn, &str); 8] = [(Btn::Back, "< PDFs"), (Btn::Save, "Save"), (Btn::SaveAs, "Save as"), (Btn::Print, "Print"), (Btn::Undo, "Undo"), (Btn::ZoomOut, "-"), (Btn::ZoomIn, "+"), (Btn::Fit, "Fit width")];
        let row2: [(Btn, &str); 18] = [
            (Btn::Tool(Tool::Select), "Select"),
            (Btn::Tool(Tool::Text), "Text"),
            (Btn::Tool(Tool::Draw), "Draw"),
            (Btn::Tool(Tool::Highlight), "Highlight"),
            (Btn::Tool(Tool::Sign), "Sign"),
            (Btn::Color(0), ""),
            (Btn::Color(1), ""),
            (Btn::Color(2), ""),
            (Btn::Color(3), ""),
            (Btn::Color(4), ""),
            (Btn::TurnLeft, "Turn left"),
            (Btn::TurnRight, "Turn right"),
            (Btn::MoveUp, "Up"),
            (Btn::MoveDown, "Down"),
            (Btn::Delete, "Delete page"),
            (Btn::AddPage, "Add page"),
            (Btn::AddPdf, "Add PDF"),
            (Btn::AddPhotos, "Add photos"),
        ];
        let mut v = Vec::new();
        let mut x = r.x + 10;
        for (b, l) in row1 {
            let w = match b {
                Btn::ZoomOut | Btn::ZoomIn => 34,
                _ => text_width(l, Size::Small, true) + 24,
            };
            if matches!(b, Btn::Undo | Btn::ZoomOut) {
                x += 14;
            }
            if b == Btn::ZoomIn {
                x += 62;
            }
            v.push((b, Rect::new(x, r.y + 7, w, 34), l));
            x += w + 6;
        }
        let mut x = r.x + 10;
        for (b, l) in row2 {
            let w = match b {
                Btn::Color(_) => 28,
                _ => text_width(l, Size::Small, true) + 22,
            };
            if matches!(b, Btn::Color(0) | Btn::TurnLeft | Btn::AddPdf) {
                x += 12;
            }
            v.push((b, Rect::new(x, r.y + 52, w, 34), l));
            x += w + if matches!(b, Btn::Color(_)) { 4 } else { 5 };
        }
        v
    }

    pub fn sig_box(r: Rect) -> Rect {
        let w = 520.min(r.w - 40);
        Rect::new(r.x + (r.w - w) / 2, r.y + (r.h - 300) / 2, w, 300)
    }
    pub fn sig_area(r: Rect) -> Rect {
        let b = Self::sig_box(r);
        Rect::new(b.x + 20, b.y + 54, b.w - 40, 170)
    }
    pub fn sig_buttons(r: Rect) -> [Rect; 3] {
        let b = Self::sig_box(r);
        [Rect::new(b.x + b.w - 20 - 120, b.y + b.h - 56, 120, 38), Rect::new(b.x + b.w - 20 - 120 - 10 - 90, b.y + b.h - 56, 90, 38), Rect::new(b.x + 20, b.y + b.h - 56, 90, 38)]
    }

    /// The window drawn, with its buttons where they're handed in (`buttons`, or those
    /// `wrapped`) and the buttons' part as tall as they need.
    pub fn draw(&self, c: &mut Rec, r: Rect, buttons: &[(Btn, Rect, &'static str)]) {
        let tool_h = Self::tool_h(buttons, r);
        let a = Self::main_area(r, tool_h);
        c.fill_rect(r.x, r.y, r.w, r.h, rgb(226, 228, 233));
        // Pages.
        c.set_clip(a);
        let z = self.zoom;
        c.own(30, a);
        if self.pages == 0 {
            c.text_centered(a.x + a.w / 2, a.y + a.h / 2 - 20, "This PDF has no pages yet.", Size::Medium, true, INK);
            c.text_centered(a.x + a.w / 2, a.y + a.h / 2 + 12, "Use Add photos or Add PDF (above) to put pages in.", Size::Small, false, DIM);
        }
        c.reset_clip();
        c.set_clip(r);
        // Thumbnails.
        let side = Rect::new(r.x, a.y, SIDE_W, a.h);
        c.fill_rect(side.x, side.y, side.w, side.h, rgb(240, 241, 244));
        c.fill_rect(side.x + side.w - 1, side.y, 1, side.h, rgb(214, 218, 226));
        c.set_clip(side);
        c.own(31, side);
        c.reset_clip();
        c.set_clip(r);
        // Toolbar.
        c.fill_rect(r.x, r.y, r.w, tool_h, rgb(244, 246, 250));
        c.fill_rect(r.x, r.y + tool_h - 1, r.w, 1, rgb(220, 224, 232));
        for &(b, br, label) in buttons {
            let on = matches!(b, Btn::Tool(t) if t == self.tool) || matches!(b, Btn::Color(k) if k == self.color) || (b == Btn::Fit && self.fit);
            let primary = b == Btn::Save && self.dirty;
            c.round_rect(br.x, br.y, br.w, br.h, 7, if on { rgb(90, 140, 230) } else { rgb(216, 220, 228) });
            let bg = if primary { ACCENT } else if on && !matches!(b, Btn::Color(_)) { rgb(214, 226, 248) } else { rgb(255, 255, 255) };
            c.round_rect(br.x + if on { 2 } else { 1 }, br.y + if on { 2 } else { 1 }, br.w - if on { 4 } else { 2 }, br.h - if on { 4 } else { 2 }, 6, bg);
            match b {
                Btn::Color(k) => c.round_rect(br.x + 6, br.y + 7, br.w - 12, br.h - 14, 4, COLORS[k]),
                _ => c.text_centered(br.x + br.w / 2, br.y + 9, label, Size::Small, true, if primary { rgb(255, 255, 255) } else { INK }),
            }
            if b == Btn::ZoomOut {
                c.text_centered(br.x + br.w + 34, br.y + 9, &format!("{}%", (z * 100.0 + 0.5) as i32), Size::Small, true, INK);
            }
        }
        // Status bar.
        let sy = r.y + r.h - STATUS_H;
        c.fill_rect(r.x, sy, r.w, STATUS_H, rgb(244, 246, 250));
        c.fill_rect(r.x, sy, r.w, 1, rgb(220, 224, 232));
        let hint = match self.tool {
            Tool::Select => "Click something you added to choose it, drag to move it, Delete to remove it",
            Tool::Text => "Click on the page where the text should go, then type (Esc when done)",
            Tool::Draw => "Hold the mouse button and draw",
            Tool::Highlight => "Drag over what you want to highlight",
            Tool::Sign => "Click where your signature should go (press Sign again for a new one)",
        };
        let mut s = format!("Page {} of {}     {}", (self.current + 1).min(self.pages.max(1)), self.pages, hint);
        if let Some(n) = &self.note {
            s = format!("{}     {}", n, s);
        }
        c.text(r.x + 14, sy + 6, &ellipsize(&s, r.w - 28, Size::Small, false), Size::Small, false, DIM);
        // Signature pad.
        if self.pad {
            c.fill_rect_alpha(r.x, r.y, r.w, r.h, 0, 110);
            let b = Self::sig_box(r);
            c.shadow(b.x, b.y + 6, b.w, b.h, 14, 22, 100);
            c.round_rect(b.x, b.y, b.w, b.h, 14, rgb(255, 255, 255));
            c.text(b.x + 20, b.y + 18, "Sign with the mouse in the box", Size::Medium, true, INK);
            let ar = Self::sig_area(r);
            c.round_rect(ar.x, ar.y, ar.w, ar.h, 8, rgb(248, 249, 252));
            c.fill_rect(ar.x + 20, ar.y + ar.h - 40, ar.w - 40, 1, rgb(180, 186, 196));
            c.own(32, ar);
            let [use_b, cancel_b, clear_b] = Self::sig_buttons(r);
            button(c, use_b, "Use this", true, ACCENT);
            button(c, cancel_b, "Cancel", false, ACCENT);
            button(c, clear_b, "Clear", false, ACCENT);
        }
    }

    /// What a press landed on: the first part of the window's `on_press`, as far as it's the
    /// frame's (what the window then did with it is its own still).
    pub fn on_press(&self, x: i32, y: i32, r: Rect, buttons: &[(Btn, Rect, &'static str)]) -> Landed {
        if self.pad {
            let ar = Self::sig_area(r);
            let [use_b, cancel_b, clear_b] = Self::sig_buttons(r);
            return if ar.contains(x, y) {
                Landed::Write
            } else if clear_b.contains(x, y) {
                Landed::Clear
            } else if cancel_b.contains(x, y) {
                Landed::Cancel
            } else if use_b.contains(x, y) {
                Landed::Use
            } else {
                Landed::Beside
            };
        }
        if let Some((b, _, _)) = buttons.iter().find(|(_, br, _)| br.contains(x, y)) {
            return Landed::Button(*b);
        }
        if x < r.x + SIDE_W && y > r.y + Self::tool_h(buttons, r) {
            return Landed::Side;
        }
        Landed::Pages
    }

    /// A press, as far as the frame and the buttons go: `on_press` down to where it looked
    /// into the pages, with `press_button`. What the window says of itself afterwards (the
    /// tool, the ink, fitted or not, the signature's box, whether there's a signature) is
    /// changed here as it was there; what it did to the pages and the file is told.
    pub fn press(&mut self, x: i32, y: i32, r: Rect, buttons: &[(Btn, Rect, &'static str)]) -> (Option<Btn>, Did) {
        if self.pad {
            let ar = Self::sig_area(r);
            let [use_b, cancel_b, clear_b] = Self::sig_buttons(r);
            if ar.contains(x, y) {
                return (None, Did::Write);
            } else if clear_b.contains(x, y) {
                return (None, Did::Clear);
            } else if cancel_b.contains(x, y) {
                self.pad = false;
                if !self.signature {
                    self.tool = Tool::Select;
                }
            } else if use_b.contains(x, y) && self.written {
                self.signature = true;
                self.pad = false;
                self.tool = Tool::Sign;
                return (None, Did::Use);
            }
            return (None, Did::Redraw);
        }
        if let Some((b, _, _)) = buttons.iter().find(|(_, br, _)| br.contains(x, y)) {
            return (Some(*b), self.press_button(*b));
        }
        if x < r.x + SIDE_W && y > r.y + Self::tool_h(buttons, r) {
            return (None, Did::Side);
        }
        (None, Did::Pages)
    }

    pub fn press_button(&mut self, b: Btn) -> Did {
        let n = self.pages;
        let cur = self.current.min(n.saturating_sub(1));
        match b {
            Btn::Back => return Did::Close,
            Btn::Save => return if n == 0 { Did::Message(String::from("Add some pages first.")) } else { Did::Save },
            Btn::SaveAs => return if n == 0 { Did::Message(String::from("Add some pages first.")) } else { Did::SaveAs },
            Btn::Print => return Did::Print,
            Btn::Undo => return Did::Undo,
            Btn::ZoomOut | Btn::ZoomIn => {
                self.fit = false;
                return Did::Zoom(b == Btn::ZoomIn);
            }
            Btn::Fit => {
                self.fit = true;
                return Did::Fit;
            }
            Btn::Tool(t) => {
                if t == Tool::Sign && (!self.signature || self.tool == Tool::Sign) {
                    self.pad = true;
                }
                self.tool = t;
                return Did::Tool;
            }
            Btn::Color(k) => {
                self.color = k;
                return Did::Ink(k);
            }
            Btn::TurnLeft | Btn::TurnRight if n > 0 => return Did::Turn(if b == Btn::TurnLeft { 270 } else { 90 }),
            Btn::MoveUp if cur > 0 => return Did::Move(-1),
            Btn::MoveDown if cur + 1 < n => return Did::Move(1),
            Btn::Delete if n > 1 => return Did::Delete(format!("Page {} deleted (Undo brings it back)", cur + 1)),
            Btn::Delete => return Did::Toast(String::from("A PDF needs at least one page")),
            Btn::AddPage => {
                // A blank page after the one in view.
                let pos = if n == 0 { 0 } else { cur + 1 };
                return Did::AddPage(pos, format!("A blank page added, as page {}", pos + 1));
            }
            Btn::AddPdf => return Did::AddPdf,
            Btn::AddPhotos => return Did::AddPhotos,
            _ => {}
        }
        Did::Redraw
    }
}
