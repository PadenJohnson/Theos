//! PDF functions (for colour tints and gradients): sampled (type 0), exponential (2),
//! stitching (3) and PostScript calculator (4). What a function is and what it gives is the
//! program's in Bravo to say (`func.bravo`, since 27 December 2026); here one is only kept
//! as the program made it, and asked for its value.

use alloc::vec;
use alloc::vec::Vec;

use super::file::{thing, PdfFile};
use super::obj::Obj;
use crate::pdfpart::{ask, Value};

/// A function as the program in Bravo keeps one.
pub struct Func(Value);

impl Func {
    /// The function a thing of the file is (a row of them: several, an answer each).
    pub fn load(file: &PdfFile, o: &Obj) -> Option<Func> {
        let made = file.told("function_of", vec![thing(o)?]);
        (!matches!(made, Value::Nothing)).then_some(Func(made))
    }

    /// What it gives for what it's given.
    pub fn eval(&self, input: &[f32]) -> Vec<f32> {
        let given = Value::of_items(input.iter().map(|x| Value::Number(*x as f64)).collect());
        ask("function_value", vec![self.0.clone(), given]).map_or(Vec::new(), |said| said.items().iter().map(|n| if let Value::Number(x) = n { *x as f32 } else { 0.0 }).collect())
    }
}
