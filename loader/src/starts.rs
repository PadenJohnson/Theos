//! Which kernel to start: the newest, or the one before.
//!
//! An update puts a new kernel in `boot/kernel`, keeps the one it replaces as
//! `boot/lastgood`, and writes `new 0` into `boot/starts.txt`. From then on the loader keeps
//! count there of the new kernel's starts, and the kernel writes `good` once it has reached
//! the desktop. So a new kernel that doesn't get there is found out at the next start: the
//! one before is started instead, the new one is given one more try at the start after
//! that (the first failure may have been a power cut), and then the one before stays until
//! a newer one comes. Nothing is written while nothing is being tried, and a stick or disk
//! with no `starts.txt` starts as it always has.
//!
//! This file is the deciding alone, with no firmware in it, so it can be checked by itself
//! (`rustc --test loader/src/starts.rs`).

/// What `boot/starts.txt` says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// No such file, or nothing in it this loader knows: start the kernel, as ever.
    Unknown,
    /// The kernel there has reached the desktop.
    Good,
    /// A new kernel, started so many times without having reached the desktop.
    New(u8),
}

/// Where in the file the count is: one digit, written over in place.
pub const COUNT_AT: u64 = 4;

/// The file's first bytes: `good`, or `new ` and a digit.
pub fn parse(b: &[u8]) -> State {
    if b.starts_with(b"good") {
        State::Good
    } else if b.len() > COUNT_AT as usize && b.starts_with(b"new ") && b[COUNT_AT as usize].is_ascii_digit() {
        State::New(b[COUNT_AT as usize] - b'0')
    } else {
        State::Unknown
    }
}

/// Why the kernel that's started is the one it is, as the kernel is told it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// Nothing is being tried.
    Plain,
    /// A new kernel on trial, for the `n`th time: it's to say when it has reached the desktop.
    Try,
    /// The one before, because the new one has failed `n` times (once: it gets one more try).
    Failed,
    /// The one before, because the person asked for it at the start.
    Asked,
    /// The other one, because the one that was to be started is missing or damaged.
    Damaged,
}

/// What to start, and what to write down first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Choice {
    /// The one before (`boot/lastgood`) rather than the kernel.
    pub last: bool,
    pub why: Why,
    pub n: u8,
    /// The count to write into the file before starting (none: nothing is written).
    pub write: Option<u8>,
}

/// From what the file says and whether there's a kernel from before to go back to.
pub fn choose(state: State, have_last: bool) -> Choice {
    let kernel = |why, n, write| Choice { last: false, why, n, write };
    match state {
        State::Unknown | State::Good => kernel(Why::Plain, 0, None),
        // Its first start.
        State::New(0) => kernel(Why::Try, 1, Some(1)),
        // It was started once and didn't say it reached the desktop: the one before this
        // time, so nobody meets two bad starts in a row.
        State::New(1) if have_last => Choice { last: true, why: Why::Failed, n: 1, write: Some(2) },
        // Its second and last try.
        State::New(1) | State::New(2) => kernel(Why::Try, 2, Some(3)),
        // Twice failed: the one before, until an update writes `new 0` again.
        State::New(_) if have_last => Choice { last: true, why: Why::Failed, n: 2, write: None },
        // (Nothing to go back to: it goes on being tried, and can still say it got there.)
        State::New(_) => kernel(Why::Try, 3, None),
    }
}

/// The word for the kernel's command line (`theos.started=lastgood,failed,1`); none when
/// nothing is being tried.
pub fn word(last: bool, why: Why, n: u8, out: &mut [u8; 40]) -> usize {
    let w: &[u8] = match why {
        Why::Plain => return 0,
        Why::Try => b"try",
        Why::Failed => b"failed",
        Why::Asked => b"asked",
        Why::Damaged => b"damaged",
    };
    let mut at = 0;
    let mut put = |s: &[u8]| {
        out[at..at + s.len()].copy_from_slice(s);
        at += s.len();
    };
    put(b"theos.started=");
    put(if last { b"lastgood" } else { b"kernel" });
    put(b",");
    put(w);
    put(b",");
    put(&[b'0' + n.min(9)]);
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stick through its starts: what's started each time, and the count left behind.
    fn run(mut text: [u8; 6], have_last: bool, reaches: impl Fn(bool) -> bool, starts: usize) -> ([u8; 6], [(bool, Why, u8); 8]) {
        let mut seen = [(false, Why::Plain, 0u8); 8];
        for s in seen.iter_mut().take(starts) {
            let c = choose(parse(&text), have_last);
            if let Some(d) = c.write {
                text[COUNT_AT as usize] = b'0' + d;
            }
            *s = (c.last, c.why, c.n);
            // (The kernel's part: a kernel on trial that reaches the desktop says so.)
            if c.why == Why::Try && reaches(c.last) {
                text = *b"good\n\n";
            }
        }
        (text, seen)
    }

    #[test]
    fn reads_the_file() {
        assert_eq!(parse(b""), State::Unknown);
        assert_eq!(parse(b"good\n"), State::Good);
        assert_eq!(parse(b"new 0\n(words)"), State::New(0));
        assert_eq!(parse(b"new 7\n"), State::New(7));
        assert_eq!(parse(b"new x\n"), State::Unknown);
        assert_eq!(parse(b"new "), State::Unknown);
        assert_eq!(parse(b"newer"), State::Unknown);
        assert_eq!(parse(&[0xff; 64]), State::Unknown);
    }

    #[test]
    fn nothing_tried_nothing_written() {
        for have_last in [false, true] {
            for s in [State::Unknown, State::Good] {
                assert_eq!(choose(s, have_last), Choice { last: false, why: Why::Plain, n: 0, write: None });
            }
        }
    }

    #[test]
    fn a_new_kernel_that_works() {
        let (text, seen) = run(*b"new 0\n", true, |_| true, 3);
        assert_eq!(&text, b"good\n\n");
        assert_eq!(seen[0], (false, Why::Try, 1));
        assert_eq!(seen[1], (false, Why::Plain, 0));
        assert_eq!(seen[2], (false, Why::Plain, 0));
    }

    #[test]
    fn a_new_kernel_that_never_gets_there() {
        let (text, seen) = run(*b"new 0\n", true, |_| false, 6);
        assert_eq!(&text, b"new 3\n");
        assert_eq!(seen[0], (false, Why::Try, 1));
        assert_eq!(seen[1], (true, Why::Failed, 1));
        assert_eq!(seen[2], (false, Why::Try, 2));
        // (From here on the one before, and nothing more is written.)
        for s in &seen[3..6] {
            assert_eq!(*s, (true, Why::Failed, 2));
        }
        // Never two bad starts in a row.
        for w in seen[..6].windows(2) {
            assert!(w[0].0 || w[1].0);
        }
    }

    #[test]
    fn a_power_cut_at_its_first_start() {
        // (It didn't get there the first time, and does the second.)
        let first = core::cell::Cell::new(true);
        let (text, seen) = run(*b"new 0\n", true, |_| !first.replace(false), 4);
        assert_eq!(&text, b"good\n\n");
        assert_eq!(seen[0], (false, Why::Try, 1));
        assert_eq!(seen[1], (true, Why::Failed, 1));
        assert_eq!(seen[2], (false, Why::Try, 2));
        assert_eq!(seen[3], (false, Why::Plain, 0));
    }

    #[test]
    fn nothing_to_go_back_to() {
        let (text, seen) = run(*b"new 0\n", false, |_| false, 5);
        assert_eq!(&text, b"new 3\n");
        assert!(seen[..5].iter().all(|s| !s.0 && s.1 == Why::Try));
        // (And it can still say it got there, however late.)
        let (text, _) = run(*b"new 3\n", false, |_| true, 1);
        assert_eq!(&text, b"good\n\n");
    }

    #[test]
    fn every_count_is_a_digit() {
        for n in 0..=9u8 {
            for have_last in [false, true] {
                if let Some(d) = choose(State::New(n), have_last).write {
                    assert!(d <= 9 && d > n);
                }
            }
        }
    }

    #[test]
    fn the_word() {
        let mut b = [0u8; 40];
        assert_eq!(word(false, Why::Plain, 0, &mut b), 0);
        let n = word(true, Why::Failed, 1, &mut b);
        assert_eq!(&b[..n], b"theos.started=lastgood,failed,1");
        let n = word(false, Why::Try, 2, &mut b);
        assert_eq!(&b[..n], b"theos.started=kernel,try,2");
        let n = word(true, Why::Asked, 0, &mut b);
        assert_eq!(&b[..n], b"theos.started=lastgood,asked,0");
        let n = word(false, Why::Damaged, 200, &mut b);
        assert_eq!(&b[..n], b"theos.started=kernel,damaged,9");
    }
}
