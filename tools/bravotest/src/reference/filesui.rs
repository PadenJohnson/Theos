//! The Files window's drawing and where its things are, as Theos's kernel had them in Rust
//! (`src/files.rs`, until 25 December 2026), kept here to hold the Bravo part
//! (`src/parts/filesui.bravo`) against. The drawing is as it was, line for line; the canvas it
//! draws on writes each call down as the stroke the part would list, and what it asked the
//! kernel it asks `kernel` below, which answers from what the test says the kernel knows
//! (`Known`). What a press lands on (`hit`) is the old `on_press` with each thing it did
//! replaced by its name.

#![allow(dead_code, unused_variables, unused_imports, clippy::all)]

use std::cell::RefCell;

use self::kernel::desktop::App;
use self::kernel::disk::human;
use self::kernel::fs::DirEntry;
use self::kernel::gfx::{rgb, text_width, Canvas, Rect, Size};
use self::kernel::icons;
use self::kernel::import::is_photo;
use self::kernel::library::Storage;
use self::kernel::lockjob::is_locked_name;
use self::kernel::math::argon2::Cost;
use self::kernel::textfield::{PassField, TextField};
use self::kernel::usb::Usb;
use self::kernel::vaultjob;
use crate::filesfacts as told;

/// What the kernel is said to know.
#[derive(Clone, Default, Debug)]
pub struct Known {
    /// The drives, discs and phones: each one's name and kind (0 a stick, 1 a phone, 2 a card,
    /// 3 a disc).
    pub drives: Vec<(String, i64)>,
    pub stuck: bool,
    /// Whether drives can be written to.
    pub writable: bool,
    pub vault_sizes: Option<String>,
    pub vault_locked: bool,
    pub kids: bool,
    pub one_click: bool,
    pub accent: u32,
    pub colours: Vec<u32>,
    /// A locked drive's key number, description and needs.
    pub locked: Option<(String, String, Vec<String>)>,
}

thread_local! {
    static KNOWN: RefCell<Known> = RefCell::new(Known::default());
}

pub fn told_that(k: &Known) {
    KNOWN.with(|t| *t.borrow_mut() = k.clone());
}

/// What it's said to know now.
pub fn known_now() -> Known {
    known(|k| k.clone())
}

fn known<T>(read: impl FnOnce(&Known) -> T) -> T {
    KNOWN.with(|t| read(&t.borrow()))
}

pub mod kernel {
    use super::known;

    pub mod gfx {
        use crate::filesfacts::Stroke;
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub struct Rect {
            pub x: i32,
            pub y: i32,
            pub w: i32,
            pub h: i32,
        }
        impl Rect {
            pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
                Self { x, y, w, h }
            }
            pub fn contains(&self, px: i32, py: i32) -> bool {
                px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
            }
        }
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Size {
            Small,
            Medium,
            Large,
        }
        pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
            (r as u32) << 16 | (g as u32) << 8 | b as u32
        }
        pub fn accent() -> u32 {
            super::known(|k| k.accent)
        }
        pub fn text_width(s: &str, size: Size, bold: bool) -> i32 {
            crate::filescheck::wide(s, size == Size::Medium, bold)
        }
        /// A canvas that writes down what's drawn on it.
        #[derive(Default)]
        pub struct Canvas {
            pub strokes: Vec<Stroke>,
        }
        impl Canvas {
            fn put(&mut self, kind: i64, n: [i32; 6], shade: u32) {
                self.strokes.push(Stroke { kind, a: n[0] as i64, b: n[1] as i64, c: n[2] as i64, d: n[3] as i64, e: n[4] as i64, f: n[5] as i64, shade: shade as i64, ..Stroke::default() });
            }
            pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
                self.put(0, [x, y, w, h, 0, 0], c);
            }
            pub fn round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
                self.put(1, [x, y, w, h, r, 0], c);
            }
            pub fn round_rect_alpha(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32, alpha: u32) {
                self.put(2, [x, y, w, h, r, alpha as i32], c);
            }
            pub fn fill_rect_alpha(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32, alpha: u32) {
                self.put(3, [x, y, w, h, alpha as i32, 0], c);
            }
            pub fn circle(&mut self, cx: i32, cy: i32, r: i32, c: u32) {
                self.put(4, [cx, cy, r, 0, 0, 0], c);
            }
            pub fn line_thick(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, w: i32, c: u32) {
                self.put(5, [x0, y0, x1, y1, w, 0], c);
            }
            pub fn triangle(&mut self, p: [(i32, i32); 3], c: u32) {
                self.put(6, [p[0].0, p[0].1, p[1].0, p[1].1, p[2].0, p[2].1], c);
            }
            pub fn text(&mut self, x: i32, y: i32, s: &str, size: Size, bold: bool, c: u32) -> i32 {
                self.strokes.push(Stroke { kind: 7, a: x as i64, b: y as i64, shade: c as i64, words: String::from(s), big: size == Size::Medium, strong: bold, ..Stroke::default() });
                0
            }
            pub fn text_centered(&mut self, cx: i32, y: i32, s: &str, size: Size, bold: bool, c: u32) {
                self.strokes.push(Stroke { kind: 8, a: cx as i64, b: y as i64, shade: c as i64, words: String::from(s), big: size == Size::Medium, strong: bold, ..Stroke::default() });
            }
            pub fn set_clip(&mut self, r: Rect) {
                self.put(9, [r.x, r.y, r.w, r.h, 0, 0], 0);
            }
            pub fn card(&mut self, x: i32, y: i32, w: i32, h: i32) {
                self.put(10, [x, y, w, h, 0, 0], 0);
            }
            pub fn field(&mut self, r: Rect, which: i32, active: bool) {
                self.put(11, [r.x, r.y, r.w, r.h, which, active as i32], 0);
            }
        }
    }

    pub mod photos {
        use super::gfx::{text_width, Size};
        pub fn ellipsize(s: &str, max_px: i32, size: Size, bold: bool) -> String {
            if text_width(s, size, bold) <= max_px {
                return String::from(s);
            }
            let mut out = String::new();
            for ch in s.chars() {
                out.push(ch);
                if text_width(&out, size, bold) + text_width("...", size, bold) > max_px {
                    out.pop();
                    break;
                }
            }
            out + "..."
        }
        pub fn ellipsize_left(s: &str, max_px: i32, size: Size, bold: bool) -> String {
            if text_width(s, size, bold) <= max_px {
                return String::from(s);
            }
            let chars: Vec<char> = s.chars().collect();
            let mut start = 0;
            while start < chars.len() {
                let tail: String = chars[start..].iter().collect();
                if text_width(&tail, size, bold) + text_width("...", size, bold) <= max_px {
                    return String::from("...") + &tail;
                }
                start += 1;
            }
            String::from("...")
        }
    }

    pub mod desktop {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum App {
            Writer,
            Documents,
            Pdf,
            Bravo,
            Books,
            Discover,
            Photos,
            Music,
            Videos,
            Import,
            Disks,
        }
    }

    pub mod icons {
        use super::desktop::App;
        pub fn tile_color(app: App) -> u32 {
            super::known(|k| k.colours.get(app as usize).copied().unwrap_or(0))
        }
    }

    pub mod disk {
        /// A size in words (made up here; the rows handed to the part are worded by it too).
        pub fn human(size: u64) -> String {
            if size >= 1000 {
                format!("{}.{} KB", size / 1000, size % 1000 / 100)
            } else {
                format!("{} bytes", size)
            }
        }
    }

    pub mod fs {
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct DirEntry {
            pub name: String,
            pub is_dir: bool,
            pub size: u64,
            pub mtime: u32,
        }
    }

    pub mod import {
        use super::gfx::Canvas;
        pub fn is_photo(name: &str) -> bool {
            name.to_ascii_lowercase().ends_with(".jpg")
        }
        pub fn sd_card(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
            c.card(x, y, w, h);
        }
    }

    pub mod movie {
        pub fn is_music(name: &str) -> bool {
            name.to_ascii_lowercase().ends_with(".mp3")
        }
        pub fn is_video(name: &str) -> bool {
            name.to_ascii_lowercase().ends_with(".mp4")
        }
    }

    pub mod lockjob {
        pub fn is_locked_name(name: &str) -> bool {
            name.ends_with(".locked")
        }
    }

    pub mod settings {
        /// When a file was changed, in words (made up here).
        pub fn when_text(mtime: u32) -> String {
            if mtime == 0 {
                String::new()
            } else {
                format!("day {}", mtime)
            }
        }
    }

    pub mod library {
        pub struct Storage {
            pub library: Option<()>,
        }
        pub fn kids_lock() -> bool {
            super::known(|k| k.kids)
        }
    }

    pub mod clicks {
        pub fn one_click() -> bool {
            super::known(|k| k.one_click)
        }
    }

    pub mod math {
        pub mod argon2 {
            #[derive(Clone, Copy)]
            pub struct Cost;
        }
    }

    pub mod lock {
        use super::math::argon2::Cost;
        pub const QUICK: Cost = Cost;
        pub const STANDARD: Cost = Cost;
        pub const STRONG: Cost = Cost;
    }

    pub mod textfield {
        use super::gfx::{Canvas, Rect};
        /// A line to type on: drawn by the kernel, so only that it's drawn is written down.
        #[derive(Default)]
        pub struct TextField;
        impl TextField {
            pub fn draw(&self, c: &mut Canvas, r: Rect) {
                c.field(r, 0, true);
            }
        }
        #[derive(Default)]
        pub struct PassField {
            pub text: String,
            pub shown: bool,
            pub caps: bool,
            /// Which of a dialog's lines it is.
            pub which: i32,
        }
        impl PassField {
            pub fn caps(&self) -> bool {
                self.caps
            }
            pub fn draw(&self, c: &mut Canvas, r: Rect, active: bool) {
                c.field(r, self.which, active);
            }
        }
    }

    pub mod usb {
        pub struct Source {
            pub drive: u32,
            pub vol: usize,
            pub label: String,
            pub phone: bool,
        }
        pub struct Usb;
        impl Usb {
            pub fn sources(&self) -> Vec<Source> {
                super::known(|k| k.drives.iter().enumerate().map(|(n, d)| Source { drive: n as u32, vol: 0, label: d.0.clone(), phone: d.1 == 1 }).collect())
            }
            fn kind(&self, drive: u32) -> i64 {
                super::known(|k| k.drives.get(drive as usize).map_or(0, |d| d.1))
            }
            pub fn is_phone(&self, drive: u32) -> bool {
                self.kind(drive) == 1
            }
            pub fn is_card(&self, drive: u32) -> bool {
                self.kind(drive) == 2
            }
            pub fn is_disc(&self, drive: u32) -> bool {
                self.kind(drive) == 3
            }
            pub fn can_write(&self, _drive: u32, _vol: usize) -> bool {
                super::known(|k| k.writable)
            }
            pub fn stuck(&self) -> usize {
                super::known(|k| k.stuck as usize)
            }
            pub fn locked_info(&self, _drive: u32, _vol: usize) -> Option<(String, String, Vec<String>)> {
                super::known(|k| k.locked.clone())
            }
        }
    }

    pub mod vaultjob {
        pub fn sizes() -> Option<String> {
            super::known(|k| k.vault_sizes.clone())
        }
        pub fn locked() -> bool {
            super::known(|k| k.vault_locked)
        }
    }
}

pub fn is_zip(e: &DirEntry) -> bool {
    !e.is_dir && e.name.len() > 4 && e.name.is_char_boundary(e.name.len() - 4) && e.name[e.name.len() - 4..].eq_ignore_ascii_case(".zip")
}

/// What a press lands on: the old `on_press`, each thing it did replaced by its name (as the
/// part's `Hit` numbers them).
pub fn hit(files: &Files, x: i32, y: i32, r: Rect, storage: &Storage, usb: &Usb) -> (i64, i64) {
    // Dialogs first.
    if !matches!(files.dialog, Dialog::None) {
        let d = files.dialog_box(r);
        if Files::dlg_ok(d).contains(x, y) {
            return (1, 0);
        }
        if Files::dlg_cancel(d).contains(x, y) && !matches!(files.dialog, Dialog::Message(_)) {
            return (2, 0);
        }
        match &files.dialog {
            Dialog::Lock(a) => {
                if Files::pass_show(d).contains(x, y) {
                    return (3, 0);
                }
                for k in 0..2 {
                    if Files::lock_field(d, k).contains(x, y) {
                        return (4, k as i64);
                    }
                }
                for k in 0..HARD.len() {
                    if Files::lock_hard(d, k).contains(x, y) {
                        return (5, k as i64);
                    }
                }
            }
            Dialog::Unlock(f, _) | Dialog::VaultOpen(f, _, _) if Files::pass_show(d).contains(x, y) => {
                return (3, 0);
            }
            _ => {}
        }
        if let Dialog::Pick(p) = &files.dialog {
            if Files::can_switch(p, usb) && Files::other_drive(d).contains(x, y) {
                return (6, 0);
            }
            if p.path.len() > 1 && Files::picker_up(d).contains(x, y) {
                return (7, 0);
            }
            for i in 0..p.folders.len().min(Files::picker_rows(d)) {
                if Files::picker_row(d, i).contains(x, y) {
                    return (8, i as i64);
                }
            }
        }
        return (0, 0);
    }

    if Files::drives_btn(r).contains(x, y) {
        return (10, 0);
    }
    if Files::try_again(r, 3 + usb_places(usb).len(), usb).is_some_and(|b| b.contains(x, y)) {
        return (11, 0);
    }
    // Sidebar
    let mut places = Vec::from([Place::Library, Place::Vault, Place::Bin]);
    places.extend(usb_places(usb).into_iter().map(|(p, _)| p));
    for (i, p) in places.iter().enumerate() {
        if Files::side_item(r, i).contains(x, y) {
            if matches!(p, Place::Library | Place::Vault | Place::Bin) && storage.library.is_none() {
                return (0, 0);
            }
            return (12, i as i64);
        }
    }
    if !files.top() && Files::up_btn(r).contains(x, y) {
        return (13, 0);
    }
    let tools = files.tools(usb);
    for (i, (label, enabled)) in tools.iter().enumerate() {
        if *enabled && Files::tool(r, i, tools.len()).contains(x, y) {
            return (14, i as i64);
        }
    }
    if files.list_area(r).contains(x, y) {
        if let Some(i) = (0..files.entries.len()).find(|&i| files.row(r, i).contains(x, y)) {
            if files.ticks() && x < files.row(r, i).x + TICK_W {
                return (15, i as i64);
            }
            return (16, i as i64);
        }
        return (17, 0);
    }
    (0, 0)
}

const SIDE_W: i32 = 210;
const HEADER_H: i32 = 48;
const TOOL_H: i32 = 48;
const ROW_H: i32 = 44;
/// The width of the round tick at a row's left (when one click opens things).
const TICK_W: i32 = 40;

const INK: u32 = rgb(40, 44, 52);
const DIM: u32 = rgb(110, 116, 126);
const BTN: u32 = rgb(230, 233, 238);
const SIDE_BG: u32 = rgb(240, 242, 246);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Library,
    /// The vault (`vault.rs`): its files listed by their paths in it.
    Vault,
    Bin,
    Usb { drive: u32, vol: usize },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NameFor {
    NewFolder,
    Rename,
    /// A drive locked with BitLocker: its recovery key or password.
    Unlock,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PickFor {
    Move,
    Copy,
    /// Where in Theos storage a USB drive's ZIP is unpacked.
    Unpack,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    Recycle,
    DeleteForever,
    EmptyBin,
    Unpack,
    /// In the vault: what's picked deleted for good, taken out, or the lock taken off.
    VaultDelete,
    TakeOut,
    VaultUnlock,
}

pub struct Picker {
    pub purpose: PickFor,
    pub place: Place,
    pub path: Vec<DirEntry>,
    pub folders: Vec<DirEntry>,
    pub selected: Option<usize>,
}

pub enum Dialog {
    None,
    Name(NameFor, TextField),
    Pick(Picker),
    Confirm(Confirm),
    Message(String),
    /// Lock what's picked: the passphrase, typed twice, and how hard it's made to try.
    Lock(LockAsk),
    /// Unlock the locked file that's picked: its passphrase, and whether the last one
    /// typed didn't open it.
    Unlock(PassField, bool),
    /// Open the locked vault: its passphrase, whether the last one didn't open it, and
    /// what's put in once it's open (if it was asked for to put something in).
    VaultOpen(PassField, bool, Option<DirEntry>),
}

/// What the Lock dialog holds.
pub struct LockAsk {
    pub fields: [PassField; 2],
    /// Which of the two is being typed on.
    pub at: usize,
    /// How hard each try is made: 0 quick, 1 standard, 2 strong.
    pub hard: usize,
    /// What was wrong with what was typed, when Lock was pressed and something was.
    pub problem: Option<&'static str>,
}

/// The three settings: a name, what it costs, and a line about it.
const HARD: [(&str, Cost, &str); 3] = [
    ("Quick", kernel::lock::QUICK, "19 MiB of memory for each try. For a small computer."),
    ("Standard", kernel::lock::STANDARD, "64 MiB of memory and some three times the work for each try."),
    ("Strong", kernel::lock::STRONG, "256 MiB and far more work for each try: seconds to open, every time."),
];

pub struct Files {
    pub place: Place,
    pub path: Vec<DirEntry>,
    pub entries: Vec<DirEntry>,
    /// For the Recycle bin: where each entry came from.
    pub origins: Vec<String>,
    pub selected: Option<usize>,
    pub scroll: i32,
    pub last_click: Option<(usize, u64)>,
    pub dialog: Dialog,
    /// The locked drive already asked about (asked once each time it's opened).
    pub unlock_asked: Option<Place>,
    /// The last try at unlocking didn't work.
    pub unlock_failed: bool,
    /// The vault is locked, and its passphrase hasn't been typed (since Theos started or
    /// last slept).
    pub vault_closed: bool,
}

pub fn button(c: &mut Canvas, b: Rect, label: &str, primary: bool, enabled: bool) {
    let (bg, fg) = match (primary, enabled) {
        (_, false) => (rgb(244, 245, 247), rgb(190, 194, 200)),
        (true, true) => (kernel::gfx::accent(), rgb(255, 255, 255)),
        (false, true) => (BTN, INK),
    };
    c.round_rect(b.x, b.y, b.w, b.h, 8, bg);
    c.text_centered(b.x + b.w / 2, b.y + b.h / 2 - 9, label, Size::Small, true, fg);
}

/// The vault's sign: a safe, with its dial.
pub fn vault_icon(c: &mut Canvas, gx: i32, gy: i32) {
    c.round_rect(gx + 1, gy + 1, 20, 19, 4, rgb(70, 78, 94));
    c.circle(gx + 11, gy + 10, 5, rgb(214, 220, 228));
    c.circle(gx + 11, gy + 10, 2, rgb(70, 78, 94));
    c.fill_rect(gx + 4, gy + 20, 3, 2, rgb(70, 78, 94));
    c.fill_rect(gx + 15, gy + 20, 3, 2, rgb(70, 78, 94));
}

/// USB drives and phones Files can show (every drive except Theos's own stick).
pub fn usb_places(usb: &Usb) -> Vec<(Place, String)> {
    usb.sources().into_iter().map(|s| (Place::Usb { drive: s.drive, vol: s.vol }, s.label)).collect()
}

/// Where copies can go: USB drives (phones are only read).
pub fn copy_targets(usb: &Usb) -> Vec<(Place, String)> {
    // (Not phones, discs, Windows and Mac drives, BitLocker ones, or Linux drives that weren't
    // put away properly: Theos only reads those.)
    usb.sources().into_iter().filter(|s| !s.phone && usb.can_write(s.drive, s.vol)).map(|s| (Place::Usb { drive: s.drive, vol: s.vol }, s.label)).collect()
}

/// A document's app and the letter on its icon.
pub fn doc_badge(name: &str) -> Option<(App, &'static str)> {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    Some(match ext.as_str() {
        "doc" | "docx" | "odt" | "rtf" => (App::Writer, "W"),
        "xls" | "xlsx" | "xlsm" | "ods" | "csv" => (App::Documents, "X"),
        "pdf" => (App::Pdf, "P"),
        "bravo" => (App::Bravo, "B"),
        "epub" => (App::Books, "B"),
        "zim" => (App::Discover, "W"),
        _ => return None,
    })
}

impl Files {
    pub fn top(&self) -> bool {
        self.path.len() <= 1
    }

    /// The folder path below the top of the current place, e.g. "Photos/Trip".
    pub fn path_text(&self) -> String {
        let names: Vec<&str> = self.path.iter().skip(1).map(|d| d.name.as_str()).collect();
        names.join("/")
    }

    pub fn place_name(&self, usb: &Usb) -> String {
        match self.place {
            Place::Library => String::from("Theos storage"),
            Place::Bin => String::from("Recycle bin"),
            Place::Vault => String::from("Vault"),
            Place::Usb { .. } => usb_places(usb).into_iter().find(|(p, _)| *p == self.place).map(|(_, n)| n).unwrap_or_else(|| String::from("USB drive")),
        }
    }


    /// "Drives", at the foot of the list on the left: how full each drive is, setting up
    /// Theos storage, checking and erasing (the Disks app's window).
    pub fn drives_btn(r: Rect) -> Rect {
        Rect::new(r.x + 10, r.y + r.h - 52, SIDE_W - 20, 40)
    }
    /// "Try again", under the drives in the list on the left, when a device plugged in
    /// couldn't be set up (`n`: how many places the list has); None when there's none, or
    /// no room for it above Drives.
    pub fn try_again(r: Rect, n: usize, usb: &Usb) -> Option<Rect> {
        if usb.stuck() == 0 {
            return None;
        }
        let top = Self::side_item(r, n.max(3)).y + if n <= 3 { 30 } else { 0 };
        let b = Rect::new(r.x + 20, top + 50, SIDE_W - 40, 32);
        (b.y + b.h + 8 < Self::drives_btn(r).y).then_some(b)
    }

    pub fn side_item(r: Rect, i: usize) -> Rect {
        let extra = if i >= 3 { 30 } else { 0 }; // gap + "USB drives" heading
        Rect::new(r.x + 10, r.y + 16 + i as i32 * 44 + extra, SIDE_W - 20, 38)
    }
    pub fn main(r: Rect) -> Rect {
        Rect::new(r.x + SIDE_W, r.y, r.w - SIDE_W, r.h)
    }
    pub fn up_btn(r: Rect) -> Rect {
        let m = Self::main(r);
        Rect::new(m.x + 12, m.y + 8, 64, 32)
    }
    /// How many of `n` tools fit side by side (each at least 96 wide).
    pub fn tool_cols(r: Rect, n: usize) -> usize {
        (((Self::main(r).w - 16) / 104).max(1) as usize).min(n.max(1))
    }
    /// The `i`th of `n` tools: in a second row where the window is too narrow for all in one.
    pub fn tool(r: Rect, i: usize, n: usize) -> Rect {
        let m = Self::main(r);
        let cols = Self::tool_cols(r, n);
        let w = ((m.w - 16) / cols as i32 - 8).min(130);
        Rect::new(m.x + 12 + (i % cols) as i32 * (w + 8), m.y + HEADER_H + 6 + (i / cols) as i32 * 40, w, 34)
    }
    /// The toolbar's height: a row, or as many as this place's tools take in this window.
    pub fn tool_h(&self, r: Rect) -> i32 {
        let n: usize = match self.place {
            Place::Library => 8,
            Place::Vault => 4,
            _ => 3,
        };
        TOOL_H + (n.div_ceil(Self::tool_cols(r, n)) as i32 - 1) * 40
    }
    pub fn list_area(&self, r: Rect) -> Rect {
        let m = Self::main(r);
        let top = HEADER_H + self.tool_h(r);
        Rect::new(m.x, m.y + top, m.w, m.h - top)
    }
    /// Rows show a round tick to pick them (one click opens; not in the Recycle bin, where a
    /// click only picks).
    pub fn ticks(&self) -> bool {
        kernel::clicks::one_click() && self.place != Place::Bin
    }

    pub fn row(&self, r: Rect, i: usize) -> Rect {
        let a = self.list_area(r);
        Rect::new(a.x + 10, a.y + 6 + i as i32 * ROW_H - self.scroll, a.w - 20, ROW_H - 4)
    }
    pub fn dialog(r: Rect, tall: bool) -> Rect {
        let w = 560.min(r.w - 40);
        let h = if tall { (r.h - 60).min(460) } else { 210 };
        Rect::new(r.x + (r.w - w) / 2, r.y + (r.h - h) / 2, w, h)
    }
    /// The open dialog's box (the unlock one has room for where to find the key).
    pub fn dialog_box(&self, r: Rect) -> Rect {
        match &self.dialog {
            Dialog::Pick(_) => Self::dialog(r, true),
            Dialog::Name(NameFor::Unlock, _) => {
                let w = 620.min(r.w - 40);
                let h = 360.min(r.h - 20);
                Rect::new(r.x + (r.w - w) / 2, r.y + (r.h - h) / 2, w, h)
            }
            Dialog::Lock(_) => {
                let w = 620.min(r.w - 40);
                let h = 452.min(r.h - 10);
                Rect::new(r.x + (r.w - w) / 2, r.y + (r.h - h) / 2, w, h)
            }
            Dialog::Unlock(..) | Dialog::VaultOpen(..) => {
                let w = 560.min(r.w - 40);
                let h = 250.min(r.h - 20);
                Rect::new(r.x + (r.w - w) / 2, r.y + (r.h - h) / 2, w, h)
            }
            _ => Self::dialog(r, false),
        }
    }
    /// In the Lock dialog: the two lines to type on, the "Show" button, and the three
    /// settings.
    pub fn lock_field(d: Rect, k: usize) -> Rect {
        Rect::new(d.x + 24, d.y + 84 + k as i32 * 72, d.w - 48, 38)
    }
    pub fn pass_show(d: Rect) -> Rect {
        Rect::new(d.x + d.w - 24 - 84, d.y + 54, 84, 26)
    }
    pub fn lock_hard(d: Rect, k: usize) -> Rect {
        Rect::new(d.x + 24 + k as i32 * 130, d.y + 262, 122, 34)
    }
    pub fn dlg_ok(d: Rect) -> Rect {
        Rect::new(d.x + d.w - 24 - 150, d.y + d.h - 58, 150, 38)
    }
    pub fn dlg_cancel(d: Rect) -> Rect {
        Rect::new(d.x + d.w - 24 - 150 - 12 - 110, d.y + d.h - 58, 110, 38)
    }

    /// Toolbar buttons: (label, enabled) for the current place.
    pub fn tools(&self, usb: &Usb) -> Vec<(&'static str, bool)> {
        let sel = self.selected.is_some();
        let zip = self.selected_entry().is_some_and(|e| is_zip(&e));
        let locked = self.selected_entry().is_some_and(|e| !e.is_dir && is_locked_name(&e.name));
        match self.place {
            Place::Library => Vec::from([
                ("New folder", true),
                ("Rename", sel),
                ("Move", sel),
                ("To vault", sel),
                ("Copy to USB", sel && !copy_targets(usb).is_empty()),
                // (A ZIP is unpacked; anything else is packed into one.)
                (if zip { "Unpack" } else { "Make ZIP" }, sel),
                // (A locked file is unlocked; anything else is locked.)
                (if locked { "Unlock" } else { "Lock" }, sel),
                ("Delete", sel),
            ]),
            Place::Bin => Vec::from([("Restore", sel), ("Delete forever", sel), ("Empty bin", !self.entries.is_empty())]),
            // (Kids mode keeps the family's files as they are: the vault's too.)
            Place::Vault if self.vault_closed => Vec::from([("Open", true)]),
            Place::Vault => {
                let can = !kernel::library::kids_lock();
                if vaultjob::locked() {
                    Vec::from([("Take out", sel && can), ("Delete", sel && can), ("Remove lock", can), ("Close", true)])
                } else {
                    Vec::from([("Take out", sel && can), ("Delete", sel && can), ("Lock vault", can && !self.entries.is_empty())])
                }
            }
            Place::Usb { drive, .. } if usb.is_disc(drive) => Vec::from([("Copy to Theos", sel), ("Unpack", zip), ("Eject", true)]),
            Place::Usb { .. } => Vec::from([("Copy to Theos", sel), ("Unpack", zip)]),
        }
    }

    // ---- drawing ----------------------------------------------------------------

    pub fn draw(&self, c: &mut Canvas, r: Rect, storage: &Storage, usb: &Usb) {
        // Its own ground under the list (the window's colour): when only the window's
        // inside is drawn again, as at every letter typed in a dialog, the dialog's shade
        // would otherwise be laid over itself and go black.
        c.fill_rect(r.x + SIDE_W, r.y, r.w - SIDE_W, r.h, rgb(251, 251, 253));
        // Sidebar
        c.fill_rect(r.x, r.y, SIDE_W, r.h, SIDE_BG);
        let mut items: Vec<(Place, String, bool)> = Vec::new();
        let has_lib = storage.library.is_some();
        items.push((Place::Library, String::from("Theos storage"), has_lib));
        items.push((Place::Vault, String::from("Vault"), has_lib));
        items.push((Place::Bin, String::from("Recycle bin"), has_lib));
        for (p, n) in usb_places(usb) {
            items.push((p, n, true));
        }
        for (i, (p, name, enabled)) in items.iter().enumerate() {
            let b = Self::side_item(r, i);
            if *p == self.place {
                c.round_rect(b.x, b.y, b.w, b.h, 8, rgb(214, 228, 246));
            }
            let (gx, gy) = (b.x + 10, b.y + 9);
            match p {
                Place::Library => {
                    c.round_rect(gx, gy, 20, 20, 5, rgb(39, 174, 96));
                    c.fill_rect(gx + 4, gy + 6, 12, 3, rgb(255, 255, 255));
                    c.fill_rect(gx + 4, gy + 11, 12, 3, rgb(255, 255, 255));
                }
                Place::Bin => {
                    c.fill_rect(gx + 3, gy + 2, 14, 3, DIM);
                    c.round_rect(gx + 4, gy + 6, 12, 14, 2, DIM);
                }
                Place::Vault => vault_icon(c, gx, gy),
                Place::Usb { drive, .. } if usb.is_phone(*drive) => {
                    c.round_rect(gx + 4, gy, 13, 21, 3, rgb(60, 64, 72));
                    c.fill_rect(gx + 6, gy + 3, 9, 13, rgb(150, 190, 240));
                }
                Place::Usb { drive, .. } if usb.is_card(*drive) => kernel::import::sd_card(c, gx + 4, gy, 13, 18),
                Place::Usb { drive, .. } if usb.is_disc(*drive) => {
                    // A disc: silver, with its hole.
                    c.circle(gx + 10, gy + 10, 10, rgb(150, 156, 166));
                    c.circle(gx + 10, gy + 10, 9, rgb(214, 220, 228));
                    c.circle(gx + 10, gy + 10, 3, SIDE_BG);
                }
                Place::Usb { .. } => {
                    c.round_rect(gx + 5, gy + 6, 10, 14, 2, icons::tile_color(App::Import));
                    c.fill_rect(gx + 7, gy + 1, 6, 5, icons::tile_color(App::Import));
                }
            }
            let label = kernel::photos::ellipsize(name, b.w - 50, Size::Small, true);
            c.text(b.x + 40, b.y + 10, &label, Size::Small, true, if *enabled { INK } else { rgb(170, 174, 180) });
            if i == 2 {
                c.text(r.x + 20, Self::side_item(r, 3).y - 24, "Drives, discs and phones", Size::Small, false, DIM);
            }
        }
        if items.len() == 3 {
            c.text(r.x + 20, Self::side_item(r, 3).y + 4, "None plugged in", Size::Small, false, rgb(160, 164, 170));
        }
        // A device plugged in that couldn't be set up (three tries, then it's left alone):
        // offered to be tried again, as unplugging it and plugging it in again would.
        if let Some(b) = Self::try_again(r, items.len(), usb) {
            c.text(r.x + 20, b.y - 46, "A plugged-in device", Size::Small, true, rgb(190, 60, 50));
            c.text(r.x + 20, b.y - 24, "isn't working.", Size::Small, false, DIM);
            button(c, b, "Try again", false, true);
        }
        let d = Self::drives_btn(r);
        c.round_rect(d.x, d.y, d.w, d.h, 8, rgb(226, 230, 236));
        // (A little gauge: a drive, partly full.)
        c.round_rect(d.x + 12, d.y + 13, 22, 14, 3, rgb(120, 126, 136));
        c.fill_rect(d.x + 14, d.y + 15, 11, 10, rgb(52, 120, 246));
        c.text(d.x + 44, d.y + 11, "Drives", Size::Small, true, INK);

        // Header: Up + where we are
        let m = Self::main(r);
        if !self.top() {
            let u = Self::up_btn(r);
            button(c, u, "Up", false, true);
        }
        let mut crumb = self.place_name(usb);
        let p = self.path_text();
        if !p.is_empty() {
            crumb = format!("{} / {}", crumb, p.replace('/', " / "));
        }
        let x = if self.top() { m.x + 16 } else { m.x + 90 };
        // (In the vault: what's in it, and what it takes on the disk, at the right.)
        let mut room = m.w - (x - m.x) - 16;
        if self.place == Place::Vault && !self.vault_closed {
            if let Some(sizes) = vaultjob::sizes() {
                let sizes = kernel::photos::ellipsize(&sizes, (m.w / 2).max(80), Size::Small, false);
                let w = text_width(&sizes, Size::Small, false);
                c.text(m.x + m.w - 16 - w, m.y + 16, &sizes, Size::Small, false, DIM);
                room -= w + 24;
            }
        }
        let crumb = kernel::photos::ellipsize_left(&crumb, room.max(40), Size::Medium, true);
        c.text(x, m.y + 13, &crumb, Size::Medium, true, INK);
        c.fill_rect(m.x, m.y + HEADER_H - 1, m.w, 1, rgb(228, 231, 236));

        // Toolbar
        if storage.library.is_some() || matches!(self.place, Place::Usb { .. }) {
            let tools = self.tools(usb);
            for (i, (label, enabled)) in tools.iter().enumerate() {
                button(c, Self::tool(r, i, tools.len()), label, false, *enabled);
            }
        }

        // List
        let a = self.list_area(r);
        if storage.library.is_none() && matches!(self.place, Place::Library | Place::Bin) {
            c.text_centered(a.x + a.w / 2, a.y + 60, "Theos storage isn't set up yet.", Size::Medium, true, INK);
            c.text_centered(a.x + a.w / 2, a.y + 92, "Click Drives, at the bottom left, to set it up.", Size::Small, false, DIM);
            self.draw_dialog(c, r, usb);
            return;
        }
        if self.place == Place::Vault && (self.vault_closed || self.entries.is_empty()) {
            // What the vault is, while there's nothing to show in it.
            let lines: &[&str] = if self.vault_closed {
                &["The vault is locked.", "Click Open, and type its passphrase."]
            } else if self.top() {
                &[
                    "Nothing in the vault yet.",
                    "In Theos storage, pick a file or folder and click To vault.",
                    "It's moved in here: whatever is the same as something already in",
                    "is kept only once, and what can be packed smaller is.",
                    "Lock the vault, and only its passphrase opens it.",
                ]
            } else {
                &["This folder is empty."]
            };
            for (k, l) in lines.iter().enumerate() {
                let y = a.y + 60 + if k == 0 { 0 } else { 18 + k as i32 * 24 };
                c.text_centered(a.x + a.w / 2, y, l, if k == 0 { Size::Medium } else { Size::Small }, k == 0, if k == 0 { INK } else { DIM });
            }
        } else if self.entries.is_empty() {
            let msg = if self.place == Place::Bin { "The Recycle bin is empty." } else { "This folder is empty." };
            c.text_centered(a.x + a.w / 2, a.y + 60, msg, Size::Medium, true, DIM);
        }
        c.set_clip(a);
        for (i, e) in self.entries.iter().enumerate() {
            let rr = self.row(r, i);
            if rr.y + rr.h < a.y || rr.y > a.y + a.h {
                continue;
            }
            if self.selected == Some(i) {
                c.round_rect_alpha(rr.x, rr.y, rr.w, rr.h, 8, kernel::gfx::accent(), 40);
            }
            // One click opens: a round tick to pick the row instead.
            let shift = if self.ticks() {
                let (cx, cy) = (rr.x + 20, rr.y + rr.h / 2);
                if self.selected == Some(i) {
                    c.circle(cx, cy, 11, kernel::gfx::accent());
                    c.line_thick(cx - 5, cy, cx - 1, cy + 4, 2, rgb(255, 255, 255));
                    c.line_thick(cx - 1, cy + 4, cx + 6, cy - 4, 2, rgb(255, 255, 255));
                } else {
                    c.circle(cx, cy, 11, rgb(150, 156, 168));
                    c.circle(cx, cy, 9, rgb(255, 255, 255));
                }
                TICK_W - 4
            } else {
                0
            };
            let rr = Rect::new(rr.x + shift, rr.y, rr.w - shift, rr.h);
            let (gx, gy) = (rr.x + 12, rr.y + 8);
            if e.is_dir {
                c.round_rect(gx, gy + 2, 13, 8, 2, rgb(240, 180, 40));
                c.round_rect(gx, gy + 6, 28, 20, 3, rgb(250, 196, 60));
            } else if is_locked_name(&e.name) {
                // A locked file: a padlock.
                c.round_rect(gx + 2, gy, 24, 26, 4, rgb(70, 78, 94));
                c.circle(gx + 14, gy + 10, 6, rgb(255, 255, 255));
                c.circle(gx + 14, gy + 10, 4, rgb(70, 78, 94));
                c.round_rect(gx + 7, gy + 11, 14, 11, 2, rgb(255, 255, 255));
                c.fill_rect(gx + 13, gy + 14, 2, 5, rgb(70, 78, 94));
            } else if is_photo(&e.name) {
                c.round_rect(gx + 2, gy, 24, 26, 4, icons::tile_color(App::Photos));
                c.triangle([(gx + 6, gy + 21), (gx + 12, gy + 12), (gx + 18, gy + 21)], rgb(255, 255, 255));
            } else if kernel::movie::is_music(&e.name) {
                // A song: a note on the Music app's colour.
                c.round_rect(gx + 2, gy, 24, 26, 4, icons::tile_color(App::Music));
                c.circle(gx + 11, gy + 19, 4, rgb(255, 255, 255));
                c.fill_rect(gx + 13, gy + 6, 2, 13, rgb(255, 255, 255));
                c.fill_rect(gx + 13, gy + 6, 7, 2, rgb(255, 255, 255));
            } else if kernel::movie::is_video(&e.name) {
                // A video: a play sign on the Videos app's colour.
                c.round_rect(gx + 2, gy, 24, 26, 4, icons::tile_color(App::Videos));
                c.triangle([(gx + 10, gy + 7), (gx + 10, gy + 19), (gx + 20, gy + 13)], rgb(255, 255, 255));
            } else if let Some((app, mark)) = doc_badge(&e.name) {
                // Documents: their app's colour with a letter.
                c.round_rect(gx + 2, gy, 24, 26, 4, icons::tile_color(app));
                c.text_centered(gx + 14, gy + 5, mark, Size::Small, true, rgb(255, 255, 255));
            } else {
                c.fill_rect(gx + 4, gy, 20, 26, rgb(220, 224, 230));
                for k in 0..3 {
                    c.fill_rect(gx + 8, gy + 8 + k * 5, 12, 2, rgb(180, 186, 196));
                }
            }
            let right = if self.place == Place::Bin {
                let from = self.origins.get(i).map(|s| s.as_str()).unwrap_or("");
                format!("from {}", if from.is_empty() { "Theos storage" } else { from })
            } else if e.is_dir {
                String::from("Folder")
            } else {
                // When it was last changed, and its size.
                let when = kernel::settings::when_text(e.mtime);
                let size = if is_locked_name(&e.name) { format!("Locked     {}", human(e.size)) } else { human(e.size) };
                if when.is_empty() { size } else { format!("{}     {}", when, size) }
            };
            let rw = text_width(&right, Size::Small, false);
            let name = kernel::photos::ellipsize(&e.name, rr.w - 80 - rw, Size::Small, e.is_dir);
            c.text(rr.x + 54, rr.y + 12, &name, Size::Small, e.is_dir, INK);
            c.text(rr.x + rr.w - 14 - rw, rr.y + 12, &right, Size::Small, false, DIM);
        }
        c.set_clip(r);
        self.draw_dialog(c, r, usb);
    }

    pub fn draw_dialog(&self, c: &mut Canvas, r: Rect, usb: &Usb) {
        let (tall, title, body, ok): (bool, String, String, &str) = match &self.dialog {
            Dialog::None => return,
            Dialog::Name(NameFor::NewFolder, _) => (false, String::from("New folder"), String::from("Name for the new folder:"), "Create"),
            Dialog::Name(NameFor::Rename, _) => (false, String::from("Rename"), String::from("New name:"), "Rename"),
            Dialog::Name(NameFor::Unlock, _) => {
                // What opens it: a password can be typed; the PC's security chip (TPM) only
                // opens it for that PC's own Windows, so then it's the recovery key.
                let needs = match self.place {
                    Place::Usb { drive, vol } => usb.locked_info(drive, vol).map(|i| i.2).unwrap_or_default(),
                    _ => Vec::new(),
                };
                let body = if needs.iter().any(|n| n == "password") {
                    "It's locked with BitLocker. Type its recovery key or password:"
                } else if needs.iter().any(|n| n.starts_with("TPM")) {
                    "Windows opens it with its PC's security chip. Type its recovery key:"
                } else {
                    "It's locked with BitLocker. Type its recovery key:"
                };
                (false, String::from("Unlock this drive"), String::from(body), "Unlock")
            }
            Dialog::Pick(p) => (
                true,
                String::from(match p.purpose {
                    PickFor::Move => "Move to...",
                    PickFor::Copy => "Copy to...",
                    PickFor::Unpack => "Unpack into...",
                }),
                String::new(),
                match p.purpose {
                    PickFor::Move => "Move here",
                    PickFor::Copy => "Copy here",
                    PickFor::Unpack => "Unpack here",
                },
            ),
            Dialog::Confirm(Confirm::Recycle) => (false, String::from("Delete?"), String::from("It goes to the Recycle bin, where you can restore it."), "Delete"),
            Dialog::Confirm(Confirm::DeleteForever) => (false, String::from("Delete forever?"), String::from("This can't be undone."), "Delete forever"),
            Dialog::Confirm(Confirm::EmptyBin) => (false, String::from("Empty the Recycle bin?"), String::from("Everything in it is deleted for good. This can't be undone."), "Empty bin"),
            Dialog::Confirm(Confirm::Unpack) => (false, String::from("Unpack this ZIP?"), String::from("Its files go into a new folder here, named after it."), "Unpack"),
            Dialog::Confirm(Confirm::VaultDelete) => (false, String::from("Delete from the vault?"), String::from("It's deleted for good: the vault has no Recycle bin. This can't be undone."), "Delete"),
            Dialog::Confirm(Confirm::TakeOut) => (false, format!("Take \"{}\" out of the vault?", self.selected_entry().map(|e| e.name).unwrap_or_default()), String::from("To open it, take it out: it goes back where it was in Theos storage."), "Take out"),
            Dialog::Confirm(Confirm::VaultUnlock) => (false, String::from("Take the vault's lock off?"), String::from("Everything in it stays, but then anyone using this computer can open the vault."), "Take it off"),
            Dialog::VaultOpen(..) => (false, String::from("Open the vault"), String::from("Its passphrase:"), "Open"),
            Dialog::Message(m) => (false, String::from("Files"), m.clone(), "OK"),
            Dialog::Lock(_) if self.place == Place::Vault => (false, String::from("Lock the vault"), String::new(), "Lock"),
            Dialog::Lock(_) => (false, format!("Lock \"{}\"", self.selected_entry().map(|e| e.name).unwrap_or_default()), String::new(), "Lock"),
            Dialog::Unlock(..) => (false, format!("Unlock \"{}\"", self.selected_entry().map(|e| e.name).unwrap_or_default()), String::from("Its passphrase:"), "Unlock"),
        };
        c.fill_rect_alpha(r.x, r.y, r.w, r.h, 0, 110);
        let _ = tall;
        let d = self.dialog_box(r);
        c.round_rect_alpha(d.x + 3, d.y + 6, d.w, d.h, 12, 0, 90);
        c.round_rect(d.x, d.y, d.w, d.h, 12, rgb(255, 255, 255));
        c.text(d.x + 24, d.y + 20, &kernel::photos::ellipsize(&title, d.w - 48, Size::Medium, true), Size::Medium, true, INK);
        if !body.is_empty() {
            // On as many lines as it takes (three at most, where nothing else is under it).
            let room = if matches!(self.dialog, Dialog::Message(_) | Dialog::Confirm(_)) { 3 } else { 1 };
            let (mut rest, mut y) = (body.as_str(), d.y + 60);
            for line in 0..room {
                let mut cut = rest.len();
                while line + 1 < room && text_width(&rest[..cut], Size::Small, false) > d.w - 48 {
                    match rest[..cut].rfind(' ') {
                        Some(k) => cut = k,
                        None => break,
                    }
                }
                c.text(d.x + 24, y, &kernel::photos::ellipsize(&rest[..cut], d.w - 48, Size::Small, false), Size::Small, false, DIM);
                rest = rest[cut..].trim_start();
                if rest.is_empty() {
                    break;
                }
                y += 22;
            }
        }
        match &self.dialog {
            Dialog::Name(_, f) => f.draw(c, Rect::new(d.x + 24, d.y + 88, d.w - 48, 38)),
            Dialog::Pick(p) => self.draw_picker(c, d, p, usb),
            Dialog::Unlock(f, failed) | Dialog::VaultOpen(f, failed, _) => {
                f.draw(c, Rect::new(d.x + 24, d.y + 88, d.w - 48, 38), true);
                button(c, Self::pass_show(d), if f.shown { "Hide" } else { "Show" }, false, true);
                if *failed {
                    c.text(d.x + 24, d.y + 138, "That passphrase doesn't open it. Check it and try again.", Size::Small, true, rgb(210, 70, 60));
                } else if f.caps() {
                    c.text(d.x + 24, d.y + 138, "Caps Lock is on.", Size::Small, false, DIM);
                }
            }
            Dialog::Lock(a) => {
                let red = rgb(210, 70, 60);
                button(c, Self::pass_show(d), if a.fields[0].shown { "Hide" } else { "Show" }, false, true);
                for (k, label) in ["A passphrase for it:", "The same again:"].iter().enumerate() {
                    let f = Self::lock_field(d, k);
                    c.text(f.x, f.y - 24, label, Size::Small, false, DIM);
                    a.fields[k].draw(c, f, a.at == k);
                }
                // What's wrong, or a word about what's typed.
                let typed = a.fields[0].text.chars().count();
                let (note, colour, bold) = match a.problem {
                    Some(p) => (p, red, true),
                    None if a.fields[a.at].caps() => ("Caps Lock is on.", DIM, false),
                    None if typed > 0 && typed < 10 => ("Short passphrases are easy to guess. Four or five unrelated words are far harder.", DIM, false),
                    None => ("", DIM, false),
                };
                c.text(d.x + 24, d.y + 202, &kernel::photos::ellipsize(note, d.w - 48, Size::Small, bold), Size::Small, bold, colour);
                c.text(d.x + 24, d.y + 236, "How hard each try is made, for you and for anyone guessing:", Size::Small, false, DIM);
                for (k, (name, _, _)) in HARD.iter().enumerate() {
                    let b = Self::lock_hard(d, k);
                    if a.hard == k {
                        c.round_rect(b.x, b.y, b.w, b.h, 8, kernel::gfx::accent());
                        c.text_centered(b.x + b.w / 2, b.y + 8, name, Size::Small, true, rgb(255, 255, 255));
                    } else {
                        button(c, b, name, false, true);
                    }
                }
                c.text(d.x + 24, d.y + 306, &kernel::photos::ellipsize(HARD[a.hard].2, d.w - 48, Size::Small, false), Size::Small, false, DIM);
                // What can't be undone, said before it's done.
                c.text(d.x + 24, d.y + 338, "If the passphrase is forgotten, nobody can open this again.", Size::Small, true, INK);
                c.text(d.x + 24, d.y + 360, "Not Theos, and not the people who made it: there is no other key.", Size::Small, false, DIM);
            }
            _ => {}
        }
        // Where the recovery key is: the drive's key number, and the places Windows keeps it.
        if let (Dialog::Name(NameFor::Unlock, _), Place::Usb { drive, vol }) = (&self.dialog, self.place) {
            let (id, desc, needs) = usb.locked_info(drive, vol).unwrap_or_default();
            let tpm = !needs.iter().any(|n| n == "password") && needs.iter().any(|n| n.starts_with("TPM"));
            let mut y = d.y + 138;
            if self.unlock_failed {
                c.text(d.x + 24, y, "That didn't open it. Check it and try again.", Size::Small, true, rgb(210, 70, 60));
                y += 26;
            }
            let mut lines = vec![
                format!("Recovery key ID: {}{}", id, if desc.is_empty() { String::new() } else { format!("  ({})", desc) }),
                String::from("The recovery key is 48 digits. Look it up on a phone at aka.ms/myrecoverykey"),
                String::from("(the Microsoft account the PC was set up with), or on the printout or"),
                String::from("USB stick saved when BitLocker was turned on."),
            ];
            if tpm {
                // (The chip checks the PC started Windows' own way; that's what keeps a stolen
                // PC's files safe, and why it won't open the drive for Theos.)
                lines.push(String::from("The chip opens it only for Windows on that PC, so Theos needs the key."));
            }
            for (k, l) in lines.iter().enumerate() {
                let l = kernel::photos::ellipsize(l, d.w - 48, Size::Small, k == 0);
                c.text(d.x + 24, y, &l, Size::Small, k == 0, if k == 0 { INK } else { DIM });
                y += 22;
            }
        }
        let danger = matches!(self.dialog, Dialog::Confirm(Confirm::DeleteForever | Confirm::EmptyBin | Confirm::VaultDelete));
        if !matches!(self.dialog, Dialog::Message(_)) {
            button(c, Self::dlg_cancel(d), "Cancel", false, true);
        }
        let ob = Self::dlg_ok(d);
        c.round_rect(ob.x, ob.y, ob.w, ob.h, 8, if danger { rgb(210, 70, 60) } else { kernel::gfx::accent() });
        c.text_centered(ob.x + ob.w / 2, ob.y + 10, ok, Size::Small, true, rgb(255, 255, 255));
    }

    pub fn picker_up(d: Rect) -> Rect {
        Rect::new(d.x + 24, d.y + 56, 64, 30)
    }
    pub fn picker_row(d: Rect, i: usize) -> Rect {
        Rect::new(d.x + 24, d.y + 96 + i as i32 * 40, d.w - 48, 36)
    }
    pub fn picker_rows(d: Rect) -> usize {
        ((d.h - 96 - 70) / 40).max(1) as usize
    }

    pub fn other_drive(d: Rect) -> Rect {
        Rect::new(d.x + d.w - 24 - 130, d.y + 56, 130, 30)
    }

    /// Copying to USB with more than one USB drive plugged in: offer to switch drives.
    pub fn can_switch(p: &Picker, usb: &Usb) -> bool {
        p.purpose == PickFor::Copy && matches!(p.place, Place::Usb { .. }) && copy_targets(usb).len() > 1
    }

    pub fn draw_picker(&self, c: &mut Canvas, d: Rect, p: &Picker, usb: &Usb) {
        if p.path.len() > 1 {
            button(c, Self::picker_up(d), "Up", false, true);
        }
        let names: Vec<&str> = p.path.iter().skip(1).map(|e| e.name.as_str()).collect();
        let place_name = match p.place {
            Place::Usb { .. } => usb_places(usb).into_iter().find(|(q, _)| *q == p.place).map(|(_, n)| n).unwrap_or_else(|| String::from("USB drive")),
            _ => String::from("Theos storage"),
        };
        let place = place_name.as_str();
        let switch = Self::can_switch(p, usb);
        if switch {
            button(c, Self::other_drive(d), "Other drive", false, true);
        }
        let cx = if p.path.len() > 1 { d.x + 100 } else { d.x + 24 };
        let crumb = if names.is_empty() { String::from(place) } else { format!("{} / {}", place, names.join(" / ")) };
        let right = if switch { Self::other_drive(d).x - 12 } else { d.x + d.w - 24 };
        let crumb = kernel::photos::ellipsize_left(&crumb, right - cx, Size::Small, true);
        c.text(cx, d.y + 62, &crumb, Size::Small, true, INK);
        if p.folders.is_empty() {
            c.text(d.x + 24, d.y + 104, "No folders here. Choose \"here\" to use this one.", Size::Small, false, DIM);
        }
        for (i, f) in p.folders.iter().take(Self::picker_rows(d)).enumerate() {
            let rr = Self::picker_row(d, i);
            if p.selected == Some(i) {
                c.round_rect_alpha(rr.x, rr.y, rr.w, rr.h, 6, kernel::gfx::accent(), 40);
            }
            c.round_rect(rr.x + 8, rr.y + 10, 22, 16, 3, rgb(250, 196, 60));
            let n = kernel::photos::ellipsize(&f.name, rr.w - 50, Size::Small, true);
            c.text(rr.x + 40, rr.y + 9, &n, Size::Small, true, INK);
        }
    }

    // ---- actions ----------------------------------------------------------------

    pub fn selected_entry(&self) -> Option<DirEntry> {
        self.selected.and_then(|i| self.entries.get(i).cloned())
    }
}

