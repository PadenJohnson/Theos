//! What the Files window is drawn from, and what it's drawn with: the records of the
//! kernel's part `parts/filesui.bravo`, as Rust. `Facts` is what's to be shown (gathered by
//! `files.rs`), `Stroke` one thing drawn, `Hit` what a press landed on.
//!
//! Made by `tools/partrecords.py` from the part's own records: change them there, and make
//! this again. Shared with `tools/bravotest`, which holds the part to the Rust it replaced.

// (Both ways are made for every record; a tool or the kernel uses the ones it needs.)
#![allow(dead_code)]

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::parts::Val;

/// Somewhere in the window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub wide: i64,
    pub tall: i64,
}

impl Rect {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Rect"), vec![Val::Whole(self.x), Val::Whole(self.y), Val::Whole(self.wide), Val::Whole(self.tall)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Rect {
        Rect { x: v.field(0).whole(), y: v.field(1).whole(), wide: v.field(2).whole(), tall: v.field(3).whole() }
    }
}

/// One thing drawn: which kind, the numbers it takes (in the order the kernel's canvas takes
/// them), its colour, and for words what they say, whether they're the bigger letters and
/// whether thick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stroke {
    pub kind: i64,
    pub a: i64,
    pub b: i64,
    pub c: i64,
    pub d: i64,
    pub e: i64,
    pub f: i64,
    pub shade: i64,
    pub words: String,
    pub big: bool,
    pub strong: bool,
}

impl Stroke {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Stroke"), vec![Val::Whole(self.kind), Val::Whole(self.a), Val::Whole(self.b), Val::Whole(self.c), Val::Whole(self.d), Val::Whole(self.e), Val::Whole(self.f), Val::Whole(self.shade), Val::Text(self.words.clone()), Val::Truth(self.big), Val::Truth(self.strong)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Stroke {
        Stroke { kind: v.field(0).whole(), a: v.field(1).whole(), b: v.field(2).whole(), c: v.field(3).whole(), d: v.field(4).whole(), e: v.field(5).whole(), f: v.field(6).whole(), shade: v.field(7).whole(), words: v.field(8).text(), big: v.field(9).truth(), strong: v.field(10).truth() }
    }
}

/// A drive, disc or phone in the list on the left (`kind`: 0 a stick or drive, 1 a phone, 2 a
/// memory card, 3 a disc).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drive {
    pub name: String,
    pub kind: i64,
}

impl Drive {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Drive"), vec![Val::Text(self.name.clone()), Val::Whole(self.kind)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Drive {
        Drive { name: v.field(0).text(), kind: v.field(1).whole() }
    }
}

/// A row of the folder: its name; whether it's a folder, a locked file, a photo, a song or a
/// video; its size and when it was changed, in words; and in the Recycle bin where it came
/// from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    pub locked: bool,
    pub photo: bool,
    pub song: bool,
    pub video: bool,
    pub size: String,
    pub changed: String,
    pub from: String,
}

impl Entry {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Entry"), vec![Val::Text(self.name.clone()), Val::Truth(self.folder), Val::Truth(self.locked), Val::Truth(self.photo), Val::Truth(self.song), Val::Truth(self.video), Val::Text(self.size.clone()), Val::Text(self.changed.clone()), Val::Text(self.from.clone())])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Entry {
        Entry { name: v.field(0).text(), folder: v.field(1).truth(), locked: v.field(2).truth(), photo: v.field(3).truth(), song: v.field(4).truth(), video: v.field(5).truth(), size: v.field(6).text(), changed: v.field(7).text(), from: v.field(8).text() }
    }
}

/// The dialog that picks a folder: what for (0 moving, 1 copying, 2 unpacking), whether it's
/// inside a folder, the folders it's inside, the place's name, whether another drive can be
/// switched to, the first folders here, how many there are, and the one picked (-1: none).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picking {
    pub purpose: i64,
    pub inside: bool,
    pub names: Vec<String>,
    pub place: String,
    pub can_switch: bool,
    pub folders: Vec<String>,
    pub many: i64,
    pub picked: i64,
}

impl Picking {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Picking"), vec![Val::Whole(self.purpose), Val::Truth(self.inside), Val::List(self.names.iter().map(|n| Val::Text(n.clone())).collect()), Val::Text(self.place.clone()), Val::Truth(self.can_switch), Val::List(self.folders.iter().map(|n| Val::Text(n.clone())).collect()), Val::Whole(self.many), Val::Whole(self.picked)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Picking {
        Picking { purpose: v.field(0).whole(), inside: v.field(1).truth(), names: v.field(2).texts(), place: v.field(3).text(), can_switch: v.field(4).truth(), folders: v.field(5).texts(), many: v.field(6).whole(), picked: v.field(7).whole() }
    }
}

/// The dialog that's open (`kind`: 0 none, 1 a new folder's name, 2 a new name, 3 a locked
/// drive's key, 4 picking a folder, 5 being sure, 6 something said, 7 locking, 8 unlocking a
/// file, 9 opening the vault). What being sure is of (0 to the bin, 1 for ever, 2 emptying the
/// bin, 3 unpacking, 4 out of the vault for ever, 5 taking out, 6 the vault's lock off); what's
/// said; the folder picked; a locked drive's needs, key number and description, and whether a
/// try failed; whether what's typed is shown, whether the last passphrase was wrong, whether
/// Caps Lock is on; in locking, which line is typed on, how hard a try is made, what's wrong,
/// and how many letters are typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dialog {
    pub kind: i64,
    pub sure: i64,
    pub said: String,
    pub picking: Picking,
    pub needs: Vec<String>,
    pub key_number: String,
    pub key_words: String,
    pub try_failed: bool,
    pub shown: bool,
    pub wrong: bool,
    pub caps: bool,
    pub typing_on: i64,
    pub hard: i64,
    pub problem: Option<String>,
    pub typed: i64,
}

impl Dialog {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Dialog"), vec![Val::Whole(self.kind), Val::Whole(self.sure), Val::Text(self.said.clone()), self.picking.val(), Val::List(self.needs.iter().map(|n| Val::Text(n.clone())).collect()), Val::Text(self.key_number.clone()), Val::Text(self.key_words.clone()), Val::Truth(self.try_failed), Val::Truth(self.shown), Val::Truth(self.wrong), Val::Truth(self.caps), Val::Whole(self.typing_on), Val::Whole(self.hard), self.problem.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::Whole(self.typed)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Dialog {
        Dialog { kind: v.field(0).whole(), sure: v.field(1).whole(), said: v.field(2).text(), picking: Picking::of(v.field(3)), needs: v.field(4).texts(), key_number: v.field(5).text(), key_words: v.field(6).text(), try_failed: v.field(7).truth(), shown: v.field(8).truth(), wrong: v.field(9).truth(), caps: v.field(10).truth(), typing_on: v.field(11).whole(), hard: v.field(12).whole(), problem: match v.field(13) { Val::Nothing => None, t => Some(t.text()) }, typed: v.field(14).whole() }
    }
}

/// What's to be shown: the place (0 Theos storage, 1 the vault, 2 the Recycle bin, 3 a drive)
/// and where it is in the list on the left (-1: nowhere); whether Theos storage is set up; the
/// drives; whether one couldn't be set up; whether this is the place's top; the place's name
/// and the folders inside it; the vault's state; kids mode; whether the place is a disc;
/// whether anything can be copied to; whether one click opens things; the highlight colour and
/// the apps' colours (Writer, Spreadsheets, PDF, Bravo, Books, Discover, Photos, Music, Videos,
/// the bringing in of photos); how many rows the folder has, the first that's handed over and
/// those rows; the row picked (-1: none), its name, whether it's a ZIP and whether a locked
/// file; how far the rows are scrolled; and the dialog.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub place: i64,
    pub at: i64,
    pub has_storage: bool,
    pub drives: Vec<Drive>,
    pub stuck: bool,
    pub top: bool,
    pub place_name: String,
    pub path: String,
    pub vault_closed: bool,
    pub vault_sizes: Option<String>,
    pub vault_locked: bool,
    pub kids: bool,
    pub disc: bool,
    pub can_copy_out: bool,
    pub one_click: bool,
    pub accent: i64,
    pub colours: Vec<i64>,
    pub total: i64,
    pub first: i64,
    pub entries: Vec<Entry>,
    pub picked: i64,
    pub picked_name: String,
    pub picked_zip: bool,
    pub picked_locked: bool,
    pub scrolled: i64,
    pub dialog: Dialog,
}

impl Facts {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Facts"), vec![Val::Whole(self.place), Val::Whole(self.at), Val::Truth(self.has_storage), Val::List(self.drives.iter().map(Drive::val).collect()), Val::Truth(self.stuck), Val::Truth(self.top), Val::Text(self.place_name.clone()), Val::Text(self.path.clone()), Val::Truth(self.vault_closed), self.vault_sizes.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone())), Val::Truth(self.vault_locked), Val::Truth(self.kids), Val::Truth(self.disc), Val::Truth(self.can_copy_out), Val::Truth(self.one_click), Val::Whole(self.accent), Val::List(self.colours.iter().map(|n| Val::Whole(*n)).collect()), Val::Whole(self.total), Val::Whole(self.first), Val::List(self.entries.iter().map(Entry::val).collect()), Val::Whole(self.picked), Val::Text(self.picked_name.clone()), Val::Truth(self.picked_zip), Val::Truth(self.picked_locked), Val::Whole(self.scrolled), self.dialog.val()])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Facts {
        Facts { place: v.field(0).whole(), at: v.field(1).whole(), has_storage: v.field(2).truth(), drives: v.field(3).items().iter().map(Drive::of).collect(), stuck: v.field(4).truth(), top: v.field(5).truth(), place_name: v.field(6).text(), path: v.field(7).text(), vault_closed: v.field(8).truth(), vault_sizes: match v.field(9) { Val::Nothing => None, t => Some(t.text()) }, vault_locked: v.field(10).truth(), kids: v.field(11).truth(), disc: v.field(12).truth(), can_copy_out: v.field(13).truth(), one_click: v.field(14).truth(), accent: v.field(15).whole(), colours: v.field(16).wholes(), total: v.field(17).whole(), first: v.field(18).whole(), entries: v.field(19).items().iter().map(Entry::of).collect(), picked: v.field(20).whole(), picked_name: v.field(21).text(), picked_zip: v.field(22).truth(), picked_locked: v.field(23).truth(), scrolled: v.field(24).whole(), dialog: Dialog::of(v.field(25)) }
    }
}

/// What a press landed on (`what`: 0 nothing; in a dialog 1 its main button, 2 Cancel, 3 Show
/// or Hide, 4 a line to type on, 5 how hard, 6 the other drive, 7 up, 8 a folder; else 10
/// Drives, 11 Try again, 12 a place, 13 Up, 14 a tool, 15 a row's tick, 16 a row, 17 the list
/// where no row is), and which one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hit {
    pub what: i64,
    pub which: i64,
}

impl Hit {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Hit"), vec![Val::Whole(self.what), Val::Whole(self.which)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Hit {
        Hit { what: v.field(0).whole(), which: v.field(1).whole() }
    }
}

/// A tool: its name, and whether it can be pressed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tool {
    pub name: String,
    pub ready: bool,
}

impl Tool {
    /// As the part takes it.
    pub fn val(&self) -> Val {
        Val::Record(String::from("Tool"), vec![Val::Text(self.name.clone()), Val::Truth(self.ready)])
    }

    /// One the part gave back.
    pub fn of(v: &Val) -> Tool {
        Tool { name: v.field(0).text(), ready: v.field(1).truth() }
    }
}
