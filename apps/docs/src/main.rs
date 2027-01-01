//! Theos's document and reading apps as a program of their own, started for one of them in
//! each window (`theos_app::arg`): Writer, PDF, the Text Editor, Paint, Spreadsheets, Books,
//! Discover, and (here because they're built on the Text Editor and on each other)
//! Bravo's editor and the Terminal. Each is its source as it was written inside the kernel (moved here,
//! or built from `src/` where the kernel shares it), with what the desktop did for it done
//! here through Theos's calls: the printers and printing, the window's title, a file opened
//! from Files or the search, where each book was left, the spelling dictionary.

#![no_std]
#![no_main]

extern crate alloc;
#[macro_use]
extern crate theos_app;

pub use theos_app::{apps, clicks, cpu, flate, font, fontfile, fs, gfx, image, imgfmt, interrupts, keys, library, math, media, parts, raster, rtc, smp, sync, usb, video};

#[allow(dead_code)]
mod books;
/// Bravo, the language for apps: read, checked and run here as `tools/bravotest` tests it.
#[allow(dead_code)]
#[path = "../../../src/bravo/mod.rs"]
mod bravo;
mod bravoedit;
mod bravoguide;
mod bravoseen;
mod build;
mod history;
#[allow(dead_code, unused_imports)]
#[path = "../../../src/g3d/mod.rs"]
pub mod g3d;
// A shader written in Bravo held to the Rust it stands for, by the Terminal's `selftest`:
// here it can have code of the processor's own (`theos_app::code`), which the kernel can't.
#[path = "../../../src/shadecheck.rs"]
mod shadecheck;
// (The game layer is a library: a studio to come uses the rest of it.)
#[allow(dead_code)]
#[path = "../../../src/game/mod.rs"]
mod game;
mod view3;
mod bravorun;
mod paper;
mod player;
mod stage;
#[allow(dead_code)]
mod chartdraw;
#[allow(dead_code, unused_imports)]
#[path = "../../../src/doc/mod.rs"]
pub mod doc;
#[allow(dead_code)]
#[path = "../../../src/docapps.rs"]
mod docapps;
#[allow(dead_code)]
#[path = "../../../src/docshell.rs"]
mod docshell;
#[allow(dead_code)]
mod documents;
#[allow(dead_code)]
mod epub;
#[allow(dead_code, unused_imports)]
#[path = "../../../src/edit.rs"]
mod edit;
#[allow(dead_code)]
#[path = "../../../src/guide.rs"]
mod guide;
#[allow(dead_code)]
#[path = "../../../src/html.rs"]
mod html;
#[allow(dead_code)]
#[path = "../../../src/icons.rs"]
mod icons;
#[allow(dead_code)]
mod paint;
#[allow(dead_code)]
#[path = "../../../src/partrun.rs"]
mod partrun;
#[allow(dead_code, unused_imports)]
#[path = "../../../src/pdf/mod.rs"]
pub mod pdf;
mod pdfpart;
/// (The records of the PDF window's part, made by `tools/partrecords.py`.)
mod pdfuifacts;
#[allow(dead_code)]
mod pdfui;
#[allow(dead_code)]
#[path = "../../../src/print.rs"]
mod print;

/// (What a window's part says is to be drawn, made on the canvas: the kernel's own file.)
#[path = "../../../src/strokes.rs"]
mod strokes;
#[allow(dead_code)]
mod reader;
#[allow(dead_code, unused_imports)]
#[path = "../../../src/retouch.rs"]
mod retouch;
#[allow(dead_code)]
mod sheetui;
mod terminal;
#[allow(dead_code)]
#[path = "../../../src/spell.rs"]
mod spell;
#[allow(dead_code)]
mod textedit;
#[allow(dead_code)]
#[path = "../../../src/textfield.rs"]
mod textfield;
#[allow(dead_code)]
mod wiki;
/// Discover's own parts (progress, quizzes, stars) and its topics.
mod discover;
mod topics;
#[allow(dead_code)]
mod writer;
#[allow(dead_code)]
#[path = "../../../src/xz.rs"]
mod xz;
/// zstd, as the encyclopedias pack their articles (Theos's own, in the kernel's folder).
#[allow(dead_code)]
#[path = "../../../src/zstd.rs"]
mod zstd;
#[allow(dead_code)]
mod zim;

/// Names the kernel's code looks for.
pub mod desktop {
    pub use theos_app::apps::App;

    /// The app with this name (as the Applications menu names it).
    pub fn app_named(name: &str) -> Option<App> {
        theos_app::apps::ALL.iter().copied().find(|a| a.name().eq_ignore_ascii_case(name))
    }
}
pub mod photos {
    pub use theos_app::gfx::{ellipsize, ellipsize_left};
    pub use theos_app::mediaio::Source;
}
pub mod movie {
    pub use theos_app::mediaio::Io;
}
pub mod movieui {
    pub use theos_app::mediaio::LibIo;
}
pub mod speak {
    pub use theos_app::speak::*;
}
pub mod disk {
    pub use theos_app::text::human;
}
pub mod settings {
    pub use theos_app::text::when_text;
}
pub mod display {
    //! The drive Theos started from: the books that come on the stick.
    use alloc::string::String;
    use alloc::vec::Vec;

    pub fn boot_folder(_storage: &mut crate::library::Storage, _usb: &mut crate::usb::Usb, folder: &str) -> Result<Vec<crate::fs::DirEntry>, String> {
        crate::library::boot_folder(folder)
    }

    pub fn boot_read_part(_storage: &mut crate::library::Storage, _usb: &mut crate::usb::Usb, file: &crate::fs::DirEntry, offset: u64, len: usize) -> Option<Vec<u8>> {
        crate::library::boot_read_part(file, offset, len)
    }
}

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use docshell::{DocApp, DocShell, DocsAction};
use gfx::{Canvas, Rect};
use library::Storage;
use print::{Layout, Paper, PrinterId, PrinterInfo};
use theos_app::abi::{call, wire};
use usb::Usb;

enum Doc {
    /// Writer, PDF, the Text Editor or Paint.
    Shell(Box<dyn DocApp>),
    Sheets(documents::DocsApp),
    Books(books::BooksApp),
    Wiki(wiki::WikiApp),
    Terminal(terminal::Terminal),
    /// A Bravo program in a window of its own.
    Program(player::Player),
}

struct Window {
    doc: Doc,
    storage: Storage,
    usb: Usb,
    /// What the window's title was last said to be, and what was last said to be read.
    title: Option<String>,
    reading: Option<(String, u64)>,
    /// Books: where the books were left, as last kept.
    places: Option<String>,
}

impl Window {
    fn new() -> Window {
        // (The 3D stage, which draws a Bravo game's world in space, times its pictures.)
        g3d::stage::set_clock(crate::cpu::now_us);
        // (The spreadsheet's formula engine, in Bravo, with machine code where it can.)
        crate::doc::formula::set_machine(|code| {
            crate::bravo::native::make(code, &mut |bytes| theos_app::code(bytes));
        });
        // (And the graphics chip, where Theos draws with one: the stage's scenes go to it.)
        static CHIP: g3d::chip::Hooks = g3d::chip::Hooks { can: theos_app::render3d::scenes, picture: theos_app::render3d::picture, forget: theos_app::render3d::forget, scene: theos_app::render3d::scene };
        g3d::chip::set_hooks(&CHIP);
        let mut storage = Storage::new();
        let mut usb = Usb::new();
        // Spelling and clicks as chosen in Settings, and the words added to the dictionary.
        let settings = theos_app::settings_text();
        if let Some(m) = theos_app::setting(&settings, "spelling").and_then(|v| v.parse::<usize>().ok()) {
            spell::set_mode(m);
        }
        theos_app::clicks_from_settings(&settings);
        theos_app::text::set_clock24(theos_app::setting(&settings, "clock24").as_deref() == Some("1"));
        if let Some(t) = theos_app::read_file("Dictionary.txt") {
            spell::load_user(core::str::from_utf8(&t).unwrap_or(""));
        }
        let doc = match theos_app::arg() {
            0 => Doc::Shell(DocShell::new(&writer::KIND, writer::new_doc, writer::load) as Box<dyn DocApp>),
            1 => Doc::Shell(DocShell::new(&pdfui::KIND, pdfui::new_doc, pdfui::load) as Box<dyn DocApp>),
            2 => Doc::Shell(DocShell::new(&textedit::KIND, textedit::new_doc, textedit::load) as Box<dyn DocApp>),
            3 => Doc::Shell(DocShell::new(&paint::KIND, paint::new_doc, paint::load) as Box<dyn DocApp>),
            4 => Doc::Sheets(documents::DocsApp::new()),
            5 => {
                let mut b = books::BooksApp::new();
                let t = theos_app::read_own("Books.txt");
                b.load_places(t.as_deref().and_then(|t| core::str::from_utf8(t).ok()));
                Doc::Books(b)
            }
            6 => Doc::Wiki(wiki::WikiApp::new()),
            7 => Doc::Shell(DocShell::new(&bravoedit::KIND, bravoedit::new_doc, bravoedit::load) as Box<dyn DocApp>),
            9 => Doc::Program(player::Player::new()),
            // One of Theos's own apps that's written in Bravo (`player::BUILT`).
            n if n >= player::BUILT_FROM && n < player::BUILT_FROM + player::BUILT.len() as u64 => {
                let mut built = player::Player::new();
                built.open_built((n - player::BUILT_FROM) as usize, &mut storage, &mut usb);
                Doc::Program(built)
            }
            _ => Doc::Terminal(terminal::Terminal::new(&mut terminal::Io { storage: &mut storage, usb: &mut usb })),
        };
        let mut w = Window { doc, storage: Storage::new(), usb: Usb::new(), title: None, reading: None, places: None };
        core::mem::swap(&mut w.storage, &mut storage);
        core::mem::swap(&mut w.usb, &mut usb);
        w.look_again();
        theos_app::frame_in(1);
        w
    }

    /// The list of documents, the shelf, the encyclopedias: made again.
    fn look_again(&mut self) {
        self.storage.refresh();
        let (storage, usb) = (&mut self.storage, &mut self.usb);
        match &mut self.doc {
            Doc::Shell(d) if !d.editing() => d.refresh(storage, usb),
            Doc::Sheets(d) if !d.editing() => d.refresh(storage, usb),
            Doc::Books(b) => b.opened(storage, usb),
            Doc::Wiki(w) => w.opened(storage, usb),
            Doc::Terminal(t) => t.changed(&mut terminal::Io { storage, usb }),
            _ => {}
        }
    }

    /// What a document app asked for.
    fn docs(&mut self, a: DocsAction) -> bool {
        match a {
            DocsAction::None => false,
            DocsAction::Redraw => true,
            DocsAction::Toast(m) => {
                theos_app::notice(&m, 5);
                self.look_again();
                true
            }
            DocsAction::WantPrinters => {
                let list = printers();
                match &mut self.doc {
                    Doc::Shell(d) => d.start_print(list),
                    Doc::Sheets(d) => d.start_print(list),
                    _ => {}
                }
                true
            }
            DocsAction::Print { pages, layout, printer } => {
                if !print(&pages, layout, &printer) {
                    theos_app::notice("Couldn't print: that printer isn't there any more", 6);
                }
                true
            }
        }
    }

    fn books(&mut self, a: books::BooksAction) -> bool {
        match a {
            books::BooksAction::None => false,
            books::BooksAction::Redraw => true,
            books::BooksAction::SavePlaces(t) => {
                self.keep_places(t);
                true
            }
        }
    }

    /// Where each book was left, kept in the person's Books.txt (when it changed).
    fn keep_places(&mut self, t: String) {
        if self.places.as_deref() != Some(t.as_str()) {
            if theos_app::write_own("Books.txt", t.as_bytes()) {
                self.places = Some(t);
            }
        }
    }

    /// After anything: the window's title, what's being read, words added to the dictionary.
    fn after(&mut self) {
        let title = match &self.doc {
            Doc::Shell(d) => d.title(),
            Doc::Sheets(d) => d.title(),
            Doc::Program(p) => p.title(),
            _ => None,
        };
        if title != self.title {
            theos_app::title(title.as_deref().unwrap_or(""));
            self.title = title;
        }
        if let Doc::Books(b) = &self.doc {
            let now = b.now_reading();
            if now.as_ref().map(|(n, s, _)| (n.clone(), *s)) != self.reading {
                if let Some((name, size, title)) = &now {
                    theos_app::recent(name, *size, title);
                }
                self.reading = now.map(|(n, s, _)| (n, s));
            }
        }
        if spell::take_dirty() {
            // (Another window may have added words too: theirs are kept with these.)
            let mine = spell::user_text();
            let mut all: Vec<String> = theos_app::read_file("Dictionary.txt").and_then(|t| String::from_utf8(t).ok()).unwrap_or_default().lines().map(String::from).collect();
            for w in mine.lines() {
                if !all.iter().any(|a| a == w) {
                    all.push(String::from(w));
                }
            }
            let mut text = all.join("\n");
            text.push('\n');
            theos_app::write_file("Dictionary.txt", text.as_bytes());
        }
    }
}

/// The printers there are, as the print dialogs want them.
fn printers() -> Vec<PrinterInfo> {
    let mut buf = alloc::vec![0u8; 4096];
    let n = loop {
        let (n, need) = theos_app::sys(call::PRINTERS, buf.as_mut_ptr() as u64, buf.len() as u64, 0);
        if n != call::NONE {
            break n as usize;
        }
        if need as usize > buf.len() {
            buf = alloc::vec![0; need as usize];
            continue;
        }
        return Vec::new();
    };
    let mut r = wire::R::new(&buf[..n]);
    let count = r.u32().unwrap_or(0);
    let mut out = Vec::new();
    for _ in 0..count {
        let (Some(kind), Some(id), Some(name), Some(color), Some(papers), Some(dpi)) = (r.u8(), r.u32(), r.str(), r.u8(), r.u8(), r.u32()) else { break };
        let id = match kind {
            1 => PrinterId::Usb(id),
            2 => PrinterId::Net(id),
            3 => PrinterId::Test,
            _ => PrinterId::TestScanner,
        };
        let papers = Paper::ALL.iter().enumerate().filter(|(k, _)| papers & 1 << k != 0).map(|(_, p)| *p).collect();
        out.push(PrinterInfo { id, name, ipp: false, lang: print::Lang::Pcl, color: color != 0, papers, dpi });
    }
    out
}

/// Hand the pages over and print them: false if the printer has gone.
fn print(pages: &[Canvas], layout: Layout, printer: &PrinterInfo) -> bool {
    for p in pages {
        if theos_app::sys(call::PRINT_PAGE, p.px.as_ptr() as u64, p.w as u64, p.h as u64).0 != 0 {
            return false;
        }
    }
    let (kind, id) = match printer.id {
        PrinterId::Usb(n) => (1, n),
        PrinterId::Net(n) => (2, n),
        PrinterId::Test => (3, 0),
        PrinterId::TestScanner => (4, 0),
    };
    let paper = Paper::ALL.iter().position(|p| *p == layout.paper).unwrap_or(0) as u8;
    let mut w = wire::W::new();
    w.u8(kind).u32(id).u8(paper).u8(layout.per_page.min(9) as u8).u8(layout.fill as u8).u8(layout.color as u8).u8(layout.copies.min(99) as u8);
    theos_app::sys(call::PRINT, w.0.as_ptr() as u64, w.0.len() as u64, 0).0 == 0
}

impl theos_app::App for Window {
    /// Drawn at the screen's own pixels at Settings > Size's larger sizes: everything goes
    /// through the canvas's calls, laid out in the window's own measure, and what's a
    /// picture (a Bravo program's papers, `paper.rs`) is made for the scale. Not yet: PDF,
    /// whose pages, and Paint, whose picture, are pixels they make themselves, a pixel a
    /// dot; those two are drawn small and enlarged, as every app was at first.
    fn native(&self) -> bool {
        !matches!(theos_app::arg(), 1 | 3)
    }

    fn draw(&mut self, c: &mut Canvas, r: Rect) {
        let (storage, usb) = (&mut self.storage, &mut self.usb);
        match &mut self.doc {
            Doc::Shell(d) => d.draw(c, r),
            Doc::Sheets(d) => d.draw(c, r),
            Doc::Books(b) => b.draw(c, r),
            Doc::Wiki(w) => w.draw(c, r, storage, usb),
            Doc::Terminal(t) => t.draw(c, r),
            Doc::Program(p) => p.draw(c, r),
        }
    }

    fn press(&mut self, x: i32, y: i32, r: Rect, right: bool) -> bool {
        let (storage, usb) = (&mut self.storage, &mut self.usb);
        let redraw = match &mut self.doc {
            Doc::Shell(d) if right => {
                let a = d.on_right_press(x, y, r, storage, usb);
                self.docs(a)
            }
            Doc::Sheets(d) if right => {
                let a = d.on_right_press(x, y, r, storage, usb);
                self.docs(a)
            }
            _ if right => false,
            Doc::Shell(d) => {
                let a = d.on_press(x, y, r, theos_app::event_ticks(), storage, usb);
                self.docs(a)
            }
            Doc::Sheets(d) => {
                let a = d.on_press(x, y, r, theos_app::event_ticks(), storage, usb);
                self.docs(a)
            }
            Doc::Books(b) => {
                let a = b.on_press(x, y, r, storage, usb);
                self.books(a)
            }
            Doc::Wiki(w) => matches!(w.on_press(x, y, r, storage, usb), wiki::WikiAction::Redraw),
            Doc::Terminal(_) => false,
            Doc::Program(p) => p.on_press(x, y, r, storage, usb),
        };
        self.after();
        redraw
    }

    fn hover(&mut self, x: i32, y: i32, r: Rect) -> bool {
        match &mut self.doc {
            Doc::Shell(d) => d.on_hover(x, y, r),
            Doc::Program(p) => p.on_hover(x, y, r),
            _ => false,
        }
    }

    fn drag(&mut self, x: i32, y: i32, r: Rect) -> bool {
        match &mut self.doc {
            Doc::Shell(d) => d.on_drag(x, y, r),
            Doc::Sheets(d) => d.on_drag(x, y, r),
            Doc::Program(p) => p.on_drag(x, y, r),
            _ => false,
        }
    }

    fn release(&mut self, _x: i32, _y: i32, _r: Rect) -> bool {
        let redraw = match &mut self.doc {
            Doc::Shell(d) => d.on_release(),
            Doc::Sheets(d) => d.on_release(),
            Doc::Program(p) => p.on_release(),
            _ => false,
        };
        self.after();
        redraw
    }

    fn key(&mut self, sc: u8, r: Rect) -> Option<bool> {
        let (storage, usb) = (&mut self.storage, &mut self.usb);
        let k = match &mut self.doc {
            Doc::Shell(d) => d.on_key(sc, r, storage, usb).map(|a| self.docs(a)),
            Doc::Sheets(d) => d.on_key(sc, r, storage, usb).map(|a| self.docs(a)),
            Doc::Books(b) => b.on_key(sc).map(|a| self.books(a)),
            Doc::Wiki(w) => w.on_key(sc, storage, usb).map(|a| matches!(a, wiki::WikiAction::Redraw)),
            Doc::Terminal(t) => {
                let k = t.on_key(sc, &mut terminal::Io { storage, usb });
                if t.wants_close() {
                    t.closing(&mut terminal::Io { storage, usb });
                    theos_app::exit("");
                }
                k
            }
            Doc::Program(p) => p.on_key(sc, storage, usb),
        };
        self.after();
        // (A key coming up isn't one the desktop wants passed on.)
        if k.is_none() && (sc & 0x80 != 0 || sc == 0xE0) {
            return Some(false);
        }
        k
    }

    fn wheel(&mut self, steps: i32, r: Rect) -> bool {
        let delta = (-steps).clamp(-127, 127) as i8;
        match &mut self.doc {
            Doc::Shell(d) => d.on_wheel(delta, r),
            Doc::Sheets(d) => d.on_wheel(delta, r),
            Doc::Books(b) => {
                let a = b.on_wheel(delta, r);
                self.books(a)
            }
            Doc::Wiki(w) => w.on_wheel(delta, r),
            Doc::Terminal(t) => t.on_wheel(delta),
            Doc::Program(p) => p.on_wheel(delta, r),
        }
    }

    fn wheel_at(&mut self, steps: i32, x: i32, y: i32, r: Rect) -> bool {
        let delta = (-steps).clamp(-127, 127) as i8;
        match &mut self.doc {
            Doc::Shell(d) => d.on_wheel_at(delta, x, y, r),
            _ => self.wheel(steps, r),
        }
    }

    fn frame(&mut self, _now: u64, _r: Rect) -> bool {
        let (storage, usb) = (&mut self.storage, &mut self.usb);
        let (redraw, soon) = match &mut self.doc {
            // Books: the shelf's titles and covers read one book at a time; the pages turning
            // along with reading aloud; where the book is open kept now and then.
            Doc::Books(b) => {
                let mut redraw = false;
                if b.busy() {
                    redraw |= b.tick(storage, usb);
                }
                redraw |= b.follow();
                let soon = b.busy() || speak::reading_for(speak::BOOKS);
                (redraw, soon)
            }
            // Discover: the sentence read aloud kept on screen; the tiles' and cards' pictures
            // made a couple at a time; what's been read kept.
            Doc::Wiki(w) => {
                let (made, more) = w.tick(storage, usb);
                (w.follow_reading() | made, more || speak::reading_for(speak::DISCOVER))
            }
            // A program running in Bravo's editor, or its text checked after a pause; what
            // the Terminal is in the middle of (each asks for its own next frame).
            Doc::Shell(d) => (d.tick(), false),
            Doc::Terminal(t) => (t.tick(&mut terminal::Io { storage, usb }), false),
            Doc::Program(p) => (p.tick(), false),
            _ => (false, false),
        };
        if let Doc::Books(b) = &mut self.doc {
            if let Some(t) = b.place_now() {
                self.keep_places(t);
            }
        }
        self.after();
        match self.doc {
            Doc::Books(_) | Doc::Wiki(_) => theos_app::frame_in(if soon { 1 } else { 200 }),
            _ => {}
        }
        redraw
    }

    fn scroll_info(&self, r: Rect) -> Option<(Rect, i32, i32)> {
        match &self.doc {
            Doc::Shell(d) => d.scroll_info(r),
            Doc::Sheets(d) => d.scroll_info(r),
            Doc::Wiki(w) => w.scroll_info(r),
            Doc::Books(_) | Doc::Terminal(_) | Doc::Program(_) => None,
        }
    }

    fn set_scroll(&mut self, v: i32) {
        match &mut self.doc {
            // (The scroll bar's area is the same whatever the window's size says here.)
            Doc::Shell(d) => d.set_scroll(v, Rect::new(0, 0, 0, 0)),
            Doc::Sheets(d) => d.set_scroll(v),
            Doc::Wiki(w) => w.set_scroll(v),
            Doc::Books(_) | Doc::Terminal(_) | Doc::Program(_) => {}
        }
    }

    fn changed(&mut self) -> bool {
        if let Doc::Program(p) = &mut self.doc {
            p.changed();
        }
        self.look_again();
        true
    }

    /// Something happened in another window of a Bravo app's (only a program has any).
    fn leaf(&mut self, window: u8, e: theos_app::abi::Event) -> bool {
        match &mut self.doc {
            Doc::Program(p) => p.leaf(window, e),
            // (An app run in Bravo's editor has its other windows too.)
            Doc::Shell(d) => d.on_leaf(window, e.kind, e.a, e.b, e.c),
            _ => false,
        }
    }

    fn closing(&mut self) {
        let (storage, usb) = (&mut self.storage, &mut self.usb);
        if let Doc::Terminal(t) = &mut self.doc {
            t.closing(&mut terminal::Io { storage, usb });
        }
        if let Doc::Program(p) = &mut self.doc {
            p.closing();
        }
    }

    fn open(&mut self, what: theos_app::Open) -> bool {
        use docshell::DocSrc;
        use theos_app::Open;
        let (storage, usb) = (&mut self.storage, &mut self.usb);
        let redraw = match (&mut self.doc, what) {
            (Doc::Shell(d), Open::Library { dir, entry }) => {
                let a = d.open_src(DocSrc::Library { dir, entry }, storage, usb);
                self.docs(a) | true
            }
            (Doc::Shell(d), Open::Usb { drive, vol, entry }) => {
                let a = d.open_src(DocSrc::Usb { drive, vol, entry }, storage, usb);
                self.docs(a) | true
            }
            (Doc::Sheets(d), Open::Library { dir, entry }) => {
                let a = d.open_src(DocSrc::Library { dir, entry }, storage, usb);
                self.docs(a) | true
            }
            (Doc::Sheets(d), Open::Usb { drive, vol, entry }) => {
                let a = d.open_src(DocSrc::Usb { drive, vol, entry }, storage, usb);
                self.docs(a) | true
            }
            (Doc::Books(b), Open::Named(name, _)) => {
                let a = b.open_file(&name, storage, usb);
                if b.now_reading().is_none() {
                    theos_app::notice("Books couldn't find that book", 4);
                }
                self.books(a) | true
            }
            (Doc::Wiki(w), Open::LookUp(q)) => {
                w.look_up(&q, storage, usb);
                true
            }
            // A program to run: from the menu (by its place in the list of the person's
            // programs), or a file another app was shown (the Terminal's `launch`).
            (Doc::Program(p), Open::Item(place)) => {
                p.open_menu(place, storage, usb);
                true
            }
            (Doc::Program(p), Open::Library { dir, entry }) => {
                p.open_library(dir, entry, storage, usb);
                true
            }
            (Doc::Program(p), Open::Usb { drive, vol, entry }) => {
                p.open_usb(drive, vol, entry, storage, usb);
                true
            }
            _ => false,
        };
        self.after();
        redraw
    }
}

theos_app::main!(Window::new);
