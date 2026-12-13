//! The big files an install left on the stick: the installer copies everything in the stick's
//! Theos storage except files over `install::LATER` (encyclopedias, mostly: a Wikipedia can be
//! 14 GB), which would make installing take a long time, and lists those in Theos storage
//! ("Later.txt": each one's path and size). The installed Theos then copies them from the
//! stick in the background, a piece at a time, whenever a USB drive that has them (the same
//! path and size) is plugged in, while the computer is used. Each one is taken off the list
//! when it's complete; one interrupted (the stick taken out, the computer turned off) starts
//! again the next time.

use alloc::format;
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

pub struct Later {
    state: State,
    /// (path in Theos storage, size) still to copy.
    list: Vec<(String, u64)>,
    /// The file being copied: where it is on USB (drive, volume, entry), its place in storage,
    /// the next offset, and its path in the list.
    stream: Option<(u32, usize, DirEntry, Pending, u64, String)>,
    copied: usize,
    bytes: u64,
}

pub enum Event {
    /// Copying from a drive began: how many files, how many bytes.
    Started(usize, u64),
    /// Everything is copied.
    Finished(usize),
}

/// The list's text: "path<TAB>size" lines.
pub fn list_text(list: &[(String, u64)]) -> String {
    list.iter().map(|(p, s)| format!("{}\t{}\r\n", p, s)).collect()
}

fn parse(text: &str) -> Vec<(String, u64)> {
    text.lines()
        .filter_map(|l| {
            let (p, s) = l.trim_end().rsplit_once('\t')?;
            Some((String::from(p), s.trim().parse().ok()?))
        })
        .collect()
}

impl Later {
    pub const fn new() -> Later {
        Later { state: State::Unchecked, list: Vec::new(), stream: None, copied: 0, bytes: 0 }
    }

    pub fn busy(&self) -> bool {
        self.state == State::Copying
    }

    /// One step (call when Theos storage is there).
    pub fn step(&mut self, storage: &mut Storage, usb: &mut Usb) -> Option<Event> {
        let now = TICKS.load(Relaxed);
        match self.state {
            State::Done => None,
            State::Unchecked => {
                self.list = storage.read_root_file(usb, LIST).map(|b| parse(&String::from_utf8_lossy(&b))).unwrap_or_default();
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
                    let bytes = self.list.iter().map(|l| l.1).sum();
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
            for (k, (path, size)) in self.list.iter().enumerate() {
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
        let _ = storage.write_root_file(usb, LIST, list_text(&self.list).as_bytes());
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
                self.list.retain(|l| l.0 != path);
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
        let path = self.list[k].0.clone();
        let (dir, name) = Self::destination(storage, usb, &path)?;
        // Already there whole (copied by hand, say): only taken off the list.
        if storage.list(usb, &dir)?.iter().any(|e| e.name.eq_ignore_ascii_case(&name) && e.size == src.size) {
            self.list.remove(k);
            self.save_list(storage, usb);
            return Ok(None);
        }
        let p = storage.begin_file(usb, &dir, &name, src.size)?;
        self.stream = Some((drive, vol, src, p, 0, path));
        Ok(None)
    }
}
