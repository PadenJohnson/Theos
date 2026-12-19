//! Files locked and unlocked in Theos storage, a step at a time so the desktop stays awake
//! (`lock.rs` is the locked file itself; this is the work around it).
//!
//! **Locking**: the passphrase's work, then the file read, locked and written a couple of
//! megabytes a step under its new name (`Letter.txt.locked`). Then it's read back and
//! opened with the passphrase that was typed, every piece, and what comes out is held
//! against what went in. Only after that is what it was made from deleted (for good: not
//! to the Recycle bin, where it would sit unlocked). If anything goes wrong on the way,
//! the half-made locked file is taken away and the original is left as it was.
//!
//! **Unlocking**: the passphrase's work, then every piece opened and written under the
//! file's own name (kept, locked, inside it). Nothing appears under that name unless every
//! piece opened; the locked file then goes to the Recycle bin.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::fs::{DirEntry, FsError, Pending};
use crate::library::Storage;
use crate::lock::{self, About, How, Opener, Sealer, Secret, What, Why, HEADER_MOST};
use crate::math::argon2::Cost;
use crate::math::blake2::Blake2b;
use crate::usb::Usb;

/// How much is read, locked (or unlocked) and written in one step.
const STEP: usize = 2 << 20;
/// What a locked file's name ends with.
pub const ENDING: &str = ".locked";

/// Is this a locked file, by its name?
pub fn is_locked_name(name: &str) -> bool {
    name.len() > ENDING.len() && name.is_char_boundary(name.len() - ENDING.len()) && name[name.len() - ENDING.len()..].eq_ignore_ascii_case(ENDING)
}

/// Photos and Videos keep a small picture of every photo and video they've shown (their
/// "thumbs" files, among Theos's own files) so that they open at once. A file that's
/// locked mustn't leave one behind. These are the files locked since Theos started, as
/// those apps know them: their small pictures are taken out of the thumbs files when the
/// original is deleted, and kept out of whatever is written there afterwards (an app
/// that's open still has them in memory, and would write them back).
static FORGOTTEN: crate::sync::Mutex<Vec<String>> = crate::sync::Mutex::new(Vec::new());

fn is_thumbs(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    (n.starts_with("photothumbs") || n.starts_with("videothumbs")) && n.ends_with(".bin")
}

/// A thumbs file's bytes without what it remembers of the files `keys` (as laid out in
/// apps/media/src/thumbstore.rs). `None`: it remembers none of them, or isn't such a file.
fn without(bytes: &[u8], keys: &[String]) -> Option<Vec<u8>> {
    if bytes.len() < 8 || &bytes[..8] != b"THEOSTH1" {
        return None;
    }
    let mut out = Vec::from(&bytes[..8]);
    let (mut at, mut dropped) = (8, false);
    while at < bytes.len() {
        let begins = at;
        let key_len = u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]) as usize;
        let key = bytes.get(at + 2..at + 2 + key_len)?;
        at += 2 + key_len + 32;
        let text_len = u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]) as usize;
        at += 2 + text_len;
        let b = bytes.get(at..at + 4)?;
        at += 4 + u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
        let whole = bytes.get(begins..at)?;
        if keys.iter().any(|k| k.as_bytes() == key) {
            dropped = true;
        } else {
            out.extend_from_slice(whole);
        }
    }
    dropped.then_some(out)
}

/// What's about to be written to one of Theos's own files, without the small pictures of
/// files locked since Theos started (`Storage::write_root_file` asks). `None`: as it is.
pub fn without_forgotten(name: &str, bytes: &[u8]) -> Option<Vec<u8>> {
    if !is_thumbs(name) {
        return None;
    }
    let keys = FORGOTTEN.lock();
    if keys.is_empty() {
        return None;
    }
    without(bytes, &keys)
}

/// How Photos and Videos know `e` (a file, or every file in a folder), which lies in the
/// folder named `folder`: the folder's name, the file's, its size and when it was changed.
pub fn picture_keys(storage: &mut Storage, usb: &mut Usb, e: &DirEntry, folder: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut todo = Vec::from([(e.clone(), String::from(folder))]);
    while let Some((x, f)) = todo.pop() {
        if x.is_dir {
            for child in storage.list(usb, &x).unwrap_or_default() {
                todo.push((child, x.name.clone()));
            }
        } else {
            keys.push(format!("{}/{}|{}|{}", f, x.name, x.size, x.mtime));
        }
    }
    keys
}

/// The small pictures of those files taken out of every thumbs file, now and from now on.
pub fn forget_pictures(storage: &mut Storage, usb: &mut Usb, keys: Vec<String>) {
    if keys.is_empty() {
        return;
    }
    FORGOTTEN.lock().extend(keys.iter().cloned());
    let Ok(root) = storage.root(usb) else { return };
    for f in storage.list(usb, &root).unwrap_or_default().into_iter().filter(|f| !f.is_dir && is_thumbs(&f.name)) {
        let Ok(bytes) = storage.read_file(usb, &f) else { continue };
        if without(&bytes, &keys).is_some() {
            // (Written back through the storage's own filter, which takes them out.)
            match storage.write_root_file(usb, &f.name, &bytes) {
                Ok(()) => kprintln!("lock: what \"{}\" remembered of what was locked is forgotten", f.name),
                Err(e) => kprintln!("lock: \"{}\" couldn't be written without what was locked: {:?}", f.name, e),
            }
        }
    }
}

/// What's being locked.
pub enum Plain {
    /// A file in Theos storage.
    File(DirEntry),
    /// Bytes in memory (a folder, packed into a ZIP).
    Bytes(Vec<u8>),
}

impl Plain {
    fn len(&self) -> u64 {
        match self {
            Plain::File(f) => f.size,
            Plain::Bytes(b) => b.len() as u64,
        }
    }

    fn read(&self, storage: &mut Storage, usb: &mut Usb, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
        match self {
            Plain::File(f) => storage.read_part(usb, f, at, len),
            Plain::Bytes(b) => Ok(b[at as usize..at as usize + len].to_vec()),
        }
    }
}

/// A file being written a part at a time. Theos storage takes parts that begin on a
/// cluster's edge and are whole clusters long (all but the last), and a locked file's
/// header and pieces are no such lengths: so what's ready is kept here until there's a
/// cluster's worth of it.
struct Out {
    pending: Pending,
    at: u64,
    kept: Vec<u8>,
    cluster: usize,
}

impl Out {
    fn begin(storage: &mut Storage, usb: &mut Usb, dir: &DirEntry, name: &str, len: u64) -> Result<Out, FsError> {
        let pending = storage.begin_file(usb, dir, name, len)?;
        Ok(Out { pending, at: 0, kept: Vec::new(), cluster: storage.cluster_bytes().max(512) as usize })
    }

    fn push(&mut self, storage: &mut Storage, usb: &mut Usb, data: &[u8]) -> Result<(), FsError> {
        self.kept.try_reserve(data.len()).map_err(|_| FsError::Io)?;
        self.kept.extend_from_slice(data);
        let whole = self.kept.len() / self.cluster * self.cluster;
        if whole > 0 {
            storage.write_part(usb, &self.pending, self.at, &self.kept[..whole])?;
            self.at += whole as u64;
            self.kept[..whole].iter_mut().for_each(|b| *b = 0);
            self.kept.drain(..whole);
        }
        Ok(())
    }

    /// What's left written, and the file added to its folder.
    fn finish(mut self, storage: &mut Storage, usb: &mut Usb) -> Result<DirEntry, FsError> {
        let last = if self.kept.is_empty() { Ok(()) } else { storage.write_part(usb, &self.pending, self.at, &self.kept) };
        self.kept.iter_mut().for_each(|b| *b = 0);
        match last {
            Ok(()) => storage.finish_file(usb, self.pending),
            Err(e) => {
                let _ = storage.abort_file(usb, self.pending);
                Err(e)
            }
        }
    }

    /// Given up: its space handed back, and nothing left under its name.
    fn abort(mut self, storage: &mut Storage, usb: &mut Usb) {
        self.kept.iter_mut().for_each(|b| *b = 0);
        let _ = storage.abort_file(usb, self.pending);
    }
}

enum Stage {
    /// Nothing done yet: the passphrase's work comes first, in a step of its own.
    Begin,
    /// Locking: pieces being written.
    Sealing { sealer: Sealer, out: Out, at: u64, hash: Blake2b },
    /// Written: about to be opened with the passphrase again.
    Written { locked: DirEntry, want: [u8; 32] },
    /// Being read back, a piece at a time.
    Checking { opener: Opener, locked: DirEntry, piece: u32, pieces: u32, hash: Blake2b, want: [u8; 32] },
    /// Unlocking: pieces being opened and written.
    Opening { opener: Opener, out: Out, piece: u32, pieces: u32 },
    Done,
}

/// How a job ended, for what's said afterwards.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Working,
    /// Locked as this name, or unlocked as this one.
    Made(String),
    /// The passphrase didn't open it: ask again.
    WrongPassphrase,
    /// Why not, in words.
    Failed(String),
}

pub struct LockJob {
    locking: bool,
    plain: Plain,
    /// Locking: what's deleted once the locked file has been checked (the file, or the
    /// folder the bytes were packed from). Unlocking: the locked file.
    source: DirEntry,
    /// The folder the result goes into, and where that is (for the Recycle bin's note).
    dir: DirEntry,
    dir_path: String,
    about: About,
    words: String,
    cost: Cost,
    stage: Stage,
    pub outcome: Outcome,
    /// Bytes to do in all, and done (for "... 40%").
    pub total: u64,
    pub done: u64,
}

fn room(bytes: usize) -> bool {
    let (size, used) = crate::memory::heap_use();
    // (As much again left over, so the desktop isn't starved while a key's being made.)
    size.saturating_sub(used) / 2 > bytes
}

fn empty(words: &mut String) {
    // SAFETY: every byte set to nought leaves valid text.
    unsafe { words.as_bytes_mut() }.iter_mut().for_each(|b| *b = 0);
    words.clear();
}

impl LockJob {
    /// Lock `plain` (which came from `source`, in `dir`) with a passphrase.
    pub fn lock(plain: Plain, source: DirEntry, dir: DirEntry, dir_path: String, words: String, cost: Cost) -> LockJob {
        let what = if source.is_dir { What::Folder } else { What::File };
        let about = About { name: source.name.clone(), time: source.mtime, what };
        let total = plain.len() * 2;
        LockJob { locking: true, plain, source, dir, dir_path, about, words, cost, stage: Stage::Begin, outcome: Outcome::Working, total, done: 0 }
    }

    /// Unlock the locked file `locked` (in `dir`) with a passphrase.
    pub fn unlock(locked: DirEntry, dir: DirEntry, dir_path: String, words: String) -> LockJob {
        let total = locked.size;
        LockJob { locking: false, plain: Plain::Bytes(Vec::new()), source: locked, dir, dir_path, about: About::file("", 0), words, cost: lock::STANDARD, stage: Stage::Begin, outcome: Outcome::Working, total, done: 0 }
    }

    pub fn finished(&self) -> bool {
        self.outcome != Outcome::Working
    }

    pub fn locking(&self) -> bool {
        self.locking
    }

    /// What's being worked on, by name.
    pub fn name(&self) -> &str {
        &self.source.name
    }

    /// The folder the result goes into.
    pub fn dir(&self) -> &DirEntry {
        &self.dir
    }

    /// What an unlocked file holds (so a folder that was packed can be unpacked next).
    pub fn what(&self) -> What {
        self.about.what
    }

    fn end(&mut self, outcome: Outcome) {
        empty(&mut self.words);
        self.stage = Stage::Done;
        self.outcome = outcome;
    }

    fn fail(&mut self, why: &str) {
        kprintln!("lock: \"{}\": {}", self.source.name, why);
        self.end(Outcome::Failed(String::from(why)));
    }

    /// One step of the work.
    pub fn step(&mut self, storage: &mut Storage, usb: &mut Usb) {
        let stage = core::mem::replace(&mut self.stage, Stage::Done);
        let next = if self.locking { self.lock_step(stage, storage, usb) } else { self.unlock_step(stage, storage, usb) };
        if let Some(stage) = next {
            self.stage = stage;
        }
    }

    /// A name in the folder that isn't taken ("Letter.txt.locked", "Letter.txt (2).locked").
    fn free_name(&self, storage: &mut Storage, usb: &mut Usb, name: &str) -> Result<String, FsError> {
        let existing = storage.list(usb, &self.dir)?;
        let taken = |n: &str| existing.iter().any(|e| e.name.eq_ignore_ascii_case(n));
        if !taken(name) {
            return Ok(String::from(name));
        }
        let (stem, ext) = match name.rfind('.') {
            Some(k) if k > 0 => (&name[..k], &name[k..]),
            _ => (name, ""),
        };
        Ok((2..).map(|k| format!("{} ({}){}", stem, k, ext)).find(|n| !taken(n)).unwrap())
    }

    fn lock_step(&mut self, stage: Stage, storage: &mut Storage, usb: &mut Usb) -> Option<Stage> {
        match stage {
            Stage::Begin => {
                let how = How { cost: self.cost, ..How::default() };
                let mut drew = true;
                let begun = lock::begin(&[(Secret::Passphrase(&self.words), "passphrase")], &how, &self.about, &mut |b| drew &= crate::random::fill(b), &mut room);
                if !drew {
                    self.fail("This computer has no way to make a key nobody could guess, so nothing can be locked on it.");
                    return None;
                }
                let Some((header, sealer)) = begun else {
                    self.fail("There isn't the memory on this computer for a passphrase that hard to try. Choose an easier setting and lock it again.");
                    return None;
                };
                let total = header.len() as u64 + Sealer::locked_len(sealer.chunk(), self.plain.len());
                if total + (1 << 20) > storage.free_bytes() {
                    self.fail("There isn't room in Theos storage for the locked file. (The original is only deleted once the locked one has been checked.)");
                    return None;
                }
                let name = match self.free_name(storage, usb, &format!("{}{}", self.source.name, ENDING)) {
                    Ok(n) => n,
                    Err(e) => {
                        self.fail(e.message());
                        return None;
                    }
                };
                let mut out = match Out::begin(storage, usb, &self.dir, &name, total) {
                    Ok(o) => o,
                    Err(e) => {
                        self.fail(e.message());
                        return None;
                    }
                };
                if let Err(e) = out.push(storage, usb, &header) {
                    out.abort(storage, usb);
                    self.fail(e.message());
                    return None;
                }
                kprintln!("lock: locking \"{}\" ({} bytes) as \"{}\"", self.source.name, self.plain.len(), name);
                Some(Stage::Sealing { sealer, out, at: 0, hash: Blake2b::new(32) })
            }
            Stage::Sealing { mut sealer, mut out, mut at, mut hash } => {
                let len = self.plain.len();
                let n = (len - at).min((STEP / sealer.chunk()).max(1) as u64 * sealer.chunk() as u64) as usize;
                let r: Result<(), FsError> = (|| {
                    let mut plain = self.plain.read(storage, usb, at, n)?;
                    if plain.len() != n {
                        return Err(FsError::Io);
                    }
                    hash.update(&plain);
                    // (A step's pieces at once, one to a core. An empty file still has
                    // its one, empty, last piece.)
                    let sealed = sealer.pieces(&plain, at + n as u64 == len).ok_or(FsError::Io)?;
                    plain.iter_mut().for_each(|b| *b = 0);
                    out.push(storage, usb, &sealed)?;
                    at += n as u64;
                    Ok(())
                })();
                if let Err(e) = r {
                    out.abort(storage, usb);
                    self.fail(&format!("It couldn't be locked ({}). Nothing was changed.", e.message()));
                    return None;
                }
                self.done = at;
                if at < len || !sealer.ended() {
                    return Some(Stage::Sealing { sealer, out, at, hash });
                }
                match out.finish(storage, usb) {
                    Ok(locked) => {
                        let (h, _) = hash.finish();
                        let mut want = [0u8; 32];
                        want.copy_from_slice(&h[..32]);
                        Some(Stage::Written { locked, want })
                    }
                    Err(e) => {
                        self.fail(&format!("It couldn't be locked ({}). Nothing was changed.", e.message()));
                        None
                    }
                }
            }
            Stage::Written { locked, want } => {
                // Opened again from the drive with the passphrase that was typed: what's
                // deleted next is only deleted if this works.
                let opened = storage.read_part(usb, &locked, 0, locked.size.min(HEADER_MOST as u64) as usize).map_err(|_| Why::Damaged).and_then(|head| lock::open(&head, &Secret::Passphrase(&self.words), &mut room));
                match opened.and_then(|o| o.pieces(locked.size).map(|(pieces, _)| (o, pieces))) {
                    Ok((opener, pieces)) => Some(Stage::Checking { opener, locked, piece: 0, pieces, hash: Blake2b::new(32), want }),
                    Err(why) => {
                        let _ = storage.delete_forever(usb, &locked);
                        self.fail(&format!("The locked file didn't open when it was checked ({:?}), so it was taken away again. The original is as it was.", why));
                        None
                    }
                }
            }
            Stage::Checking { opener, locked, mut piece, pieces, mut hash, want } => {
                // (A step's pieces read in one go and opened at once, one to a core.)
                let per = (STEP / (opener.chunk() + 16)).max(1) as u32;
                let to = pieces.min(piece + per);
                let (at, _) = opener.place(piece);
                let n = (opener.place(to).0.min(locked.size) - at) as usize;
                let ok = match storage.read_part(usb, &locked, at, n).ok().and_then(|sealed| opener.pieces_from(piece, &sealed, to == pieces).ok()) {
                    Some(mut plain) => {
                        hash.update(&plain);
                        self.done += plain.len() as u64;
                        plain.iter_mut().for_each(|b| *b = 0);
                        true
                    }
                    None => false,
                };
                piece = to;
                if ok && piece < pieces {
                    return Some(Stage::Checking { opener, locked, piece, pieces, hash, want });
                }
                let (h, _) = hash.finish();
                if !ok || h[..32] != want[..] {
                    let _ = storage.delete_forever(usb, &locked);
                    self.fail("The locked file didn't read back as it was written, so it was taken away again. The original is as it was.");
                    return None;
                }
                // Checked: now what it was made from goes, for good, and with it the small
                // pictures Photos and Videos kept of it.
                let pictures = picture_keys(storage, usb, &self.source, &self.dir.name);
                match storage.delete_forever(usb, &self.source) {
                    Ok(()) => {
                        forget_pictures(storage, usb, pictures);
                        kprintln!("lock: \"{}\" locked as \"{}\" ({} bytes), checked, and the original deleted", self.source.name, locked.name, locked.size);
                        self.end(Outcome::Made(locked.name.clone()));
                    }
                    Err(e) => {
                        kprintln!("lock: \"{}\" locked as \"{}\", but the original couldn't be deleted: {:?}", self.source.name, locked.name, e);
                        self.end(Outcome::Failed(format!("\"{}\" was made and checked, but the original couldn't be deleted ({}). It's still there, unlocked.", locked.name, e.message())));
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn unlock_step(&mut self, stage: Stage, storage: &mut Storage, usb: &mut Usb) -> Option<Stage> {
        match stage {
            Stage::Begin => {
                let locked = self.source.clone();
                let head = match storage.read_part(usb, &locked, 0, locked.size.min(HEADER_MOST as u64) as usize) {
                    Ok(h) => h,
                    Err(e) => {
                        self.fail(e.message());
                        return None;
                    }
                };
                let opener = match lock::open(&head, &Secret::Passphrase(&self.words), &mut room) {
                    Ok(o) => o,
                    Err(Why::WrongSecret) => {
                        kprintln!("lock: \"{}\": that passphrase doesn't open it", locked.name);
                        self.end(Outcome::WrongPassphrase);
                        return None;
                    }
                    Err(why) => {
                        self.fail(says(why));
                        return None;
                    }
                };
                let (pieces, len) = match opener.pieces(locked.size) {
                    Ok(p) => p,
                    Err(why) => {
                        self.fail(says(why));
                        return None;
                    }
                };
                if opener.about.what == What::FolderKey {
                    self.fail("This is a locked folder's own key, which belongs with its folder. There's nothing in it to unlock by itself.");
                    return None;
                }
                if len + (1 << 20) > storage.free_bytes() {
                    self.fail("There isn't room in Theos storage to unlock it.");
                    return None;
                }
                self.about = opener.about.clone();
                // Its own name (only the last part of it: a locked file can't say where to
                // be written), or the locked file's without its ending.
                let mut name: String = self.about.name.rsplit(['/', '\\']).next().unwrap_or("").chars().filter(|c| !"\"*:<>?|".contains(*c) && !c.is_control()).collect();
                if name.trim_matches(['.', ' ']).is_empty() {
                    name = String::from(locked.name[..locked.name.len() - if is_locked_name(&locked.name) { ENDING.len() } else { 0 }].trim_end_matches(['.', ' ']));
                }
                if self.about.what == What::Folder && !name.to_ascii_lowercase().ends_with(".zip") {
                    name.push_str(".zip");
                }
                let made = self.free_name(storage, usb, &name).and_then(|name| Out::begin(storage, usb, &self.dir, &name, len).map(|o| (name, o)));
                match made {
                    Ok((name, out)) => {
                        kprintln!("lock: unlocking \"{}\" as \"{}\" ({} bytes)", locked.name, name, len);
                        self.about.name = name;
                        Some(Stage::Opening { opener, out, piece: 0, pieces })
                    }
                    Err(e) => {
                        self.fail(e.message());
                        None
                    }
                }
            }
            Stage::Opening { opener, mut out, mut piece, pieces } => {
                let locked = self.source.clone();
                let per = (STEP / (opener.chunk() + 16)).max(1) as u32;
                let to = pieces.min(piece + per);
                let (place, _) = opener.place(piece);
                let n = (opener.place(to).0.min(locked.size) - place) as usize;
                let read = storage.read_part(usb, &locked, place, n).map_err(|_| Why::Damaged).and_then(|sealed| opener.pieces_from(piece, &sealed, to == pieces));
                let (mut opened, why) = match read {
                    Ok(plain) => (plain, None),
                    Err(w) => (Vec::new(), Some(w)),
                };
                piece = to;
                let wrote = match why {
                    None => out.push(storage, usb, &opened).map_err(|e| String::from(e.message())),
                    Some(w) => Err(String::from(says(w))),
                };
                opened.iter_mut().for_each(|b| *b = 0);
                self.done = opener.place(piece).0.min(locked.size);
                if let Err(e) = wrote {
                    // (Nothing is left under the file's name unless every piece opened.)
                    out.abort(storage, usb);
                    self.fail(&e);
                    return None;
                }
                if piece < pieces {
                    return Some(Stage::Opening { opener, out, piece, pieces });
                }
                match out.finish(storage, usb) {
                    Ok(made) => {
                        // The locked one goes to the Recycle bin: still locked there, and
                        // there if the unlocked copy is lost.
                        if let Err(e) = storage.recycle(usb, &locked, &self.dir_path) {
                            kprintln!("lock: \"{}\" unlocked, but the locked file couldn't go to the bin: {:?}", locked.name, e);
                        }
                        kprintln!("lock: \"{}\" unlocked as \"{}\" ({} bytes)", locked.name, made.name, made.size);
                        self.end(Outcome::Made(made.name.clone()));
                    }
                    Err(e) => self.fail(e.message()),
                }
                None
            }
            _ => None,
        }
    }

    /// What's said when it's over.
    pub fn summary(&self) -> String {
        match (&self.outcome, self.locking) {
            (Outcome::Made(name), true) => format!("Locked as \"{}\"", name),
            (Outcome::Made(name), false) => format!("Unlocked \"{}\"", name),
            (Outcome::WrongPassphrase, _) => String::from("That passphrase doesn't open it"),
            (Outcome::Failed(why), _) => why.clone(),
            (Outcome::Working, locking) => {
                // (How far it's got, once there's something to say.)
                let what = if locking { "Locking" } else { "Unlocking" };
                match (self.done * 100).checked_div(self.total) {
                    Some(pct) if self.done > 0 => format!("{} \"{}\"... {}%", what, self.source.name, pct.min(99)),
                    _ => format!("{} \"{}\"...", what, self.source.name),
                }
            }
        }
    }
}

/// Why a locked file didn't open, in words.
pub fn says(why: Why) -> &'static str {
    match why {
        Why::NotLocked => "This isn't a file locked by Theos (it only has a locked file's name).",
        Why::Newer => "This was locked by a newer Theos, in a way this one doesn't know.",
        Why::WrongSecret => "That passphrase doesn't open it.",
        Why::Damaged => "This locked file has been changed or cut short since it was locked, and can't be opened. Nothing was written.",
        Why::NoMemory => "There isn't the memory on this computer to try a passphrase on this file (it was locked on a bigger one, with a harder setting).",
    }
}

/// Boot option "selftest=lock": a file of a few megabytes locked and unlocked in Theos
/// storage at each of the three settings, timed; a wrong passphrase refused; a changed
/// byte found, with nothing written. True if all of it went as it should.
pub fn self_test(storage: &mut Storage, usb: &mut Usb) -> bool {
    const FOLDER: &str = "Lock test";
    const NAME: &str = "Lock test.bin";
    let run = |job: &mut LockJob, storage: &mut Storage, usb: &mut Usb| -> (u64, u64) {
        // (How long the first step took: the passphrase's work; and all of it.)
        let t = crate::cpu::now_us();
        job.step(storage, usb);
        let first = crate::cpu::now_us() - t;
        while !job.finished() {
            job.step(storage, usb);
        }
        (first / 1000, (crate::cpu::now_us() - t) / 1000)
    };
    let r: Result<(), String> = (|| {
        let io = |e: FsError| String::from(e.message());
        let root = storage.root(usb).map_err(io)?;
        if let Some(old) = storage.list(usb, &root).map_err(io)?.into_iter().find(|e| e.name == FOLDER) {
            storage.delete_forever(usb, &old).map_err(io)?;
        }
        let dir = storage.mkdir_in(usb, &root, FOLDER).map_err(io)?;
        let mut plain = alloc::vec![0u8; 3 * 1024 * 1024 + 123];
        let mut x = 0x9E37_79B9u32;
        for b in plain.iter_mut() {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            *b = (x >> 11) as u8;
        }
        let find = |storage: &mut Storage, usb: &mut Usb, name: &str| storage.list(usb, &dir).ok().and_then(|all| all.into_iter().find(|e| e.name == name));
        // What Photos would remember of the file and of another: a thumbs file of the
        // test's own, as apps/media/src/thumbstore.rs lays one out.
        const THUMBS: &str = "PhotoThumbs-locktest.bin";
        let remembered = |key: &str| {
            let mut e = Vec::new();
            e.extend_from_slice(&(key.len() as u16).to_le_bytes());
            e.extend_from_slice(key.as_bytes());
            e.extend_from_slice(&[7u8; 32]);
            e.extend_from_slice(&4u16.to_le_bytes());
            e.extend_from_slice(b"text");
            e.extend_from_slice(&5u32.to_le_bytes());
            e.extend_from_slice(b"JPEG!");
            e
        };
        for (setting, cost) in [("quick", lock::QUICK), ("standard", lock::STANDARD), ("strong", lock::STRONG)] {
            let file = storage.create_in(usb, &dir, NAME, &plain).map_err(io)?;
            let mut thumbs = Vec::from(&b"THEOSTH1"[..]);
            let other = remembered("Photos/Another.jpg|10|20");
            thumbs.extend_from_slice(&remembered(&format!("{}/{}|{}|{}", FOLDER, NAME, file.size, file.mtime)));
            thumbs.extend_from_slice(&other);
            let mut want = Vec::from(&b"THEOSTH1"[..]);
            want.extend_from_slice(&other);
            if setting == "quick" {
                storage.write_root_file(usb, THUMBS, &thumbs).map_err(io)?;
            }
            let mut job = LockJob::lock(Plain::File(file.clone()), file, dir.clone(), String::from(FOLDER), String::from("correct horse battery staple"), cost);
            let (key_ms, lock_ms) = run(&mut job, storage, usb);
            let Outcome::Made(locked_name) = job.outcome.clone() else {
                // (No memory for the strongest setting on a small computer isn't a fault.)
                if cost.memory == lock::STRONG.memory && matches!(&job.outcome, Outcome::Failed(w) if w.contains("memory")) {
                    kprintln!("lock selftest: {}: not tried (not enough memory on this computer)", setting);
                    if let Some(f) = find(storage, usb, NAME) {
                        storage.delete_forever(usb, &f).map_err(io)?;
                    }
                    continue;
                }
                return Err(alloc::format!("{}: locking: {:?}", setting, job.outcome));
            };
            if find(storage, usb, NAME).is_some() {
                return Err(alloc::format!("{}: the original is still there after locking", setting));
            }
            if setting == "quick" {
                // The small picture kept of it is gone, the other's is still there; and an
                // app that still has both in memory can't write the first back.
                if storage.read_root_file(usb, THUMBS).as_deref() != Some(&want[..]) {
                    return Err(String::from("the small picture Photos kept of the locked file is still there (or the other one isn't)"));
                }
                storage.write_root_file(usb, THUMBS, &thumbs).map_err(io)?;
                if storage.read_root_file(usb, THUMBS).as_deref() != Some(&want[..]) {
                    return Err(String::from("the small picture of the locked file could be written back"));
                }
                storage.remove_root_file(usb, THUMBS).map_err(io)?;
            }
            let locked = find(storage, usb, &locked_name).ok_or("the locked file isn't there")?;
            let whole = storage.read_file(usb, &locked).map_err(io)?;
            if whole.windows(16).any(|w| w == &plain[..16]) || !lock::is_locked(&whole) {
                return Err(alloc::format!("{}: the locked file isn't locked", setting));
            }
            // A wrong passphrase.
            let mut job = LockJob::unlock(locked.clone(), dir.clone(), String::from(FOLDER), String::from("correct horse battery stable"));
            run(&mut job, storage, usb);
            if job.outcome != Outcome::WrongPassphrase || find(storage, usb, NAME).is_some() {
                return Err(alloc::format!("{}: a wrong passphrase: {:?}", setting, job.outcome));
            }
            // A changed byte, in the middle (only tried once: it costs a passphrase's work).
            if setting == "quick" {
                // (Storage is written over a whole cluster at a time.)
                let cluster = storage.cluster_bytes().max(512);
                let at = locked.size / 2 / cluster * cluster;
                let was = storage.read_part(usb, &locked, at, cluster as usize).map_err(io)?;
                let mut changed = was.clone();
                changed[was.len() / 3] ^= 0x10;
                storage.overwrite_part(usb, &locked, at, &changed).map_err(io)?;
                let mut job = LockJob::unlock(locked.clone(), dir.clone(), String::from(FOLDER), String::from("correct horse battery staple"));
                run(&mut job, storage, usb);
                if !matches!(&job.outcome, Outcome::Failed(_)) || find(storage, usb, NAME).is_some() {
                    return Err(alloc::format!("a changed byte: {:?}, and the file written: {}", job.outcome, find(storage, usb, NAME).is_some()));
                }
                storage.overwrite_part(usb, &locked, at, &was).map_err(io)?;
            }
            // The right one.
            let mut job = LockJob::unlock(locked, dir.clone(), String::from(FOLDER), String::from("correct horse battery staple"));
            let (_, unlock_ms) = run(&mut job, storage, usb);
            if job.outcome != Outcome::Made(String::from(NAME)) {
                return Err(alloc::format!("{}: unlocking: {:?}", setting, job.outcome));
            }
            let back = find(storage, usb, NAME).ok_or("the unlocked file isn't there")?;
            if storage.read_file(usb, &back).map_err(io)? != plain {
                return Err(alloc::format!("{}: what came back isn't what was locked", setting));
            }
            if find(storage, usb, &locked_name).is_some() {
                return Err(alloc::format!("{}: the locked file is still there after unlocking", setting));
            }
            kprintln!("lock selftest: {}: {} KiB locked and checked in {} ms (the passphrase's work {} ms), unlocked in {} ms", setting, plain.len() / 1024, lock_ms, key_ms, unlock_ms);
            storage.delete_forever(usb, &back).map_err(io)?;
        }
        // An empty file, and a name of its own kept through a rename.
        let empty = storage.create_in(usb, &dir, "Nothing.txt", &[]).map_err(io)?;
        let mut job = LockJob::lock(Plain::File(empty.clone()), empty, dir.clone(), String::from(FOLDER), String::from("pass"), lock::QUICK);
        run(&mut job, storage, usb);
        let locked = find(storage, usb, "Nothing.txt.locked").ok_or("an empty file wasn't locked")?;
        let renamed = storage.rename(usb, &locked, &dir, "x.locked").map_err(io)?;
        let mut job = LockJob::unlock(renamed, dir.clone(), String::from(FOLDER), String::from("pass"));
        run(&mut job, storage, usb);
        if job.outcome != Outcome::Made(String::from("Nothing.txt")) || find(storage, usb, "Nothing.txt").map(|e| e.size) != Some(0) {
            return Err(alloc::format!("an empty file, renamed while locked: {:?}", job.outcome));
        }
        // How quick, in memory: 32 MiB in the steps the job takes them in, each step's
        // pieces shared among the cores.
        {
            let key = [7u8; 32];
            let (header, mut sealer) = lock::begin(&[(Secret::Key(&key), "key")], &How::default(), &About::file("speed", 0), &mut |b| {
                let _ = crate::random::fill(b);
            }, &mut room).ok_or("the speed trial couldn't begin")?;
            let opener = lock::open(&header, &Secret::Key(&key), &mut room).map_err(|w| alloc::format!("the speed trial: {:?}", w))?;
            let step = alloc::vec![0x5Au8; STEP];
            let pieces_a_step = (STEP / sealer.chunk()) as u32;
            let t = crate::cpu::now_us();
            let mut sealed = Vec::new();
            for _ in 0..16 {
                sealed = sealer.pieces(&step, false).ok_or("the speed trial: no memory")?;
            }
            let lock_us = (crate::cpu::now_us() - t).max(1);
            let t = crate::cpu::now_us();
            for _ in 0..16 {
                if opener.pieces_from(15 * pieces_a_step, &sealed, false).as_deref() != Ok(&step[..]) {
                    return Err(String::from("the speed trial: what was locked didn't open the same"));
                }
            }
            let unlock_us = (crate::cpu::now_us() - t).max(1);
            let bytes = 16 * STEP as u64;
            kprintln!("lock selftest: in memory, on {} core(s): {} MB/s locking, {} MB/s unlocking", crate::math::par::threads(), bytes * 1_000_000 / lock_us >> 20, bytes * 1_000_000 / unlock_us >> 20);
        }
        // Tidied away: the folder, and the locked files the unlocking put in the bin.
        storage.delete_forever(usb, &dir).map_err(io)?;
        for (e, from) in storage.bin_items(usb) {
            if from == FOLDER && is_locked_name(&e.name) {
                storage.delete_forever(usb, &e).map_err(io)?;
            }
        }
        Ok(())
    })();
    match &r {
        Ok(()) => kprintln!("lock selftest: ok (locked, the small picture Photos kept forgotten, a wrong passphrase refused, a changed byte found, unlocked the same; an empty file; a name kept through a rename)"),
        Err(why) => kprintln!("lock selftest: FAILED: {}", why),
    }
    r.is_ok()
}
