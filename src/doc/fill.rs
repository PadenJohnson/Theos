//! AutoFill: carrying a block of cells on when its fill handle is dragged, as a person
//! would carry the pattern on. Numbers go on along the straight line that fits them best
//! (least squares: 1, 2, 4 goes on 5.33, 6.83), dates by days or, when they fall on the same
//! day of the month, by months; "Item 1" goes on to "Item 2", Monday to Tuesday, Jan to Feb;
//! formulas are copied with their references moved; anything else is repeated.
//!
//! How each line of the block goes on is worked out in Bravo (`sheet_fill.bravo`, part of
//! the formula engine); here are the cells taken from the sheet and put back, with their
//! styles, and the formulas moved.

use alloc::string::String;
use alloc::vec::Vec;

use super::formula::{Holds, Made};
use super::sheet::{Cell, Content, Style, Workbook, MAX_COLS, MAX_ROWS};
use super::xlsx::shift_formula;

/// The way the fill handle was dragged.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Down,
    Right,
    Up,
    Left,
}

/// The cell `t` steps along (t may be before the first, negative, when filling up or left),
/// made from the source cells as the engine said; `shift(t0)` moves a formula copied from
/// source cell t0.
fn make(made: &Made, src: &[Option<Cell>], t: i64, shift: &dyn Fn(&str, i64) -> String) -> Option<Cell> {
    let k = src.len() as i64;
    let from = t.rem_euclid(k);
    let model = src[from as usize].clone();
    let style = model.as_ref().map(|c| c.style.clone()).unwrap_or_default();
    let content = match made {
        Made::Num(n) => Content::Num(*n),
        Made::Text(t) => Content::Text(t.clone()),
        Made::Again => match model.map(|c| c.content) {
            Some(Content::Formula(f, _)) => Content::Formula(shift(&f, t - from), None),
            Some(c) => c,
            None => return if style == Style::default() { None } else { Some(Cell { content: Content::Text(String::new()), style }) },
        },
    };
    Some(Cell { content, style })
}

impl Workbook {
    /// The block (r0, c0, r1, c1) on sheet `s` carried on `n` more rows (Down, Up) or
    /// columns (Right, Left). What was in the cells it covers is replaced.
    pub fn fill(&mut self, s: usize, block: (u32, u32, u32, u32), way: Way, n: u32) {
        let (r0, c0, r1, c1) = block;
        if s >= self.sheets.len() || n == 0 || r1 < r0 || c1 < c0 {
            return;
        }
        let along_rows = matches!(way, Way::Down | Way::Up);
        let lines = if along_rows { c0..=c1 } else { r0..=r1 };
        let (len, start) = if along_rows { (r1 - r0 + 1, r0) } else { (c1 - c0 + 1, c0) };
        let limit = if along_rows { MAX_ROWS } else { MAX_COLS };
        for line in lines {
            let at = |i: u32| if along_rows { (i, line) } else { (line, i) };
            let src: Vec<Option<Cell>> = (0..len).map(|i| self.sheets[s].cells.get(&at(start + i)).cloned().or_else(|| {
                let st = self.sheets[s].styles.get(&at(start + i)).cloned()?;
                Some(Cell { content: Content::Text(String::new()), style: st })
            })).collect();
            let src: Vec<Option<Cell>> = src.into_iter().map(|c| c.filter(|c| !matches!(&c.content, Content::Text(t) if t.is_empty() && c.style == Style::default()))).collect();
            let holds: Vec<Holds> = src
                .iter()
                .map(|c| match c.as_ref().map(|c| &c.content) {
                    None => Holds::Nothing,
                    Some(Content::Num(n)) => Holds::Num(*n),
                    Some(Content::Text(t)) => Holds::Text(t),
                    Some(_) => Holds::Other,
                })
                .collect();
            let date = src.first().and_then(|c| c.as_ref()).is_some_and(|c| c.style.fmt.is_date());
            let ts: Vec<i64> = (0..n)
                .map(|j| match way {
                    Way::Down | Way::Right => (len + j) as i64,
                    Way::Up | Way::Left => -1 - j as i64,
                })
                .collect();
            // (Should the engine stop, as on numbers too big for it, the cells are repeated.)
            let made = super::formula::fill_line(&holds, date, &ts).unwrap_or_else(|| ts.iter().map(|_| Made::Again).collect());
            for (&t, made) in ts.iter().zip(&made) {
                let pos = start as i64 + t;
                if pos < 0 || pos >= limit as i64 {
                    continue;
                }
                let dest = at(pos as u32);
                let shift = |f: &str, by: i64| if along_rows { shift_formula(f, by, 0) } else { shift_formula(f, 0, by) };
                let sh = &mut self.sheets[s];
                sh.cells.remove(&dest);
                sh.styles.remove(&dest);
                match make(made, &src, t, &shift) {
                    Some(Cell { content: Content::Text(t), style }) if t.is_empty() => {
                        sh.styles.insert(dest, style);
                    }
                    Some(cell) => {
                        sh.cells.insert(dest, cell);
                    }
                    None => {}
                }
            }
        }
        self.recalc();
    }
}
