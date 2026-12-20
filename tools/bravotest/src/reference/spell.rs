//! Spelling's suggestions as Theos worked them out in Rust (`src/spell.rs`, until 20 December
//! 2026): the typo distance, the sound key, the spellings one edit and one sound-alike swap
//! away, and the ranking of the words found, kept here to hold the Bravo part
//! (`src/parts/spell.bravo`) against. (The dictionary and its lookups stay Rust.)

/// Keys next to each other on a QWERTY keyboard (typos usually hit a neighbour).
fn neighbours(a: u8, b: u8) -> bool {
    const ROWS: [&[u8]; 3] = [b"qwertyuiop", b"asdfghjkl", b"zxcvbnm"];
    let pos = |c: u8| ROWS.iter().enumerate().find_map(|(r, row)| row.iter().position(|&x| x == c).map(|p| (r as i32, p as i32)));
    match (pos(a), pos(b)) {
        (Some((ra, pa)), Some((rb, pb))) => (ra - rb).abs() <= 1 && (pa - pb).abs() <= 1,
        _ => false,
    }
}

fn vowel(c: u8) -> bool {
    b"aeiouy".contains(&c)
}

/// Spellings that sound alike, swapped either way at the cost of one easy slip.
const SOUND_ALIKE: [(&[u8], &[u8]); 54] = [
    (b"ee", b"y"), (b"ie", b"y"), (b"ey", b"y"), (b"ea", b"ee"), (b"ei", b"ie"), (b"ai", b"ay"),
    (b"ph", b"f"), (b"gh", b"f"), (b"ough", b"uff"), (b"ough", b"ow"), (b"igh", b"i"), (b"ight", b"ite"),
    (b"c", b"k"), (b"ck", b"k"), (b"ch", b"k"), (b"ch", b"sh"), (b"qu", b"kw"), (b"x", b"ks"),
    (b"x", b"cks"), (b"s", b"c"), (b"s", b"z"), (b"ss", b"c"), (b"tion", b"shun"), (b"sion", b"shun"),
    (b"cian", b"shun"), (b"ti", b"sh"), (b"ci", b"sh"), (b"er", b"or"), (b"er", b"ar"), (b"or", b"ar"),
    (b"ent", b"ant"), (b"ence", b"ance"), (b"ible", b"able"), (b"oo", b"u"), (b"ew", b"oo"), (b"ou", b"ow"),
    (b"j", b"g"), (b"j", b"dg"), (b"wr", b"r"), (b"kn", b"n"), (b"mb", b"m"), (b"sc", b"s"),
    (b"le", b"el"), (b"ture", b"cher"), (b"oul", b"u"), (b"oul", b"oo"), (b"augh", b"aw"), (b"au", b"aw"),
    (b"ough", b"aw"), (b"ough", b"of"), (b"ai", b"e"), (b"dn", b"n"), (b"ate", b"ait"), (b"ane", b"ain"),
];

/// How alike two spellings are as typos (0 = the same; one easy slip is 2-4, a plain one
/// 6-7): Damerau-Levenshtein with costs for doubled letters, vowels, keyboard neighbours,
/// swapped letters and sound-alike spellings.
pub fn distance(a: &[u8], b: &[u8]) -> i32 {
    const FAR: i32 = i32::MAX / 2;
    let (n, m) = (a.len(), b.len());
    if n > 40 || m > 40 {
        return FAR;
    }
    let w = m + 1;
    let mut dp = [FAR; 41 * 41];
    dp[0] = 0;
    let doubled = |s: &[u8], i: usize| (i > 0 && s[i - 1] == s[i]) || (i + 1 < s.len() && s[i + 1] == s[i]);
    let gap = |s: &[u8], i: usize| match s[i] {
        _ if doubled(s, i) => 2,
        b' ' | b'-' | b'\'' => 2,
        c if vowel(c) => 4,
        _ => 6,
    };
    for i in 0..=n {
        // The sound-alike spellings that a[i..] starts with: (its length, what it may be instead).
        let mut fits: [(usize, &[u8]); 8] = [(0, b""); 8];
        let mut nf = 0;
        for &(p, q) in SOUND_ALIKE.iter() {
            for (x, y) in [(p, q), (q, p)] {
                if nf < fits.len() && a[i..].starts_with(x) {
                    fits[nf] = (x.len(), y);
                    nf += 1;
                }
            }
        }
        for j in 0..=m {
            let d = dp[i * w + j];
            if d >= FAR {
                continue;
            }
            let mut relax = |ii: usize, jj: usize, c: i32| {
                let k = ii * w + jj;
                if d + c < dp[k] {
                    dp[k] = d + c;
                }
            };
            if i < n && j < m {
                let (x, y) = (a[i], b[j]);
                relax(i + 1, j + 1, if x == y { 0 } else if neighbours(x, y) || (vowel(x) && vowel(y)) { 4 } else { 7 });
            }
            if i < n {
                relax(i + 1, j, gap(a, i));
            }
            if j < m {
                relax(i, j + 1, gap(b, j));
            }
            if i + 1 < n && j + 1 < m && a[i] == b[j + 1] && a[i + 1] == b[j] && a[i] != a[i + 1] {
                relax(i + 2, j + 2, 3);
            }
            for &(xl, y) in &fits[..nf] {
                if b[j..].starts_with(y) {
                    relax(i + xl, j + y.len(), 3);
                }
            }
        }
    }
    dp[n * w + m]
}

/// A rough pronunciation key (in the spirit of Metaphone): consonant sounds only, so
/// "partee" and "party" are both "PRT", "fonetik" and "phonetic" both "FNTK".
pub fn sounds(w: &[u8]) -> Vec<u8> {
    let s: Vec<u8> = w.iter().map(|c| c.to_ascii_lowercase()).filter(|c| c.is_ascii_lowercase()).collect();
    let n = s.len();
    let at = |i: usize| if i < n { s[i] } else { 0 };
    let soft = |c: u8| matches!(c, b'e' | b'i' | b'y');
    let mut out: Vec<u8> = Vec::with_capacity(n);
    let mut i = 0;
    // Silent first letters: knee, gnome, pneumonia, write, psalm; "x" in xylophone.
    if n >= 2 && matches!(&s[..2], b"kn" | b"gn" | b"pn" | b"wr" | b"ps") {
        i = 1;
    }
    if at(i) == b'x' {
        out.push(b'S');
        i += 1;
    }
    if at(i) != 0 && vowel(at(i)) && at(i) != b'y' {
        out.push(b'A');
    }
    while i < n {
        let (c, nx) = (s[i], at(i + 1));
        let mut skip = 0;
        let code: &[u8] = match c {
            b'a' | b'e' | b'i' | b'o' | b'u' => b"",
            b'b' if i + 1 == n && i > 0 && s[i - 1] == b'm' => b"", // dumb
            b'c' if nx == b'h' => {
                skip = 1;
                b"X"
            }
            b'c' if soft(nx) => b"S",
            b'c' if nx == b'k' => b"",
            b'd' if nx == b'g' && soft(at(i + 2)) => {
                skip = 1;
                b"J"
            }
            b'g' if nx == b'h' => {
                skip = 1;
                if i > 0 && s[i - 1] == b'u' && i + 2 == n {
                    b"F" // enough, laugh
                } else if vowel(at(i + 2)) && at(i + 2) != b'y' {
                    b"K"
                } else {
                    b"" // night, high
                }
            }
            b'g' if nx == b'n' && i + 2 == n => b"", // sign
            b'g' if soft(nx) => b"J",
            b'h' if !(vowel(nx) && nx != b'y') || (i > 0 && b"cgpst".contains(&s[i - 1])) => b"",
            b'p' if nx == b'h' => {
                skip = 1;
                b"F"
            }
            b'q' => b"K",
            b's' if nx == b'h' => {
                skip = 1;
                b"X"
            }
            b's' | b't' if nx == b'i' && matches!(at(i + 2), b'o' | b'a') => b"X", // nation, vision
            b't' if nx == b'h' => {
                skip = 1;
                b"0"
            }
            b't' if nx == b'c' && at(i + 2) == b'h' => b"",
            b'v' => b"F",
            b'w' | b'y' if !(vowel(nx) && nx != b'y') => b"",
            b'x' => b"KS",
            b'z' => b"S",
            b'b' => b"B",
            b'c' | b'k' => b"K",
            b'd' | b't' => b"T",
            b'g' => b"K",
            b'h' => b"H",
            b'p' => b"P",
            b's' => b"S",
            b'w' => b"W",
            b'y' => b"Y",
            b'f' => b"F",
            b'j' => b"J",
            b'l' => b"L",
            b'm' => b"M",
            b'n' => b"N",
            b'r' => b"R",
            _ => b"",
        };
        for &u in code {
            if out.last() != Some(&u) {
                out.push(u);
            }
        }
        i += 1 + skip;
    }
    out
}

/// Every spelling one edit away from `w`: a letter left out, two swapped, one changed, one
/// added, or a sound-alike spelling swapped in.
pub fn edits(w: &[u8], f: &mut dyn FnMut(&[u8])) {
    let mut buf: Vec<u8> = Vec::with_capacity(w.len() + 4);
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz'";
    for i in 0..w.len() {
        buf.clear();
        buf.extend_from_slice(&w[..i]);
        buf.extend_from_slice(&w[i + 1..]);
        f(&buf);
    }
    for i in 0..w.len().saturating_sub(1) {
        buf.clear();
        buf.extend_from_slice(w);
        buf.swap(i, i + 1);
        f(&buf);
    }
    for i in 0..w.len() {
        for &c in LETTERS {
            if c != w[i] {
                buf.clear();
                buf.extend_from_slice(w);
                buf[i] = c;
                f(&buf);
            }
        }
    }
    for i in 0..=w.len() {
        for &c in LETTERS {
            buf.clear();
            buf.extend_from_slice(&w[..i]);
            buf.push(c);
            buf.extend_from_slice(&w[i..]);
            f(&buf);
        }
    }
    sound_swaps(w, f);
}

/// `w` with one sound-alike spelling swapped in ("nite" -> "night", "fone" -> "phone").
pub fn sound_swaps(w: &[u8], f: &mut dyn FnMut(&[u8])) {
    let mut buf: Vec<u8> = Vec::with_capacity(w.len() + 4);
    for i in 0..w.len() {
        for &(p, q) in SOUND_ALIKE.iter() {
            for (x, y) in [(p, q), (q, p)] {
                if w[i..].starts_with(x) {
                    buf.clear();
                    buf.extend_from_slice(&w[..i]);
                    buf.extend_from_slice(y);
                    buf.extend_from_slice(&w[i + x.len()..]);
                    f(&buf);
                }
            }
        }
    }
}

// Ranking weights (the typo distance counts 10 per point): rarer words (SCOWL level 0-6)
// cost COMMON each, a different first letter FIRST_LETTER, and sounding the same takes
// SOUNDS_ALIKE off. Tuned on lists of common typos and sound-alike spellings.
const COMMON: i32 = 10;
const FIRST_LETTER: i32 = 4;
const SOUNDS_ALIKE: i32 = 18;


/// The words found (as the dictionary spells them, with how common they are) in order,
/// likeliest first (`suggest`'s ranking, before the word's own capitals are put back).
pub fn ranked(lw: &[u8], found: Vec<(String, u8)>) -> Vec<String> {
    let key = sounds(lw);
    let mut ranked: Vec<(i32, String)> = found
        .into_iter()
        .map(|(s, lv)| {
            let l = s.to_lowercase();
            let lb = l.as_bytes();
            let d = distance(lw, lb);
            if d == 0 {
                return (i32::MIN, s);
            }
            let mut cost = d * 10 + lv as i32 * COMMON;
            if lb.first() != lw.first() {
                cost += FIRST_LETTER;
            }
            if key.len() >= 2 && sounds(lb) == key {
                cost -= SOUNDS_ALIKE;
            }
            (cost, s)
        })
        .collect();
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    ranked.into_iter().map(|(_, s)| s).collect()
}
