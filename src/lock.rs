//! A locked file: bytes that only someone with one of its keys can read, and that nobody
//! can change without it showing.
//!
//! How it's laid out (everything a whole number of bytes, numbers low byte first):
//!
//! ```text
//! "THEOSLOCK" 0          ten bytes that say what this is
//! version                1
//! cipher                 1: XChaCha20-Poly1305
//! chunk                  how big a piece is, as a power of two (16: 64 KiB)
//! slots                  how many ways in there are (1 to 16)
//! file id                sixteen bytes drawn at random
//! nonce                  nineteen bytes drawn at random (each piece's begins with them)
//! each slot:
//!     kind               1: a passphrase; 2: a key handed over as it is
//!     length             two bytes: how many bytes of this slot follow
//!     label              a byte of length, then that many of words ("passphrase", "Ann")
//!     (a passphrase:)    memory in KiB (4), passes (4), lanes (1), salt (16)
//!     nonce              twenty-four bytes
//!     wrapped            the file's key locked with the slot's: 32 + 16 bytes
//! about                  two bytes of length, then that many and a sixteen-byte tag:
//!                        the file's own name and date and what it is, locked
//! pieces                 each `chunk` bytes (the last, what's left), locked, with its
//!                        sixteen-byte tag
//! ```
//!
//! The file has one key of its own, drawn at random, which locks the pieces. Each slot
//! holds that key locked with another: one made from a passphrase (Argon2id, with the cost
//! written beside it), or one handed over as it is (a locked folder's key, a key kept on a
//! USB stick, one a computer's security chip gives up). So a passphrase is changed, or
//! another way in added, by rewriting slots. There is no slot unless someone asks for it:
//! a file locked with one passphrase and nothing else can be opened with that passphrase
//! and nothing else, by anyone, Theos's makers included.
//!
//! A slot says how long it is, so a Theos that meets a kind of slot it doesn't know (one
//! added later) steps over it and can still open the file by a kind it does.
//!
//! A piece's nonce is the file's nineteen bytes, then the piece's number, then 1 for the
//! last piece and 0 for the others; and every piece's tag covers the header (as its
//! hash). So pieces can't be dropped from the end, put in another order, or moved to
//! another file, and a header that's been changed opens nothing.
//!
//! Pieces are locked and unlocked one at a time (`Sealer`, `Opener`), so a file never has
//! to fit in memory, and any part of a locked file can be read without the rest. No piece
//! depends on another, so several are done at once, one to a core (`pieces`).

use alloc::string::String;
use alloc::vec::Vec;

use crate::math::argon2::{argon2id, Cost};
use crate::math::blake2::blake2b;
use crate::math::chacha::{xopen, xseal, KEY, TAG, XNONCE};
use crate::math::par;

const MAGIC: &[u8; 10] = b"THEOSLOCK\0";
const VERSION: u8 = 1;
/// The most slots a file has, and the longest a slot's label is.
pub const SLOTS_MOST: usize = 16;
pub const LABEL_MOST: usize = 60;
/// The most passes and lanes a passphrase's work may have (and `argon2::MEMORY_MOST` the
/// most memory).
pub const PASSES_MOST: u32 = 64;
pub const LANES_MOST: u32 = 16;
/// The longest a header is (everything before the pieces): reading this much of a locked
/// file's beginning is always enough to open it.
pub const HEADER_MOST: usize = 32 * 1024;
/// The longest the notes about a file are, and a name in them.
const ABOUT_MOST: usize = 2048;
pub const NAME_MOST: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cipher {
    XChaCha20Poly1305 = 1,
}

/// What opens a slot.
pub enum Secret<'a> {
    /// Words someone knows.
    Passphrase(&'a str),
    /// Thirty-two bytes held somewhere.
    Key(&'a [u8; KEY]),
}

/// How a file is to be locked.
#[derive(Clone, Copy, Debug)]
pub struct How {
    pub cipher: Cipher,
    /// How big a piece is, as a power of two (12 to 24: 4 KiB to 16 MiB).
    pub chunk: u8,
    /// What a passphrase costs to try (`argon2::Cost`).
    pub cost: Cost,
}

impl Default for How {
    fn default() -> How {
        How { cipher: Cipher::XChaCha20Poly1305, chunk: 16, cost: STANDARD }
    }
}

/// What a passphrase costs to try, three ways (each try, by anyone, takes the memory and
/// the passes): quick for a small computer or a great many files, standard, and strong.
pub const QUICK: Cost = Cost { memory: 19 * 1024, passes: 2, lanes: 1 };
pub const STANDARD: Cost = Cost { memory: 64 * 1024, passes: 3, lanes: 1 };
pub const STRONG: Cost = Cost { memory: 256 * 1024, passes: 4, lanes: 1 };

/// What a locked file holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// A file's own bytes.
    File = 0,
    /// The key of a locked folder (this is the folder's keeper).
    FolderKey = 1,
    /// A whole folder packed into one file (a ZIP).
    Folder = 2,
}

/// The notes kept, locked, with a file: its own name (so a locked file that's been renamed
/// still comes back under its own), when it was last changed, and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct About {
    pub name: String,
    /// As the file systems' entries hold it (FAT's packing; 0: not known).
    pub time: u32,
    pub what: What,
}

impl About {
    pub fn file(name: &str, time: u32) -> About {
        About { name: String::from(name), time, what: What::File }
    }

    /// As bytes: each note a byte of what it is, two of length, and itself (so notes a
    /// Theos doesn't know are stepped over).
    fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut name = self.name.as_bytes();
        if name.len() > NAME_MOST {
            let mut cut = NAME_MOST;
            while !self.name.is_char_boundary(cut) {
                cut -= 1;
            }
            name = &name[..cut];
        }
        let mut note = |what: u8, value: &[u8]| {
            out.push(what);
            out.extend_from_slice(&(value.len() as u16).to_le_bytes());
            out.extend_from_slice(value);
        };
        note(1, name);
        note(2, &self.time.to_le_bytes());
        note(3, &[self.what as u8]);
        out
    }

    fn read(b: &[u8]) -> Result<About, Why> {
        let mut about = About { name: String::new(), time: 0, what: What::File };
        let mut at = 0;
        while at < b.len() {
            let head = take(b, &mut at, 3)?;
            let (what, len) = (head[0], u16::from_le_bytes([head[1], head[2]]) as usize);
            let value = take(b, &mut at, len)?;
            match (what, len) {
                (1, _) => about.name = String::from_utf8_lossy(value).into_owned(),
                (2, 4) => about.time = u32::from_le_bytes([value[0], value[1], value[2], value[3]]),
                (3, 1) => {
                    about.what = match value[0] {
                        0 => What::File,
                        1 => What::FolderKey,
                        2 => What::Folder,
                        _ => return Err(Why::Newer),
                    }
                }
                _ => {}
            }
        }
        Ok(about)
    }
}

/// Why a locked file didn't open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    /// These bytes aren't a locked file.
    NotLocked,
    /// It was locked by a newer Theos, in a way this one doesn't know.
    Newer,
    /// None of its slots opens with what was given.
    WrongSecret,
    /// It's been changed, or cut short, since it was locked.
    Damaged,
    /// There isn't the memory to try the passphrase.
    NoMemory,
}

/// A slot as it's shown before opening: what kind it is, and its label.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub kind: Kind,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Passphrase,
    Key,
    /// A kind this Theos doesn't know (by its number).
    Other(u8),
}

/// A header read: how the file is locked, where its pieces begin, and its slots as bytes.
struct Header<'a> {
    chunk: usize,
    prefix: [u8; PREFIX],
    slots: Vec<RawSlot<'a>>,
    /// Where the slots end (what the pieces' tags cover ends here).
    slots_end: usize,
    /// The notes about the file, locked, with their tag.
    about: &'a [u8],
    /// How many bytes the header is.
    len: usize,
}

struct RawSlot<'a> {
    kind: u8,
    label: &'a [u8],
    cost: Cost,
    salt: &'a [u8],
    nonce: &'a [u8],
    wrapped: &'a [u8],
    /// The slot's own beginning (its kind, length, label, and a passphrase's cost and
    /// salt), which its tag covers.
    own: &'a [u8],
    /// All of it, as it lies in the file.
    all: &'a [u8],
}

/// Where the fixed part ends, the file's id, and the pieces' nonce.
const FIXED: usize = 14;
const ID: usize = 16;
const PREFIX: usize = 19;
/// The piece number the notes about the file are locked under (no file has so many
/// pieces), and the last byte of their nonce.
const ABOUT_PIECE: u32 = u32::MAX;
const ABOUT_FLAG: u8 = 2;

fn take<'a>(b: &'a [u8], at: &mut usize, n: usize) -> Result<&'a [u8], Why> {
    let piece = b.get(*at..at.checked_add(n).ok_or(Why::Damaged)?).ok_or(Why::Damaged)?;
    *at += n;
    Ok(piece)
}

/// Bytes that held a key, emptied (in a way the compiler may not leave out).
fn wipe(b: &mut [u8]) {
    for x in b.iter_mut() {
        // SAFETY: a plain write through a reference that's ours.
        unsafe { core::ptr::write_volatile(x, 0) };
    }
}

fn header(start: &[u8]) -> Result<Header<'_>, Why> {
    if start.len() < FIXED || &start[..10] != MAGIC {
        return Err(Why::NotLocked);
    }
    let start = &start[..start.len().min(HEADER_MOST)];
    let (version, cipher, chunk, count) = (start[10], start[11], start[12], start[13] as usize);
    if version != VERSION || cipher != Cipher::XChaCha20Poly1305 as u8 {
        return Err(Why::Newer);
    }
    if !(12..=24).contains(&chunk) || count == 0 || count > SLOTS_MOST {
        return Err(Why::Damaged);
    }
    let mut at = FIXED + ID;
    let mut prefix = [0u8; PREFIX];
    prefix.copy_from_slice(take(start, &mut at, PREFIX)?);
    let mut slots = Vec::new();
    for _ in 0..count {
        let begins = at;
        let head = take(start, &mut at, 3)?;
        let (kind, len) = (head[0], u16::from_le_bytes([head[1], head[2]]) as usize);
        let body = take(start, &mut at, len)?;
        let all = &start[begins..at];
        let none = Cost { memory: 0, passes: 0, lanes: 0 };
        if kind != 1 && kind != 2 {
            // (A kind from a later Theos: kept as it is, and stepped over.)
            slots.push(RawSlot { kind, label: &[], cost: none, salt: &[], nonce: &[], wrapped: &[], own: &[], all });
            continue;
        }
        let mut b = 0;
        let label_len = take(body, &mut b, 1)?[0] as usize;
        let label = take(body, &mut b, label_len)?;
        let (cost, salt): (Cost, &[u8]) = if kind == 1 {
            let n = take(body, &mut b, 9)?;
            let salt = take(body, &mut b, 16)?;
            (Cost { memory: u32::from_le_bytes([n[0], n[1], n[2], n[3]]), passes: u32::from_le_bytes([n[4], n[5], n[6], n[7]]), lanes: n[8] as u32 }, salt)
        } else {
            (none, &[])
        };
        // (A header can't ask for more work than anyone would have chosen: a file that's
        // been meddled with mustn't keep a computer busy for a week.)
        if kind == 1 && (cost.passes == 0 || cost.passes > PASSES_MOST || cost.lanes == 0 || cost.lanes > LANES_MOST || cost.memory > crate::math::argon2::MEMORY_MOST) {
            return Err(Why::Damaged);
        }
        let own = &all[..3 + b];
        let nonce = take(body, &mut b, XNONCE)?;
        let wrapped = take(body, &mut b, KEY + TAG)?;
        if b != body.len() {
            return Err(Why::Damaged);
        }
        slots.push(RawSlot { kind, label, cost, salt, nonce, wrapped, own, all });
    }
    let slots_end = at;
    let n = take(start, &mut at, 2)?;
    let about_len = u16::from_le_bytes([n[0], n[1]]) as usize;
    if about_len > ABOUT_MOST {
        return Err(Why::Damaged);
    }
    let about = take(start, &mut at, about_len + TAG)?;
    Ok(Header { chunk: 1usize << chunk, prefix, slots, slots_end, about, len: at })
}

/// What a slot's tag covers besides the slot's own beginning: what this is, how it's
/// locked, and the file's id. (Not how many slots there are, nor the pieces' nonce: both
/// change when a slot is added, and the pieces' tags cover them.)
fn slot_covers(fixed: &[u8], own: &[u8]) -> Vec<u8> {
    let mut covered = Vec::with_capacity(13 + ID + own.len());
    covered.extend_from_slice(&fixed[..13]);
    covered.extend_from_slice(&fixed[FIXED..FIXED + ID]);
    covered.extend_from_slice(own);
    covered
}

/// The slots of a locked file, for saying what will open it (`start`: its beginning,
/// `HEADER_MOST` bytes of it or all there is).
pub fn slots(start: &[u8]) -> Result<Vec<Slot>, Why> {
    Ok(header(start)?
        .slots
        .iter()
        .map(|s| Slot {
            kind: match s.kind {
                1 => Kind::Passphrase,
                2 => Kind::Key,
                k => Kind::Other(k),
            },
            label: String::from_utf8_lossy(s.label).into_owned(),
        })
        .collect())
}

/// Whether these bytes begin a locked file (ten bytes are enough to say).
pub fn is_locked(start: &[u8]) -> bool {
    start.len() >= MAGIC.len() && &start[..MAGIC.len()] == MAGIC
}

/// The key a slot is locked with, from what was given (`None`: not that kind of slot).
fn slot_key(secret: &Secret, kind: u8, cost: Cost, salt: &[u8], room: &mut dyn FnMut(usize) -> bool) -> Result<Option<[u8; KEY]>, Why> {
    match (secret, kind) {
        (Secret::Passphrase(words), 1) => {
            let mut key = [0u8; KEY];
            match argon2id(&mut key, words.as_bytes(), salt, &[], b"Theos lock 1", cost, room) {
                Some(()) => Ok(Some(key)),
                None => Err(Why::NoMemory),
            }
        }
        (Secret::Key(key), 2) => Ok(Some(**key)),
        _ => Ok(None),
    }
}

/// A piece's nonce: the file's nineteen bytes, the piece's number, and whether it's the last.
fn piece_nonce(prefix: &[u8; PREFIX], number: u32, flag: u8) -> [u8; XNONCE] {
    let mut n = [0u8; XNONCE];
    n[..19].copy_from_slice(prefix);
    n[19..23].copy_from_slice(&number.to_be_bytes());
    n[23] = flag;
    n
}

/// One slot's bytes: its kind, length and label, a passphrase's cost and salt, and the
/// file's key locked with the slot's (`fixed`: the header's beginning, for what the tag
/// covers).
fn write_slot(out: &mut Vec<u8>, fixed: &[u8], secret: &Secret, label: &str, file_key: &[u8; KEY], cost: Cost, random: &mut dyn FnMut(&mut [u8]), room: &mut dyn FnMut(usize) -> bool) -> Option<()> {
    let mut cut = label.len().min(LABEL_MOST);
    while !label.is_char_boundary(cut) {
        cut -= 1;
    }
    let label = &label.as_bytes()[..cut];
    let begins = out.len();
    let mut salt = [0u8; 16];
    let kind = match secret {
        Secret::Passphrase(_) => 1u8,
        Secret::Key(_) => 2,
    };
    out.push(kind);
    out.extend_from_slice(&[0, 0]);
    out.push(label.len() as u8);
    out.extend_from_slice(label);
    if kind == 1 {
        random(&mut salt);
        out.extend_from_slice(&cost.memory.to_le_bytes());
        out.extend_from_slice(&cost.passes.to_le_bytes());
        out.push(cost.lanes as u8);
        out.extend_from_slice(&salt);
    }
    let len = (out.len() - begins - 3 + XNONCE + KEY + TAG) as u16;
    out[begins + 1..begins + 3].copy_from_slice(&len.to_le_bytes());
    let mut key = slot_key(secret, kind, cost, &salt, room).ok()??;
    let mut nonce = [0u8; XNONCE];
    random(&mut nonce);
    let mut wrapped = *file_key;
    let covered = slot_covers(fixed, &out[begins..]);
    let tag = xseal(&key, &nonce, &covered, &mut wrapped);
    wipe(&mut key);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&wrapped);
    out.extend_from_slice(&tag);
    Some(())
}

/// What every piece's tag covers: the header up to the end of its slots, as its hash.
fn covers(header_to_slots_end: &[u8]) -> [u8; 32] {
    let mut covered = [0u8; 32];
    blake2b(&mut covered, &[b"Theos lock 1 header", header_to_slots_end]);
    covered
}

/// Locks a file's pieces, one after another.
pub struct Sealer {
    key: [u8; KEY],
    prefix: [u8; PREFIX],
    covered: [u8; 32],
    chunk: usize,
    next: u32,
    ended: bool,
}

impl Sealer {
    /// How many bytes every piece but the last is.
    pub fn chunk(&self) -> usize {
        self.chunk
    }

    /// The next piece, locked: what to write after what's been written. Every piece but
    /// the last is `chunk` bytes; the last is whatever's left (nothing, perhaps), and has
    /// to be given, and said to be the last, even for an empty file. `None`: a piece of
    /// the wrong length, or one after the last.
    pub fn piece(&mut self, plain: &[u8], last: bool) -> Option<Vec<u8>> {
        if self.ended || plain.len() > self.chunk || (!last && plain.len() != self.chunk) || self.next == ABOUT_PIECE - 1 {
            return None;
        }
        let mut out = Vec::new();
        out.try_reserve_exact(plain.len() + TAG).ok()?;
        out.extend_from_slice(plain);
        let tag = xseal(&self.key, &piece_nonce(&self.prefix, self.next, last as u8), &self.covered, &mut out);
        out.extend_from_slice(&tag);
        self.next += 1;
        self.ended = last;
        Some(out)
    }

    /// The next pieces, locked, all at once and on every core: `plain` is those pieces one
    /// after another (each `chunk` bytes; if `last`, the file's last piece is among them
    /// and may be shorter, or empty), and what comes back is what to write after what's
    /// been written. The same bytes as `piece` gives, piece by piece. `None`: bytes that
    /// aren't whole pieces, pieces after the last, or no memory.
    pub fn pieces(&mut self, plain: &[u8], last: bool) -> Option<Vec<u8>> {
        let n = if last { plain.len().div_ceil(self.chunk).max(1) } else { plain.len() / self.chunk };
        if self.ended || (!last && plain.len() % self.chunk != 0) || n == 0 || self.next as u64 + n as u64 >= ABOUT_PIECE as u64 {
            return None;
        }
        let whole = self.chunk + TAG;
        let mut out = Vec::new();
        out.try_reserve_exact(plain.len() + n * TAG).ok()?;
        out.resize(plain.len() + n * TAG, 0);
        let to = par::Shared(out.as_mut_ptr());
        let (first, chunk) = (self.next, self.chunk);
        let (key, prefix, covered) = (&self.key, &self.prefix, &self.covered);
        par::run(n, &|k| {
            let to = &to;
            let piece = &plain[(k * chunk).min(plain.len())..plain.len().min((k + 1) * chunk)];
            // SAFETY: each piece has its own place in `out`: `whole` bytes from k times
            // `whole` on (the last, what's left), within what was laid out above.
            let place = unsafe { core::slice::from_raw_parts_mut(to.0.add(k * whole), piece.len() + TAG) };
            place[..piece.len()].copy_from_slice(piece);
            let is_last = last && k + 1 == n;
            let tag = xseal(key, &piece_nonce(prefix, first + k as u32, is_last as u8), covered, &mut place[..piece.len()]);
            place[piece.len()..].copy_from_slice(&tag);
        });
        self.next += n as u32;
        self.ended = last;
        Some(out)
    }

    /// Whether the last piece has been given.
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// How long a file of `plain` bytes is once its pieces are locked (without its header).
    pub fn locked_len(chunk: usize, plain: u64) -> u64 {
        plain + plain.div_ceil(chunk as u64).max(1) * TAG as u64
    }
}

impl Drop for Sealer {
    fn drop(&mut self) {
        wipe(&mut self.key);
    }
}

/// The notes about a file, locked, with their two bytes of length before them.
fn write_about(out: &mut Vec<u8>, about: &About, key: &[u8; KEY], prefix: &[u8; PREFIX], covered: &[u8; 32]) {
    let mut notes = about.bytes();
    let tag = xseal(key, &piece_nonce(prefix, ABOUT_PIECE, ABOUT_FLAG), covered, &mut notes);
    out.extend_from_slice(&(notes.len() as u16).to_le_bytes());
    out.extend_from_slice(&notes);
    out.extend_from_slice(&tag);
}

/// Begin a locked file: its header (what to write first), and what locks its pieces.
/// `secrets`: each thing that's to open it, with a label for it (a passphrase costs a
/// second or so each to prepare). `random` fills bytes with ones nobody could guess;
/// `room` says whether there's memory for so many bytes. `None`: there wasn't, or nothing
/// was given to open it with.
pub fn begin(secrets: &[(Secret, &str)], how: &How, about: &About, random: &mut dyn FnMut(&mut [u8]), room: &mut dyn FnMut(usize) -> bool) -> Option<(Vec<u8>, Sealer)> {
    begin_with(secrets, &[], how, about, random, room)
}

/// The same, with slots of other kinds besides, each given as its kind's number and its
/// bytes as they are (kinds this file doesn't make: they go first, and whoever made them
/// reads them). The tests use it for "a kind from a later Theos".
pub fn begin_with(secrets: &[(Secret, &str)], others: &[(u8, &[u8])], how: &How, about: &About, random: &mut dyn FnMut(&mut [u8]), room: &mut dyn FnMut(usize) -> bool) -> Option<(Vec<u8>, Sealer)> {
    let count = secrets.len() + others.len();
    if secrets.is_empty() || count > SLOTS_MOST || !(12..=24).contains(&how.chunk) || others.iter().any(|(kind, body)| *kind == 1 || *kind == 2 || body.len() > u16::MAX as usize) {
        return None;
    }
    let mut file_key = [0u8; KEY];
    random(&mut file_key);
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&[VERSION, how.cipher as u8, how.chunk, count as u8]);
    let mut id_and_prefix = [0u8; ID + PREFIX];
    random(&mut id_and_prefix);
    out.extend_from_slice(&id_and_prefix);
    let fixed = out.clone();
    for (kind, body) in others {
        out.push(*kind);
        out.extend_from_slice(&(body.len() as u16).to_le_bytes());
        out.extend_from_slice(body);
    }
    for (secret, label) in secrets {
        if write_slot(&mut out, &fixed, secret, label, &file_key, how.cost, random, room).is_none() {
            wipe(&mut file_key);
            return None;
        }
    }
    let mut prefix = [0u8; PREFIX];
    prefix.copy_from_slice(&id_and_prefix[ID..]);
    let covered = covers(&out);
    write_about(&mut out, about, &file_key, &prefix, &covered);
    let sealer = Sealer { key: file_key, prefix, covered, chunk: 1 << how.chunk, next: 0, ended: false };
    wipe(&mut file_key);
    (out.len() <= HEADER_MOST).then_some((out, sealer))
}

/// A locked file that's been opened: unlocks its pieces, any of them, in any order.
pub struct Opener {
    key: [u8; KEY],
    prefix: [u8; PREFIX],
    covered: [u8; 32],
    chunk: usize,
    begins: usize,
    pub about: About,
    /// The header's fixed part and file id, and each slot as it lies in the file (for a
    /// header with other ways in: `again`).
    fixed: Vec<u8>,
    slots: Vec<Vec<u8>>,
}

impl Drop for Opener {
    fn drop(&mut self) {
        wipe(&mut self.key);
    }
}

/// Open a locked file from its beginning (`HEADER_MOST` bytes of it, or all there is), or
/// say why not.
pub fn open(start: &[u8], secret: &Secret, room: &mut dyn FnMut(usize) -> bool) -> Result<Opener, Why> {
    let h = header(start)?;
    let mut key = None;
    for s in &h.slots {
        let Some(mut slot) = slot_key(secret, s.kind, s.cost, s.salt, room)? else { continue };
        let covered = slot_covers(start, s.own);
        let mut nonce = [0u8; XNONCE];
        nonce.copy_from_slice(s.nonce);
        let mut wrapped = [0u8; KEY];
        wrapped.copy_from_slice(&s.wrapped[..KEY]);
        let mut tag = [0u8; TAG];
        tag.copy_from_slice(&s.wrapped[KEY..]);
        let ok = xopen(&slot, &nonce, &covered, &mut wrapped, &tag);
        wipe(&mut slot);
        if ok {
            key = Some(wrapped);
            break;
        }
    }
    let Some(mut key) = key else { return Err(Why::WrongSecret) };
    let covered = covers(&start[..h.slots_end]);
    let cut = h.about.len() - TAG;
    let mut notes = h.about[..cut].to_vec();
    let mut tag = [0u8; TAG];
    tag.copy_from_slice(&h.about[cut..]);
    if !xopen(&key, &piece_nonce(&h.prefix, ABOUT_PIECE, ABOUT_FLAG), &covered, &mut notes, &tag) {
        wipe(&mut key);
        return Err(Why::Damaged);
    }
    let about = match About::read(&notes) {
        Ok(a) => a,
        Err(why) => {
            wipe(&mut key);
            return Err(why);
        }
    };
    let opener = Opener { key, prefix: h.prefix, covered, chunk: h.chunk, begins: h.len, about, fixed: start[..FIXED + ID].to_vec(), slots: h.slots.iter().map(|s| s.all.to_vec()).collect() };
    wipe(&mut key);
    Ok(opener)
}

impl Opener {
    /// Where the pieces begin in the locked file.
    pub fn begins(&self) -> usize {
        self.begins
    }

    /// How many bytes every piece but the last unlocks to.
    pub fn chunk(&self) -> usize {
        self.chunk
    }

    /// For a locked file of so many bytes in all: how many pieces it has, and how many
    /// bytes it is unlocked.
    pub fn pieces(&self, locked_len: u64) -> Result<(u32, u64), Why> {
        let body = locked_len.checked_sub(self.begins as u64).ok_or(Why::Damaged)?;
        let whole = (self.chunk + TAG) as u64;
        let n = body.div_ceil(whole).max(1);
        let last = body.checked_sub((n - 1) * whole).ok_or(Why::Damaged)?;
        if last < TAG as u64 || n >= ABOUT_PIECE as u64 {
            return Err(Why::Damaged);
        }
        Ok((n as u32, (n - 1) * self.chunk as u64 + last - TAG as u64))
    }

    /// Where piece `number` lies in the locked file, and how many bytes of it there are
    /// (for all but the last).
    pub fn place(&self, number: u32) -> (u64, usize) {
        (self.begins as u64 + number as u64 * (self.chunk + TAG) as u64, self.chunk + TAG)
    }

    /// A piece unlocked: `sealed` is the piece as it lies in the file, with its tag.
    /// `last`: whether it's the file's last piece (which the file's length says: `pieces`).
    pub fn piece(&self, number: u32, last: bool, sealed: &[u8]) -> Result<Vec<u8>, Why> {
        let cut = sealed.len().checked_sub(TAG).ok_or(Why::Damaged)?;
        if cut > self.chunk || (!last && cut != self.chunk) || number >= ABOUT_PIECE - 1 {
            return Err(Why::Damaged);
        }
        let mut out = Vec::new();
        out.try_reserve_exact(cut).map_err(|_| Why::NoMemory)?;
        out.extend_from_slice(&sealed[..cut]);
        let mut tag = [0u8; TAG];
        tag.copy_from_slice(&sealed[cut..]);
        if !xopen(&self.key, &piece_nonce(&self.prefix, number, last as u8), &self.covered, &mut out, &tag) {
            return Err(Why::Damaged);
        }
        Ok(out)
    }

    /// Several pieces unlocked at once, on every core: `sealed` is pieces `first` and on
    /// as they lie in the file, one after another with their tags; `last`: the file's
    /// last piece is the last of them. Nothing is given unless every one of them opened.
    pub fn pieces_from(&self, first: u32, sealed: &[u8], last: bool) -> Result<Vec<u8>, Why> {
        let whole = self.chunk + TAG;
        let n = sealed.len().div_ceil(whole);
        let short = sealed.len() - (n.max(1) - 1) * whole;
        if n == 0 || short < TAG || (!last && short != whole) || first as u64 + n as u64 >= ABOUT_PIECE as u64 {
            return Err(Why::Damaged);
        }
        let len = sealed.len() - n * TAG;
        let mut out = Vec::new();
        out.try_reserve_exact(len).map_err(|_| Why::NoMemory)?;
        out.resize(len, 0);
        let to = par::Shared(out.as_mut_ptr());
        let chunk = self.chunk;
        let failed = core::sync::atomic::AtomicBool::new(false);
        par::run(n, &|k| {
            let to = &to;
            let piece = &sealed[k * whole..sealed.len().min((k + 1) * whole)];
            let cut = piece.len() - TAG;
            // SAFETY: each piece has its own place in `out`: `chunk` bytes from k times
            // `chunk` on (the last, what's left), within what was laid out above.
            let place = unsafe { core::slice::from_raw_parts_mut(to.0.add(k * chunk), cut) };
            place.copy_from_slice(&piece[..cut]);
            let mut tag = [0u8; TAG];
            tag.copy_from_slice(&piece[cut..]);
            let is_last = last && k + 1 == n;
            if !xopen(&self.key, &piece_nonce(&self.prefix, first + k as u32, is_last as u8), &self.covered, place, &tag) {
                failed.store(true, core::sync::atomic::Ordering::Relaxed);
            }
        });
        if failed.load(core::sync::atomic::Ordering::Relaxed) {
            wipe(&mut out);
            return Err(Why::Damaged);
        }
        Ok(out)
    }

    /// The slots it has, as `slots` gives them.
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// The same file begun again with other ways in: a header and what locks the pieces
    /// for it (every piece has to be locked again, since each one's tag covers the
    /// header; the file's own key stays, under a fresh nonce). `keep` says which of the
    /// slots it has stay (by number, from 0), `add` are new ones. `None`: no slot would
    /// be left, or too many, or no memory for a passphrase's work.
    ///
    /// (Taking a way in away keeps out whoever only ever knew that way in. It can't keep
    /// out someone who opened the file while they could and kept what they read, or the
    /// file's own key; for that the file has to be locked afresh: `begin`.)
    pub fn again(&self, keep: &dyn Fn(usize) -> bool, add: &[(Secret, &str)], cost: Cost, random: &mut dyn FnMut(&mut [u8]), room: &mut dyn FnMut(usize) -> bool) -> Option<(Vec<u8>, Sealer)> {
        let kept: Vec<&Vec<u8>> = self.slots.iter().enumerate().filter(|(k, _)| keep(*k)).map(|(_, s)| s).collect();
        let count = kept.len() + add.len();
        if count == 0 || count > SLOTS_MOST {
            return None;
        }
        let mut out = self.fixed.clone();
        out[13] = count as u8;
        let mut prefix = [0u8; PREFIX];
        random(&mut prefix);
        out.extend_from_slice(&prefix);
        for s in kept {
            out.extend_from_slice(s);
        }
        for (secret, label) in add {
            write_slot(&mut out, &self.fixed, secret, label, &self.key, cost, random, room)?;
        }
        let covered = covers(&out);
        write_about(&mut out, &self.about, &self.key, &prefix, &covered);
        if out.len() > HEADER_MOST {
            return None;
        }
        Some((out, Sealer { key: self.key, prefix, covered, chunk: self.chunk, next: 0, ended: false }))
    }
}

/// A whole file's bytes locked at once (small files, and the tests): what to write in
/// their place.
pub fn lock(plain: &[u8], secrets: &[(Secret, &str)], how: &How, about: &About, random: &mut dyn FnMut(&mut [u8]), room: &mut dyn FnMut(usize) -> bool) -> Option<Vec<u8>> {
    if !(12..=24).contains(&how.chunk) || !room(plain.len() + (plain.len() >> how.chunk) * TAG + HEADER_MOST) {
        return None;
    }
    let (mut out, mut sealer) = begin(secrets, how, about, random, room)?;
    seal_all(&mut out, &mut sealer, plain)?;
    Some(out)
}

fn seal_all(out: &mut Vec<u8>, sealer: &mut Sealer, plain: &[u8]) -> Option<()> {
    let chunk = sealer.chunk();
    let pieces = plain.len().div_ceil(chunk).max(1);
    out.try_reserve_exact(plain.len() + pieces * TAG).ok()?;
    for k in 0..pieces {
        let piece = &plain[(k * chunk).min(plain.len())..plain.len().min((k + 1) * chunk)];
        out.extend_from_slice(&sealer.piece(piece, k + 1 == pieces)?);
    }
    Some(())
}

/// A whole locked file's bytes unlocked at once: what it's about, and its bytes; or why
/// not. (Nothing of a file that didn't open whole is handed over.)
pub fn unlock(locked: &[u8], secret: &Secret, room: &mut dyn FnMut(usize) -> bool) -> Result<(About, Vec<u8>), Why> {
    let opener = open(locked, secret, room)?;
    let plain = open_all(&opener, locked, room)?;
    Ok((opener.about.clone(), plain))
}

fn open_all(opener: &Opener, locked: &[u8], room: &mut dyn FnMut(usize) -> bool) -> Result<Vec<u8>, Why> {
    let (pieces, len) = opener.pieces(locked.len() as u64)?;
    if !room(len as usize) {
        return Err(Why::NoMemory);
    }
    let mut out = Vec::new();
    out.try_reserve_exact(len as usize).map_err(|_| Why::NoMemory)?;
    for k in 0..pieces {
        let (at, n) = opener.place(k);
        let sealed = &locked[at as usize..locked.len().min(at as usize + n)];
        match opener.piece(k, k + 1 == pieces, sealed) {
            Ok(mut piece) => {
                out.extend_from_slice(&piece);
                wipe(&mut piece);
            }
            Err(why) => {
                wipe(&mut out);
                return Err(why);
            }
        }
    }
    Ok(out)
}

/// A whole locked file with its ways in changed, by someone who can open it (`Opener::
/// again` for a file all in memory): `keep` says which slots stay, `add` are new.
pub fn reslot(locked: &[u8], with: &Secret, keep: &dyn Fn(usize) -> bool, add: &[(Secret, &str)], cost: Cost, random: &mut dyn FnMut(&mut [u8]), room: &mut dyn FnMut(usize) -> bool) -> Option<Vec<u8>> {
    let opener = open(locked, with, room).ok()?;
    let mut plain = open_all(&opener, locked, room).ok()?;
    let (mut out, mut sealer) = opener.again(keep, add, cost, random, room)?;
    let done = seal_all(&mut out, &mut sealer, &plain);
    wipe(&mut plain);
    done.map(|()| out)
}
