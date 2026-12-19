//! The vault (`vault.rs`) in Theos storage: its own folder there ("Vault", which Files
//! keeps out of sight), the files put in and taken out by their paths from the top of
//! Theos storage, the vault that's open, and its jobs as Files runs them a step a tick.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::fs::{DirEntry, FsError, Pending};
use crate::library::Storage;
use crate::usb::Usb;
use crate::vault::{self, Hands, Job, Source, Task, Vault, Why};

/// The vault that's open: opened when Files first shows it (a locked one with its
/// passphrase), kept open until Theos sleeps (a locked one) or stops.
pub static OPEN: crate::sync::Mutex<Option<Vault>> = crate::sync::Mutex::new(None);

/// How the vault is, for Files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Open (or there's none yet: it's made when something's put in).
    Open,
    /// Locked, and its passphrase not typed since Theos started or last slept.
    Closed,
}

/// The vault as it is now (opened, if it isn't locked). Err: it can't be read, in words.
pub fn state(storage: &mut Storage, usb: &mut Usb) -> Result<State, String> {
    if OPEN.lock().is_some() {
        return Ok(State::Open);
    }
    let mut memo = Memo::default();
    let mut hands = StorageHands { storage, usb, memo: &mut memo };
    match Vault::open(&mut hands, None) {
        Ok(v) => {
            *OPEN.lock() = Some(v);
            Ok(State::Open)
        }
        Err(Why::Locked) => Ok(State::Closed),
        Err(why) => Err(said(why)),
    }
}

/// A locked vault opened with its passphrase.
pub fn open(storage: &mut Storage, usb: &mut Usb, words: &str) -> Result<(), Why> {
    let mut memo = Memo::default();
    let mut hands = StorageHands { storage, usb, memo: &mut memo };
    let v = Vault::open(&mut hands, Some(words))?;
    kprintln!("vault: opened ({})", vault::sizes_said(&v));
    *OPEN.lock() = Some(v);
    Ok(())
}

/// A locked vault closed (its key forgotten): its passphrase is asked for again.
pub fn close_locked() {
    let mut open = OPEN.lock();
    if open.as_ref().is_some_and(|v| v.locked()) {
        *open = None;
        kprintln!("vault: closed");
    }
}

/// Why it can't be opened, in words.
pub fn said(why: Why) -> String {
    match why {
        Why::Locked => String::from("The vault is locked."),
        Why::WrongPassphrase => String::from("That passphrase doesn't open the vault."),
        Why::Damaged(what) => format!("The vault can't be read: {}.", what),
        Why::NoMemory => String::from("There isn't enough memory to open the vault."),
    }
}

/// Is the vault open and locked?
pub fn locked() -> bool {
    OPEN.lock().as_ref().is_some_and(|v| v.locked())
}

/// What's in a folder of the open vault, as Files lists things (none if it isn't open).
pub fn entries(folder: &str) -> Vec<DirEntry> {
    let open = OPEN.lock();
    let Some(v) = open.as_ref() else { return Vec::new() };
    v.list(folder).into_iter().map(|s| DirEntry { name: s.name, is_dir: s.is_dir, size: s.size, first_cluster: 0, contiguous: false, loc: Vec::new(), mtime: s.time }).collect()
}

/// "12 files, 3.4 MB kept in 1.2 MB (64% less)", or None if it isn't open.
pub fn sizes() -> Option<String> {
    OPEN.lock().as_ref().map(vault::sizes_said)
}

/// What Theos remembers between a job's steps: the vault's folder, folders and files
/// found, by their paths (in small letters), and the file being written out.
pub struct Memo {
    folder: &'static str,
    dirs: BTreeMap<String, DirEntry>,
    files: BTreeMap<String, DirEntry>,
    out: Option<Out>,
}

impl Default for Memo {
    fn default() -> Memo {
        Memo { folder: vault::FOLDER, dirs: BTreeMap::new(), files: BTreeMap::new(), out: None }
    }
}

/// A file being written a part at a time. Parts must begin at a cluster's edge and be
/// whole clusters (all but the last): what's ready is kept here until there's a cluster's
/// worth (as `lockjob.rs` does).
struct Out {
    pending: Pending,
    at: u64,
    kept: Vec<u8>,
    cluster: usize,
    path: String,
}

/// The vault's hands in Theos storage.
pub struct StorageHands<'a> {
    pub storage: &'a mut Storage,
    pub usb: &'a mut Usb,
    pub memo: &'a mut Memo,
}

fn key(path: &str) -> String {
    path.to_lowercase()
}

fn err(e: FsError) -> String {
    String::from(e.message())
}

impl StorageHands<'_> {
    /// One of the vault's own files, by its path from the top.
    fn in_vault(&self, name: &str) -> String {
        format!("{}/{}", self.memo.folder, name)
    }

    /// A folder by its path ("" for the top), made (with those it's in) if `make`.
    fn dir(&mut self, path: &str, make: bool) -> Result<DirEntry, String> {
        if let Some(d) = self.memo.dirs.get(&key(path)) {
            return Ok(d.clone());
        }
        let d = if path.is_empty() {
            self.storage.root(self.usb).map_err(err)?
        } else {
            let (parent, name) = vault::split(path);
            let p = self.dir(parent, make)?;
            let found = self.storage.list(self.usb, &p).map_err(err)?.into_iter().find(|e| e.is_dir && e.name.eq_ignore_ascii_case(name));
            match found {
                Some(e) => e,
                None if make => self.storage.mkdir_in(self.usb, &p, name).map_err(err)?,
                None => return Err(format!("\"{}\" isn't there", path)),
            }
        };
        self.memo.dirs.insert(key(path), d.clone());
        Ok(d)
    }

    /// A file by its path (None: there's none). A folder's files are all remembered the
    /// first time one of them is looked for.
    fn file(&mut self, path: &str) -> Result<Option<DirEntry>, String> {
        if let Some(e) = self.memo.files.get(&key(path)) {
            return Ok(Some(e.clone()));
        }
        let (parent, name) = vault::split(path);
        let Ok(p) = self.dir(parent, false) else { return Ok(None) };
        let all = self.storage.list(self.usb, &p).map_err(err)?;
        let found = all.iter().find(|e| !e.is_dir && e.name.eq_ignore_ascii_case(name)).cloned();
        for e in all.into_iter().filter(|e| !e.is_dir) {
            let k = key(&if parent.is_empty() { e.name.clone() } else { format!("{}/{}", parent, e.name) });
            self.memo.files.insert(k, e);
        }
        Ok(found)
    }

    /// A file or folder gone for good, and forgotten.
    fn delete(&mut self, path: &str, e: &DirEntry) -> Result<(), String> {
        self.storage.delete_tree(self.usb, e).map_err(err)?;
        let k = key(path);
        let under = format!("{}/", k);
        self.memo.files.retain(|p, _| *p != k && !p.starts_with(&under));
        self.memo.dirs.retain(|p, _| *p != k && !p.starts_with(&under));
        Ok(())
    }
}

impl Hands for StorageHands<'_> {
    fn shelf(&mut self, name: &str) -> Result<Option<Vec<u8>>, String> {
        // (If Theos stopped between taking the old away and naming the new, the new.)
        for n in [String::from(name), format!("{}.new", name)] {
            if let Some(e) = self.file(&self.in_vault(&n))? {
                return self.storage.read_file(self.usb, &e).map(Some).map_err(err);
            }
        }
        Ok(None)
    }

    fn shelf_part(&mut self, name: &str, at: u64, len: usize) -> Result<Vec<u8>, String> {
        let e = self.file(&self.in_vault(name))?.ok_or_else(|| format!("the vault's \"{}\" is missing", name))?;
        self.storage.read_part(self.usb, &e, at, len).map_err(err)
    }

    fn shelve(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        let dir = self.dir(self.memo.folder, true)?;
        let new = format!("{}.new", name);
        if let Some(e) = self.file(&self.in_vault(&new))? {
            self.delete(&self.in_vault(&new), &e)?;
        }
        let made = self.storage.create_in(self.usb, &dir, &new, data).map_err(err)?;
        if let Some(old) = self.file(&self.in_vault(name))? {
            self.delete(&self.in_vault(name), &old)?;
        }
        let named = self.storage.rename(self.usb, &made, &dir, name).map_err(err)?;
        self.memo.files.insert(key(&self.in_vault(name)), named);
        Ok(())
    }

    fn unshelve(&mut self, name: &str) -> Result<(), String> {
        match self.file(&self.in_vault(name))? {
            Some(e) => self.delete(&self.in_vault(name), &e),
            None => Ok(()),
        }
    }

    fn shelf_names(&mut self) -> Result<Vec<String>, String> {
        let dir = self.dir(self.memo.folder, true)?;
        Ok(self.storage.list(self.usb, &dir).map_err(err)?.into_iter().filter(|e| !e.is_dir).map(|e| e.name).collect())
    }

    fn part(&mut self, path: &str, at: u64, len: usize) -> Result<Vec<u8>, String> {
        let e = self.file(path)?.ok_or_else(|| format!("\"{}\" isn't there any more", path))?;
        self.storage.read_part(self.usb, &e, at, len).map_err(err)
    }

    fn begin(&mut self, path: &str, len: u64, _time: u32) -> Result<String, String> {
        let (parent, name) = vault::split(path);
        let dir = self.dir(parent, true)?;
        let existing = self.storage.list(self.usb, &dir).map_err(err)?;
        let taken = |n: &str| existing.iter().any(|e| e.name.eq_ignore_ascii_case(n));
        let (stem, ext) = match name.rfind('.') {
            Some(k) if k > 0 => (&name[..k], &name[k..]),
            _ => (name, ""),
        };
        let chosen = core::iter::once(String::from(name)).chain((2..).map(|k| format!("{} ({}){}", stem, k, ext))).find(|n| !taken(n)).unwrap();
        let pending = self.storage.begin_file(self.usb, &dir, &chosen, len).map_err(err)?;
        let path = if parent.is_empty() { chosen } else { format!("{}/{}", parent, chosen) };
        let cluster = self.storage.cluster_bytes().max(512) as usize;
        self.memo.out = Some(Out { pending, at: 0, kept: Vec::new(), cluster, path: path.clone() });
        Ok(path)
    }

    fn push(&mut self, data: &[u8]) -> Result<(), String> {
        let o = self.memo.out.as_mut().ok_or_else(|| String::from("Theos went wrong here"))?;
        o.kept.try_reserve(data.len()).map_err(|_| String::from("there isn't enough memory"))?;
        o.kept.extend_from_slice(data);
        let whole = o.kept.len() / o.cluster * o.cluster;
        if whole > 0 {
            self.storage.write_part(self.usb, &o.pending, o.at, &o.kept[..whole]).map_err(err)?;
            o.at += whole as u64;
            o.kept.drain(..whole);
        }
        Ok(())
    }

    fn end(&mut self) -> Result<(), String> {
        let o = self.memo.out.take().ok_or_else(|| String::from("Theos went wrong here"))?;
        let last = if o.kept.is_empty() { Ok(()) } else { self.storage.write_part(self.usb, &o.pending, o.at, &o.kept) };
        match last {
            Ok(()) => {
                let e = self.storage.finish_file(self.usb, o.pending).map_err(err)?;
                self.memo.files.insert(key(&o.path), e);
                Ok(())
            }
            Err(e) => {
                let _ = self.storage.abort_file(self.usb, o.pending);
                Err(err(e))
            }
        }
    }

    fn abandon(&mut self) {
        if let Some(o) = self.memo.out.take() {
            let _ = self.storage.abort_file(self.usb, o.pending);
        }
    }

    fn folder(&mut self, path: &str) -> Result<(), String> {
        self.dir(path, true).map(|_| ())
    }

    fn remove(&mut self, path: &str) -> Result<(), String> {
        if let Some(e) = self.file(path)? {
            return self.delete(path, &e);
        }
        let d = self.dir(path, false)?;
        self.delete(path, &d)
    }

    fn random(&mut self, out: &mut [u8]) {
        // (Files doesn't lock the vault, or put anything in a locked one, on a computer
        // with no way to make these: see `can_seal`.)
        if !crate::random::fill(out) {
            kprintln!("vault: no random numbers");
        }
    }

    fn room(&mut self, bytes: usize) -> bool {
        let (size, used) = crate::memory::heap_use();
        size.saturating_sub(used) / 2 > bytes
    }
}

/// Can this computer make numbers nobody can guess (which locking, and putting things in a
/// locked vault, need)?
pub fn can_seal() -> bool {
    crate::random::fill(&mut [0u8; 8])
}

/// A job on the vault as Files runs it.
pub struct VaultWork {
    pub job: Job,
    memo: Memo,
    /// What Photos and Videos remember of the files being put in: forgotten once they're in.
    pictures: Vec<String>,
}

impl VaultWork {
    fn new(task: Task) -> VaultWork {
        VaultWork { job: Job::new(task), memo: Memo::default(), pictures: Vec::new() }
    }

    /// `item` (a file or folder of Theos storage, in the folder at `from`, whose own entry
    /// is `parent`) put in the vault, and taken from where it was.
    pub fn put(storage: &mut Storage, usb: &mut Usb, item: &DirEntry, parent: &DirEntry, from: &str) -> Result<VaultWork, String> {
        let top = if from.is_empty() { item.name.clone() } else { format!("{}/{}", from, item.name) };
        let (mut files, mut folders) = (Vec::new(), Vec::new());
        let mut todo = Vec::from([(item.clone(), top.clone())]);
        while let Some((e, path)) = todo.pop() {
            if e.is_dir {
                folders.push(path.clone());
                for child in storage.list(usb, &e).map_err(err)? {
                    let p = format!("{}/{}", path, child.name);
                    todo.push((child, p));
                }
            } else {
                files.push(Source { path, size: e.size, time: e.mtime });
            }
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        let need: u64 = files.iter().map(|f| f.size).sum();
        // (While it's put in and checked, it's in Theos storage twice at most.)
        if need + (16 << 20) > storage.free_bytes() {
            return Err(format!("There isn't room to put it in the vault: it's {}, and while it's put in it's kept twice until it's checked ({} free).", crate::disk::human(need), crate::disk::human(storage.free_bytes())));
        }
        kprintln!("vault: putting in \"{}\": {} files, {} folders, {}", top, files.len(), folders.len(), crate::disk::human(need));
        let mut work = VaultWork::new(Task::Put { files, folders, tops: Vec::from([top]) });
        work.pictures = crate::lockjob::picture_keys(storage, usb, item, &parent.name);
        Ok(work)
    }

    /// The things at `paths` in the vault taken out, back where they were.
    pub fn take_out(paths: Vec<String>) -> VaultWork {
        VaultWork::new(Task::TakeOut { paths })
    }

    pub fn delete(paths: Vec<String>) -> VaultWork {
        VaultWork::new(Task::Delete { paths })
    }

    pub fn lock(words: String, cost: crate::math::argon2::Cost) -> VaultWork {
        VaultWork::new(Task::Lock { words, cost })
    }

    pub fn unlock() -> VaultWork {
        VaultWork::new(Task::Unlock)
    }

    /// A step of the work, on the vault that's open.
    pub fn step(&mut self, storage: &mut Storage, usb: &mut Usb) {
        let mut open = OPEN.lock();
        match open.as_mut() {
            Some(v) => self.step_on(v, storage, usb),
            None => self.job.outcome = Some(Err(String::from("The vault was closed"))),
        }
    }

    fn step_on(&mut self, v: &mut Vault, storage: &mut Storage, usb: &mut Usb) {
        let mut hands = StorageHands { storage, usb, memo: &mut self.memo };
        self.job.step(v, &mut hands);
        let Some(outcome) = &self.job.outcome else { return };
        match outcome {
            Ok(msg) => kprintln!("vault: {} ({})", msg, vault::sizes_said(v)),
            Err(why) => kprintln!("vault: didn't go through: {}", why),
        }
        if matches!(self.job.task, Task::Put { .. }) && matches!(self.job.outcome, Some(Ok(_))) {
            crate::lockjob::forget_pictures(storage, usb, core::mem::take(&mut self.pictures));
        }
    }

    pub fn finished(&self) -> bool {
        self.job.finished()
    }

    /// While it's working: "Putting in the vault... 40%"; when it's done: what's said.
    pub fn summary(&self) -> String {
        match &self.job.outcome {
            Some(Ok(msg)) => msg.clone(),
            Some(Err(why)) => why.clone(),
            None => {
                let doing = match self.job.task {
                    Task::Put { .. } => "Putting in the vault",
                    Task::TakeOut { .. } => "Taking out of the vault",
                    Task::Delete { .. } | Task::Tidy => "Tidying the vault",
                    Task::Lock { .. } => "Locking the vault",
                    Task::Unlock => "Taking the vault's lock off",
                };
                format!("{}... {}%", doing, (self.job.fraction() * 100.0) as u32)
            }
        }
    }

    /// Why it didn't go through, if it didn't.
    pub fn failed(&self) -> Option<&str> {
        match &self.job.outcome {
            Some(Err(why)) => Some(why),
            _ => None,
        }
    }
}

/// Theos's own check of the vault on its storage (`selftest=vault`), in a vault folder of
/// its own (so a real vault is never touched): a folder of files made, put in (one of them
/// twice over), locked, opened with its passphrase (and not with another), taken out and
/// held against what went in, and everything it made taken away again.
pub fn self_test(storage: &mut Storage, usb: &mut Usb) -> bool {
    const SHELF: &str = "Vault self-test";
    const NAME: &str = "Put in the vault";
    let ms = |t: u64| (crate::cpu::now_us() - t) / 1000;
    let r: Result<(), String> = (|| {
        let root = storage.root(usb).map_err(err)?;
        for old in storage.list(usb, &root).map_err(err)?.into_iter().filter(|e| e.name == NAME || e.name == SHELF) {
            storage.delete_tree(usb, &old).map_err(err)?;
        }
        let dir = storage.mkdir_in(usb, &root, NAME).map_err(err)?;
        let mut text = Vec::new();
        let mut x: u32 = 12345;
        while text.len() < 600_000 {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            text.extend_from_slice([&b"kept once "[..], b"packed smaller ", b"in the vault\n", b"Theos "][(x >> 16) as usize % 4]);
        }
        let noise: Vec<u8> = (0..3_000_000u32).map(|k| (k.wrapping_mul(2_654_435_761) >> 13) as u8 ^ (k >> 7) as u8).collect();
        storage.create_in(usb, &dir, "letter.txt", &text).map_err(err)?;
        storage.create_in(usb, &dir, "copy of letter.txt", &text).map_err(err)?;
        storage.create_in(usb, &dir, "noise.bin", &noise).map_err(err)?;
        storage.mkdir_in(usb, &dir, "Nothing in here").map_err(err)?;
        let hands_memo = || Memo { folder: SHELF, ..Memo::default() };
        let run = |work: &mut VaultWork, v: &mut Vault, storage: &mut Storage, usb: &mut Usb| -> Result<String, String> {
            work.memo.folder = SHELF;
            let mut steps = 0;
            while !work.finished() {
                work.step_on(v, storage, usb);
                steps += 1;
                if steps > 100_000 {
                    return Err(String::from("a job that never ended"));
                }
            }
            work.job.outcome.clone().unwrap()
        };
        let open = |storage: &mut Storage, usb: &mut Usb, words: Option<&str>| {
            let mut memo = hands_memo();
            Vault::open(&mut StorageHands { storage, usb, memo: &mut memo }, words)
        };
        let mut v = open(storage, usb, None).map_err(said)?;
        let t = crate::cpu::now_us();
        let mut w = VaultWork::put(storage, usb, &dir, &root, "")?;
        let msg = run(&mut w, &mut v, storage, usb)?;
        kprintln!("vault test: {} in {} ms; {}", msg, ms(t), vault::sizes_said(&v));
        if storage.list(usb, &root).map_err(err)?.iter().any(|e| e.name == NAME) {
            return Err(String::from("what was put in is still where it was"));
        }
        let (_, raw, disk) = v.sizes();
        if disk * 10 > raw * 7 {
            return Err(format!("{} kept in {}: not kept once, or not packed", raw, disk));
        }
        let t = crate::cpu::now_us();
        let msg = run(&mut VaultWork::lock(String::from("a test passphrase"), crate::lock::QUICK), &mut v, storage, usb)?;
        kprintln!("vault test: {} in {} ms", msg, ms(t));
        drop(v);
        if open(storage, usb, None).err() != Some(Why::Locked) {
            return Err(String::from("locked, it opened without its passphrase"));
        }
        if open(storage, usb, Some("another passphrase")).err() != Some(Why::WrongPassphrase) {
            return Err(String::from("a wrong passphrase didn't say so"));
        }
        let t = crate::cpu::now_us();
        let mut v = open(storage, usb, Some("a test passphrase")).map_err(said)?;
        kprintln!("vault test: opened with its passphrase in {} ms", ms(t));
        let t = crate::cpu::now_us();
        let msg = run(&mut VaultWork::take_out(Vec::from([String::from(NAME)])), &mut v, storage, usb)?;
        kprintln!("vault test: {} in {} ms", msg, ms(t));
        let back = storage.list(usb, &root).map_err(err)?.into_iter().find(|e| e.name == NAME).ok_or_else(|| String::from("nothing came back"))?;
        let inside = storage.list(usb, &back).map_err(err)?;
        for (n, want) in [("letter.txt", &text), ("copy of letter.txt", &text), ("noise.bin", &noise)] {
            let e = inside.iter().find(|e| e.name == n).ok_or_else(|| format!("\"{}\" didn't come back", n))?;
            if storage.read_file(usb, e).map_err(err)? != *want {
                return Err(format!("\"{}\" came back changed", n));
            }
        }
        if !inside.iter().any(|e| e.is_dir && e.name == "Nothing in here") {
            return Err(String::from("the empty folder didn't come back"));
        }
        run(&mut VaultWork::unlock(), &mut v, storage, usb)?;
        if v.locked() || !v.items.is_empty() {
            return Err(String::from("the lock didn't come off, or something was left in"));
        }
        for old in storage.list(usb, &root).map_err(err)?.into_iter().filter(|e| e.name == NAME || e.name == SHELF) {
            storage.delete_tree(usb, &old).map_err(err)?;
        }
        Ok(())
    })();
    match r {
        Ok(()) => {
            kprintln!("vault test: PASSED");
            true
        }
        Err(why) => {
            kprintln!("vault test: FAILED: {}", why);
            false
        }
    }
}
