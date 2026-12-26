//! Host tests for Writer and Spreadsheets: the real editors (src/writer, src/sheetui.rs,
//! src/doc) driven by key presses and clicks on their own buttons, what they do checked in
//! the document, and their Word and Excel files saved and read back.
//!
//!   edittest [out-folder]    every check; pictures of the pages and the files go in the folder

extern crate alloc;

macro_rules! kprintln {
    ($($t:tt)*) => { println!($($t)*) };
}

/// (Theos's own locks, which the shared files reach as `crate::sync`.)
#[path = "../../../src/sync.rs"]
#[allow(dead_code)]
mod sync;
#[path = "../../../src/video/bits.rs"]
#[allow(dead_code)]
pub mod bits;
#[path = "../../../src/video/tables.rs"]
#[allow(dead_code)]
pub mod tables;
#[path = "../../../src/video/h264d.rs"]
#[allow(dead_code)]
pub mod h264d;
#[path = "../../../src/video/h264cavlc.rs"]
#[allow(dead_code)]
pub mod h264cavlc;
#[path = "../../../src/video/h264cabac.rs"]
#[allow(dead_code)]
pub mod h264cabac;
#[path = "../../../src/video/h264.rs"]
#[allow(dead_code)]
pub mod h264;
#[path = "../../../src/video/aac.rs"]
#[allow(dead_code)]
pub mod aac;
#[path = "../../../src/video/mp4src.rs"]
#[allow(dead_code)]
pub mod mp4src;
#[path = "../../../src/video/mp4read.rs"]
#[allow(dead_code)]
pub mod mp4read;
#[path = "../../../src/video/avi.rs"]
#[allow(dead_code)]
pub mod avi;
/// The kernel's module layout, for `crate::video::...` paths.
mod video {
    pub use super::{aac, avi, bits, h264d, mp4src, tables};
}
#[path = "../../../src/math/mod.rs"]
#[allow(dead_code)]
mod math;
#[path = "../../../src/raster.rs"]
#[allow(dead_code)]
mod raster;
#[path = "../../../src/fontfile/mod.rs"]
#[allow(dead_code)]
mod fontfile;
#[path = "../../../src/font.rs"]
#[allow(dead_code)]
mod font;
#[path = "../../../src/gfx.rs"]
#[allow(dead_code)]
mod gfx;
#[path = "../../../src/flate.rs"]
#[allow(dead_code)]
mod flate;
#[path = "../../../src/image.rs"]
#[allow(dead_code)]
pub mod image;
#[path = "../../../src/media/mod.rs"]
#[allow(dead_code, unused_imports)]
mod media;
#[path = "../../../src/imgfmt/mod.rs"]
#[allow(dead_code)]
mod imgfmt;
#[path = "../../../src/pdf/mod.rs"]
#[allow(dead_code)]
mod pdf;
#[path = "../../../src/keys.rs"]
#[allow(dead_code)]
mod keys;
#[path = "../../../src/spell.rs"]
#[allow(dead_code)]
mod spell;
#[path = "../../../src/textfield.rs"]
#[allow(dead_code)]
mod textfield;
#[path = "../../../src/doc/mod.rs"]
#[allow(dead_code)]
mod doc;
#[path = "../../../apps/docs/src/writer/mod.rs"]
#[allow(dead_code)]
mod writer;
#[path = "../../../apps/docs/src/sheetui.rs"]
#[allow(dead_code)]
mod sheetui;
#[path = "../../../apps/docs/src/chartdraw.rs"]
#[allow(dead_code)]
mod chartdraw;

include!(concat!(env!("OUT_DIR"), "/lifted.rs"));

/// The kernel's parts in Bravo, as far as the editors need them: the keys, typed through
/// `src/parts/keys.bravo` itself (read and checked here once, and run as instructions), so
/// the editors are driven through the keys Theos types with. (The keys in Bravo are held to
/// the Rust they replaced, and to what keyboards type, by `tools/bravotest`.)
#[allow(dead_code)]
#[path = "../../bravotest/src/host_parts.rs"]
mod host_parts;
/// The films' and songs' program in Bravo (`src/media/media.bravo`), which the film readers
/// built in here ask, read from its source as the kernel's parts are.
#[allow(dead_code)]
#[path = "../../bravotest/src/mediapart_host.rs"]
mod mediapart;

/// Bravo itself, as `crate::bravo` (the spreadsheet's formula engine is in Bravo).
pub use bravotest::bravo;
/// What the PDF reader asks its program in Bravo through (from its source).
#[allow(dead_code)]
mod pdfpart {
    pub use crate::host_parts::{Counted, Items, Value};
    pub fn ask(function: &str, args: Vec<Value>) -> Option<Value> {
        change(function, args).0
    }
    pub fn change(function: &str, args: Vec<Value>) -> (Option<Value>, Option<Value>) {
        crate::host_parts::change_here("pdf", function, args)
    }
    pub fn record_of(name: &str) -> Option<u32> {
        crate::host_parts::record_of("pdf", name)
    }
    pub fn choice_of(name: &str) -> Option<u16> {
        crate::host_parts::choice_of("pdf", name)
    }
}

mod parts {
    // (And the other parts, as the kernel asks them: `ask`, for spelling.)
    pub use crate::host_parts::{ask, Val};

    use crate::keys::Key;
    use bravotest::bravo::code::Code;
    use bravotest::bravo::run::{self, Host, Limits, Value};
    use bravotest::bravo::share::Counted;
    use std::cell::RefCell;
    use std::path::Path;

    struct Quiet;

    impl Host for Quiet {
        fn show(&mut self, _line: &str) {}
    }

    thread_local! {
        static KEYS: RefCell<Option<(Code, run::Kept)>> = const { RefCell::new(None) };
    }

    fn call(function: &str, args: Vec<Value>) -> Option<Value> {
        KEYS.with(|k| {
            let mut k = k.borrow_mut();
            if k.is_none() {
                let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/parts");
                let source = std::fs::read_to_string(folder.join("keys.bravo")).expect("src/parts/keys.bravo");
                let read = |name: &str| std::fs::read_to_string(folder.join(format!("{}.bravo", name))).map_err(|e| e.to_string());
                let code = bravotest::bravo::compile_for(&source, "keys", &mut |name| read(name), false).unwrap_or_else(|p| panic!("src/parts/keys.bravo doesn't pass the checker: {:?}", p));
                *k = Some((code, run::Kept::default()));
            }
            let (code, kept) = k.as_mut()?;
            run::call_keeping(code, function, args, &mut Quiet, Limits { share: false, ..Limits::default() }, kept).ok()
        })
    }

    pub fn layout_names() -> Option<Vec<String>> {
        let Value::List(l) = call("layout_names", Vec::new())? else { return None };
        Some(l.iter().map(|v| if let Value::Text(t) = v { t.to_string() } else { String::new() }).collect())
    }

    /// As the kernel's `parts::key_fed`: the state after, the accent that waits after, and
    /// what the key made.
    pub fn key_fed(state: u64, waiting: char, sc: u8, layout: usize) -> Option<(u64, char, Option<Key>)> {
        let dead = if waiting == '\0' { String::new() } else { String::from(waiting) };
        let args = vec![Value::Whole(state as i64), Value::Text(Counted::new(dead)), Value::Whole(sc as i64), Value::Whole(layout as i64 + 1)];
        let Value::Record(_, f) = call("feed", args)? else { return None };
        let n = |k: usize| if let Some(Value::Whole(w)) = f.get(k) { *w } else { 0 };
        let first = |k: usize| if let Some(Value::Text(t)) = f.get(k) { t.chars().next().unwrap_or('\0') } else { '\0' };
        let key = match n(2) {
            1 => Some(Key::Char(first(3))),
            2 => Some(Key::Enter),
            3 => Some(Key::Backspace),
            4 => Some(Key::Delete),
            5 => Some(Key::Tab),
            6 => Some(Key::Esc),
            7 => Some(Key::Left),
            8 => Some(Key::Right),
            9 => Some(Key::Up),
            10 => Some(Key::Down),
            11 => Some(Key::Home),
            12 => Some(Key::End),
            13 => Some(Key::PageUp),
            14 => Some(Key::PageDown),
            15 => Some(Key::Ctrl(first(3))),
            16 => Some(Key::F(n(4) as u8)),
            17 => Some(Key::Menu),
            _ => None,
        };
        Some((n(0) as u64, first(1), key))
    }
}

/// Stand-ins for the kernel's clock, cores and clicks.
#[allow(dead_code)]
mod rtc {
    pub fn fat_timestamp() -> u32 {
        (46 << 25) | (11 << 21) | (20 << 16) | (12 << 11)
    }
    pub fn date() -> (u16, u8, u8) {
        (2026, 12, 8)
    }
}
#[allow(dead_code)]
mod smp {
    pub fn can_spawn() -> bool {
        false
    }
    pub fn spawn(t: Box<dyn FnOnce() + Send>) -> Result<(), Box<dyn FnOnce() + Send>> {
        Err(t)
    }
    pub fn sleep_on(_w: &core::sync::atomic::AtomicU64, _seen: u64) {}
    pub fn threads() -> usize {
        1
    }
    pub fn run(n: usize, f: &(dyn Fn(usize) + Sync)) {
        (0..n).for_each(f)
    }
}
mod cpu {
    pub fn now_us() -> u64 {
        static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        T0.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
    }
}
mod clicks {
    pub fn double(last: u64, now: u64) -> bool {
        now.saturating_sub(last) <= 40
    }
}

#[allow(dead_code)]
mod drive;
mod writer_checks;
mod sheet_checks;
mod zip_checks;

mod layout_demo;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("glyphcheck") {
        let mut f = font::FONTS.lock();
        for face in [font::Face::Sans, font::Face::Serif, font::Face::SerifItalic] {
            let mut g = |c: char| f.face_for(face, c);
            let _ = &mut g;
            let missing: String = "±√∑∫∏≤≥≠×÷∞→←↔⇒∂∇∈∉⊂∪∩∀∃αβγδεζηθικλμνξοπρστυφχψωΓΔΘΛΞΠΣΦΨΩ·…′″∘⋅−∓≈≡∝°ℝℕ∮∬⟨⟩⌊⌋⌈⌉".chars().filter(|&c| f.glyph_index(face, c) == 0 && f.face_for(face, c) == face).collect();
            println!("{:?} missing: {}", face, missing);
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("layout") {
        layout_demo::run(&std::env::args().nth(2).unwrap_or_else(|| String::from(".")));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("showcase") {
        let out = std::env::args().nth(2).unwrap_or_else(|| String::from("."));
        writer_checks::showcase(&out);
        sheet_checks::showcase(&out);
        return;
    }
    let out = std::env::args().nth(1).unwrap_or_else(|| String::from("edittest-out"));
    std::fs::create_dir_all(&out).unwrap();
    let mut t = drive::Tally::new(&out);
    writer_checks::run(&mut t);
    sheet_checks::run(&mut t);
    zip_checks::run(&mut t);
    t.finish();
}
