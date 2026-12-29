//! What a window's part in Bravo says is to be drawn, made on the canvas: the one piece of
//! Rust that draws for every window whose drawing is its part's (the Settings window; the
//! Files window's part lists the same strokes).
//!
//! A part gives a list of strokes in the order they're made: a filled box, one with round
//! corners, words, a clip, and so on (the kinds are numbered here as the parts number
//! them). What only the window itself can draw (a photo made small, a person's face, a line
//! being typed on) is a stroke of a kind this doesn't know, handed back to the window.

use crate::gfx::{Canvas, Rect, Size};

/// One stroke, as a part's record has it.
pub trait Stroke {
    fn kind(&self) -> i64;
    /// The six numbers it takes, in the order the canvas takes them.
    fn numbers(&self) -> [i32; 6];
    fn shade(&self) -> u32;
    fn words(&self) -> &str;
    /// The bigger letters; thick ones.
    fn big(&self) -> bool;
    fn strong(&self) -> bool;
}

/// The strokes made on the canvas, in order. `own`: the window's own drawing, for the kinds
/// that are its alone.
pub fn play<S: Stroke>(c: &mut Canvas, strokes: &[S], own: &mut dyn FnMut(&mut Canvas, &S)) {
    for s in strokes {
        let [a, b, w, h, e, f] = s.numbers();
        let (shade, size) = (s.shade(), if s.big() { Size::Medium } else { Size::Small });
        match s.kind() {
            0 => c.fill_rect(a, b, w, h, shade),
            1 => c.round_rect(a, b, w, h, e, shade),
            2 => c.round_rect_alpha(a, b, w, h, e, shade, f as u32),
            3 => c.fill_rect_alpha(a, b, w, h, shade, e as u32),
            4 => c.circle(a, b, w, shade),
            5 => c.line_thick(a, b, w, h, e, shade),
            6 => c.triangle([(a, b), (w, h), (e, f)], shade),
            7 => {
                c.text(a, b, s.words(), size, s.strong(), shade);
            }
            8 => c.text_centered(a, b, s.words(), size, s.strong(), shade),
            9 => c.set_clip(Rect::new(a, b, w, h)),
            12 => c.outline_rect(a, b, w, h, shade),
            // (A shadow's darkness is in the colour's place.)
            13 => c.shadow(a, b, w, h, e, f, shade),
            14 => c.reset_clip(),
            _ => own(c, s),
        }
    }
}
