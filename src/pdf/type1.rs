//! Type 1 (PostScript) fonts embedded in PDFs. What such a font is, which of its letters a
//! name is, and what a letter's program draws is the program's in Bravo to say
//! (`type1.bravo`, since 27 December 2026); here a font is only kept as the program made
//! it, and asked: for a letter by its name, for a letter's width and for its outline (each
//! once: they're kept, since a page draws the same letters over and over).

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::fontfile::OutlineBuilder;
use crate::pdfpart::{ask, Counted, Value};

/// A font as the program in Bravo keeps one, and its letters' widths and outlines as
/// they've been asked for.
pub struct Type1 {
    font: Value,
    widths: RefCell<Vec<Option<f32>>>,
    shapes: RefCell<Vec<Option<Rc<Vec<f32>>>>>,
}

fn text(t: &str) -> Value {
    Value::Text(Counted::new(String::from(t)))
}

impl Type1 {
    /// The font a file is (none: it has no letters). The program is handed the names
    /// Adobe's standard table gives the 256 codes, which the fonts' tables here know.
    pub fn parse(data: &[u8]) -> Option<Type1> {
        let standard = Value::of_items((0..=255u8).map(|code| text(&super::fonts::std_glyph_name(code).unwrap_or_default())).collect());
        let font = ask("type1_of", vec![Value::of_bytes(data.to_vec()), standard])?;
        if matches!(font, Value::Nothing) {
            return None;
        }
        let letters = font.field(0).map_or(0, |names| names.items().len());
        Some(Type1 { font, widths: RefCell::new(vec![None; letters]), shapes: RefCell::new(vec![None; letters]) })
    }

    /// The name of the letter a code is by the font's own table.
    pub fn encoded(&self, code: usize) -> Option<String> {
        match ask("type1_encoded", vec![self.font.clone(), Value::Whole(code as i64)])? {
            Value::Text(name) => Some(String::from(name.as_str())),
            _ => None,
        }
    }

    /// Which of the font's letters has this name.
    pub fn glyph_index(&self, name: &str) -> Option<usize> {
        match ask("type1_letter", vec![self.font.clone(), text(name)])? {
            Value::Whole(at) if at >= 0 => Some(at as usize),
            _ => None,
        }
    }

    /// How wide a letter is.
    pub fn width(&self, gid: usize) -> f32 {
        if let Some(Some(wide)) = self.widths.borrow().get(gid) {
            return *wide;
        }
        let wide = match ask("type1_width", vec![self.font.clone(), Value::Whole(gid as i64)]) {
            Some(Value::Number(wide)) => wide as f32,
            _ => 500.0,
        };
        if let Some(kept) = self.widths.borrow_mut().get_mut(gid) {
            *kept = Some(wide);
        }
        wide
    }

    /// A letter's outline, drawn with `b`: the program gives it as numbers (1 and a point,
    /// the pen put down; 2 and a point, a line; 4 and three points, a curve; 5, the shape
    /// closed).
    pub fn outline(&self, gid: usize, b: &mut dyn OutlineBuilder) {
        let kept = self.shapes.borrow().get(gid).cloned().flatten();
        let numbers = match kept {
            Some(numbers) => numbers,
            None => {
                let Some(drawn) = ask("type1_outline", vec![self.font.clone(), Value::Whole(gid as i64)]) else { return };
                let numbers: Rc<Vec<f32>> = Rc::new(drawn.items().iter().map(|n| if let Value::Number(x) = n { *x as f32 } else { 0.0 }).collect());
                if let Some(keep) = self.shapes.borrow_mut().get_mut(gid) {
                    *keep = Some(numbers.clone());
                }
                numbers
            }
        };
        let mut at = 0;
        while at < numbers.len() {
            let n = &numbers[at..];
            at += match n[0] as u8 {
                1 if n.len() >= 3 => {
                    b.move_to(n[1], n[2]);
                    3
                }
                2 if n.len() >= 3 => {
                    b.line_to(n[1], n[2]);
                    3
                }
                4 if n.len() >= 7 => {
                    b.curve_to(n[1], n[2], n[3], n[4], n[5], n[6]);
                    7
                }
                5 => {
                    b.close();
                    1
                }
                _ => return,
            };
        }
    }
}
