//! What a window's part in Bravo says is to be drawn, made on the canvas: the one piece of
//! Rust that draws for every window whose drawing is its part's (the Settings and the Files
//! windows in the kernel, the PDF window's frame in the docs program), and the one that
//! answers what such a part asks while it lays a window out: how wide words are.
//!
//! A part gives a list of strokes in the order they're made: a filled box, one with round
//! corners, words, a clip, and so on (the kinds are numbered here as the parts number
//! them). What only the window itself can draw (a photo made small, a person's face, a line
//! being typed on) is a stroke of a kind this doesn't know, handed back to the window.
//!
//! And, since the night of 29 December 2026, the other half of what such windows share: what a part was
//! last asked and what it said (`Asked`: a window asks for its strokes with every picture,
//! and the part is asked again only when what it's asked for is other than the last time),
//! and what a window remembers from one picture to the next, kept as its part's own record
//! and taken back from what the part says when it's told of a press, a key or the wheel
//! (`Kept`). Until then each window had its own of both.

use alloc::format;
use alloc::string::String;

use crate::bravo::run::Value;
use crate::gfx::{text_width, Canvas, Rect, Size};

/// How wide the windows' letters are just now (they change with the settings' thicker
/// letters): what a part laid out for one width isn't right for another.
pub fn letters() -> i32 {
    text_width("Delete page", Size::Small, true)
}

/// What a part was last asked, and what it said. `key`: everything the asking is made
/// from (the window's place, what it remembers, what there is to show), compared with the
/// last time's; the letters' width is looked at here, for every window. The part is asked
/// (`ask`) only when one of them differs.
pub struct Asked<K, T> {
    last: crate::sync::Mutex<Option<(K, i32, T)>>,
}

impl<K: PartialEq, T: Clone> Asked<K, T> {
    pub const fn new() -> Asked<K, T> {
        Asked { last: crate::sync::Mutex::new(None) }
    }

    pub fn answer(&self, key: K, ask: impl FnOnce(&K) -> T) -> T {
        let wide = letters();
        let mut last = self.last.lock();
        if let Some((k, w, said)) = last.as_ref() {
            if *w == wide && *k == key {
                return said.clone();
            }
        }
        let said = ask(&key);
        *last = Some((key, wide, said.clone()));
        said
    }
}

/// What a window remembers from one picture to the next (the page it's on, how far down
/// it is, what's open in it), kept as its part's own record, not taken apart here: the
/// part is handed it with whatever happens in the window, and says what it is afterwards.
pub struct Kept<M> {
    pub now: M,
}

impl<M: PartialEq> Kept<M> {
    pub const fn new(now: M) -> Kept<M> {
        Kept { now }
    }

    /// The part was told of something (a press, a key, the wheel) and this is what it said
    /// the window remembers afterwards: taken. True if that's other than before. (None:
    /// the part couldn't say, and the window remembers what it did.)
    pub fn take(&mut self, said: Option<M>) -> bool {
        match said {
            Some(now) if now != self.now => {
                self.now = now;
                true
            }
            _ => false,
        }
    }
}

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
            // (Something lifted off what's behind it, by so much; frosted glass of a tint,
            // so solid: the taskbar's, and what floats over the desktop.)
            15 => c.elevation(a, b, w, h, e, f),
            16 => c.glass(a, b, w, h, e, shade, f as u32),
            _ => own(c, s),
        }
    }
}

/// A part's own `Stroke` record (as `tools/partrecords.py` makes it in Rust) is a stroke.
macro_rules! is_stroke {
    ($record:ty) => {
        impl $crate::strokes::Stroke for $record {
            fn kind(&self) -> i64 {
                self.kind
            }
            fn numbers(&self) -> [i32; 6] {
                [self.a as i32, self.b as i32, self.c as i32, self.d as i32, self.e as i32, self.f as i32]
            }
            fn shade(&self) -> u32 {
                self.shade as u32
            }
            fn words(&self) -> &str {
                &self.words
            }
            fn big(&self) -> bool {
                self.big
            }
            fn strong(&self) -> bool {
                self.strong
            }
        }
    };
}
pub(crate) use is_stroke;

/// Whoever answers a window's part's drawing words: only how wide words are, in the
/// window's smaller or bigger letters, thick or not. (`window`: whose part, for the log.)
pub struct Measures {
    window: &'static str,
    size: Size,
    bold: bool,
}

impl Measures {
    pub fn of(window: &'static str) -> Measures {
        Measures { window, size: Size::Small, bold: false }
    }
}

impl crate::bravo::run::Host for Measures {
    fn show(&mut self, line: &str) {
        kprintln!("{}: {}", self.window, line);
    }

    fn kit(&mut self, _kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        match function {
            "letters" => {
                self.size = if args.first().is_some_and(|v| v.whole() >= 18) { Size::Medium } else { Size::Small };
                Ok(Value::Nothing)
            }
            "bold" => {
                self.bold = args.first().is_some_and(Value::truth);
                Ok(Value::Nothing)
            }
            "written_wide" => Ok(Value::Number(text_width(args.first().map_or("", Value::text), self.size, self.bold) as f64)),
            _ => Err(format!("the {} window's part asked for `{}`", self.window, function)),
        }
    }
}
