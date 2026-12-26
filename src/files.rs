//! Files app: browse Theos storage, the Recycle bin and USB drives; organize Theos storage
//! (new folder, rename, move, delete to the Recycle bin); copy between USB drives and
//! Theos storage. USB drives are only ever added to, never changed. ZIP archives are unpacked
//! into a new folder of Theos storage (from there or from a USB drive), and a file or folder
//! of Theos storage is packed into one. A file or folder of Theos storage is locked with a
//! passphrase, and unlocked with it (`lockjob.rs`; docs/encryption.md). A file or folder
//! of Theos storage is put in the vault, where what's the same is kept once and what packs
//! is packed, and taken out again; the vault can be locked with a passphrase
//! (`vault.rs`, `vaultjob.rs`).
//!
//! What the window draws, and what a press lands on, is the kernel's part
//! `parts/filesui.bravo`'s to say (`filesfacts.rs` is its records): here, what's to be shown
//! is gathered for it, its strokes are made on the screen, and what a press asks for is done.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::desktop::App;
use crate::disk::human;
use crate::doc::zip;
use crate::filesacts::in_sight;
use crate::filesfacts as told;
use crate::fs::{DirEntry, FsError};
use crate::gfx::{text_width, Canvas, Rect, Size};
use crate::icons;
use crate::import::is_photo;
use crate::library::{Storage, BIN};
use crate::lockjob::{is_locked_name, LockJob, Outcome, Plain};
use crate::math::argon2::Cost;
use crate::parts::{Val, Value};
use crate::photos::Source;
use crate::textfield::{PassField, TextEvent, TextField};
use crate::usb::Usb;
use crate::vaultjob::{self, VaultWork};


const ROW_H: i32 = crate::filesacts::ROW;


/// Items at the top of Theos storage that Files doesn't show.
const HIDDEN: [&str; 3] = [BIN, "Originals", crate::vault::FOLDER];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Library,
    /// The vault (`vault.rs`): its files listed by their paths in it.
    Vault,
    Bin,
    Usb { drive: u32, vol: usize },
}

/// Copy `item` (from `from`) into folder `dest` on `to`.
pub struct CopySpec {
    pub from: Place,
    pub item: DirEntry,
    pub to: Place,
    pub dest: DirEntry,
}

pub enum FilesAction {
    None,
    Redraw,
    ShowPhotos { origin: String, items: Vec<(String, Source)>, open_at: Option<usize> },
    /// Open a spreadsheet in Documents.
    OpenDocument(crate::docshell::DocSrc),
    /// A video or a song: played in Videos or Music (which find it by its name and size).
    OpenNamed(App, String, u64),
    Copy(CopySpec),
    /// Theos storage changed (Photos should refresh).
    Changed(String),
    /// Something went to the Recycle bin (the notice offers Undo): the message, and its name
    /// in the bin.
    Recycled { msg: String, bin_name: String },
    /// A ZIP to unpack or make, a step a tick like a copy: the job, and what to say meanwhile.
    Job(CopyJob, String),
    /// Open another app's window (Drives: the Disks app).
    OpenApp(App),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NameFor {
    NewFolder,
    Rename,
    /// A drive locked with BitLocker: its recovery key or password.
    Unlock,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PickFor {
    Move,
    Copy,
    /// Where in Theos storage a USB drive's ZIP is unpacked.
    Unpack,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirm {
    Recycle,
    DeleteForever,
    EmptyBin,
    Unpack,
    /// In the vault: what's picked deleted for good, taken out, or the lock taken off.
    VaultDelete,
    TakeOut,
    VaultUnlock,
}

struct Picker {
    purpose: PickFor,
    place: Place,
    path: Vec<DirEntry>,
    folders: Vec<DirEntry>,
    selected: Option<usize>,
}

enum Dialog {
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
struct LockAsk {
    fields: [PassField; 2],
    /// Which of the two is being typed on.
    at: usize,
    /// How hard each try is made: 0 quick, 1 standard, 2 strong.
    hard: usize,
    /// What was wrong with what was typed, when Lock was pressed and something was.
    problem: Option<&'static str>,
}

/// The three settings: a name, what it costs, and a line about it.
const HARD: [(&str, Cost, &str); 3] = [
    ("Quick", crate::lock::QUICK, "19 MiB of memory for each try. For a small computer."),
    ("Standard", crate::lock::STANDARD, "64 MiB of memory and some three times the work for each try."),
    ("Strong", crate::lock::STRONG, "256 MiB and far more work for each try: seconds to open, every time."),
];

pub struct Files {
    place: Place,
    path: Vec<DirEntry>,
    entries: Vec<DirEntry>,
    /// For the Recycle bin: where each entry came from.
    origins: Vec<String>,
    selected: Option<usize>,
    scroll: i32,
    last_click: Option<(usize, u64)>,
    dialog: Dialog,
    /// The locked drive already asked about (asked once each time it's opened).
    unlock_asked: Option<Place>,
    /// The last try at unlocking didn't work.
    unlock_failed: bool,
    /// The vault is locked, and its passphrase hasn't been typed (since Theos started or
    /// last slept).
    vault_closed: bool,
}

/// USB drives and phones Files can show (every drive except Theos's own stick).
fn usb_places(usb: &Usb) -> Vec<(Place, String)> {
    usb.sources().into_iter().map(|s| (Place::Usb { drive: s.drive, vol: s.vol }, s.label)).collect()
}

/// Where copies can go: USB drives (phones are only read).
fn copy_targets(usb: &Usb) -> Vec<(Place, String)> {
    // (Not phones, discs, Windows and Mac drives, BitLocker ones, or Linux drives that weren't
    // put away properly: Theos only reads those.)
    usb.sources().into_iter().filter(|s| !s.phone && usb.can_write(s.drive, s.vol)).map(|s| (Place::Usb { drive: s.drive, vol: s.vol }, s.label)).collect()
}

fn list_place(storage: &mut Storage, usb: &mut Usb, place: Place, dir: &DirEntry, top: bool) -> Result<Vec<DirEntry>, &'static str> {
    match place {
        Place::Library => {
            let mut v = storage.list(usb, dir).map_err(|e| e.message())?;
            if top {
                v.retain(|e| !HIDDEN.iter().any(|h| h.eq_ignore_ascii_case(&e.name)) && !(!e.is_dir && crate::library::is_theos_file(&e.name)));
            }
            Ok(v)
        }
        Place::Bin => Ok(storage.bin_items(usb).into_iter().map(|(e, _)| e).collect()),
        // (Listed by `Files::refresh`, by its path in the vault.)
        Place::Vault => Ok(Vec::new()),
        Place::Usb { drive, vol } => usb.list(drive, vol, dir).map_err(|e| e.message()),
    }
}

fn root_of(storage: &mut Storage, usb: &mut Usb, place: Place) -> Option<DirEntry> {
    match place {
        Place::Library | Place::Bin | Place::Vault => storage.root(usb).ok(),
        Place::Usb { drive, vol } => usb.source_root(drive, vol),
    }
}

impl Files {
    pub fn new() -> Files {
        Files { place: Place::Library, path: Vec::new(), entries: Vec::new(), origins: Vec::new(), selected: None, scroll: 0, last_click: None, dialog: Dialog::None, unlock_asked: None, unlock_failed: false, vault_closed: false }
    }

    fn top(&self) -> bool {
        self.path.len() <= 1
    }

    /// The folder path below the top of the current place, e.g. "Photos/Trip".
    fn path_text(&self) -> String {
        let names: Vec<&str> = self.path.iter().skip(1).map(|d| d.name.as_str()).collect();
        names.join("/")
    }

    fn place_name(&self, usb: &Usb) -> String {
        match self.place {
            Place::Library => String::from("Theos storage"),
            Place::Bin => String::from("Recycle bin"),
            Place::Vault => String::from("Vault"),
            Place::Usb { .. } => usb_places(usb).into_iter().find(|(p, _)| *p == self.place).map(|(_, n)| n).unwrap_or_else(|| String::from("USB drive")),
        }
    }

    /// Re-read the current folder (after changes, plug/unplug, opening the window).
    pub fn refresh(&mut self, storage: &mut Storage, usb: &mut Usb) {
        if storage.library.is_none() && matches!(self.place, Place::Bin | Place::Vault) {
            self.place = Place::Library;
            self.path.clear();
        }
        if let Place::Usb { drive, vol } = self.place {
            let present = usb.sources().iter().any(|s| s.drive == drive && s.vol == vol);
            if !present {
                self.place = Place::Library;
                self.path.clear();
            }
        }
        if self.path.is_empty() {
            match root_of(storage, usb, self.place) {
                Some(r) => self.path.push(r),
                None => {
                    self.entries.clear();
                    return;
                }
            }
        }
        // A drive locked with BitLocker: a startup key file on another drive opens it, or
        // else its recovery key or password is asked for (once each time it's opened).
        if let Place::Usb { drive, vol } = self.place {
            if usb.locked_info(drive, vol).is_some() && self.unlock_asked != Some(self.place) {
                self.unlock_asked = Some(self.place);
                if usb.unlock_with_key_file(drive, vol) {
                    self.path.clear();
                    return self.refresh(storage, usb);
                }
                if matches!(self.dialog, Dialog::None) {
                    self.unlock_failed = false;
                    self.dialog = Dialog::Name(NameFor::Unlock, TextField::any("", 120, false));
                }
            }
        }
        let dir = self.path.last().unwrap().clone();
        let top = self.top();
        if self.place == Place::Vault {
            // The vault, opened if it isn't locked (made when something's first put in).
            self.vault_closed = match vaultjob::state(storage, usb) {
                Ok(state) => state == vaultjob::State::Closed,
                Err(why) => {
                    if matches!(self.dialog, Dialog::None) {
                        self.dialog = Dialog::Message(why);
                    }
                    true
                }
            };
            self.entries = vaultjob::entries(&self.path_text());
            self.origins.clear();
            self.selected = self.selected.filter(|&i| i < self.entries.len());
            return;
        }
        self.entries = list_place(storage, usb, self.place, &dir, top).unwrap_or_default();
        self.origins = if self.place == Place::Bin { storage.bin_items(usb).into_iter().map(|(_, f)| f).collect() } else { Vec::new() };
        self.selected = self.selected.filter(|&i| i < self.entries.len());
    }

    fn go(&mut self, place: Place, storage: &mut Storage, usb: &mut Usb) {
        self.place = place;
        self.path.clear();
        self.selected = None;
        self.scroll = 0;
        self.dialog = Dialog::None;
        self.unlock_asked = None;
        self.refresh(storage, usb);
        // (A locked vault asks for its passphrase as it's opened.)
        if place == Place::Vault && self.vault_closed && matches!(self.dialog, Dialog::None) {
            self.dialog = Dialog::VaultOpen(PassField::new(), false, None);
        }
    }

    // ---- layout and drawing: by the kernel's part `parts/filesui.bravo` -----------------

    /// Which kind of place this is, as the part counts them.
    fn place_kind(&self) -> i64 {
        match self.place {
            Place::Library => 0,
            Place::Vault => 1,
            Place::Bin => 2,
            Place::Usb { .. } => 3,
        }
    }

    /// Where the folder's rows go (the part says: it knows how many rows the tools take).
    fn list_area(&self, r: Rect) -> Rect {
        ask("list_area", vec![Val::Whole(self.place_kind()), rect(r).val()]).map_or(Rect::new(r.x, r.y, 0, 0), |a| unrect(&told::Rect::of(&a)))
    }

    fn row(&self, r: Rect, i: usize) -> Rect {
        let a = self.list_area(r);
        Rect::new(a.x + 10, a.y + 6 + i as i32 * ROW_H - self.scroll, a.w - 20, ROW_H - 4)
    }

    /// What's to be shown, gathered for the part: the places, where one is, the rows of the
    /// folder that may be in sight (however many it has), what's picked, and the dialog.
    fn facts(&self, r: Rect, storage: &Storage, usb: &Usb) -> told::Facts {
        let sources = usb.sources();
        let mut places = Vec::from([Place::Library, Place::Vault, Place::Bin]);
        places.extend(sources.iter().map(|s| Place::Usb { drive: s.drive, vol: s.vol }));
        let picked = self.selected_entry();
        let (first, many) = in_sight(self.entries.len(), self.list_area(r).h, self.scroll);
        let mut dialog = told::Dialog { picking: told::Picking { picked: -1, ..told::Picking::default() }, ..told::Dialog::default() };
        match &self.dialog {
            Dialog::None => {}
            Dialog::Name(what, _) => {
                dialog.kind = match what {
                    NameFor::NewFolder => 1,
                    NameFor::Rename => 2,
                    NameFor::Unlock => 3,
                }
            }
            Dialog::Pick(p) => {
                dialog.kind = 4;
                dialog.picking = told::Picking {
                    purpose: match p.purpose {
                        PickFor::Move => 0,
                        PickFor::Copy => 1,
                        PickFor::Unpack => 2,
                    },
                    inside: p.path.len() > 1,
                    names: p.path.iter().skip(1).map(|e| e.name.clone()).collect(),
                    place: match p.place {
                        Place::Usb { .. } => usb_places(usb).into_iter().find(|(q, _)| *q == p.place).map(|(_, n)| n).unwrap_or_else(|| String::from("USB drive")),
                        _ => String::from("Theos storage"),
                    },
                    // (Copying to USB with more than one USB drive plugged in: another can be switched to.)
                    can_switch: p.purpose == PickFor::Copy && matches!(p.place, Place::Usb { .. }) && copy_targets(usb).len() > 1,
                    folders: p.folders.iter().take(12).map(|e| e.name.clone()).collect(),
                    many: p.folders.len() as i64,
                    picked: p.selected.map_or(-1, |i| i as i64),
                };
            }
            Dialog::Confirm(c) => {
                dialog.kind = 5;
                dialog.sure = match c {
                    Confirm::Recycle => 0,
                    Confirm::DeleteForever => 1,
                    Confirm::EmptyBin => 2,
                    Confirm::Unpack => 3,
                    Confirm::VaultDelete => 4,
                    Confirm::TakeOut => 5,
                    Confirm::VaultUnlock => 6,
                };
            }
            Dialog::Message(m) => (dialog.kind, dialog.said) = (6, m.clone()),
            Dialog::Lock(a) => {
                dialog.kind = 7;
                (dialog.shown, dialog.caps, dialog.typing_on, dialog.hard) = (a.fields[0].shown, a.fields[a.at].caps(), a.at as i64, a.hard as i64);
                (dialog.problem, dialog.typed) = (a.problem.map(String::from), a.fields[0].text.chars().count() as i64);
            }
            Dialog::Unlock(f, failed) => (dialog.kind, dialog.shown, dialog.wrong, dialog.caps) = (8, f.shown, *failed, f.caps()),
            Dialog::VaultOpen(f, failed, _) => (dialog.kind, dialog.shown, dialog.wrong, dialog.caps) = (9, f.shown, *failed, f.caps()),
        }
        if let (3, Place::Usb { drive, vol }) = (dialog.kind, self.place) {
            let (number, said, needs) = usb.locked_info(drive, vol).unwrap_or_default();
            (dialog.key_number, dialog.key_words, dialog.needs) = (number, said, needs);
        }
        dialog.try_failed = self.unlock_failed;
        told::Facts {
            place: self.place_kind(),
            at: places.iter().position(|p| *p == self.place).map_or(-1, |i| i as i64),
            has_storage: storage.library.is_some(),
            drives: sources.iter().map(|s| told::Drive { name: s.label.clone(), kind: if usb.is_phone(s.drive) { 1 } else if usb.is_card(s.drive) { 2 } else if usb.is_disc(s.drive) { 3 } else { 0 } }).collect(),
            stuck: usb.stuck() != 0,
            top: self.top(),
            place_name: self.place_name(usb),
            path: self.path_text(),
            vault_closed: self.vault_closed,
            vault_sizes: if self.place == Place::Vault && !self.vault_closed { vaultjob::sizes() } else { None },
            vault_locked: vaultjob::locked(),
            kids: crate::library::kids_lock(),
            disc: matches!(self.place, Place::Usb { drive, .. } if usb.is_disc(drive)),
            can_copy_out: !copy_targets(usb).is_empty(),
            one_click: crate::clicks::one_click(),
            accent: crate::gfx::accent() as i64,
            colours: [App::Writer, App::Documents, App::Pdf, App::Bravo, App::Books, App::Discover, App::Photos, App::Music, App::Videos, App::Import].iter().map(|app| icons::tile_color(*app) as i64).collect(),
            total: self.entries.len() as i64,
            first: first as i64,
            entries: self.entries[first..first + many]
                .iter()
                .enumerate()
                .map(|(n, e)| told::Entry {
                    name: e.name.clone(),
                    folder: e.is_dir,
                    locked: is_locked_name(&e.name),
                    photo: is_photo(&e.name),
                    song: crate::movie::is_music(&e.name),
                    video: crate::movie::is_video(&e.name),
                    size: human(e.size),
                    changed: crate::settings::when_text(e.mtime),
                    from: self.origins.get(first + n).cloned().unwrap_or_default(),
                })
                .collect(),
            picked: self.selected.map_or(-1, |i| i as i64),
            picked_name: picked.as_ref().map_or(String::new(), |e| e.name.clone()),
            picked_zip: picked.as_ref().is_some_and(is_zip),
            picked_locked: picked.as_ref().is_some_and(|e| !e.is_dir && is_locked_name(&e.name)),
            scrolled: self.scroll as i64,
            dialog,
        }
    }

    // ---- drawing ----------------------------------------------------------------

    /// The window drawn: the part lists the strokes (asked again only when something to be
    /// shown has changed), and each is made on the screen here. A line to type on is the
    /// text field's own drawing.
    pub fn draw(&self, c: &mut Canvas, r: Rect, storage: &Storage, usb: &Usb) {
        let f = self.facts(r, storage, usb);
        let mut drawn = DRAWN.lock();
        if !drawn.as_ref().is_some_and(|d| d.window == r && d.facts == f) {
            let strokes = ask("drawn", vec![f.val(), rect(r).val()]).map_or(Vec::new(), |v| v.items().iter().map(told::Stroke::of).collect());
            *drawn = Some(Drawn { facts: f, window: r, strokes });
        }
        let Some(d) = drawn.as_ref() else { return };
        for s in &d.strokes {
            let (a, b, w, h, e, f) = (s.a as i32, s.b as i32, s.c as i32, s.d as i32, s.e as i32, s.f as i32);
            let (shade, size) = (s.shade as u32, if s.big { Size::Medium } else { Size::Small });
            match s.kind {
                0 => c.fill_rect(a, b, w, h, shade),
                1 => c.round_rect(a, b, w, h, e, shade),
                2 => c.round_rect_alpha(a, b, w, h, e, shade, f as u32),
                3 => c.fill_rect_alpha(a, b, w, h, shade, e as u32),
                4 => c.circle(a, b, w, shade),
                5 => c.line_thick(a, b, w, h, e, shade),
                6 => c.triangle([(a, b), (w, h), (e, f)], shade),
                7 => {
                    c.text(a, b, &s.words, size, s.strong, shade);
                }
                8 => c.text_centered(a, b, &s.words, size, s.strong, shade),
                9 => c.set_clip(Rect::new(a, b, w, h)),
                10 => crate::import::sd_card(c, a, b, w, h),
                11 => match &self.dialog {
                    Dialog::Name(_, field) => field.draw(c, Rect::new(a, b, w, h)),
                    Dialog::Unlock(field, _) | Dialog::VaultOpen(field, _, _) => field.draw(c, Rect::new(a, b, w, h), f != 0),
                    Dialog::Lock(asked) => asked.fields[(e.max(0) as usize).min(1)].draw(c, Rect::new(a, b, w, h), f != 0),
                    _ => {}
                },
                _ => {}
            }
        }
    }

    fn selected_entry(&self) -> Option<DirEntry> {
        self.selected.and_then(|i| self.entries.get(i).cloned())
    }

    fn open_picker(&mut self, purpose: PickFor, place: Place, storage: &mut Storage, usb: &mut Usb) {
        let Some(root) = root_of(storage, usb, place) else { return };
        let mut p = Picker { purpose, place, path: Vec::from([root]), folders: Vec::new(), selected: None };
        Self::picker_load(&mut p, storage, usb);
        self.dialog = Dialog::Pick(p);
    }

    fn picker_load(p: &mut Picker, storage: &mut Storage, usb: &mut Usb) {
        let dir = p.path.last().unwrap().clone();
        let top = p.path.len() == 1;
        p.folders = list_place(storage, usb, p.place, &dir, top).unwrap_or_default().into_iter().filter(|e| e.is_dir).collect();
        p.selected = None;
    }

    fn photos_here(&self, open: &DirEntry) -> FilesAction {
        let dir = self.path.last().cloned().unwrap();
        let photos: Vec<DirEntry> = self.entries.iter().filter(|e| !e.is_dir && is_photo(&e.name)).cloned().collect();
        let open_at = photos.iter().position(|e| e.name == open.name);
        let items = photos
            .into_iter()
            .map(|e| {
                let src = match self.place {
                    Place::Usb { drive, vol } => Source::Usb { drive, vol, entry: e.clone() },
                    _ => Source::Library { dir: dir.clone(), entry: e.clone() },
                };
                (e.name.clone(), src)
            })
            .collect();
        let p = self.path_text();
        let origin = if p.is_empty() { self.place_name_static() } else { format!("{} / {}", self.place_name_static(), p.replace('/', " / ")) };
        FilesAction::ShowPhotos { origin, items, open_at }
    }

    fn place_name_static(&self) -> String {
        String::from(match self.place {
            Place::Library => "Theos storage",
            Place::Bin => "Recycle bin",
            Place::Vault => "Vault",
            Place::Usb { .. } => "USB drive",
        })
    }

    fn activate(&mut self, i: usize, storage: &mut Storage, usb: &mut Usb) -> FilesAction {
        let Some(e) = self.entries.get(i).cloned() else { return FilesAction::None };
        if self.place == Place::Bin {
            return FilesAction::None;
        }
        if e.is_dir {
            self.path.push(e);
            self.selected = None;
            self.scroll = 0;
            self.refresh(storage, usb);
            FilesAction::Redraw
        } else if self.place == Place::Vault {
            // A file in the vault is opened by taking it out (after asking).
            self.selected = Some(i);
            self.dialog = Dialog::Confirm(Confirm::TakeOut);
            FilesAction::Redraw
        } else if crate::library::is_document(&e.name) || crate::docapps::opens_any(&e.name) {
            let dir = self.path.last().cloned().unwrap();
            FilesAction::OpenDocument(match self.place {
                Place::Usb { drive, vol } => crate::docshell::DocSrc::Usb { drive, vol, entry: e },
                _ => crate::docshell::DocSrc::Library { dir, entry: e },
            })
        } else if is_photo(&e.name) {
            self.photos_here(&e)
        } else if crate::movie::is_video(&e.name) {
            FilesAction::OpenNamed(App::Videos, e.name.clone(), e.size)
        } else if crate::movie::is_music(&e.name) {
            FilesAction::OpenNamed(App::Music, e.name.clone(), e.size)
        } else if is_locked_name(&e.name) {
            // A locked file is opened by unlocking it (which asks for its passphrase).
            self.selected = Some(i);
            if self.place == Place::Library {
                self.tool_action("Unlock", storage, usb)
            } else {
                self.dialog = Dialog::Message(String::from("This file is locked. Copy it to Theos, and unlock it there."));
                FilesAction::Redraw
            }
        } else if is_zip(&e) {
            // A ZIP is opened by unpacking it (after asking).
            self.selected = Some(i);
            self.tool_action("Unpack", storage, usb)
        } else {
            self.dialog = Dialog::Message(String::from("Theos can't open this kind of file yet."));
            FilesAction::Redraw
        }
    }

    fn tool_action(&mut self, label: &str, storage: &mut Storage, usb: &mut Usb) -> FilesAction {
        let sel = self.selected_entry();
        match (label, sel) {
            ("New folder", _) => self.dialog = Dialog::Name(NameFor::NewFolder, TextField::new("New folder", 80)),
            ("Rename", Some(e)) => self.dialog = Dialog::Name(NameFor::Rename, TextField::new(&e.name, 120)),
            ("Move", Some(_)) => self.open_picker(PickFor::Move, Place::Library, storage, usb),
            ("Copy to USB", Some(_)) => {
                if let Some(p) = copy_targets(usb).first().map(|(p, _)| *p) {
                    self.open_picker(PickFor::Copy, p, storage, usb);
                }
            }
            ("Copy to Theos", Some(_)) => {
                if storage.library.is_none() {
                    self.dialog = Dialog::Message(String::from("Set up Theos storage first (Drives, at the bottom left)."));
                } else {
                    self.open_picker(PickFor::Copy, Place::Library, storage, usb);
                }
            }
            ("Eject", _) => {
                if let Place::Usb { drive, .. } = self.place {
                    usb.eject(drive);
                }
            }
            ("Unpack", Some(e)) if is_zip(&e) => match self.place {
                Place::Library => self.dialog = Dialog::Confirm(Confirm::Unpack),
                Place::Usb { .. } if storage.library.is_none() => self.dialog = Dialog::Message(String::from("Set up Theos storage first (Drives, at the bottom left).")),
                Place::Usb { .. } => self.open_picker(PickFor::Unpack, Place::Library, storage, usb),
                Place::Bin | Place::Vault => {}
            },
            ("Make ZIP", Some(e)) => {
                let Some(dir) = self.path.last().cloned() else { return FilesAction::None };
                return match CopyJob::pack(e, dir, storage, usb) {
                    Ok(job) => {
                        let msg = format!("Packing \"{}\"...", job.top_name);
                        FilesAction::Job(job, msg)
                    }
                    Err(why) => {
                        self.dialog = Dialog::Message(why);
                        FilesAction::Redraw
                    }
                };
            }
            ("Lock", Some(e)) => {
                self.dialog = if e.name.starts_with('.') || HIDDEN.contains(&e.name.as_str()) {
                    Dialog::Message(String::from("That's one of Theos's own, and can't be locked."))
                } else if storage.kept_by_kids(&e) {
                    Dialog::Message(String::from("Kids mode keeps this as it is, so it can't be locked here."))
                } else if !crate::random::fill(&mut [0u8; 8]) {
                    Dialog::Message(String::from("This computer has no way to make a key nobody could guess, so nothing can be locked on it."))
                } else {
                    Dialog::Lock(LockAsk { fields: [PassField::new(), PassField::new()], at: 0, hard: 1, problem: None })
                };
            }
            ("Unlock", Some(e)) if is_locked_name(&e.name) => self.dialog = Dialog::Unlock(PassField::new(), false),
            ("To vault", Some(e)) => {
                if e.name.starts_with('.') || HIDDEN.contains(&e.name.as_str()) {
                    self.dialog = Dialog::Message(String::from("That's one of Theos's own, and can't go in the vault."));
                } else if storage.kept_by_kids(&e) {
                    self.dialog = Dialog::Message(String::from("Kids mode keeps this as it is, so it can't go in the vault."));
                } else if matches!(vaultjob::state(storage, usb), Ok(vaultjob::State::Closed)) {
                    // (A locked vault is opened first.)
                    self.dialog = Dialog::VaultOpen(PassField::new(), false, Some(e));
                } else {
                    return self.put_in_vault(e, storage, usb);
                }
            }
            ("Open", _) => self.dialog = Dialog::VaultOpen(PassField::new(), false, None),
            ("Take out", Some(_)) => return self.vault_job(VaultWork::take_out(Vec::from([self.vault_path()])), "Taking out of the vault..."),
            ("Delete", Some(_)) if self.place == Place::Vault => self.dialog = Dialog::Confirm(Confirm::VaultDelete),
            ("Lock vault", _) => {
                self.dialog = if !vaultjob::can_seal() {
                    Dialog::Message(String::from("This computer has no way to make a key nobody could guess, so nothing can be locked on it."))
                } else {
                    Dialog::Lock(LockAsk { fields: [PassField::new(), PassField::new()], at: 0, hard: 1, problem: None })
                };
            }
            ("Remove lock", _) => self.dialog = Dialog::Confirm(Confirm::VaultUnlock),
            ("Close", _) => {
                vaultjob::close_locked();
                self.go(Place::Vault, storage, usb);
                self.dialog = Dialog::None;
            }
            ("Delete", Some(_)) => self.dialog = Dialog::Confirm(Confirm::Recycle),
            ("Delete forever", Some(_)) => self.dialog = Dialog::Confirm(Confirm::DeleteForever),
            ("Empty bin", _) => self.dialog = Dialog::Confirm(Confirm::EmptyBin),
            ("Restore", Some(e)) => {
                let from = self.selected.and_then(|i| self.origins.get(i).cloned()).unwrap_or_default();
                let r = storage.restore(usb, &e, &from);
                self.refresh(storage, usb);
                return match r {
                    Ok(name) =>  {
                        kprintln!("files: restored \"{}\"", name);
                        FilesAction::Changed(format!("Restored \"{}\"", name))
                    }
                    Err(err) => {
                        self.dialog = Dialog::Message(String::from(err.message()));
                        FilesAction::Redraw
                    }
                };
            }
            _ => return FilesAction::None,
        }
        FilesAction::Redraw
    }

    /// The path in the vault of what's picked there ("Trip/Beach.jpg").
    fn vault_path(&self) -> String {
        let name = self.selected_entry().map(|e| e.name).unwrap_or_default();
        let p = self.path_text();
        if p.is_empty() { name } else { format!("{}/{}", p, name) }
    }

    /// A job on the vault started (a step a tick, as a copy is).
    fn vault_job(&mut self, work: VaultWork, msg: &str) -> FilesAction {
        self.selected = None;
        FilesAction::Job(CopyJob::vault(work), String::from(msg))
    }

    /// `e` (in the folder shown, in Theos storage) put in the vault; or why it can't be.
    fn put_in_vault(&mut self, e: DirEntry, storage: &mut Storage, usb: &mut Usb) -> FilesAction {
        let Some(parent) = self.path.last().cloned() else { return FilesAction::None };
        if vaultjob::locked() && !vaultjob::can_seal() {
            self.dialog = Dialog::Message(String::from("This computer has no way to make a key nobody could guess, so nothing can be put in a locked vault on it."));
            return FilesAction::Redraw;
        }
        match VaultWork::put(storage, usb, &e, &parent, &self.path_text()) {
            Ok(work) => self.vault_job(work, &format!("Putting \"{}\" in the vault...", e.name)),
            Err(why) => {
                self.dialog = Dialog::Message(why);
                FilesAction::Redraw
            }
        }
    }

    /// Something said in full in Files (why a vault job didn't go through).
    pub fn say(&mut self, msg: &str) {
        self.dialog = Dialog::Message(String::from(msg));
    }

    /// Start unpacking the ZIP `archive` (in the place shown) into a new folder of `dest` in
    /// Theos storage; or say why it can't be.
    fn unpack(&mut self, archive: DirEntry, dest: DirEntry, storage: &mut Storage, usb: &mut Usb) -> FilesAction {
        match CopyJob::unpack(self.place, archive, dest, storage, usb) {
            Ok(job) => {
                let msg = format!("Unpacking \"{}\"...", job.top_name);
                FilesAction::Job(job, msg)
            }
            Err(why) => {
                self.dialog = Dialog::Message(why);
                FilesAction::Redraw
            }
        }
    }

    /// The OK button of the open dialog.
    fn confirm_dialog(&mut self, storage: &mut Storage, usb: &mut Usb) -> FilesAction {
        let dialog = core::mem::replace(&mut self.dialog, Dialog::None);
        let parent = self.path.last().cloned();
        let sel = self.selected_entry();
        let result: Result<String, &'static str> = match dialog {
            Dialog::None | Dialog::Message(_) => return FilesAction::Redraw,
            Dialog::Lock(mut ask) => {
                // (The vault is locked whole: nothing in it need be picked.)
                if self.place != Place::Vault && (sel.is_none() || parent.is_none()) {
                    return FilesAction::Redraw;
                }
                let problem = if ask.fields[0].text.is_empty() {
                    Some("Type a passphrase.")
                } else if ask.fields[0].text != ask.fields[1].text {
                    Some(if ask.fields[1].text.is_empty() { "Type it again on the second line, to be sure of it." } else { "The two aren't the same. Type the second again." })
                } else {
                    None
                };
                if problem.is_some() {
                    if !ask.fields[0].text.is_empty() {
                        ask.fields[1].forget();
                        ask.at = 1;
                    }
                    ask.problem = problem;
                    self.dialog = Dialog::Lock(ask);
                    return FilesAction::Redraw;
                }
                let words = ask.fields[0].text.clone();
                ask.fields.iter_mut().for_each(|f| f.forget());
                let cost = HARD[ask.hard].1;
                if self.place == Place::Vault {
                    return self.vault_job(VaultWork::lock(words, cost), "Locking the vault...");
                }
                let (Some(e), Some(dir)) = (sel, parent) else { return FilesAction::Redraw };
                let from = self.path_text();
                self.selected = None;
                let msg = format!("Locking \"{}\"...", e.name);
                return match CopyJob::lock(e, dir, from, words, cost) {
                    Ok(job) => FilesAction::Job(job, msg),
                    Err(why) => {
                        self.dialog = Dialog::Message(why);
                        FilesAction::Redraw
                    }
                };
            }
            Dialog::VaultOpen(mut field, _, then) => {
                if field.text.is_empty() {
                    self.dialog = Dialog::VaultOpen(field, false, then);
                    return FilesAction::Redraw;
                }
                let words = field.text.clone();
                field.forget();
                return match vaultjob::open(storage, usb, &words) {
                    Ok(()) => {
                        self.refresh(storage, usb);
                        match then {
                            Some(e) => self.put_in_vault(e, storage, usb),
                            None => FilesAction::Redraw,
                        }
                    }
                    Err(crate::vault::Why::WrongPassphrase) => {
                        self.dialog = Dialog::VaultOpen(PassField::new(), true, then);
                        FilesAction::Redraw
                    }
                    Err(why) => {
                        self.dialog = Dialog::Message(vaultjob::said(why));
                        FilesAction::Redraw
                    }
                };
            }
            Dialog::Confirm(Confirm::VaultDelete) => return self.vault_job(VaultWork::delete(Vec::from([self.vault_path()])), "Deleting from the vault..."),
            Dialog::Confirm(Confirm::TakeOut) => return self.vault_job(VaultWork::take_out(Vec::from([self.vault_path()])), "Taking out of the vault..."),
            Dialog::Confirm(Confirm::VaultUnlock) => return self.vault_job(VaultWork::unlock(), "Taking the vault's lock off..."),
            Dialog::Unlock(mut field, _) => {
                let (Some(e), Some(dir)) = (sel, parent) else { return FilesAction::Redraw };
                if field.text.is_empty() {
                    self.dialog = Dialog::Unlock(field, false);
                    return FilesAction::Redraw;
                }
                let words = field.text.clone();
                field.forget();
                let msg = format!("Unlocking \"{}\"...", e.name);
                return FilesAction::Job(CopyJob::unlock(e, dir, self.path_text(), words), msg);
            }
            Dialog::Name(kind, field) => {
                let name = String::from(field.text.trim());
                let parent = parent.unwrap();
                if name.is_empty() {
                    return FilesAction::Redraw;
                }
                match kind {
                    NameFor::Unlock => {
                        let Place::Usb { drive, vol } = self.place else { return FilesAction::Redraw };
                        return match usb.unlock(drive, vol, &name) {
                            Ok(()) => {
                                self.path.clear();
                                self.refresh(storage, usb);
                                FilesAction::Changed(String::from("Unlocked"))
                            }
                            Err(crate::fs::FsError::NeedsKey) => {
                                // Asked again, saying it didn't work.
                                self.unlock_failed = true;
                                self.dialog = Dialog::Name(NameFor::Unlock, TextField::any(&name, 120, false).selected());
                                FilesAction::Redraw
                            }
                            Err(e) => {
                                self.dialog = Dialog::Message(String::from(match e {
                                    crate::fs::FsError::Corrupt => "Theos can't read this BitLocker drive (it may be in the middle of being encrypted).",
                                    _ => e.message(),
                                }));
                                FilesAction::Redraw
                            }
                        };
                    }
                    NameFor::NewFolder => storage.mkdir_in(usb, &parent, &name).map(|_| format!("Created \"{}\"", name)).map_err(|e| e.message()),
                    NameFor::Rename => match sel {
                        Some(e) if e.name != name => storage.rename(usb, &e, &parent, &name).map(|_| format!("Renamed to \"{}\"", name)).map_err(|e| e.message()),
                        _ => return FilesAction::Redraw,
                    },
                }
            }
            Dialog::Confirm(Confirm::Recycle) => match sel {
                Some(e) => {
                    let from = self.path_text();
                    match storage.recycle(usb, &e, &from) {
                        Ok(bin_name) => {
                            self.selected = None;
                            self.refresh(storage, usb);
                            let msg = format!("\"{}\" moved to the Recycle bin", e.name);
                            kprintln!("files: {}", msg);
                            return FilesAction::Recycled { msg, bin_name };
                        }
                        Err(err) => Err(err.message()),
                    }
                }
                None => return FilesAction::Redraw,
            },
            Dialog::Confirm(Confirm::DeleteForever) => match sel {
                Some(e) => storage.delete_forever(usb, &e).map(|_| format!("\"{}\" deleted", e.name)).map_err(|e| e.message()),
                None => return FilesAction::Redraw,
            },
            Dialog::Confirm(Confirm::EmptyBin) => storage.empty_bin(usb).map(|n| format!("Recycle bin emptied ({} item{})", n, if n == 1 { "" } else { "s" })).map_err(|e| e.message()),
            Dialog::Confirm(Confirm::Unpack) => match (sel, parent) {
                (Some(e), Some(dir)) => return self.unpack(e, dir, storage, usb),
                _ => return FilesAction::Redraw,
            },
            Dialog::Pick(p) => {
                let Some(item) = sel else { return FilesAction::Redraw };
                let dest = match p.selected {
                    Some(i) => p.folders[i].clone(),
                    None => p.path.last().unwrap().clone(),
                };
                match p.purpose {
                    PickFor::Move => {
                        if item.is_dir && item.first_cluster == dest.first_cluster {
                            Err("A folder can't be moved into itself")
                        } else {
                            storage.move_to(usb, &item, &dest).map(|m| format!("Moved \"{}\"", m.name)).map_err(|e| e.message())
                        }
                    }
                    PickFor::Copy => return FilesAction::Copy(CopySpec { from: self.place, item, to: p.place, dest }),
                    PickFor::Unpack => return self.unpack(item, dest, storage, usb),
                }
            }
        };
        self.selected = None;
        self.refresh(storage, usb);
        match result {
            Ok(msg) => {
                kprintln!("files: {}", msg);
                FilesAction::Changed(msg)
            }
            Err(e) => {
                kprintln!("files: failed: {}", e);
                self.dialog = Dialog::Message(String::from(e));
                FilesAction::Redraw
            }
        }
    }


    pub fn on_press(&mut self, x: i32, y: i32, r: Rect, now: u64, storage: &mut Storage, usb: &mut Usb) -> FilesAction {
        // What the press landed on is the part's to say; what's done about it is done here.
        let f = self.facts(r, storage, usb);
        let hit = ask("pressed", vec![f.val(), rect(r).val(), Val::Whole(x as i64), Val::Whole(y as i64)]).map_or(told::Hit::default(), |h| told::Hit::of(&h));
        let which = hit.which.max(0) as usize;
        // Dialogs first.
        if !matches!(self.dialog, Dialog::None) {
            match hit.what {
                1 => return self.confirm_dialog(storage, usb),
                2 => {
                    self.close_dialog();
                    return FilesAction::Redraw;
                }
                3 => {
                    match &mut self.dialog {
                        Dialog::Lock(a) => {
                            let shown = !a.fields[0].shown;
                            a.fields.iter_mut().for_each(|f| f.shown = shown);
                        }
                        Dialog::Unlock(f, _) | Dialog::VaultOpen(f, _, _) => f.shown = !f.shown,
                        _ => {}
                    }
                    return FilesAction::Redraw;
                }
                4 | 5 => {
                    if let Dialog::Lock(a) = &mut self.dialog {
                        if hit.what == 4 {
                            a.at = which.min(1);
                        } else {
                            a.hard = which.min(HARD.len() - 1);
                        }
                    }
                    return FilesAction::Redraw;
                }
                6..=8 => {
                    if let Dialog::Pick(p) = &mut self.dialog {
                        if hit.what == 6 {
                            let places: Vec<Place> = copy_targets(usb).into_iter().map(|(q, _)| q).collect();
                            let k = places.iter().position(|q| *q == p.place).map(|k| (k + 1) % places.len()).unwrap_or(0);
                            if let Some(to) = places.get(k).copied() {
                                if let Some(root) = root_of(storage, usb, to) {
                                    p.place = to;
                                    p.path = Vec::from([root]);
                                    Self::picker_load(p, storage, usb);
                                }
                            }
                        } else if hit.what == 7 {
                            p.path.pop();
                            Self::picker_load(p, storage, usb);
                        } else if which < p.folders.len() {
                            if p.selected == Some(which) {
                                // Second click opens the folder.
                                let f = p.folders[which].clone();
                                p.path.push(f);
                                Self::picker_load(p, storage, usb);
                            } else {
                                p.selected = Some(which);
                            }
                        }
                    }
                    return FilesAction::Redraw;
                }
                _ => return FilesAction::None,
            }
        }

        match hit.what {
            10 => FilesAction::OpenApp(App::Disks),
            11 => {
                usb.look_again();
                self.refresh(storage, usb);
                FilesAction::Changed(String::from(if usb.stuck() == 0 {
                    "Looked again: it's working now"
                } else {
                    "It still isn't working: unplug it and plug it in again (or try another port)"
                }))
            }
            // The list on the left.
            12 => {
                let mut places = Vec::from([Place::Library, Place::Vault, Place::Bin]);
                places.extend(usb_places(usb).into_iter().map(|(p, _)| p));
                match places.get(which).copied() {
                    Some(p) => {
                        self.go(p, storage, usb);
                        FilesAction::Redraw
                    }
                    None => FilesAction::None,
                }
            }
            13 => {
                self.path.pop();
                self.selected = None;
                self.scroll = 0;
                self.refresh(storage, usb);
                FilesAction::Redraw
            }
            14 => {
                let tools = ask("tools", vec![f.val()]).map_or(Vec::new(), |v| v.items().iter().map(told::Tool::of).collect::<Vec<_>>());
                match tools.get(which) {
                    Some(tool) => self.tool_action(&tool.name, storage, usb),
                    None => FilesAction::None,
                }
            }
            // With one click opening things, the round tick at the row's left picks it (for
            // Rename, Move, Delete) without opening it.
            15 => {
                self.selected = if self.selected == Some(which) { None } else { Some(which) };
                self.last_click = None;
                FilesAction::Redraw
            }
            16 if which < self.entries.len() => {
                let i = which;
                let double = matches!(self.last_click, Some((j, t)) if j == i && crate::clicks::double(t, now));
                self.selected = Some(i);
                self.last_click = Some((i, now));
                if crate::clicks::opens(double) {
                    self.last_click = None;
                    return match self.activate(i, storage, usb) {
                        FilesAction::None => FilesAction::Redraw,
                        a => a,
                    };
                }
                FilesAction::Redraw
            }
            17 => {
                self.selected = None;
                FilesAction::Redraw
            }
            _ => FilesAction::None,
        }
    }

    pub fn scroll_info(&self, r: Rect) -> Option<(Rect, i32, i32)> {
        let a = self.list_area(r);
        matches!(self.dialog, Dialog::None).then(|| (a, (self.entries.len() as i32 * ROW_H + 12 - a.h).max(0), self.scroll))
    }
    pub fn set_scroll(&mut self, v: i32) {
        self.scroll = v.max(0);
    }


    pub fn on_wheel(&mut self, delta: i8, r: Rect) -> bool {
        let a = self.list_area(r);
        let max = (self.entries.len() as i32 * ROW_H + 12 - a.h).max(0);
        let old = self.scroll;
        self.scroll = (self.scroll + delta as i32 * 3 * ROW_H).clamp(0, max);
        old != self.scroll
    }

    /// None = not handled (Esc closes the window when no dialog is open).
    pub fn on_key(&mut self, sc: u8, r: Rect, storage: &mut Storage, usb: &mut Usb) -> Option<FilesAction> {
        // A passphrase being typed: Tab and the arrows go between the two lines, Enter on
        // the first goes to the second.
        let typed = match &mut self.dialog {
            Dialog::Lock(a) => {
                if matches!(sc, 0x0F | 0x48 | 0x50) {
                    a.at = if sc == 0x48 { 0 } else if sc == 0x50 { 1 } else { 1 - a.at };
                    return Some(FilesAction::Redraw);
                }
                let at = a.at;
                let event = a.fields[at].on_key(sc);
                // (Every key goes to both lines' sense of Shift and Caps Lock.)
                if !matches!(event, TextEvent::Changed) {
                    let _ = a.fields[1 - at].on_key(sc);
                } else {
                    a.problem = None;
                }
                match event {
                    TextEvent::Submit if at == 0 => {
                        a.at = 1;
                        Some(TextEvent::Changed)
                    }
                    e => Some(e),
                }
            }
            Dialog::Unlock(f, _) | Dialog::VaultOpen(f, _, _) => Some(f.on_key(sc)),
            _ => None,
        };
        if let Some(event) = typed {
            return Some(match event {
                TextEvent::Submit => self.confirm_dialog(storage, usb),
                TextEvent::Cancel => {
                    self.close_dialog();
                    FilesAction::Redraw
                }
                TextEvent::Changed => FilesAction::Redraw,
                TextEvent::None => FilesAction::None,
            });
        }
        if let Dialog::Name(_, field) = &mut self.dialog {
            return Some(match field.on_key(sc) {
                TextEvent::Submit => self.confirm_dialog(storage, usb),
                TextEvent::Cancel => {
                    self.dialog = Dialog::None;
                    FilesAction::Redraw
                }
                TextEvent::Changed => FilesAction::Redraw,
                TextEvent::None => FilesAction::None,
            });
        }
        if sc & 0x80 != 0 {
            return Some(FilesAction::None);
        }
        if !matches!(self.dialog, Dialog::None) {
            return Some(match sc {
                0x01 => {
                    self.dialog = Dialog::None;
                    FilesAction::Redraw
                }
                0x1C => self.confirm_dialog(storage, usb),
                _ => FilesAction::None,
            });
        }
        let n = self.entries.len();
        match sc {
            0x48 | 0x50 if n > 0 => {
                let next = match (self.selected, sc) {
                    (None, _) => 0,
                    (Some(i), 0x48) => i.saturating_sub(1),
                    (Some(i), _) => (i + 1).min(n - 1),
                };
                self.selected = Some(next);
                let rr = self.row(r, next);
                let a = self.list_area(r);
                if rr.y < a.y {
                    self.scroll -= a.y - rr.y + 6;
                } else if rr.y + rr.h > a.y + a.h {
                    self.scroll += rr.y + rr.h - (a.y + a.h) + 6;
                }
                Some(FilesAction::Redraw)
            }
            0x1C => Some(match self.selected {
                Some(i) => self.activate(i, storage, usb),
                None => FilesAction::None,
            }),
            0x0E if !self.top() => {
                self.path.pop();
                self.selected = None;
                self.refresh(storage, usb);
                Some(FilesAction::Redraw)
            }
            0x53 if self.selected.is_some() && self.place == Place::Vault && !crate::library::kids_lock() => {
                self.dialog = Dialog::Confirm(Confirm::VaultDelete); // Delete key
                Some(FilesAction::Redraw)
            }
            0x53 if self.selected.is_some() && self.place == Place::Library => {
                self.dialog = Dialog::Confirm(Confirm::Recycle); // Delete key
                Some(FilesAction::Redraw)
            }
            0x3C if self.selected.is_some() && self.place == Place::Library => {
                let e = self.selected_entry().unwrap();
                self.dialog = Dialog::Name(NameFor::Rename, TextField::new(&e.name, 120)); // F2
                Some(FilesAction::Redraw)
            }
            0x01 => None,
            _ => Some(FilesAction::None),
        }
    }

    /// USB drives came or went.
    /// The dialog closed, and any passphrase typed in it emptied out of memory.
    fn close_dialog(&mut self) {
        match &mut self.dialog {
            Dialog::Lock(a) => a.fields.iter_mut().for_each(|f| f.forget()),
            Dialog::Unlock(f, _) | Dialog::VaultOpen(f, _, _) => f.forget(),
            _ => {}
        }
        self.dialog = Dialog::None;
    }

    /// A lock or unlock is over (the desktop says so): a wrong passphrase is asked for
    /// again, with the file picked as it was; anything else that went wrong is said in
    /// full. True if a dialog was put up.
    pub fn lock_ended(&mut self, outcome: &Outcome, name: &str) -> bool {
        match outcome {
            Outcome::WrongPassphrase => {
                self.selected = self.entries.iter().position(|e| e.name == name);
                if self.selected.is_some() && self.place == Place::Library {
                    self.dialog = Dialog::Unlock(PassField::new(), true);
                } else {
                    self.dialog = Dialog::Message(String::from("That passphrase doesn't open it."));
                }
                true
            }
            Outcome::Failed(why) => {
                self.dialog = Dialog::Message(why.clone());
                true
            }
            _ => false,
        }
    }

    pub fn drives_changed(&mut self, storage: &mut Storage, usb: &mut Usb) {
        self.refresh(storage, usb);
    }

    #[allow(dead_code)]
    pub fn place(&self) -> Place {
        self.place
    }
}

// ---- copying between USB drives and Theos storage ------------------------------------

fn is_zip(e: &DirEntry) -> bool {
    !e.is_dir && e.name.len() > 4 && e.name.is_char_boundary(e.name.len() - 4) && e.name[e.name.len() - 4..].eq_ignore_ascii_case(".zip")
}

/// Part of a file, wherever it is.
fn read_span(storage: &mut Storage, usb: &mut Usb, place: Place, file: &DirEntry, offset: u64, len: usize) -> Result<Vec<u8>, FsError> {
    match place {
        Place::Library | Place::Bin | Place::Vault => storage.read_part(usb, file, offset, len),
        Place::Usb { drive, vol } => usb.read_span(drive, vol, file, offset, len),
    }
}

fn list_any(storage: &mut Storage, usb: &mut Usb, place: Place, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
    match place {
        Place::Library | Place::Bin | Place::Vault => storage.list(usb, dir),
        Place::Usb { drive, vol } => usb.list(drive, vol, dir),
    }
}

fn read_any(storage: &mut Storage, usb: &mut Usb, place: Place, file: &DirEntry) -> Result<Vec<u8>, FsError> {
    match place {
        Place::Library | Place::Bin | Place::Vault => storage.read_file(usb, file),
        Place::Usb { drive, vol } => usb.read_file(drive, vol, file),
    }
}

/// Add a file (`Some(data)`) or folder (`None`). USB drives are only ever added to.
fn create_any(storage: &mut Storage, usb: &mut Usb, place: Place, dir: &DirEntry, name: &str, data: Option<&[u8]>) -> Result<DirEntry, FsError> {
    match (place, data) {
        (Place::Library | Place::Bin | Place::Vault, Some(d)) => storage.create_in(usb, dir, name, d),
        (Place::Library | Place::Bin | Place::Vault, None) => storage.mkdir_in(usb, dir, name),
        (Place::Usb { drive, vol }, _) => usb.usb_create(drive, vol, dir, name, data),
    }
}

/// A folder name not used in `existing` ("Trip", "Trip (2)", ...).
fn free_folder_name(existing: &[DirEntry], name: &str) -> String {
    let taken = |n: &str| existing.iter().any(|e| e.name.eq_ignore_ascii_case(n));
    if !taken(name) {
        return String::from(name);
    }
    (2..).map(|k| format!("{} ({})", name, k)).find(|n| !taken(n)).unwrap()
}

/// Copies one file or folder per tick so the screen stays responsive.
pub struct CopyJob {
    from: Place,
    pub to: Place,
    /// (source, destination folder)
    queue: alloc::collections::VecDeque<(DirEntry, DirEntry)>,
    pub copied: usize,
    pub skipped: usize,
    pub failed: usize,
    pub top_name: String,
    stop: bool,
    /// A big file from a phone being copied a piece at a time: (space, source, next offset).
    stream: Option<(crate::fs::Pending, DirEntry, u64)>,
    /// Not a copy: a ZIP being unpacked or made.
    zip: Option<ZipWork>,
    /// Not a copy: something being locked or unlocked (`lockjob.rs`).
    lock: Option<LockJob>,
    /// A folder being locked is packed first: what it's locked with once it is.
    lock_next: Option<LockNext>,
    /// A locked folder, unlocked, is a ZIP: unpacked next, and this (the ZIP) deleted after.
    unpacked_from: Option<DirEntry>,
    /// Not a copy: a job on the vault.
    vault: Option<VaultWork>,
}

/// What a folder is locked with, kept while it's being packed.
struct LockNext {
    source: DirEntry,
    from: String,
    words: String,
    cost: Cost,
}

/// A ZIP being unpacked (a member a step) or made (a file a step).
enum ZipWork {
    Unpack {
        archive: DirEntry,
        members: alloc::collections::VecDeque<zip::Member>,
        /// The new folder everything goes into, and the folders made in it so far, by path
        /// (lower case).
        top: DirEntry,
        folders: alloc::collections::BTreeMap<String, DirEntry>,
        /// Files made so far, by path (lower case): an archive can name one twice.
        files: alloc::collections::BTreeSet<String>,
        /// Members left out because they need a password.
        locked: usize,
    },
    Pack {
        /// What's still to go in: (the file or folder, its path in the archive).
        queue: alloc::collections::VecDeque<(DirEntry, String)>,
        writer: Option<zip::Writer>,
        dest: DirEntry,
        name: String,
        /// Why it was given up, if it was.
        gave_up: Option<&'static str>,
    },
}

/// The most that's read into memory at once for a ZIP (a member, or the archive being made):
/// a third of what's free, 1 GiB at most.
fn zip_room() -> u64 {
    let (size, used) = crate::memory::heap_use();
    ((size.saturating_sub(used) / 3) as u64).min(1 << 30)
}

impl CopyJob {
    pub fn new(spec: CopySpec) -> CopyJob {
        let top_name = spec.item.name.clone();
        let mut queue = alloc::collections::VecDeque::new();
        queue.push_back((spec.item, spec.dest));
        CopyJob { from: spec.from, to: spec.to, queue, copied: 0, skipped: 0, failed: 0, top_name, stop: false, stream: None, zip: None, lock: None, lock_next: None, unpacked_from: None, vault: None }
    }

    fn zip_job(from: Place, top_name: String, work: ZipWork) -> CopyJob {
        CopyJob { from, to: Place::Library, queue: alloc::collections::VecDeque::new(), copied: 0, skipped: 0, failed: 0, top_name, stop: false, stream: None, zip: Some(work), lock: None, lock_next: None, unpacked_from: None, vault: None }
    }

    /// A job that's neither a copy nor a ZIP (yet).
    fn other(top_name: String) -> CopyJob {
        CopyJob { from: Place::Library, to: Place::Library, queue: alloc::collections::VecDeque::new(), copied: 0, skipped: 0, failed: 0, top_name, stop: false, stream: None, zip: None, lock: None, lock_next: None, unpacked_from: None, vault: None }
    }

    /// A job on the vault.
    pub fn vault(work: VaultWork) -> CopyJob {
        let mut job = CopyJob::other(String::from("Vault"));
        job.vault = Some(work);
        job
    }

    pub fn is_vault(&self) -> bool {
        self.vault.is_some()
    }

    /// Why a job on the vault didn't go through, if it didn't.
    pub fn vault_failed(&self) -> Option<String> {
        self.vault.as_ref().and_then(|w| w.failed()).map(String::from)
    }

    /// Lock `item` (a file or folder of Theos storage, in `dir`, which is at `from`) with a
    /// passphrase. A file is locked as it's read; a folder is packed into a ZIP in memory
    /// first, and that is what's locked.
    pub fn lock(item: DirEntry, dir: DirEntry, from: String, words: String, cost: Cost) -> Result<CopyJob, String> {
        if !item.is_dir {
            let mut job = CopyJob::other(item.name.clone());
            job.lock = Some(LockJob::lock(Plain::File(item.clone()), item, dir, from, words, cost));
            return Ok(job);
        }
        let mut queue = alloc::collections::VecDeque::new();
        queue.push_back((item.clone(), item.name.clone()));
        kprintln!("files: packing \"{}\" to lock it", item.name);
        let mut job = CopyJob::zip_job(Place::Library, item.name.clone(), ZipWork::Pack { queue, writer: Some(zip::Writer::new(crate::rtc::fat_timestamp())), dest: dir, name: item.name.clone(), gave_up: None });
        job.lock_next = Some(LockNext { source: item, from, words, cost });
        Ok(job)
    }

    /// Unlock the locked file `locked` (in `dir`, which is at `from`) with a passphrase.
    pub fn unlock(locked: DirEntry, dir: DirEntry, from: String, words: String) -> CopyJob {
        let mut job = CopyJob::other(locked.name.clone());
        job.lock = Some(LockJob::unlock(locked, dir, from, words));
        job
    }

    /// How a lock or unlock ended, and what it was working on (None: this job isn't one,
    /// or it went on to unpack a folder).
    pub fn lock_outcome(&self) -> Option<(&Outcome, &str)> {
        self.lock.as_ref().map(|l| (&l.outcome, l.name()))
    }

    /// The last things done when a job is over: an unlocked folder's ZIP, unpacked, is
    /// deleted.
    pub fn wrap_up(&mut self, storage: &mut Storage, usb: &mut Usb) {
        if let Some(zip) = self.unpacked_from.take() {
            if let Err(e) = storage.delete_forever(usb, &zip) {
                kprintln!("files: \"{}\" couldn't be deleted after unpacking: {:?}", zip.name, e);
            }
        }
    }

    /// A step of locking or unlocking. An unlocked folder (a ZIP) goes on to be unpacked.
    fn lock_step(&mut self, storage: &mut Storage, usb: &mut Usb) {
        let Some(l) = self.lock.as_mut() else { return };
        l.step(storage, usb);
        if let (Outcome::Made(name), false, crate::lock::What::Folder) = (&l.outcome, l.locking(), l.what()) {
            let (name, dir) = (name.clone(), l.dir().clone());
            let found = storage.list(usb, &dir).ok().and_then(|all| all.into_iter().find(|e| e.name == name));
            let Some(zip) = found else { return };
            match CopyJob::unpack(Place::Library, zip.clone(), dir, storage, usb) {
                Ok(job) => {
                    self.zip = job.zip;
                    self.unpacked_from = Some(zip);
                    self.lock = None;
                }
                Err(why) => kprintln!("files: \"{}\" was unlocked but can't be unpacked: {}", name, why),
            }
        }
    }

    /// Unpack the ZIP `archive` (in `from`) into a new folder, named after it, of `dest` in
    /// Theos storage. Its directory is read here; Err says why it can't be unpacked.
    pub fn unpack(from: Place, archive: DirEntry, dest: DirEntry, storage: &mut Storage, usb: &mut Usb) -> Result<CopyJob, String> {
        let io = |e: FsError| String::from(e.message());
        let tail_len = archive.size.min(zip::TAIL);
        let tail = read_span(storage, usb, from, &archive, archive.size - tail_len, tail_len as usize).map_err(io)?;
        let not_zip = |why: &'static str| match why {
            "Not a zip file" => String::from("This isn't a ZIP file Theos can read (it may be damaged, or another kind of archive under that name)."),
            "The file is too big" => String::from("This ZIP is too big for Theos to unpack."),
            _ => String::from("This ZIP is damaged: its list of contents can't be read."),
        };
        let d = zip::find_directory(&tail, archive.size).map_err(not_zip)?;
        if d.len > zip_room() {
            return Err(String::from("This ZIP lists more files than fit in this computer's memory."));
        }
        let dir = match d.at >= archive.size - tail_len {
            true => tail[(d.at - (archive.size - tail_len)) as usize..][..d.len as usize].to_vec(),
            false => read_span(storage, usb, from, &archive, d.at, d.len as usize).map_err(io)?,
        };
        let all = zip::members(&dir, d.count).map_err(not_zip)?;
        let locked = all.iter().filter(|m| m.encrypted && !m.is_dir).count();
        let members: alloc::collections::VecDeque<zip::Member> = all.into_iter().filter(|m| !m.encrypted || m.is_dir).collect();
        if members.iter().all(|m| m.is_dir) {
            return Err(String::from(if locked > 0 { "This ZIP is locked with a password. Theos can't unpack those." } else { "This ZIP is empty." }));
        }
        let need: u64 = members.iter().map(|m| m.size).sum();
        if need > storage.free_bytes() {
            return Err(format!("Not enough room in Theos storage: unpacked, this ZIP is {}, and {} is free.", human(need), human(storage.free_bytes())));
        }
        // The new folder: the archive's name without ".zip".
        let existing = storage.list(usb, &dest).map_err(io)?;
        let name = free_folder_name(&existing, archive.name[..archive.name.len() - 4].trim_end_matches(['.', ' ']));
        let top = storage.mkdir_in(usb, &dest, &name).map_err(io)?;
        kprintln!("files: unpacking \"{}\" ({} members, {} unpacked) into \"{}\"", archive.name, members.len(), human(need), name);
        Ok(CopyJob::zip_job(from, archive.name.clone(), ZipWork::Unpack { archive, members, top, folders: alloc::collections::BTreeMap::new(), files: alloc::collections::BTreeSet::new(), locked }))
    }

    /// Pack `item` (a file or folder of Theos storage, in `dir`) into a ZIP beside it.
    pub fn pack(item: DirEntry, dir: DirEntry, storage: &mut Storage, usb: &mut Usb) -> Result<CopyJob, String> {
        let existing = storage.list(usb, &dir).map_err(|e| String::from(e.message()))?;
        // "Trip.zip" for the folder "Trip" or the file "Trip.jpg"; "Trip (2).zip" if taken.
        let stem = match item.name.rfind('.') {
            Some(i) if i > 0 && !item.is_dir => &item.name[..i],
            _ => &item.name[..],
        };
        let taken = |n: &str| existing.iter().any(|e| e.name.eq_ignore_ascii_case(n));
        let name = core::iter::once(format!("{}.zip", stem)).chain((2..).map(|k| format!("{} ({}).zip", stem, k))).find(|n| !taken(n)).unwrap();
        let mut queue = alloc::collections::VecDeque::new();
        queue.push_back((item.clone(), item.name.clone()));
        kprintln!("files: packing \"{}\" into \"{}\"", item.name, name);
        Ok(CopyJob::zip_job(Place::Library, item.name, ZipWork::Pack { queue, writer: Some(zip::Writer::new(crate::rtc::fat_timestamp())), dest: dir, name, gave_up: None }))
    }

    pub fn finished(&self) -> bool {
        if let Some(w) = &self.vault {
            return w.finished();
        }
        if let Some(l) = &self.lock {
            return l.finished();
        }
        match &self.zip {
            Some(ZipWork::Unpack { members, .. }) => members.is_empty() || self.stop,
            Some(ZipWork::Pack { writer, .. }) => writer.is_none(),
            None => (self.queue.is_empty() && self.stream.is_none()) || self.stop,
        }
    }

    /// The next member of a ZIP unpacked, or the next file packed into one.
    fn zip_step(&mut self, storage: &mut Storage, usb: &mut Usb) {
        let from = self.from;
        match self.zip.as_mut().unwrap() {
            ZipWork::Unpack { archive, members, top, folders, files, .. } => {
                let Some(m) = members.pop_front() else { return };
                let Some(path) = zip::safe_path(&m.name) else {
                    // (Nothing usable in its name, or it points out of the folder.)
                    self.skipped += 1;
                    return;
                };
                // The folder it goes in, made on the way (a folder's own entry: all of it).
                let (folder_path, file_name) = match (m.is_dir, path.rfind('/')) {
                    (true, _) => (&path[..], None),
                    (false, Some(i)) => (&path[..i], Some(&path[i + 1..])),
                    (false, None) => ("", Some(&path[..])),
                };
                let r: Result<(), FsError> = (|| {
                    let mut dir = top.clone();
                    let mut so_far = String::new();
                    for part in folder_path.split('/').filter(|p| !p.is_empty()) {
                        so_far.push('/');
                        so_far.push_str(&part.to_lowercase());
                        dir = match folders.get(&so_far) {
                            Some(d) => d.clone(),
                            None => {
                                let made = storage.mkdir_in(usb, &dir, part)?;
                                folders.insert(so_far.clone(), made.clone());
                                made
                            }
                        };
                    }
                    let Some(file_name) = file_name else { return Ok(()) };
                    if !files.insert(path.to_lowercase()) {
                        self.skipped += 1;
                        return Ok(());
                    }
                    if m.size.max(m.packed) > zip_room() {
                        kprintln!("files: \"{}\" is too big to unpack in this computer's memory ({})", m.name, human(m.size));
                        self.failed += 1;
                        return Ok(());
                    }
                    let local = read_span(storage, usb, from, archive, m.local, zip::LOCAL)?;
                    let data = zip::data_start(&m, &local).and_then(|at| {
                        let packed = read_span(storage, usb, from, archive, at, m.packed as usize).map_err(|_| "it can't be read")?;
                        zip::unpack(&m, &packed, true)
                    });
                    match data {
                        Ok(bytes) => {
                            storage.create_in(usb, &dir, file_name, &bytes)?;
                            self.copied += 1;
                        }
                        Err(why) => {
                            kprintln!("files: \"{}\" not unpacked: {}", m.name, why);
                            self.failed += 1;
                        }
                    }
                    Ok(())
                })();
                if let Err(e) = r {
                    kprintln!("files: unpacking \"{}\" failed: {:?}", m.name, e);
                    self.failed += 1;
                    if matches!(e, FsError::Full | FsError::ReadOnly) {
                        self.failed += members.iter().filter(|m| !m.is_dir).count();
                        self.stop = true;
                    }
                }
            }
            ZipWork::Pack { queue, writer, dest, name, gave_up } => {
                let Some(w) = writer.as_mut() else { return };
                let Some((src, path)) = queue.pop_front() else {
                    // Everything is in: the archive goes into Theos storage in one piece (or,
                    // for a folder being locked, is what's locked).
                    let bytes = writer.take().unwrap().finish();
                    if let Some(next) = self.lock_next.take() {
                        self.lock = Some(LockJob::lock(Plain::Bytes(bytes), next.source, dest.clone(), next.from, next.words, next.cost));
                        self.zip = None;
                        return;
                    }
                    match storage.create_in(usb, dest, name, &bytes) {
                        Ok(_) => kprintln!("files: \"{}\" made ({})", name, human(bytes.len() as u64)),
                        Err(e) => {
                            kprintln!("files: writing \"{}\" failed: {:?}", name, e);
                            *gave_up = Some(if matches!(e, FsError::Full) { "Theos storage is full" } else { "it couldn't be written" });
                        }
                    }
                    return;
                };
                let r: Result<(), FsError> = (|| {
                    if src.is_dir {
                        let inside = storage.list(usb, &src)?;
                        if inside.is_empty() {
                            w.add_folder(&path);
                        }
                        for child in inside {
                            let p = format!("{}/{}", path, child.name);
                            queue.push_back((child, p));
                        }
                        return Ok(());
                    }
                    // (The archive is put together in memory.)
                    if w.len() as u64 + src.size > zip_room() || !w.fits(src.size) {
                        *gave_up = Some("it's too much to pack at once on this computer");
                        return Ok(());
                    }
                    let data = storage.read_file(usb, &src)?;
                    w.add(&path, &data);
                    self.copied += 1;
                    Ok(())
                })();
                if let Err(e) = r {
                    kprintln!("files: packing \"{}\" failed: {:?}", src.name, e);
                    self.failed += 1;
                }
                if gave_up.is_some() {
                    *writer = None;
                }
            }
        }
    }

    /// Copy the next item. Folders are created (under a free name) and their contents queued.
    pub fn step(&mut self, storage: &mut Storage, usb: &mut Usb) {
        if let Some(w) = self.vault.as_mut() {
            return w.step(storage, usb);
        }
        if self.lock.is_some() {
            return self.lock_step(storage, usb);
        }
        if self.zip.is_some() {
            return self.zip_step(storage, usb);
        }
        if let Some((pending, src, off)) = self.stream.take() {
            let Place::Usb { drive, .. } = self.from else { return };
            let r = usb.read_part(drive, &src, off, crate::phone::PIECE).and_then(|part| {
                if part.is_empty() {
                    return Err(FsError::Io);
                }
                storage.write_part(usb, &pending, off, &part)?;
                Ok(off + part.len() as u64)
            });
            match r {
                Ok(next) if next < pending.len => self.stream = Some((pending, src, next)),
                Ok(_) => match storage.finish_file(usb, pending) {
                    Ok(_) => self.copied += 1,
                    Err(_) => self.failed += 1,
                },
                Err(e) => {
                    kprintln!("files: copying \"{}\" failed: {:?}", src.name, e);
                    let _ = storage.abort_file(usb, pending);
                    self.failed += 1;
                }
            }
            return;
        }
        let Some((src, dest)) = self.queue.pop_front() else { return };
        let r: Result<(), FsError> = (|| {
            let existing = list_any(storage, usb, self.to, &dest)?;
            if src.is_dir {
                let name = free_folder_name(&existing, &src.name);
                let made = create_any(storage, usb, self.to, &dest, &name, None)?;
                for child in list_any(storage, usb, self.from, &src)? {
                    self.queue.push_back((child, made.clone()));
                }
                return Ok(());
            }
            let pairs: Vec<(String, u64)> = existing.iter().map(|e| (e.name.clone(), e.size)).collect();
            match crate::library::unique_name(&pairs, &src.name, src.size) {
                None => self.skipped += 1, // same name and size already there
                Some(name) if matches!((self.from, self.to), (Place::Usb { drive, .. }, Place::Library) if usb.is_phone(drive)) && src.size > crate::phone::PIECE as u64 => {
                    // Big phone files (videos) go a piece at a time on the next steps.
                    let p = storage.begin_file(usb, &dest, &name, src.size)?;
                    self.stream = Some((p, src.clone(), 0));
                }
                Some(name) => {
                    let data = read_any(storage, usb, self.from, &src)?;
                    create_any(storage, usb, self.to, &dest, &name, Some(&data))?;
                    self.copied += 1;
                }
            }
            Ok(())
        })();
        if let Err(e) = r {
            kprintln!("files: copying \"{}\" failed: {:?}", src.name, e);
            self.failed += 1;
            if matches!(e, FsError::Full | FsError::ReadOnly) {
                self.failed += self.queue.len();
                self.stop = true;
            }
        }
    }

    pub fn summary(&self) -> String {
        let files = |n: usize| format!("{} file{}", n, if n == 1 { "" } else { "s" });
        if let Some(w) = &self.vault {
            return w.summary();
        }
        if let Some(l) = &self.lock {
            return l.summary();
        }
        match &self.zip {
            Some(ZipWork::Unpack { top, locked, .. }) => {
                let mut msg = format!("Unpacked {} into \"{}\"", files(self.copied), top.name);
                if self.failed > 0 {
                    msg += &format!("; {} couldn't be unpacked", files(self.failed));
                }
                if *locked > 0 {
                    msg += &format!("; {} left out (locked with a password)", files(*locked));
                }
                if self.skipped > 0 {
                    msg += &format!("; {} left out (a name that can't be used, or there twice)", files(self.skipped));
                }
                return msg;
            }
            Some(ZipWork::Pack { name, gave_up, .. }) => {
                return match gave_up {
                    Some(why) if self.lock_next.is_some() => format!("\"{}\" wasn't locked: {} (a folder is packed in memory to be locked)", name, why),
                    Some(why) => format!("\"{}\" wasn't made: {}", name, why),
                    None if self.failed > 0 => format!("Made \"{}\" with {}; {} couldn't be read", name, files(self.copied), files(self.failed)),
                    None => format!("Made \"{}\" with {}", name, files(self.copied)),
                };
            }
            None => {}
        }
        let dest = match self.to {
            Place::Usb { .. } => "the USB drive",
            _ => "Theos storage",
        };
        let mut msg = format!("Copied {} file{} to {}", self.copied, if self.copied == 1 { "" } else { "s" }, dest);
        if self.skipped > 0 {
            msg += &format!(", {} already there", self.skipped);
        }
        if self.failed > 0 {
            msg += &format!(", {} failed", self.failed);
        }
        msg
    }
}

/// What was last drawn, with everything it was drawn from.
struct Drawn {
    facts: told::Facts,
    window: Rect,
    strokes: Vec<told::Stroke>,
}

static DRAWN: crate::sync::Mutex<Option<Drawn>> = crate::sync::Mutex::new(None);

fn rect(r: Rect) -> told::Rect {
    told::Rect { x: r.x as i64, y: r.y as i64, wide: r.w as i64, tall: r.h as i64 }
}

fn unrect(r: &told::Rect) -> Rect {
    Rect::new(r.x as i32, r.y as i32, r.wide as i32, r.tall as i32)
}

/// Whoever answers the part's drawing words: only how wide words are, in the window's smaller
/// or bigger letters.
struct Measures {
    size: Size,
    bold: bool,
}

impl crate::bravo::run::Host for Measures {
    fn show(&mut self, line: &str) {
        kprintln!("files: {}", line);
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
            _ => Err(format!("the Files window's part asked for `{}`", function)),
        }
    }
}

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask_hosted("filesui", function, args, &mut Measures { size: Size::Small, bold: false })
}
