//! The big files an install left on the stick: the installer copies everything in the stick's
//! Theos storage except files over `install::LATER` (encyclopedias, mostly: a Wikipedia can be
//! 14 GB), which would make installing take a long time, and lists those in Theos storage
//! ("Later.txt": each one's path and size). The installed Theos then copies them from the
//! stick in the background, a piece at a time, whenever a USB drive that has them (the same
//! path and size) is plugged in, while the computer is used. Each one is taken off the list
//! when it's complete; one interrupted (the stick taken out, the computer turned off) starts
//! again the next time.
//!
//! Discover adds to the same list (`add`): an encyclopedia on a USB drive kept on the
//! computer (in Theos storage's Encyclopedia folder), and, for a newer edition of one already
//! there, the old one deleted once the new one is complete. So encyclopedias can be added or
//! brought up to date later, over USB.

use alloc::format;
use crate::parts::Val;
use alloc::string::String;
use alloc::vec::Vec;

use crate::fs::{DirEntry, FsError, Pending};
use crate::interrupts::{HZ, TICKS};
use crate::library::Storage;
use crate::usb::Usb;
use core::sync::atomic::Ordering::Relaxed;

/// The list in Theos storage (one of Theos's own files, not shown in Files).
pub const LIST: &str = "Later.txt";
/// Bytes copied per step: the desktop stays smooth.
const PIECE: usize = 1 << 20;
/// How often a stick is looked for while none has the files.
const LOOK_EVERY: u64 = 10;

#[derive(PartialEq, Eq)]
enum State {
    Unchecked,
    /// Files to copy, but no plugged-in drive has them right now.
    Waiting(u64),
    Copying,
    Done,
}

/// One file to copy: where it is on a USB drive, its size, where it goes in Theos storage,
/// and what it replaces there (empty: nothing).
#[derive(Clone)]
pub struct Item {
    pub from: String,
    pub size: u64,
    pub to: String,
    pub replaces: String,
}

pub struct Later {
    state: State,
    /// Still to copy.
    list: Vec<Item>,
    /// The file being copied: where it is on USB (drive, volume, entry), its place in storage,
    /// the next offset, and its path in the list.
    stream: Option<(u32, usize, DirEntry, Pending, u64, String)>,
    copied: usize,
    bytes: u64,
    /// The list couldn't be read: it isn't written over.
    unread: bool,
}

pub enum Event {
    /// Copying from a drive began: how many files, how many bytes.
    Started(usize, u64),
    /// Everything is copied.
    Finished(usize),
}

// The list's text, read and written by the kernel's part in Bravo `parts/later.bravo`: a
// line for each file, "path<TAB>size" (copied to the same path in Theos storage), or
// "path<TAB>size<TAB>destination<TAB>what it replaces".

fn item_val(i: &Item) -> Val {
    Val::Record(String::from("Item"), alloc::vec![Val::Text(i.from.clone()), Val::Whole(i.size.min(i64::MAX as u64) as i64), Val::Text(i.to.clone()), Val::Text(i.replaces.clone())])
}

fn items_val(list: &[Item]) -> Val {
    Val::List(list.iter().map(item_val).collect())
}

/// The list's text for files copied to the same paths (the installer's; None: it couldn't
/// be made, so it mustn't be written).
pub fn list_text(list: &[(String, u64)]) -> Option<String> {
    items_text(&list.iter().map(|(p, s)| Item { from: p.clone(), size: *s, to: p.clone(), replaces: String::new() }).collect::<Vec<_>>())
}

fn items_text(list: &[Item]) -> Option<String> {
    let t = crate::parts::ask("later", "list_text", alloc::vec![items_val(list)]);
    if t.is_none() {
        kprintln!("later: the list couldn't be made, so it isn't saved");
    }
    t.map(|v| v.text())
}

/// The list read from a text, as (from, size, to, what it replaces), for `selftest=parts`.
pub fn read_list_for_test(text: &str) -> Vec<(String, u64, String, String)> {
    parse(text).unwrap_or_default().into_iter().map(|i| (i.from, i.size, i.to, i.replaces)).collect()
}

/// (None: it couldn't be read, so it mustn't be written over.)
fn parse(text: &str) -> Option<Vec<Item>> {
    let v = crate::parts::ask("later", "read_list", alloc::vec![Val::Text(String::from(text))])?;
    Some(v.items().iter().map(|i| Item { from: i.field(0).text(), size: i.field(1).whole().max(0) as u64, to: i.field(2).text(), replaces: i.field(3).text() }).collect())
}

/// The list in Theos storage (empty if there's none; None if it couldn't be read).
fn read_list(storage: &mut Storage, usb: &mut Usb) -> Option<Vec<Item>> {
    match storage.read_root_file(usb, LIST) {
        Some(b) => {
            let list = parse(&String::from_utf8_lossy(&b));
            if list.is_none() {
                kprintln!("later: the list couldn't be read, so it won't be written over");
            }
            list
        }
        None => Some(Vec::new()),
    }
}

impl Later {
    pub const fn new() -> Later {
        Later { state: State::Unchecked, list: Vec::new(), stream: None, copied: 0, bytes: 0, unread: false }
    }

    pub fn busy(&self) -> bool {
        self.state == State::Copying
    }

    /// One more file to copy from a USB drive (Discover's "Keep on this computer" and
    /// "Update"): kept in the list, so it carries on after a restart. Err: why not.
    pub fn add(&mut self, storage: &mut Storage, usb: &mut Usb, item: Item) -> Result<(), &'static str> {
        if storage.library.is_none() {
            return Err("there's no Theos storage to keep it in");
        }
        if self.state == State::Unchecked {
            self.list = read_list(storage, usb).ok_or("the list of files still to copy couldn't be read")?;
        }
        if self.unread {
            return Err("the list of files still to copy couldn't be read");
        }
        if crate::parts::ask("later", "listed", alloc::vec![items_val(&self.list), Val::Text(item.to.clone())]).is_some_and(|v| v.truth()) {
            return Ok(());
        }
        kprintln!("later: \"{}\" ({} MB) to copy into \"{}\"{}", item.from, item.size >> 20, item.to, if item.replaces.is_empty() { String::new() } else { format!(", replacing \"{}\"", item.replaces) });
        self.list.push(item);
        if let Some(t) = items_text(&self.list) {
            let _ = storage.write_root_file(usb, LIST, t.as_bytes());
        }
        if self.state != State::Copying {
            self.state = State::Waiting(0);
        }
        Ok(())
    }

    /// One step (call when Theos storage is there).
    pub fn step(&mut self, storage: &mut Storage, usb: &mut Usb) -> Option<Event> {
        let now = TICKS.load(Relaxed);
        match self.state {
            State::Done => None,
            State::Unchecked => {
                // (A list that can't be read is left alone: nothing copied, nothing written.)
                let list = read_list(storage, usb);
                self.unread = list.is_none();
                self.list = list.unwrap_or_default();
                self.state = if self.list.is_empty() { State::Done } else { State::Waiting(0) };
                if !self.list.is_empty() {
                    kprintln!("later: {} big file(s) from the install still to copy from the stick", self.list.len());
                }
                None
            }
            State::Waiting(next) if now < next => None,
            State::Waiting(_) => {
                if self.find(usb).is_some() {
                    self.state = State::Copying;
                    let bytes = self.list.iter().map(|l| l.size).sum();
                    kprintln!("later: copying {} file(s), {} MB, from a USB drive", self.list.len(), bytes >> 20);
                    Some(Event::Started(self.list.len(), bytes))
                } else {
                    self.state = State::Waiting(now + LOOK_EVERY * HZ);
                    None
                }
            }
            State::Copying => match self.copy_step(storage, usb) {
                Ok(e) => e,
                Err(e) => {
                    if let Some((_, _, src, p, _, _)) = self.stream.take() {
                        let _ = storage.abort_file(usb, p);
                        kprintln!("later: \"{}\" stopped part way ({:?}); again when the drive is back", src.name, e);
                    }
                    self.state = if e == FsError::Full { State::Done } else { State::Waiting(now + LOOK_EVERY * HZ) };
                    None
                }
            },
        }
    }

    /// The first listed file a plugged-in drive has: (its place in the list, drive, volume,
    /// entry).
    fn find(&self, usb: &mut Usb) -> Option<(usize, u32, usize, DirEntry)> {
        for s in usb.sources().into_iter().filter(|s| !s.phone && !s.disc) {
            let Some(root) = usb.source_root(s.drive, s.vol) else { continue };
            for (k, Item { from: path, size, .. }) in self.list.iter().enumerate() {
                let mut at = root.clone();
                let mut found = None;
                let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
                for (i, part) in parts.iter().enumerate() {
                    let Ok(list) = usb.list(s.drive, s.vol, &at) else { break };
                    let Some(e) = list.into_iter().find(|e| e.name.eq_ignore_ascii_case(part)) else { break };
                    if i + 1 == parts.len() {
                        found = (!e.is_dir && e.size == *size).then_some(e);
                    } else if e.is_dir {
                        at = e;
                    } else {
                        break;
                    }
                }
                if let Some(e) = found {
                    return Some((k, s.drive, s.vol, e));
                }
            }
        }
        None
    }

    /// The folder in Theos storage a listed path goes in (made if missing), and its name.
    fn destination(storage: &mut Storage, usb: &mut Usb, path: &str) -> Result<(DirEntry, String), FsError> {
        let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let name = String::from(parts.pop().ok_or(FsError::Io)?);
        let mut dir = storage.root(usb)?;
        for part in parts {
            dir = match storage.list(usb, &dir)?.into_iter().find(|e| e.name.eq_ignore_ascii_case(part)) {
                Some(e) if e.is_dir => e,
                Some(_) => return Err(FsError::Io),
                None => storage.mkdir_in(usb, &dir, part)?,
            };
        }
        Ok((dir, name))
    }

    fn save_list(&self, storage: &mut Storage, usb: &mut Usb) {
        if self.unread {
            return;
        }
        if let Some(t) = items_text(&self.list) {
            let _ = storage.write_root_file(usb, LIST, t.as_bytes());
        }
    }

    /// A file in Theos storage by its path.
    fn find_in_storage(storage: &mut Storage, usb: &mut Usb, path: &str) -> Option<DirEntry> {
        let mut at = storage.root(usb).ok()?;
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        for (i, part) in parts.iter().enumerate() {
            let e = storage.list(usb, &at).ok()?.into_iter().find(|e| e.name.eq_ignore_ascii_case(part))?;
            if i + 1 == parts.len() {
                return (!e.is_dir).then_some(e);
            }
            at = e;
        }
        None
    }

    fn copy_step(&mut self, storage: &mut Storage, usb: &mut Usb) -> Result<Option<Event>, FsError> {
        if let Some((drive, vol, src, p, off, path)) = self.stream.take() {
            let part = usb.read_span(drive, vol, &src, off, PIECE.min((src.size - off) as usize));
            let part = match part {
                Ok(b) if !b.is_empty() => b,
                _ => {
                    self.stream = Some((drive, vol, src, p, off, path));
                    return Err(FsError::Io);
                }
            };
            if let Err(e) = storage.write_part(usb, &p, off, &part) {
                self.stream = Some((drive, vol, src, p, off, path));
                return Err(e);
            }
            let next = off + part.len() as u64;
            if next < src.size {
                self.stream = Some((drive, vol, src, p, next, path));
            } else {
                storage.finish_file(usb, p)?;
                self.copied += 1;
                self.bytes += src.size;
                kprintln!("later: \"{}\" copied ({} MB)", path, src.size >> 20);
                // A newer edition: the old one goes, now that the new one is whole.
                let old = self.list.iter().find(|l| l.to == path).map(|l| l.replaces.clone()).unwrap_or_default();
                if !old.is_empty() && !old.eq_ignore_ascii_case(&path) {
                    if let Some(e) = Self::find_in_storage(storage, usb, &old) {
                        match storage.delete(usb, &e) {
                            Ok(()) => kprintln!("later: the older \"{}\" deleted", old),
                            Err(e) => kprintln!("later: the older \"{}\" couldn't be deleted ({:?})", old, e),
                        }
                    }
                }
                self.list.retain(|l| l.to != path);
                self.save_list(storage, usb);
            }
            return Ok(None);
        }
        if self.list.is_empty() {
            let _ = storage.write_root_file(usb, LIST, b"");
            kprintln!("later: done ({} file(s), {} MB)", self.copied, self.bytes >> 20);
            self.state = State::Done;
            return Ok(Some(Event::Finished(self.copied)));
        }
        let Some((k, drive, vol, src)) = self.find(usb) else {
            // (None of what's left is on a drive plugged in now.)
            self.state = State::Waiting(TICKS.load(Relaxed) + LOOK_EVERY * HZ);
            return Ok(None);
        };
        let path = self.list[k].to.clone();
        let (dir, name) = Self::destination(storage, usb, &path)?;
        // Already there whole (copied by hand, say): taken off the list (and an older edition
        // it replaces deleted).
        if storage.list(usb, &dir)?.iter().any(|e| e.name.eq_ignore_ascii_case(&name) && e.size == src.size) {
            let old = self.list.remove(k).replaces;
            if !old.is_empty() && !old.eq_ignore_ascii_case(&path) {
                if let Some(e) = Self::find_in_storage(storage, usb, &old) {
                    let _ = storage.delete(usb, &e);
                }
            }
            self.save_list(storage, usb);
            return Ok(None);
        }
        let p = storage.begin_file(usb, &dir, &name, src.size)?;
        self.stream = Some((drive, vol, src, p, 0, path));
        Ok(None)
    }
}
