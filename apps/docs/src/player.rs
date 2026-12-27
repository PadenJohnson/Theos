//! A Bravo program in a window of its own, as any app has.
//!
//! Opened from the Applications menu (My programs: the programs Bravo's editor was asked to
//! put there) or with the Terminal's `launch`, the program runs at once, and the window is
//! all its own: what it shows, what it draws, the line an answer is typed on
//! (`stage.rs`). Along the bottom: how it's getting on, a button to stop it or run it
//! again, and one to open it in Bravo. The window's title is the program's name.
//!
//! Some of Theos's own apps are Bravo programs too (`BUILT`: the Calculator was the first).
//! Their text is part of this program, and each opens from the Applications menu like any
//! other app, in a window that's all its own.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::docshell::{DIM, INK};
use crate::fs::DirEntry;
use crate::gfx::{rgb, text_width, Canvas, Rect, Size};
use crate::keys::{Key, Keys};
use crate::library::Storage;
use crate::stage::{Stage, BAD, GOOD};
use crate::usb::Usb;

const BG: u32 = rgb(250, 250, 252);
const FOOT_BG: u32 = rgb(240, 242, 246);
/// The strip along the bottom, and the room round the stage.
const FOOT: i32 = 48;
const EDGE: i32 = 16;

/// The file every person's menu programs are listed in, a file's name to a line
/// (Bravo's editor writes it; the Applications menu and this window read it).
pub const MENU_FILE: &str = "Programs.txt";

/// The menu's programs, as the file lists them.
pub fn menu_programs() -> Vec<String> {
    let text = theos_app::read_own(MENU_FILE).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
    text.lines().map(|l| String::from(l.trim())).filter(|l| !l.is_empty()).collect()
}

/// A program's name as people see it: its file's, without the ending.
pub fn shown_name(file: &str) -> &str {
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    if stem.is_empty() {
        file
    } else {
        stem
    }
}

/// The apps of Theos's own that are written in Bravo: each one's name, its text
/// (`apps/bravo`), the files it keeps where Theos keeps its own rather than in a folder of
/// its own (the Clock's alarms, which Theos rings), and the Bravo files it uses (`use`),
/// which Theos carries with it (the Clock's `alarms`, which is the kernel's too: one file
/// reads Clock.txt for both), in the order the desktop numbers them when it starts this
/// program for one (`BUILT_FROM` and on).
pub const BUILT: [Built; 7] = [
    ("Calculator", include_str!("../../bravo/calculator.bravo"), &[], &[]),
    ("Game Studio", include_str!("../../bravo/studio.bravo"), &[], &[]),
    ("Clock", include_str!("../../bravo/clock.bravo"), &["Clock.txt"], &[("alarms", include_str!("../../../src/parts/alarms.bravo"))]),
    // (Notes.txt is each person's own: `~`. The notes file is read with the kernel's part,
    // which the search uses too; the box a note is written in is the apps' own.)
    (
        "Notes",
        include_str!("../../bravo/notes_app.bravo"),
        &["~Notes.txt"],
        &[("notes", include_str!("../../../src/parts/notes.bravo")), ("fuzzy", include_str!("../../../src/parts/fuzzy.bravo")), ("writing", include_str!("../../bravo/writing.bravo"))],
    ),
    // (Contacts.vcf, each person's own, read and written with the kernel's part.)
    (
        "Contacts",
        include_str!("../../bravo/contacts_app.bravo"),
        &["~Contacts.vcf"],
        &[("contacts", include_str!("../../../src/parts/contacts.bravo")), ("fuzzy", include_str!("../../../src/parts/fuzzy.bravo")), ("writing", include_str!("../../bravo/writing.bravo"))],
    ),
    // (Calendar.txt with the kernel's part, which rings the reminders and says what's on
    // under the clock; the birthdays from Contacts.vcf.)
    (
        "Calendar",
        include_str!("../../bravo/calendar_app.bravo"),
        &["~Calendar.txt", "~Contacts.vcf"],
        &[("calendar", include_str!("../../../src/parts/calendar.bravo")), ("contacts", include_str!("../../../src/parts/contacts.bravo")), ("writing", include_str!("../../bravo/writing.bravo"))],
    ),
    // (Pinch.txt, the household's cook book (`~`: each person's own where Settings says so:
    // `people::own_file_of`), read and written with `recipes.bravo`, and a
    // recipe that's being written, kept in a file of its own until it's saved; the photos
    // and other files that go with a recipe stay where they are in Theos storage.)
    (
        "Pinch",
        include_str!("../../bravo/pinch.bravo"),
        &["~Pinch.txt", "~Pinch draft.txt"],
        &[("recipes", include_str!("../../bravo/recipes.bravo")), ("fuzzy", include_str!("../../../src/parts/fuzzy.bravo")), ("writing", include_str!("../../bravo/writing.bravo"))],
    ),
];

pub type Built = (&'static str, &'static str, &'static [&'static str], &'static [(&'static str, &'static str)]);
pub const BUILT_FROM: u64 = 10;

/// Where the program is kept, to read it again from (it may have been changed in Bravo
/// since it was last run here).
enum Kept {
    /// In Theos storage: the folder, and the file's name.
    Library(DirEntry, String),
    Usb(u32, usize, DirEntry),
    /// One of Theos's own (`BUILT`): its text, the files Theos keeps for it, and the
    /// Bravo files it uses.
    Built(&'static str, &'static [&'static str], &'static [(&'static str, &'static str)]),
}

pub struct Player {
    stage: Stage,
    kept: Option<Kept>,
    /// The program's name as people see it (the window's title).
    name: String,
    keys: Keys,
    /// How things stand, said along the bottom, and whether that's bad news.
    state: (String, bool),
    /// The program was started and hasn't ended (so its end is still to be said).
    going: bool,
    /// The size last asked of Theos for this window (an app says how big its window is).
    sized: Option<(u32, u32)>,
}

/// The window's size for a program that isn't an app, if an app has had it made smaller.
const USUAL: (u32, u32) = (760, 520);

impl Player {
    pub fn new() -> Player {
        let mut stage = Stage::new();
        // (An app here has a window to itself: Esc is a key like any other to it.)
        stage.own_window = true;
        Player { stage, kept: None, name: String::new(), keys: Keys::default(), state: (String::new(), false), going: false, sized: None }
    }

    /// One of Theos's own apps that's written in Bravo (which of `BUILT`): it runs at once.
    pub fn open_built(&mut self, which: usize, storage: &mut Storage, usb: &mut Usb) {
        let Some((name, text, theirs, uses)) = BUILT.get(which) else { return };
        self.name = String::from(*name);
        self.kept = Some(Kept::Built(text, theirs, uses));
        self.run(storage, usb);
    }

    /// The program is one of Theos's own.
    fn built(&self) -> bool {
        matches!(self.kept, Some(Kept::Built(..)))
    }

    /// The window's title: an app's own, or the program's name.
    pub fn title(&self) -> Option<String> {
        self.stage.window_title().filter(|t| !t.trim().is_empty()).or_else(|| (!self.name.is_empty()).then(|| self.name.clone()))
    }

    /// A program in Theos storage, opened: it runs at once.
    pub fn open_library(&mut self, dir: DirEntry, entry: DirEntry, storage: &mut Storage, usb: &mut Usb) {
        self.name = String::from(shown_name(&entry.name));
        self.kept = Some(Kept::Library(dir, entry.name));
        self.run(storage, usb);
    }

    /// A program on a USB drive.
    pub fn open_usb(&mut self, drive: u32, vol: usize, entry: DirEntry, storage: &mut Storage, usb: &mut Usb) {
        self.name = String::from(shown_name(&entry.name));
        self.kept = Some(Kept::Usb(drive, vol, entry));
        self.run(storage, usb);
    }

    /// One of the menu's programs, by its place in the list: found by its name, wherever
    /// in Theos storage it is now.
    pub fn open_menu(&mut self, place: usize, storage: &mut Storage, usb: &mut Usb) {
        // (One of Theos's own apps is opened at one of its things instead: a note or a
        // person the Applications menu's search found, its place in the app's list. The
        // app hears of it once its window says what that does.)
        if self.built() {
            return self.stage.open_at(place as i64 + 1);
        }
        let Some(file) = menu_programs().into_iter().nth(place) else {
            return self.say("That program isn't in the menu any more.", true);
        };
        self.stage.forget();
        self.name = String::from(shown_name(&file));
        let wanted = file.to_lowercase();
        match storage.all_files(usb, &|n| n.to_lowercase() == wanted).into_iter().next() {
            Some((dir, entry)) => {
                self.kept = Some(Kept::Library(dir, entry.name));
                self.run(storage, usb);
            }
            None => {
                self.kept = None;
                self.say(&format!("{} isn't in Theos storage any more (it was renamed, moved to a drive or deleted).", file), true);
            }
        }
    }

    fn say(&mut self, words: &str, bad: bool) {
        self.state = (String::from(words), bad);
        self.going = false;
    }

    /// The program's text as it is now.
    fn read(&self, storage: &mut Storage, usb: &mut Usb) -> Result<String, String> {
        let bytes = match &self.kept {
            Some(Kept::Library(dir, name)) => {
                let inside = storage.list(usb, dir).map_err(|e| String::from(e.message()))?;
                let Some(entry) = inside.into_iter().find(|e| !e.is_dir && e.name.eq_ignore_ascii_case(name)) else { return Err(format!("{} isn't where it was any more.", name)) };
                storage.read_file(usb, &entry).map_err(|e| String::from(e.message()))?
            }
            Some(Kept::Usb(drive, vol, entry)) => usb.read_file(*drive, *vol, entry).map_err(|e| String::from(e.message()))?,
            Some(Kept::Built(text, ..)) => return Ok(String::from(*text)),
            None => return Err(String::from("There's no program here to run.")),
        };
        if bytes.len() > 2 * 1024 * 1024 {
            return Err(String::from("It's too big to be a Bravo program (over 2 MB)."));
        }
        let text = String::from_utf8_lossy(&bytes);
        Ok(String::from(text.strip_prefix('\u{FEFF}').unwrap_or(&text)))
    }

    /// Read the program, check it and start it (again).
    pub fn run(&mut self, storage: &mut Storage, usb: &mut Usb) {
        self.stage.forget();
        let source = match self.read(storage, usb) {
            Ok(s) => s,
            Err(why) => return self.say(&why, true),
        };
        // (The program's other files are beside it.)
        let beside = match &self.kept {
            Some(Kept::Library(dir, _)) => crate::bravorun::Beside::Folder(dir.clone()),
            Some(Kept::Built(_, _, uses)) => crate::bravorun::Beside::Carried(uses),
            _ => crate::bravorun::Beside::Nowhere("a program started from a drive can't use other files from there yet (copy its folder into Theos storage)"),
        };
        // (One of Theos's own goes by no file name of its own: Notes uses the kernel's
        // `notes`, which its name would otherwise be taken for.)
        let own = if self.built() { "" } else { self.name.as_str() };
        match crate::bravorun::made_ready(&source, own, &beside, false) {
            Ok(code) => {
                let theirs = match &self.kept {
                    Some(Kept::Built(_, theirs, _)) => *theirs,
                    _ => &[],
                };
                // (Opened to be used: it's as it was when it was last used, `Stage::
                // start_used`. One of Theos's own keeps that with the person's own files.)
                let own = self.built().then(|| format!("{} as it was.txt", self.name));
                self.stage.start_used(code, &self.name, theirs, Some(own));
                // (How long making it ready took, for the log: a program is made ready the
                // first time it's opened, and taken as it was after that.)
                theos_app::log(&format!("bravo: {} {} ({} lines)", self.name, crate::bravorun::last_made(), source.lines().count()));
                self.state = (String::from("Running"), false);
                self.going = true;
            }
            Err(problems) => {
                for p in &problems {
                    let at = crate::bravorun::place(&p.file, p.line);
                    self.stage.line(format!("{}{}: {}", at[..1].to_uppercase(), &at[1..], p.message), BAD, None);
                }
                self.say("It can't run until it's put right (Open in Bravo shows where)", true);
            }
        }
    }

    /// Theos changed a file it keeps for the program (the Clock's alarms: one that rang
    /// once is off now).
    pub fn changed(&mut self) {
        self.stage.files_changed();
    }

    /// The window is closing: the program is stopped and seen out.
    pub fn closing(&mut self) {
        // (An app that says what closing its window does does it first.)
        self.stage.closing();
        self.stage.forget();
    }

    /// Something happened in another of the app's windows (`theos_app::App::leaf`). True:
    /// the first window wants drawing again.
    pub fn leaf(&mut self, window: u8, e: theos_app::abi::Event) -> bool {
        let key = if e.kind == theos_app::abi::event::KEY { self.keys.feed(e.a as u8) } else { None };
        self.stage.leaf(window, e.kind, e.a, e.b, e.c, key)
    }

    // ---- where things are --------------------------------------------------------------------

    /// An app is open: the whole window is its own, as any app's is (no strip along the
    /// bottom until it has closed or been stopped).
    fn app_open(&self) -> bool {
        self.stage.live() && self.stage.has_window()
    }

    fn stage_place(&self, r: Rect) -> Rect {
        if self.app_open() {
            return r;
        }
        Rect::new(r.x + EDGE, r.y + EDGE, r.w - 2 * EDGE, r.h - FOOT - 2 * EDGE)
    }

    /// The buttons along the bottom, from the right: Open in Bravo, and Stop or Run again.
    fn buttons(&self, r: Rect) -> [(Rect, &'static str); 2] {
        let main = if self.stage.live() { "Stop" } else { "Run again" };
        let y = r.y + r.h - FOOT + 8;
        let w0 = text_width("Open in Bravo", Size::Small, true) + 28;
        let w1 = text_width(main, Size::Small, true) + 28;
        let first = Rect::new(r.x + r.w - EDGE - w0, y, w0, FOOT - 16);
        [(first, "Open in Bravo"), (Rect::new(first.x - 10 - w1, y, w1, FOOT - 16), main)]
    }

    pub fn draw(&self, c: &mut Canvas, r: Rect) {
        c.fill_rect(r.x, r.y, r.w, r.h, BG);
        if self.kept.is_none() && self.state.0.is_empty() {
            // (Opened with nothing to run.)
            c.text_centered(r.x + r.w / 2, r.y + r.h / 2 - 30, "Programs written in Bravo open here.", Size::Medium, true, INK);
            c.text_centered(r.x + r.w / 2, r.y + r.h / 2 + 4, "In Bravo, the Menu button puts the program you're writing into the Applications menu.", Size::Small, false, DIM);
            return;
        }
        let place = self.stage_place(r);
        c.set_clip(place);
        self.stage.draw(c, place);
        c.reset_clip();
        if self.app_open() {
            return;
        }
        // Along the bottom.
        let y = r.y + r.h - FOOT;
        c.fill_rect(r.x, y, r.w, FOOT, FOOT_BG);
        c.fill_rect(r.x, y, r.w, 1, rgb(214, 219, 228));
        let buttons = self.buttons(r);
        let room = buttons[1].0.x - (r.x + EDGE) - 16;
        let (words, colour) = match (self.stage.live(), self.stage.asking(), self.stage.has_picture()) {
            (true, true, _) => (String::from("It's asking: type the answer, then Enter"), GOOD),
            (true, false, _) if self.stage.has_window() => (String::from("Open (Esc closes it)"), GOOD),
            (true, false, true) => (String::from("Running: the keys are the program's, Esc stops it"), GOOD),
            (true, false, false) => (String::from("Running (Esc stops it)"), GOOD),
            _ => (self.state.0.clone(), if self.state.1 { BAD } else { DIM }),
        };
        let words = crate::photos::ellipsize(&words, room, Size::Small, true);
        c.text(r.x + EDGE, y + 15, &words, Size::Small, true, colour);
        for (k, (b, label)) in buttons.iter().enumerate() {
            // (Nothing to open in Bravo or to run again when there's no program.)
            // (And one of Theos's own isn't a file to open.)
            let able = self.kept.is_some() && !(k == 0 && self.built());
            let fill = if k == 1 && able { crate::gfx::accent() } else { rgb(226, 230, 237) };
            c.round_rect(b.x, b.y, b.w, b.h, 8, fill);
            c.text_centered(b.x + b.w / 2, b.y + (b.h - 20) / 2, label, Size::Small, true, if k == 1 && able { rgb(255, 255, 255) } else if able { INK } else { DIM });
        }
    }

    // ---- what's done to it -------------------------------------------------------------------

    pub fn on_press(&mut self, x: i32, y: i32, r: Rect, storage: &mut Storage, usb: &mut Usb) -> bool {
        if self.app_open() {
            let _ = self.stage.on_press(x, y, r);
            return true;
        }
        let buttons = self.buttons(r);
        if buttons[1].0.contains(x, y) && self.kept.is_some() {
            if self.stage.live() {
                self.stage.stop();
            } else {
                self.run(storage, usb);
            }
            return true;
        }
        if buttons[0].0.contains(x, y) && !self.built() {
            self.open_in_bravo(storage, usb);
            return true;
        }
        let _ = self.stage.on_press(x, y, self.stage_place(r));
        true
    }

    /// The program opened in Bravo's editor, to read or change.
    fn open_in_bravo(&mut self, storage: &mut Storage, usb: &mut Usb) {
        match &self.kept {
            Some(Kept::Library(dir, name)) => {
                let found = storage.list(usb, dir).ok().and_then(|l| l.into_iter().find(|e| !e.is_dir && e.name.eq_ignore_ascii_case(name)));
                match found {
                    Some(entry) => theos_app::open_in("Bravo", entry.first_cluster, dir.first_cluster),
                    None => theos_app::notice("That program isn't where it was any more", 5),
                }
            }
            Some(Kept::Usb(_, _, entry)) => theos_app::open_in("Bravo", entry.first_cluster, 0),
            Some(Kept::Built(..)) => {}
            None => theos_app::open_app("Bravo"),
        }
    }

    pub fn on_drag(&mut self, x: i32, y: i32, r: Rect) -> bool {
        self.stage.on_drag(x, y, self.stage_place(r));
        false
    }

    pub fn on_release(&mut self) -> bool {
        self.stage.on_release();
        false
    }

    pub fn on_hover(&mut self, x: i32, y: i32, r: Rect) -> bool {
        self.stage.on_hover(x, y, self.stage_place(r));
        false
    }

    pub fn on_wheel(&mut self, delta: i8, r: Rect) -> bool {
        let place = if self.app_open() { r } else { self.stage_place(r) };
        if !self.stage.wheel_on_canvas(delta, place) {
            self.stage.on_wheel(delta);
        }
        true
    }

    /// A key: the program's own while it draws or has asked something; otherwise F5 runs it
    /// again and Esc stops it. None: not a key for this window.
    pub fn on_key(&mut self, sc: u8, storage: &mut Storage, usb: &mut Usb) -> Option<bool> {
        let key = self.keys.feed(sc);
        // (An app in its own window is closed by closing the window, as any app is: Esc
        // is a key like any other to it, which it hears of if it says what keys do.)
        if self.stage.wants_keys() {
            return Some(self.stage.on_key(sc, key));
        }
        match key? {
            Key::F(5) if self.kept.is_some() => self.run(storage, usb),
            Key::Esc if self.stage.live() => self.stage.stop(),
            Key::PageUp => self.stage.on_wheel(-1),
            Key::PageDown => self.stage.on_wheel(1),
            _ => return None,
        }
        Some(true)
    }

    /// A frame: a little more of the program. True: draw again.
    pub fn tick(&mut self) -> bool {
        let turn = self.stage.tick();
        // An app says how big its window is; a program that isn't one gets the usual size
        // back if the window was made small for an app before it.
        let want = match self.stage.window_size() {
            Some(size) => Some(size),
            None if self.sized.is_some() && self.stage.live() => Some(USUAL),
            None => None,
        };
        if let Some((w, h)) = want.filter(|w| self.sized != Some(*w)) {
            theos_app::window_size(w, h);
            self.sized = if self.stage.window_size().is_some() { Some((w, h)) } else { None };
        }
        if self.going && !self.stage.live() {
            self.going = false;
            self.state = match &turn.ended {
                Some(Err(s)) if s.message == "stopped" => (String::from("Stopped"), false),
                Some(Err(s)) if s.line > 0 && s.file.is_none() => (format!("Stopped at line {} (Open in Bravo shows it)", s.line), true),
                Some(Err(s)) if s.line > 0 => (format!("Stopped at {}", crate::bravorun::place(&s.file, s.line)), true),
                Some(Err(_)) => (String::from("Stopped"), true),
                _ => (String::from("Finished (F5 runs it again)"), false),
            };
            return true;
        }
        turn.redraw
    }
}
