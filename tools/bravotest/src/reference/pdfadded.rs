//! What's added to a PDF's page in its window (words, a line drawn, a highlight, a
//! signature): which of them a place is on, the box round one, what a press on a page begins
//! by the tool in hand, what letting go of a highlight makes, what a key types into words,
//! and a signature taken from its box and put on a page, as the docs program's own Rust
//! worked them out until 29 December 2026, late (`apps/docs/src/pdfui.rs`: `overlay_hit`,
//! `overlay_box`, `press_pages`, `on_release`, the typing in `on_key`, `finish_text`, and of
//! `asked` the signature taken), kept to hold the part that does it now
//! (`apps/docs/src/pdfui.bravo`) to. What the window did to its file is told and not done.

#[derive(Clone, Debug, PartialEq)]
pub enum Overlay {
    Text { x: f32, y: f32, size: f32, color: u32, text: String },
    Ink { strokes: Vec<Vec<(f32, f32)>>, width: f32, color: u32 },
    Highlight { x0: f32, y0: f32, x1: f32, y1: f32, color: u32 },
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

pub const COLORS: [u32; 5] = [rgb(20, 20, 20), rgb(30, 60, 170), rgb(200, 30, 30), rgb(20, 130, 60), rgb(255, 220, 0)];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Text,
    Draw,
    Highlight,
    Sign,
}

/// What a press on a page began.
#[derive(Clone, Debug, PartialEq)]
pub enum Began {
    /// Something chosen, and its moving begun.
    Move(usize),
    /// Nothing chosen any more.
    Nothing,
    /// Words there already, to type into.
    Edit(usize),
    /// New words: where, how big, their colour.
    Words(f32, f32, f32, u32),
    /// A line begun; a highlight's box.
    Ink,
    Box,
    /// The signature put on the page: its lines, how thick, its colour.
    Signed(Vec<Vec<(f32, f32)>>, f32, u32),
    /// The signature's box opened.
    Pad,
}

pub fn overlay_hit(overlays: &[Overlay], pt: (f32, f32)) -> Option<usize> {
    for (k, o) in overlays.iter().enumerate().rev() {
        let hit = match o {
            Overlay::Text { x, y, size, text, .. } => {
                let lines = text.split('\n').count() as f32;
                let w = text.split('\n').map(|l| l.chars().count()).max().unwrap_or(1) as f32 * size * 0.55;
                pt.0 >= *x - 4.0 && pt.0 <= x + w.max(20.0) + 4.0 && pt.1 <= y + size && pt.1 >= y - size * 1.2 * (lines - 1.0) - size * 0.3
            }
            Overlay::Highlight { x0, y0, x1, y1, .. } => pt.0 >= x0.min(*x1) && pt.0 <= x0.max(*x1) && pt.1 >= y0.min(*y1) && pt.1 <= y0.max(*y1),
            Overlay::Ink { strokes, width, .. } => strokes.iter().flatten().any(|&(x, y)| (x - pt.0).abs() < width + 6.0 && (y - pt.1).abs() < width + 6.0),
        };
        if hit {
            return Some(k);
        }
    }
    None
}

pub fn overlay_box(o: &Overlay) -> (f32, f32, f32, f32) {
    match o {
        Overlay::Text { x, y, size, text, .. } => {
            let lines = text.split('\n').count().max(1) as f32;
            let w = text.split('\n').map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f32 * size * 0.55;
            (*x, y + size, x + w, y - size * 1.2 * (lines - 1.0) - size * 0.3)
        }
        Overlay::Highlight { x0, y0, x1, y1, .. } => (*x0, *y0, *x1, *y1),
        Overlay::Ink { strokes, .. } => {
            let pts: Vec<&(f32, f32)> = strokes.iter().flatten().collect();
            let x0 = pts.iter().map(|p| p.0).fold(f32::MAX, f32::min);
            let x1 = pts.iter().map(|p| p.0).fold(f32::MIN, f32::max);
            let y0 = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            let y1 = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
            (x0, y0, x1, y1)
        }
    }
}

/// A press on a page (`press_pages`, once the page and the place on it were found): by the
/// tool in hand, with the ink (from 0) and the signature if there's one.
pub fn press_pages(overlays: &[Overlay], tool: Tool, color: usize, signature: Option<&Vec<Vec<(f32, f32)>>>, pt: (f32, f32)) -> Began {
    let col = COLORS[color];
    match tool {
        Tool::Select => match overlay_hit(overlays, pt) {
            Some(k) => Began::Move(k),
            None => Began::Nothing,
        },
        Tool::Text => {
            if let Some(k) = overlay_hit(overlays, pt).filter(|&k| matches!(overlays[k], Overlay::Text { .. })) {
                Began::Edit(k)
            } else {
                let col = if color == 4 { COLORS[0] } else { col };
                Began::Words(pt.0, pt.1 - 10.0, 14.0, col)
            }
        }
        Tool::Draw => Began::Ink,
        Tool::Highlight => Began::Box,
        Tool::Sign => {
            if let Some(sig) = signature {
                let w = 150.0;
                let strokes: Vec<Vec<(f32, f32)>> = sig.iter().map(|s| s.iter().map(|&(u, v)| (pt.0 - w / 2.0 + u * w, pt.1 + 20.0 + v * w)).collect()).collect();
                let c = if color == 4 { COLORS[1] } else { col };
                Began::Signed(strokes, 1.6, c)
            } else {
                Began::Pad
            }
        }
    }
}

/// Letting go of a highlight's box (`on_release`): the highlight's colour, or nothing where
/// the box is too small to be one.
pub fn release_box(color: usize, a: (f32, f32), b: (f32, f32)) -> Option<u32> {
    if (a.0 - b.0).abs() > 2.0 && (a.1 - b.1).abs() > 2.0 {
        Some(if color == 0 { COLORS[4] } else { COLORS[color] })
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    Esc,
    /// Ctrl+V.
    Paste,
    /// Any other.
    Other,
}

/// A key while words are typed onto a page (`on_key`): whether it's taken, whether the
/// typing's over, and the words afterwards.
pub fn type_key(text: &mut String, key: Key, pasted: &str) -> (bool, bool) {
    match key {
        Key::Char(ch) => text.push(ch),
        Key::Enter => text.push('\n'),
        Key::Backspace => {
            text.pop();
        }
        Key::Esc => return (true, true),
        Key::Paste => text.push_str(pasted),
        Key::Other => return (false, false),
    }
    (true, false)
}

/// Whether words typed are kept when the typing's over (`finish_text`).
pub fn kept(text: &str) -> bool {
    !text.trim().is_empty()
}

/// What's written in the signature's box taken as the signature (`asked`, 23): in a box 1.0
/// wide, y up, left and top at 0.
pub fn signature_of(strokes: &[Vec<(i32, i32)>]) -> Vec<Vec<(f32, f32)>> {
    let pts: Vec<(i32, i32)> = strokes.iter().flatten().copied().collect();
    let x0 = pts.iter().map(|p| p.0).min().unwrap_or(0);
    let x1 = pts.iter().map(|p| p.0).max().unwrap_or(0);
    let y0 = pts.iter().map(|p| p.1).min().unwrap_or(0);
    let w = (x1 - x0).max(1) as f32;
    strokes.iter().map(|s| s.iter().map(|&(px, py)| ((px - x0) as f32 / w, -((py - y0) as f32) / w)).collect()).collect()
}
