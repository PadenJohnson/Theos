//! The vault (Files' "Vault"): files kept in Theos storage with every stretch that's the same
//! as one already kept kept only once (deduplicated), packed smaller where they pack
//! (compressed), and, if its owner asks, locked with a passphrase.
//!
//! A file put in is cut into pieces where its content says (a rolling hash over the bytes,
//! FastCDC's way: at least 16 KiB, 64 KiB on average, at most 256 KiB), so the same stretch
//! in two files, or a file put in twice, or a long file with a few bytes added at the front,
//! comes to the same pieces. Each piece is known by its BLAKE2b hash and kept once. A piece
//! that packs (deflate, Theos's own) is kept packed; one that doesn't, as it is (a file whose
//! first piece doesn't pack, a photo or a film, isn't tried again).
//!
//! On the disk, in Theos storage's "Vault" folder:
//!
//! ```text
//! Catalog        "THEOSVAULT" version (1) flags (bit 0: locked), then the rest, sealed if
//!                locked (a 24-byte nonce, the rest locked, a 16-byte tag; the first twelve
//!                bytes are what the tag covers besides):
//!                  the next pack's number (4)
//!                  packs: how many (4), each its number (4) and size (8)
//!                  pieces: how many (4), each its id (32), pack (4), place in it (4),
//!                          size there (4), size as it was (4), packed or not (1)
//!                  files: how many (4), each its path (2 + that many), size (8), time
//!                         (4), hash of the whole (32), how many pieces (4) and each
//!                         piece's number in the list above (4 each)
//!                  folders: how many (4), each its path (2 + that many)
//! Key.locked     the vault's key (32 random bytes) as a locked file (`lock.rs`): opened with
//!                the passphrase. Only there while the vault is locked.
//! pack-000001    pieces one after another, each as it's kept: packed or not, and if the
//!                vault is locked, sealed (a 24-byte nonce, the piece, a 16-byte tag; the
//!                tag covers the piece's id too, so a piece can't be passed off as another)
//! ```
//!
//! Numbers are written low byte first. A locked vault's ids are hashes keyed with its key,
//! so they say nothing of what's in it, and its catalog (the names) is sealed too.
//!
//! Nothing is ever changed where it is: new pieces go into new packs, the catalog is
//! written whole in place of the old one (`Hands::shelve`), and packs that nothing is kept
//! in any more are taken away only once a catalog that doesn't need them is written. So the
//! vault is always the old one or the new one, whatever happens part way. What's put in is
//! read back out of the vault and held against what went in before it's taken from
//! where it was.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::lock::{self, About, How, Secret};
use crate::math::argon2::Cost;
use crate::math::blake2::{blake2b, Blake2b};
use crate::math::chacha::{xopen, xseal, KEY, TAG, XNONCE};

/// The vault's folder in Theos storage.
pub const FOLDER: &str = "Vault";
const CATALOG: &str = "Catalog";
const KEYFILE: &str = "Key.locked";
const MAGIC: &[u8; 10] = b"THEOSVAULT";
const VERSION: u8 = 1;
/// The most a pack holds; and how much is read from a file in one step.
pub const PACK_MOST: usize = 8 << 20;
const STEP: usize = 2 << 20;
/// Pieces: at least, on average, and at most.
const PIECE_LEAST: usize = 16 << 10;
const PIECE_AVERAGE: usize = 64 << 10;
const PIECE_MOST: usize = 256 << 10;
/// A piece is kept packed if that saves at least a thirty-second of it.
fn worth_packing(raw: usize, packed: usize) -> bool {
    packed + raw / 32 < raw
}
/// A pack is tidied (what's still kept in it moved to a new one) when less than this much of
/// it, in sixteenths, is kept in; and tidying is done when at least this much of the vault,
/// in sixteenths, is held by pieces nothing is kept in.
const KEEP_PACK: u64 = 10;
const TIDY_WHEN: u64 = 4;

// ---- where pieces are cut -------------------------------------------------------------------

/// 256 numbers, the same every time, for the rolling hash (SplitMix64 from a fixed start).
const fn gear() -> [u64; 256] {
    let mut t = [0u64; 256];
    let mut x: u64 = 0x5448_454F_5356_4C54;
    let mut i = 0;
    while i < 256 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        t[i] = z ^ (z >> 31);
        i += 1;
    }
    t
}
static GEAR: [u64; 256] = gear();

/// Where the first piece of `data` ends: where the rolling hash's top bits are all nought
/// (eighteen of them before the average, so a cut comes less easily, fourteen after, so it
/// comes more easily: FastCDC's "normalized" cutting), never before the least nor after
/// the most. `data` that's no longer than the least is one piece.
pub fn cut(data: &[u8]) -> usize {
    let n = data.len();
    if n <= PIECE_LEAST {
        return n;
    }
    let end = n.min(PIECE_MOST);
    let middle = PIECE_AVERAGE.min(end);
    const HARD: u64 = !0u64 << (64 - 18);
    const EASY: u64 = !0u64 << (64 - 14);
    let mut h: u64 = 0;
    let mut i = PIECE_LEAST;
    while i < middle {
        h = (h << 1).wrapping_add(GEAR[data[i] as usize]);
        if h & HARD == 0 {
            return i + 1;
        }
        i += 1;
    }
    while i < end {
        h = (h << 1).wrapping_add(GEAR[data[i] as usize]);
        if h & EASY == 0 {
            return i + 1;
        }
        i += 1;
    }
    end
}

/// Files of these kinds are packed already: not tried.
fn packed_already(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi" | "mp3" | "m4a" | "aac" | "ogg" | "opus" | "flac" | "zip" | "gz" | "xz" | "zst" | "bz2" | "7z" | "rar" | "epub" | "docx" | "xlsx" | "pptx" | "odt" | "ods" | "locked" | "zim"
    )
}

// ---- what's kept ----------------------------------------------------------------------------

/// A piece kept: its id, the pack it's in, where, how long it is there and was, and
/// whether it's kept packed.
#[derive(Clone, Debug)]
pub struct Piece {
    pub id: [u8; 32],
    pub pack: u32,
    pub at: u32,
    pub stored: u32,
    pub raw: u32,
    pub packed: bool,
}

/// A file kept: where it was ("Photos/Trip/Beach.jpg"), its size and time, the hash of the
/// whole of it, and its pieces in order (numbers in the vault's list of pieces).
#[derive(Clone, Debug)]
pub struct Item {
    pub path: String,
    pub size: u64,
    pub time: u32,
    pub hash: [u8; 32],
    pub pieces: Vec<u32>,
}

/// The vault as it's open: everything in its catalog, and its key while it's locked and
/// open.
pub struct Vault {
    pub items: Vec<Item>,
    /// Every folder put in (so each comes back, empty or not).
    pub folders: Vec<String>,
    pub pieces: Vec<Piece>,
    by_id: BTreeMap<[u8; 32], u32>,
    /// Each pack's size.
    pub packs: BTreeMap<u32, u64>,
    next_pack: u32,
    key: Option<[u8; KEY]>,
}

impl Drop for Vault {
    fn drop(&mut self) {
        if let Some(k) = self.key.as_mut() {
            k.iter_mut().for_each(|b| *b = 0);
        }
    }
}

/// Why a vault can't be opened.
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// It's locked: a passphrase opens it.
    Locked,
    /// That passphrase didn't.
    WrongPassphrase,
    /// It can't be read, or isn't as it should be: what's wrong, in words.
    Damaged(String),
    /// Not enough memory to open it.
    NoMemory,
}

/// What a vault job does its work with: the vault's own folder, and the files outside it
/// (in Theos storage, by their paths from its top: "Photos/Trip/Beach.jpg").
pub trait Hands {
    /// One of the vault's own files, whole (None: there's no such file).
    fn shelf(&mut self, name: &str) -> Result<Option<Vec<u8>>, String>;
    /// Part of one of them.
    fn shelf_part(&mut self, name: &str, at: u64, len: usize) -> Result<Vec<u8>, String>;
    /// One of them written whole, in place of what was under that name (if anything): the
    /// old or the new is there whatever happens.
    fn shelve(&mut self, name: &str, data: &[u8]) -> Result<(), String>;
    /// One of them taken away.
    fn unshelve(&mut self, name: &str) -> Result<(), String>;
    /// The names of the vault's own files.
    fn shelf_names(&mut self) -> Result<Vec<String>, String>;
    /// Part of a file outside the vault.
    fn part(&mut self, path: &str, at: u64, len: usize) -> Result<Vec<u8>, String>;
    /// A file written outside the vault a part at a time: begun (folders made as needed;
    /// what it's called, which is another name if that one's taken), parts, and done (or
    /// given up, leaving nothing).
    fn begin(&mut self, path: &str, len: u64, time: u32) -> Result<String, String>;
    fn push(&mut self, data: &[u8]) -> Result<(), String>;
    fn end(&mut self) -> Result<(), String>;
    fn abandon(&mut self);
    /// A folder made outside the vault (if it isn't there).
    fn folder(&mut self, path: &str) -> Result<(), String>;
    /// A file or folder outside the vault gone for good (what was put in, once it's been
    /// read back out of the vault and found the same).
    fn remove(&mut self, path: &str) -> Result<(), String>;
    /// Bytes nobody can guess.
    fn random(&mut self, out: &mut [u8]);
    /// Is there room in memory for this many bytes more?
    fn room(&mut self, bytes: usize) -> bool;
}

fn pack_name(n: u32) -> String {
    format!("pack-{:06}", n)
}

fn whole_hash(h: Blake2b) -> [u8; 32] {
    let (all, _) = h.finish();
    let mut out = [0u8; 32];
    out.copy_from_slice(&all[..32]);
    out
}

fn new_hash() -> Blake2b {
    Blake2b::new(32)
}

/// A path's parent folder ("" at the top) and its own name.
pub fn split(path: &str) -> (&str, &str) {
    match path.rfind('/') {
        Some(k) => (&path[..k], &path[k + 1..]),
        None => ("", path),
    }
}

/// Is `path` `top` itself, or inside it?
fn within(path: &str, top: &str) -> bool {
    path == top || (path.len() > top.len() && path.starts_with(top) && path.as_bytes()[top.len()] == b'/')
}

/// One thing in a folder of the vault: its name, whether it's a folder, its size (a
/// folder's: everything in it), and its time.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub time: u32,
}

impl Vault {
    fn empty() -> Vault {
        Vault { items: Vec::new(), folders: Vec::new(), pieces: Vec::new(), by_id: BTreeMap::new(), packs: BTreeMap::new(), next_pack: 1, key: None }
    }

    /// Is it locked (open now, with its key)?
    pub fn locked(&self) -> bool {
        self.key.is_some()
    }

    /// Is there a vault in this folder, and is it locked? (None: there's none yet.)
    pub fn look(hands: &mut dyn Hands) -> Result<Option<bool>, String> {
        let Some(head) = hands.shelf_part(CATALOG, 0, 12).ok().filter(|h| h.len() == 12) else {
            return Ok(hands.shelf(CATALOG)?.map(|_| false));
        };
        Ok(Some(head[11] & 1 != 0))
    }

    /// The vault opened (an empty one if there's none yet). A locked one needs `words`.
    pub fn open(hands: &mut dyn Hands, words: Option<&str>) -> Result<Vault, Why> {
        let Some(catalog) = hands.shelf(CATALOG).map_err(Why::Damaged)? else {
            return Ok(Vault::empty());
        };
        if catalog.len() < 12 || &catalog[..10] != MAGIC {
            return Err(Why::Damaged(String::from("its catalog isn't a vault's")));
        }
        if catalog[10] != VERSION {
            return Err(Why::Damaged(format!("its catalog is of version {}, which this Theos doesn't know", catalog[10])));
        }
        if catalog[11] & 1 == 0 {
            return Vault::decode(&catalog[12..], None);
        }
        let Some(words) = words else { return Err(Why::Locked) };
        let Some(keyfile) = hands.shelf(KEYFILE).map_err(Why::Damaged)? else {
            return Err(Why::Damaged(String::from("it's locked, and its key file is missing")));
        };
        let key = {
            let mut room = |n: usize| hands.room(n);
            match lock::unlock(&keyfile, &Secret::Passphrase(words), &mut room) {
                Ok((_, mut bytes)) if bytes.len() == KEY => {
                    let mut k = [0u8; KEY];
                    k.copy_from_slice(&bytes);
                    bytes.iter_mut().for_each(|b| *b = 0);
                    k
                }
                Ok(_) => return Err(Why::Damaged(String::from("its key file holds something other than a key"))),
                Err(lock::Why::WrongSecret) => return Err(Why::WrongPassphrase),
                Err(lock::Why::NoMemory) => return Err(Why::NoMemory),
                Err(_) => return Err(Why::Damaged(String::from("its key file is damaged"))),
            }
        };
        let body = Vault::unseal(&key, &catalog[..12], &catalog[12..]).ok_or_else(|| Why::Damaged(String::from("its catalog has been changed or damaged")))?;
        let mut v = Vault::decode(&body, Some(key))?;
        v.key = Some(key);
        Ok(v)
    }

    /// The catalog read again from the disk, with the key already in hand (after a job
    /// that didn't finish, so what's open is what's on the disk).
    pub fn reload(&mut self, hands: &mut dyn Hands) -> Result<(), Why> {
        let Some(catalog) = hands.shelf(CATALOG).map_err(Why::Damaged)? else {
            *self = Vault::empty();
            return Ok(());
        };
        if catalog.len() < 12 || &catalog[..10] != MAGIC {
            return Err(Why::Damaged(String::from("its catalog isn't a vault's")));
        }
        let fresh = match (catalog[11] & 1 != 0, self.key) {
            (false, _) => Vault::decode(&catalog[12..], None)?,
            (true, Some(key)) => {
                let body = Vault::unseal(&key, &catalog[..12], &catalog[12..]).ok_or_else(|| Why::Damaged(String::from("its catalog has been changed or damaged")))?;
                let mut v = Vault::decode(&body, Some(key))?;
                v.key = Some(key);
                v
            }
            (true, None) => return Err(Why::Locked),
        };
        *self = fresh;
        Ok(())
    }

    fn unseal(key: &[u8; KEY], head: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        if sealed.len() < XNONCE + TAG {
            return None;
        }
        let mut nonce = [0u8; XNONCE];
        nonce.copy_from_slice(&sealed[..XNONCE]);
        let mut body = sealed[XNONCE..sealed.len() - TAG].to_vec();
        let mut tag = [0u8; TAG];
        tag.copy_from_slice(&sealed[sealed.len() - TAG..]);
        xopen(key, &nonce, head, &mut body, &tag).then_some(body)
    }

    fn decode(b: &[u8], key: Option<[u8; KEY]>) -> Result<Vault, Why> {
        let bad = || Why::Damaged(String::from("its catalog is damaged"));
        let mut at = 0usize;
        let mut take = |n: usize| -> Result<&[u8], Why> {
            let s = b.get(at..at + n).ok_or_else(bad)?;
            at += n;
            Ok(s)
        };
        fn u32_of(s: &[u8]) -> u32 {
            u32::from_le_bytes([s[0], s[1], s[2], s[3]])
        }
        let mut v = Vault::empty();
        v.key = key;
        v.next_pack = u32_of(take(4)?);
        let packs = u32_of(take(4)?);
        for _ in 0..packs {
            let n = u32_of(take(4)?);
            let size = u64::from_le_bytes(take(8)?.try_into().map_err(|_| bad())?);
            v.packs.insert(n, size);
        }
        let pieces = u32_of(take(4)?) as usize;
        if pieces > b.len() / 49 + 1 {
            return Err(bad());
        }
        v.pieces.reserve(pieces);
        for k in 0..pieces {
            let mut id = [0u8; 32];
            id.copy_from_slice(take(32)?);
            let f = take(17)?;
            let p = Piece { id, pack: u32_of(&f[0..]), at: u32_of(&f[4..]), stored: u32_of(&f[8..]), raw: u32_of(&f[12..]), packed: f[16] != 0 };
            if !v.packs.contains_key(&p.pack) {
                return Err(bad());
            }
            v.by_id.insert(id, k as u32);
            v.pieces.push(p);
        }
        let items = u32_of(take(4)?) as usize;
        if items > b.len() / 50 + 1 {
            return Err(bad());
        }
        for _ in 0..items {
            let len = u16::from_le_bytes(take(2)?.try_into().map_err(|_| bad())?) as usize;
            let path = String::from(core::str::from_utf8(take(len)?).map_err(|_| bad())?);
            let size = u64::from_le_bytes(take(8)?.try_into().map_err(|_| bad())?);
            let time = u32_of(take(4)?);
            let mut hash = [0u8; 32];
            hash.copy_from_slice(take(32)?);
            let count = u32_of(take(4)?) as usize;
            if count > b.len() / 4 {
                return Err(bad());
            }
            let mut list = Vec::with_capacity(count);
            for _ in 0..count {
                let p = u32_of(take(4)?);
                if p as usize >= v.pieces.len() {
                    return Err(bad());
                }
                list.push(p);
            }
            v.items.push(Item { path, size, time, hash, pieces: list });
        }
        let folders = u32_of(take(4)?) as usize;
        for _ in 0..folders {
            let len = u16::from_le_bytes(take(2)?.try_into().map_err(|_| bad())?) as usize;
            v.folders.push(String::from(core::str::from_utf8(take(len)?).map_err(|_| bad())?));
        }
        Ok(v)
    }

    fn encode(&self) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&self.next_pack.to_le_bytes());
        b.extend_from_slice(&(self.packs.len() as u32).to_le_bytes());
        for (n, size) in &self.packs {
            b.extend_from_slice(&n.to_le_bytes());
            b.extend_from_slice(&size.to_le_bytes());
        }
        b.extend_from_slice(&(self.pieces.len() as u32).to_le_bytes());
        for p in &self.pieces {
            b.extend_from_slice(&p.id);
            for n in [p.pack, p.at, p.stored, p.raw] {
                b.extend_from_slice(&n.to_le_bytes());
            }
            b.push(p.packed as u8);
        }
        b.extend_from_slice(&(self.items.len() as u32).to_le_bytes());
        for i in &self.items {
            b.extend_from_slice(&(i.path.len() as u16).to_le_bytes());
            b.extend_from_slice(i.path.as_bytes());
            b.extend_from_slice(&i.size.to_le_bytes());
            b.extend_from_slice(&i.time.to_le_bytes());
            b.extend_from_slice(&i.hash);
            b.extend_from_slice(&(i.pieces.len() as u32).to_le_bytes());
            for p in &i.pieces {
                b.extend_from_slice(&p.to_le_bytes());
            }
        }
        b.extend_from_slice(&(self.folders.len() as u32).to_le_bytes());
        for f in &self.folders {
            b.extend_from_slice(&(f.len() as u16).to_le_bytes());
            b.extend_from_slice(f.as_bytes());
        }
        b
    }

    /// The catalog written (sealed if the vault is locked).
    fn save(&self, hands: &mut dyn Hands) -> Result<(), String> {
        let mut out = Vec::from(&MAGIC[..]);
        out.push(VERSION);
        out.push(self.key.is_some() as u8);
        let mut body = self.encode();
        match &self.key {
            Some(key) => {
                let mut nonce = [0u8; XNONCE];
                hands.random(&mut nonce);
                let head = out.clone();
                let tag = xseal(key, &nonce, &head, &mut body);
                out.extend_from_slice(&nonce);
                out.extend_from_slice(&body);
                out.extend_from_slice(&tag);
                body.iter_mut().for_each(|b| *b = 0);
            }
            None => out.extend_from_slice(&body),
        }
        hands.shelve(CATALOG, &out)
    }

    /// A piece's id: its hash, keyed with the vault's key if it's locked.
    fn id_of(&self, raw: &[u8]) -> [u8; 32] {
        id_with(self.key.as_ref(), raw)
    }

    /// A piece as it's kept, its seal (if the vault's locked) opened: packed or not.
    fn open_body(&self, p: &Piece, stored: &[u8]) -> Result<Vec<u8>, String> {
        let Some(key) = &self.key else { return Ok(stored.to_vec()) };
        if stored.len() < XNONCE + TAG {
            return Err(damaged());
        }
        let mut nonce = [0u8; XNONCE];
        nonce.copy_from_slice(&stored[..XNONCE]);
        let mut body = stored[XNONCE..stored.len() - TAG].to_vec();
        let mut tag = [0u8; TAG];
        tag.copy_from_slice(&stored[stored.len() - TAG..]);
        if !xopen(key, &nonce, &p.id, &mut body, &tag) {
            return Err(damaged());
        }
        Ok(body)
    }

    /// A piece's bytes as they were, from its body (unpacked if it's packed); held against
    /// its id where that's a plain hash (a locked vault's seal has already said it's whole).
    fn unpack_body(&self, p: &Piece, body: &[u8]) -> Result<Vec<u8>, String> {
        let raw = if p.packed { crate::flate::inflate(body, p.raw as usize).map_err(|_| damaged())? } else { body.to_vec() };
        if raw.len() != p.raw as usize || (self.key.is_none() && self.id_of(&raw) != p.id) {
            return Err(damaged());
        }
        Ok(raw)
    }

    /// A piece's bytes as they were, read from its pack.
    fn read_piece(&self, hands: &mut dyn Hands, n: u32) -> Result<Vec<u8>, String> {
        let p = self.pieces.get(n as usize).ok_or_else(|| String::from("the vault's catalog is damaged"))?;
        let stored = hands.shelf_part(&pack_name(p.pack), p.at as u64, p.stored as usize)?;
        if stored.len() != p.stored as usize {
            return Err(String::from("a pack in the vault is shorter than it should be"));
        }
        let body = self.open_body(p, &stored)?;
        self.unpack_body(p, &body)
    }

    /// What's in a folder of the vault ("" for its top): folders first, then files, each in
    /// order of name.
    pub fn list(&self, folder: &str) -> Vec<Shown> {
        let mut dirs: BTreeMap<String, (u64, u32)> = BTreeMap::new();
        let mut files: Vec<Shown> = Vec::new();
        let under = |p: &str| -> Option<String> {
            let rest = if folder.is_empty() { p } else if within(p, folder) && p.len() > folder.len() { &p[folder.len() + 1..] } else { return None };
            Some(String::from(rest))
        };
        for f in &self.folders {
            if let Some(rest) = under(f) {
                let name = rest.split('/').next().unwrap_or("");
                if !name.is_empty() {
                    dirs.entry(String::from(name)).or_insert((0, 0));
                }
            }
        }
        for i in &self.items {
            if let Some(rest) = under(&i.path) {
                match rest.split_once('/') {
                    Some((d, _)) => {
                        let e = dirs.entry(String::from(d)).or_insert((0, 0));
                        e.0 += i.size;
                        e.1 = e.1.max(i.time);
                    }
                    None => files.push(Shown { name: rest, is_dir: false, size: i.size, time: i.time }),
                }
            }
        }
        let mut out: Vec<Shown> = dirs.into_iter().map(|(name, (size, time))| Shown { name, is_dir: true, size, time }).collect();
        files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out.extend(files);
        out
    }

    /// How many files it keeps, how much they come to, and how much the vault takes on the
    /// disk.
    pub fn sizes(&self) -> (usize, u64, u64) {
        let files: u64 = self.items.iter().map(|i| i.size).sum();
        let disk: u64 = self.packs.values().sum();
        (self.items.len(), files, disk)
    }

    /// How much of the packs is held by pieces nothing is kept in any more.
    fn waste(&self) -> (u64, u64) {
        let live = self.live();
        let used: u64 = live.iter().map(|&n| self.pieces[n as usize].stored as u64).sum();
        let all: u64 = self.packs.values().sum();
        (all.saturating_sub(used), all)
    }

    /// Would tidying give back enough to be worth it?
    pub fn wants_tidying(&self) -> bool {
        let (waste, all) = self.waste();
        all > 0 && waste * 16 >= all * TIDY_WHEN
    }

    /// The pieces the vault's files are made of.
    fn live(&self) -> BTreeSet<u32> {
        self.items.iter().flat_map(|i| i.pieces.iter().copied()).collect()
    }

    /// The files and folders a choice comes to: everything at or under each of `paths`.
    fn chosen(&self, paths: &[String]) -> (Vec<usize>, Vec<usize>) {
        let items = (0..self.items.len()).filter(|&k| paths.iter().any(|p| within(&self.items[k].path, p))).collect();
        let folders = (0..self.folders.len()).filter(|&k| paths.iter().any(|p| within(&self.folders[k], p))).collect();
        (items, folders)
    }

    /// A path in the vault that isn't taken (the file or folder's own, or "Name (2).ext").
    fn free_path(&self, path: &str) -> String {
        let taken = |p: &str| self.items.iter().any(|i| i.path.eq_ignore_ascii_case(p)) || self.folders.iter().any(|f| f.eq_ignore_ascii_case(p));
        if !taken(path) {
            return String::from(path);
        }
        let (dir, name) = split(path);
        let (stem, ext) = match name.rfind('.') {
            Some(k) if k > 0 => (&name[..k], &name[k..]),
            _ => (name, ""),
        };
        (2..).map(|k| if dir.is_empty() { format!("{} ({}){}", stem, k, ext) } else { format!("{}/{} ({}){}", dir, stem, k, ext) }).find(|p| !taken(p)).unwrap()
    }
}


fn damaged() -> String {
    String::from("a piece of it in the vault is damaged")
}

fn id_with(key: Option<&[u8; KEY]>, raw: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    match key {
        // (A block of its own: the key, then words that say what it's for.)
        Some(k) => {
            let mut block = [0u8; 128];
            block[..KEY].copy_from_slice(k);
            block[KEY..KEY + 14].copy_from_slice(b"theos vault id");
            blake2b(&mut out, &[&block, raw]);
            block.iter_mut().for_each(|b| *b = 0);
        }
        None => blake2b(&mut out, &[raw]),
    }
    out
}

/// A piece packed, if it's to be tried and that's worth it: its body, and whether it is.
fn pack_body(raw: &[u8], try_packing: bool) -> (Vec<u8>, bool) {
    if try_packing {
        let p = crate::flate::deflate(raw);
        if worth_packing(raw.len(), p.len()) {
            return (p, true);
        }
    }
    (raw.to_vec(), false)
}

/// A piece's body as it's kept: sealed with the key (the seal covering its id too), or as
/// it is when there's none.
fn seal(key: Option<&[u8; KEY]>, id: &[u8; 32], mut body: Vec<u8>, random: &mut dyn FnMut(&mut [u8])) -> Vec<u8> {
    let Some(key) = key else { return body };
    let mut nonce = [0u8; XNONCE];
    random(&mut nonce);
    let tag = xseal(key, &nonce, id, &mut body);
    let mut out = Vec::with_capacity(XNONCE + body.len() + TAG);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&body);
    out.extend_from_slice(&tag);
    out
}

// ---- jobs -----------------------------------------------------------------------------------

/// A file to put in: its path outside the vault, and its size and time.
#[derive(Clone, Debug)]
pub struct Source {
    pub path: String,
    pub size: u64,
    pub time: u32,
}

/// What a job does.
pub enum Task {
    /// These files (and folders: every folder in the choice, so empty ones come back too)
    /// put in, then the chosen things (`tops`) taken from where they were.
    Put { files: Vec<Source>, folders: Vec<String>, tops: Vec<String> },
    /// The chosen things taken out (to where they were), and out of the vault.
    TakeOut { paths: Vec<String> },
    /// The chosen things deleted from the vault.
    Delete { paths: Vec<String> },
    /// Packs that little is kept in any more given back.
    Tidy,
    /// Locked with a passphrase from now on (what it costs to try), or the lock taken off.
    Lock { words: String, cost: Cost },
    Unlock,
}

enum Stage {
    Begin,
    /// Putting in: the file at `file`, read up to `read`; what's read but not cut yet; the
    /// whole file's hash so far; whether its pieces are worth trying to pack; its pieces so
    /// far; and the files made so far (their numbers in the vault's list).
    Reading { file: usize, read: u64, pending: Vec<u8>, hash: Blake2b, try_packing: bool, pieces: Vec<u32>, made: Vec<usize> },
    /// Put in: each new file read back out of the vault: the file (the `next` in `made`),
    /// its next piece, its hash and size so far.
    Checking { made: Vec<usize>, next: usize, piece: usize, hash: Blake2b, size: u64 },
    /// Taking out: the file at `item` (of `items`), the next of its pieces, its hash so far,
    /// whether it's begun outside.
    Writing { items: Vec<usize>, item: usize, piece: usize, hash: Blake2b, open: bool },
    /// Tidying, locking or taking the lock off: the pieces to move (by number, in the order
    /// they lie in their packs) and the next of them; what's become of each piece so far
    /// (its new number) and the new list of pieces, by id too; the packs that go when it's
    /// done; the key from now on, and its file.
    Moving { todo: Vec<u32>, next: usize, renumber: BTreeMap<u32, u32>, pieces: Vec<Piece>, ids: BTreeMap<[u8; 32], u32>, old: BTreeSet<u32>, key: Option<[u8; KEY]>, keyfile: Option<Vec<u8>> },
    Done,
}

/// A job on the vault, done a step at a time (`step`), so the desktop stays awake.
pub struct Job {
    pub task: Task,
    stage: Stage,
    /// The pack being filled, and its number (0: none begun).
    pack: Vec<u8>,
    pack_number: u32,
    /// Packs this job has written (taken away again if it doesn't finish).
    written: Vec<u32>,
    /// Bytes to do in all, and done (for "... 40%").
    pub total: u64,
    pub done: u64,
    /// When it's over: what's said (Ok) or why not (Err).
    pub outcome: Option<Result<String, String>>,
    /// Files put in, taken out or deleted.
    pub count: usize,
}

fn plural(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {}", one)
    } else {
        format!("{} {}s", n, one)
    }
}

/// Bytes in words ("3.4 MB").
pub fn human(n: u64) -> String {
    if n < 1000 {
        format!("{} bytes", n)
    } else if n < 1_000_000 {
        format!("{}.{} KB", n / 1000, n / 100 % 10)
    } else if n < 1_000_000_000 {
        format!("{}.{} MB", n / 1_000_000, n / 100_000 % 10)
    } else {
        format!("{}.{:02} GB", n / 1_000_000_000, n / 10_000_000 % 100)
    }
}

impl Job {
    pub fn new(task: Task) -> Job {
        let total = match &task {
            Task::Put { files, .. } => files.iter().map(|f| f.size).sum::<u64>() * 2,
            _ => 0,
        };
        Job { task, stage: Stage::Begin, pack: Vec::new(), pack_number: 0, written: Vec::new(), total, done: 0, outcome: None, count: 0 }
    }

    pub fn finished(&self) -> bool {
        self.outcome.is_some()
    }

    /// Does this job end by tidying (only packs mostly of pieces nothing's kept in moved)?
    fn tidies(&self) -> bool {
        matches!(self.task, Task::Tidy | Task::Delete { .. } | Task::TakeOut { .. })
    }

    /// What's said when it's done.
    fn said(&self, v: &Vault) -> String {
        match &self.task {
            Task::Put { files, .. } => format!("Put {} in the vault ({})", plural(files.len(), "file"), human(files.iter().map(|f| f.size).sum())),
            Task::TakeOut { .. } => format!("Took {} out of the vault", plural(self.count, "file")),
            Task::Delete { .. } => format!("Deleted {} from the vault", plural(self.count, "file")),
            Task::Tidy => {
                let (_, files, disk) = v.sizes();
                format!("The vault is tidied: {} kept in {}", human(files), human(disk))
            }
            Task::Lock { .. } => String::from("The vault is locked: its passphrase opens it from now on"),
            Task::Unlock => String::from("The vault's lock is taken off"),
        }
    }

    /// One step of the work. When it's over `outcome` says how it went; if it went wrong,
    /// what's open is what's on the disk again (packs it wrote, taken away).
    pub fn step(&mut self, v: &mut Vault, hands: &mut dyn Hands) {
        if self.outcome.is_some() {
            return;
        }
        let stage = core::mem::replace(&mut self.stage, Stage::Done);
        match self.step_in(stage, v, hands) {
            Ok(Some(next)) => self.stage = next,
            Ok(None) => {
                if self.outcome.is_none() {
                    self.outcome = Some(Ok(self.said(v)));
                }
            }
            Err(why) => {
                hands.abandon();
                for n in core::mem::take(&mut self.written) {
                    let _ = hands.unshelve(&pack_name(n));
                }
                self.pack.clear();
                let _ = v.reload(hands);
                self.outcome = Some(Err(why));
            }
        }
    }

    /// The pack being filled, written if there's anything in it.
    fn flush(&mut self, v: &mut Vault, hands: &mut dyn Hands) -> Result<(), String> {
        if self.pack.is_empty() {
            return Ok(());
        }
        // (Counted as written before it's tried: a pack half written is taken away too.)
        self.written.push(self.pack_number);
        hands.shelve(&pack_name(self.pack_number), &self.pack)?;
        v.packs.insert(self.pack_number, self.pack.len() as u64);
        self.pack.clear();
        self.pack_number = 0;
        Ok(())
    }

    /// A piece's kept bytes added to the pack being filled (a new pack begun if it's full):
    /// where it went.
    fn add(&mut self, v: &mut Vault, hands: &mut dyn Hands, kept: &[u8]) -> Result<(u32, u32), String> {
        if !self.pack.is_empty() && self.pack.len() + kept.len() > PACK_MOST {
            self.flush(v, hands)?;
        }
        if self.pack_number == 0 {
            self.pack_number = v.next_pack;
            v.next_pack += 1;
        }
        let at = self.pack.len() as u32;
        self.pack.try_reserve(kept.len()).map_err(|_| String::from("there isn't enough memory"))?;
        self.pack.extend_from_slice(kept);
        Ok((self.pack_number, at))
    }

    fn step_in(&mut self, stage: Stage, v: &mut Vault, hands: &mut dyn Hands) -> Result<Option<Stage>, String> {
        match stage {
            Stage::Begin => self.begin(v, hands),
            Stage::Reading { file, read, mut pending, mut hash, mut try_packing, mut pieces, mut made } => {
                let Task::Put { files, .. } = &self.task else { return Err(String::from("Theos went wrong here")) };
                let next_packs = files.get(file + 1).is_some_and(|f| !packed_already(&f.path));
                let Some(src) = files.get(file).cloned() else {
                    self.flush(v, hands)?;
                    return Ok(Some(Stage::Checking { made, next: 0, piece: 0, hash: new_hash(), size: 0 }));
                };
                // A part read (nothing if it's all read), and what's read cut into pieces;
                // what's left at the end is the file's last piece.
                let n = (src.size.saturating_sub(read) as usize).min(STEP);
                if n > 0 {
                    let part = hands.part(&src.path, read, n)?;
                    if part.len() != n {
                        return Err(format!("\"{}\" couldn't be read whole", src.path));
                    }
                    hash.update(&part);
                    pending.extend_from_slice(&part);
                    self.done += n as u64;
                }
                let end = read + n as u64 >= src.size;
                while !pending.is_empty() && (end || pending.len() >= PIECE_MOST) {
                    let k = cut(&pending);
                    let raw: Vec<u8> = pending.drain(..k).collect();
                    let id = v.id_of(&raw);
                    if let Some(&have) = v.by_id.get(&id) {
                        pieces.push(have);
                        continue;
                    }
                    // (Whether a file's pieces pack is seen from its first.)
                    let (body, packed) = pack_body(&raw, try_packing);
                    if pieces.is_empty() && try_packing && !packed {
                        try_packing = false;
                    }
                    let kept = {
                        let mut random = |b: &mut [u8]| hands.random(b);
                        seal(v.key.as_ref(), &id, body, &mut random)
                    };
                    let (pack, at) = self.add(v, hands, &kept)?;
                    let number = v.pieces.len() as u32;
                    v.pieces.push(Piece { id, pack, at, stored: kept.len() as u32, raw: raw.len() as u32, packed });
                    v.by_id.insert(id, number);
                    pieces.push(number);
                }
                if !end {
                    return Ok(Some(Stage::Reading { file, read: read + n as u64, pending, hash, try_packing, pieces, made }));
                }
                // The file kept: under its own path, or another if that's taken in the vault.
                let path = v.free_path(&src.path);
                v.items.push(Item { path, size: src.size, time: src.time, hash: whole_hash(hash), pieces });
                made.push(v.items.len() - 1);
                self.count += 1;
                Ok(Some(Stage::Reading { file: file + 1, read: 0, pending: Vec::new(), hash: new_hash(), try_packing: next_packs, pieces: Vec::new(), made }))
            }
            Stage::Checking { made, mut next, mut piece, mut hash, mut size } => {
                // A couple of megabytes read back out of the vault in a step.
                let mut budget = STEP;
                while let Some(&k) = made.get(next) {
                    let item = &v.items[k];
                    if piece < item.pieces.len() {
                        let raw = v.read_piece(hands, item.pieces[piece]).map_err(|e| format!("\"{}\" wasn't kept right ({}), so nothing was taken from where it was", item.path, e))?;
                        size += raw.len() as u64;
                        hash.update(&raw);
                        self.done += raw.len() as u64;
                        piece += 1;
                        budget = budget.saturating_sub(raw.len().max(1));
                        if budget == 0 {
                            return Ok(Some(Stage::Checking { made, next, piece, hash, size }));
                        }
                        continue;
                    }
                    let whole = whole_hash(core::mem::replace(&mut hash, new_hash()));
                    if size != item.size || whole != item.hash {
                        return Err(format!("\"{}\" didn't come back out of the vault the same, so nothing was taken from where it was", item.path));
                    }
                    (next, piece, size) = (next + 1, 0, 0);
                }
                // All of it there and the same: the catalog written, then what it came from
                // taken away.
                let Task::Put { folders, tops, .. } = &self.task else { return Err(String::from("Theos went wrong here")) };
                for f in folders {
                    if !v.folders.iter().any(|g| g.eq_ignore_ascii_case(f)) {
                        v.folders.push(f.clone());
                    }
                }
                v.save(hands)?;
                self.written.clear();
                for t in tops {
                    if let Err(e) = hands.remove(t) {
                        self.outcome = Some(Err(format!("Everything was put in the vault, but \"{}\" couldn't be taken from where it was ({})", t, e)));
                    }
                }
                Ok(None)
            }
            Stage::Writing { items, item, piece, mut hash, open } => {
                let Some(&k) = items.get(item) else {
                    // All out and the same: out of the vault now too (and its empty folders
                    // made outside).
                    let Task::TakeOut { paths } = &self.task else { return Err(String::from("Theos went wrong here")) };
                    let (_, folders) = v.chosen(paths);
                    for &f in &folders {
                        hands.folder(&v.folders[f])?;
                    }
                    let gone: BTreeSet<usize> = items.iter().copied().collect();
                    let mut k = 0;
                    v.items.retain(|_| {
                        k += 1;
                        !gone.contains(&(k - 1))
                    });
                    let gone: BTreeSet<usize> = folders.into_iter().collect();
                    let mut k = 0;
                    v.folders.retain(|_| {
                        k += 1;
                        !gone.contains(&(k - 1))
                    });
                    v.save(hands)?;
                    return if v.wants_tidying() { self.moving(v, None, None) } else { Ok(None) };
                };
                let it = &v.items[k];
                if !open {
                    hands.begin(&it.path, it.size, it.time)?;
                }
                let mut budget = STEP;
                let mut piece = piece;
                while piece < it.pieces.len() && budget > 0 {
                    let raw = v.read_piece(hands, it.pieces[piece]).map_err(|e| format!("\"{}\" couldn't be taken out: {}", it.path, e))?;
                    hash.update(&raw);
                    hands.push(&raw)?;
                    self.done += raw.len() as u64;
                    budget = budget.saturating_sub(raw.len().max(1));
                    piece += 1;
                }
                if piece < it.pieces.len() {
                    return Ok(Some(Stage::Writing { items, item, piece, hash, open: true }));
                }
                if whole_hash(hash) != it.hash {
                    return Err(format!("\"{}\" didn't come out of the vault the same as it went in, so it's left in the vault", it.path));
                }
                hands.end()?;
                self.count += 1;
                Ok(Some(Stage::Writing { items, item: item + 1, piece: 0, hash: new_hash(), open: false }))
            }
            Stage::Moving { todo, mut next, mut renumber, mut pieces, mut ids, old, mut key, keyfile } => {
                // Pieces moved a couple of megabytes a step: as they are (tidying), or
                // opened and sealed again with the new key (or none).
                let mut budget = STEP;
                while next < todo.len() && budget > 0 {
                    let k = todo[next];
                    next += 1;
                    let p = v.pieces[k as usize].clone();
                    let stored = hands.shelf_part(&pack_name(p.pack), p.at as u64, p.stored as usize)?;
                    if stored.len() != p.stored as usize {
                        return Err(String::from("a pack in the vault is shorter than it should be"));
                    }
                    let (id, kept) = if self.tidies() {
                        (p.id, stored)
                    } else {
                        let body = v.open_body(&p, &stored)?;
                        let raw = v.unpack_body(&p, &body)?;
                        let id = id_with(key.as_ref(), &raw);
                        let mut random = |b: &mut [u8]| hands.random(b);
                        (id, seal(key.as_ref(), &id, body, &mut random))
                    };
                    budget = budget.saturating_sub(p.stored as usize);
                    self.done += p.stored as u64;
                    if let Some(&j) = ids.get(&id) {
                        renumber.insert(k, j);
                        continue;
                    }
                    let (pack, at) = self.add(v, hands, &kept)?;
                    let number = pieces.len() as u32;
                    renumber.insert(k, number);
                    ids.insert(id, number);
                    pieces.push(Piece { id, pack, at, stored: kept.len() as u32, raw: p.raw, packed: p.packed });
                }
                if next < todo.len() {
                    return Ok(Some(Stage::Moving { todo, next, renumber, pieces, ids, old, key, keyfile }));
                }
                // Every piece moved: the new list, the key's file (locking), the catalog,
                // and only then the old packs taken away.
                self.flush(v, hands)?;
                let mut new_items = v.items.clone();
                for it in new_items.iter_mut() {
                    for p in it.pieces.iter_mut() {
                        *p = *renumber.get(p).ok_or_else(|| String::from("Theos went wrong here"))?;
                    }
                }
                if let Some(bytes) = &keyfile {
                    hands.shelve(KEYFILE, bytes)?;
                }
                let was_locked = v.key.is_some();
                let old_key = v.key;
                v.items = new_items;
                v.pieces = pieces;
                v.by_id = ids;
                v.key = key;
                for n in &old {
                    v.packs.remove(n);
                }
                if let Some(k) = key.as_mut() {
                    k.iter_mut().for_each(|b| *b = 0);
                }
                if let Err(e) = v.save(hands) {
                    // (Read again with the key the catalog on the disk has.)
                    v.key = old_key;
                    return Err(e);
                }
                self.written.clear();
                for n in &old {
                    let _ = hands.unshelve(&pack_name(*n));
                }
                // (Packs no catalog knows of, left by a job that didn't finish, go too.)
                if let Ok(names) = hands.shelf_names() {
                    for name in names {
                        let Some(d) = name.strip_prefix("pack-") else { continue };
                        if !d.parse::<u32>().is_ok_and(|d| v.packs.contains_key(&d)) {
                            let _ = hands.unshelve(&name);
                        }
                    }
                }
                if was_locked && v.key.is_none() {
                    let _ = hands.unshelve(KEYFILE);
                }
                Ok(None)
            }
            Stage::Done => Ok(None),
        }
    }

    fn begin(&mut self, v: &mut Vault, hands: &mut dyn Hands) -> Result<Option<Stage>, String> {
        match &mut self.task {
            Task::Put { files, folders, .. } => {
                if files.is_empty() && folders.is_empty() {
                    return Ok(None);
                }
                let try_first = files.first().is_some_and(|f| !packed_already(&f.path));
                Ok(Some(Stage::Reading { file: 0, read: 0, pending: Vec::new(), hash: new_hash(), try_packing: try_first, pieces: Vec::new(), made: Vec::new() }))
            }
            Task::TakeOut { paths } => {
                let (items, _) = v.chosen(paths);
                self.total = items.iter().map(|&k| v.items[k].size).sum();
                Ok(Some(Stage::Writing { items, item: 0, piece: 0, hash: new_hash(), open: false }))
            }
            Task::Delete { paths } => {
                let (items, folders) = v.chosen(paths);
                self.count = items.len();
                let gone: BTreeSet<usize> = items.into_iter().collect();
                let mut k = 0;
                v.items.retain(|_| {
                    k += 1;
                    !gone.contains(&(k - 1))
                });
                let gone: BTreeSet<usize> = folders.into_iter().collect();
                let mut k = 0;
                v.folders.retain(|_| {
                    k += 1;
                    !gone.contains(&(k - 1))
                });
                // (The catalog written at once; the packs tidied if that's worth it.)
                v.save(hands)?;
                if v.wants_tidying() {
                    return self.moving(v, None, None);
                }
                Ok(None)
            }
            Task::Tidy => self.moving(v, None, None),
            Task::Lock { words, cost } => {
                if v.key.is_some() {
                    return Err(String::from("The vault is locked already"));
                }
                // The vault's own key, made here, locked with the passphrase as a file of
                // its own (the passphrase's work is this step).
                let mut key = [0u8; KEY];
                hands.random(&mut key);
                let how = How { cost: *cost, ..How::default() };
                let about = About::file("Vault key", 0);
                let words = core::mem::take(words);
                let fits = hands.room(cost.memory as usize * 1024 * 2);
                let keyfile = {
                    let mut random = |b: &mut [u8]| hands.random(b);
                    let mut room = |_: usize| fits;
                    lock::lock(&key, &[(Secret::Passphrase(&words), "passphrase")], &how, &about, &mut random, &mut room)
                };
                let mut w = words.into_bytes();
                w.iter_mut().for_each(|b| *b = 0);
                let keyfile = keyfile.ok_or_else(|| String::from("There isn't enough memory to make the vault's key"))?;
                let stage = self.moving(v, Some(key), Some(keyfile));
                key.iter_mut().for_each(|b| *b = 0);
                stage
            }
            Task::Unlock => {
                if v.key.is_none() {
                    return Err(String::from("The vault isn't locked"));
                }
                self.moving(v, None, None)
            }
        }
    }

    /// The pieces still kept, to be moved: all of them (to seal them with `key` when
    /// locking, or none when taking the lock off), or, tidying, those in packs mostly of
    /// pieces nothing's kept in. The rest keep their place.
    fn moving(&mut self, v: &Vault, key: Option<[u8; KEY]>, keyfile: Option<Vec<u8>>) -> Result<Option<Stage>, String> {
        let tidying = self.tidies();
        let live = v.live();
        let mut kept_in: BTreeMap<u32, u64> = BTreeMap::new();
        for &k in &live {
            let p = &v.pieces[k as usize];
            *kept_in.entry(p.pack).or_insert(0) += p.stored as u64;
        }
        let old: BTreeSet<u32> = v.packs.iter().filter(|(n, size)| !(tidying && kept_in.get(n).copied().unwrap_or(0) * 16 >= **size * KEEP_PACK)).map(|(n, _)| *n).collect();
        if tidying && old.is_empty() {
            return Ok(None);
        }
        let (mut renumber, mut pieces, mut ids, mut todo) = (BTreeMap::new(), Vec::new(), BTreeMap::new(), Vec::new());
        for &k in &live {
            let p = &v.pieces[k as usize];
            if old.contains(&p.pack) {
                todo.push(k);
            } else {
                renumber.insert(k, pieces.len() as u32);
                ids.insert(p.id, pieces.len() as u32);
                pieces.push(p.clone());
            }
        }
        todo.sort_by_key(|&k| (v.pieces[k as usize].pack, v.pieces[k as usize].at));
        self.total = todo.iter().map(|&k| v.pieces[k as usize].stored as u64).sum();
        self.done = 0;
        let key = if tidying { v.key } else { key };
        Ok(Some(Stage::Moving { todo, next: 0, renumber, pieces, ids, old, key, keyfile }))
    }

    /// For "... 40%".
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.done as f32 / self.total as f32).min(1.0)
        }
    }
}

/// The vault's sizes in words: "12 files, 3.4 MB kept in 1.2 MB (64% less)".
pub fn sizes_said(v: &Vault) -> String {
    let (files, raw, disk) = v.sizes();
    if files == 0 {
        return String::from("Nothing in the vault yet");
    }
    let saved = if raw > disk { format!(" ({}% less)", (raw - disk) * 100 / raw) } else { String::new() };
    format!("{}, {} kept in {}{}", plural(files, "file"), human(raw), human(disk), saved)
}
