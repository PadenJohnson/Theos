//! A laptop screen's brightness levels as Theos's kernel read them in Rust (`src/laptop.rs`,
//! until 20 December 2026), kept here to hold the Bravo part (`src/parts/brightness.bravo`)
//! against. `bcl` stands for `_BCL`'s elements: each a number, or None for one that isn't.

/// The brightness levels the screen supports (`_BCL`, per cent, without its first two
/// entries, which are the levels for "plugged in" and "on battery"), lowest first.
pub fn levels(bcl: &[Option<u64>]) -> Vec<u8> {
    let mut v: Vec<u8> = bcl.iter().skip(2).filter_map(|x| *x).filter(|&x| x <= 100).map(|x| x as u8).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// The level of `levels` nearest to `percent`.
pub fn nearest(levels: &[u8], percent: u8) -> Option<u8> {
    levels.iter().copied().min_by_key(|&l| (l as i32 - percent as i32).abs())
}
