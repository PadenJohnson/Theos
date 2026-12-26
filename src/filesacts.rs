//! What the Files window's Rust and the test that holds its part share: which of a folder's
//! rows may be in sight, so that only those are handed to the part (`parts/filesui.bravo`),
//! however many the folder has. Nothing here asks the kernel anything.

/// A row's height with the gap under it, as the part has it.
pub const ROW: i32 = 44;

/// The rows that may be in sight in a list `tall` high scrolled by `scrolled`: the first, and
/// how many (a row more than are, either end; the part leaves out what isn't in sight).
pub fn in_sight(total: usize, tall: i32, scrolled: i32) -> (usize, usize) {
    let first = ((scrolled - 46) / ROW - 1).max(0) as usize;
    let last = (tall + scrolled) / ROW + 1;
    if last < 0 || first >= total {
        return (first.min(total), 0);
    }
    let last = (last as usize).min(total - 1);
    if last < first {
        return (first, 0);
    }
    (first, last + 1 - first)
}
