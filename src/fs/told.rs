//! A file system that's read by one of the kernel's parts written in Bravo, whichever it is:
//! CDs and DVDs (`parts/iso.bravo`, `parts/udf.bravo`), Windows' drives (`parts/ntfs.bravo`)
//! and the Mac's (`parts/mac.bravo`). Each has the same five functions (`parts/volume.bravo` says what
//! they are and give), and reads the volume itself, by `drive`'s one word, which is
//! answered here. Here too: a file's bytes brought in from where the part says they lie,
//! what was read last kept for the next asking, and reading ahead on discs.

use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::{BlockDev, DirEntry, FsError, VolumeIo};
use crate::bravo::run::{Host, Packed};
use crate::bravo::share::Counted;
use crate::parts::{self, Value};

/// How much of a file is read ahead at a time on a disc: players read a little at a time,
/// and every command to a disc drive takes a while.
const AHEAD: u64 = 512 * 1024;
/// How many of a part's own readings are kept (a tree's nodes, a folder's sectors), and how
/// long each may be.
const KEPT: usize = 24;
const KEPT_LONG: usize = 32 * 1024;

/// Which file it is: its number, its place and its length. (The length too: a DVD's film
/// shown whole begins where its first piece does.)
type Which = (u32, Vec<u64>, u64);

fn which(file: &DirEntry) -> Which {
    (file.first_cluster, file.loc.clone(), file.size)
}

/// Where a file's bytes lie: a place on the volume (none: nothing was written there, it
/// reads as noughts) and how many bytes.
type Runs = Vec<(Option<u64>, u64)>;

/// What a part says of where a file's bytes are.
enum Lies {
    /// On the volume, one stretch after another.
    There(Runs),
    /// To be asked for (`piece`), so many bytes at a time: packed files, and small ones kept
    /// among what describes them.
    Asked { unit: u64, size: u64 },
}

impl Lies {
    fn from(v: &Value) -> Lies {
        let n = v.items();
        if n.len() == 3 && n[0].whole() == -2 {
            return Lies::Asked { unit: (n[1].whole() as u64).max(1), size: n[2].whole() as u64 };
        }
        Lies::There(n.chunks_exact(2).map(|r| ((r[0].whole() >= 0).then_some(r[0].whole() as u64), r[1].whole() as u64)).collect())
    }

    /// The file's length.
    fn size(&self) -> u64 {
        match self {
            Lies::There(runs) => runs.iter().fold(0, |a, r| a.saturating_add(r.1)),
            Lies::Asked { size, .. } => *size,
        }
    }
}

pub struct Told {
    part: &'static str,
    /// The open volume, as the part keeps it.
    volume: Value,
    root: DirEntry,
    /// Discs: read ahead, and at most 64 KiB in one command.
    disc: bool,
    /// Where the last file's bytes are.
    last: Option<(Which, Lies)>,
    /// The last piece that was asked for: whose, which, and its bytes.
    piece: Option<(Which, u64, Vec<u8>)>,
    /// How many bytes are free, once counted: nothing's ever written here, so it stays true.
    free: Option<u64>,
    /// What was read ahead of a file, and from where in it.
    ahead: Option<(Which, u64, Vec<u8>)>,
    kept: VecDeque<(u64, Counted<Packed<u8>>)>,
}

/// The volume, as a part reads it.
struct Drive<'a> {
    io: &'a mut VolumeIo,
    dev: &'a mut dyn BlockDev,
    kept: &'a mut VecDeque<(u64, Counted<Packed<u8>>)>,
    disc: bool,
    /// Why the last reading that went wrong did.
    problem: Option<FsError>,
}

impl Host for Drive<'_> {
    fn show(&mut self, line: &str) {
        kprintln!("{}", line);
    }

    fn kit(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        let (Some(at), Some(n), "read_drive") = (args.first().map(Value::whole), args.get(1).map(Value::whole), function) else {
            return Err(alloc::format!("`{}` is one of the `{}` sub-language's words, which a drive doesn't answer", function, kit));
        };
        let (at, n) = (at as u64, n as usize);
        if let Some((_, b)) = self.kept.iter().find(|(place, b)| *place == at && b.0.len() == n) {
            return Ok(Value::Bytes(b.clone()));
        }
        // (No part has a use for more in one go: a damaged volume's idea of a length.)
        if n > 64 << 20 {
            return Ok(Value::Nothing);
        }
        match bytes_at(self.io, self.dev, at, n, self.disc) {
            Ok(b) => {
                let b = Counted::new(Packed(b));
                if n <= KEPT_LONG {
                    if self.kept.len() == KEPT {
                        self.kept.pop_front();
                    }
                    self.kept.push_back((at, b.clone()));
                }
                Ok(Value::Bytes(b))
            }
            Err(e) => {
                self.problem = Some(e);
                Ok(Value::Nothing)
            }
        }
    }
}

/// `n` bytes of the volume from byte `at` on.
fn bytes_at(io: &mut VolumeIo, dev: &mut dyn BlockDev, at: u64, n: usize, disc: bool) -> Result<Vec<u8>, FsError> {
    let ss = io.sector as u64;
    let end = at.checked_add(n as u64).filter(|&e| e < 1 << 62).ok_or(FsError::Corrupt)?;
    let first = at / ss;
    let mut buf = vec![0u8; ((end.div_ceil(ss) - first) * ss) as usize];
    let most = if disc { 65536 } else { buf.len().max(1) };
    for (k, piece) in buf.chunks_mut(most).enumerate() {
        io.read_sectors(dev, first + (k * most) as u64 / ss, piece)?;
    }
    let skip = (at - first * ss) as usize;
    if skip > 0 {
        buf.drain(..skip);
    }
    buf.truncate(n);
    Ok(buf)
}

/// One of the part's functions asked of the volume: what it gives, or what went wrong (the
/// drive's reading, or the volume's not being as it should).
fn ask(part: &str, function: &str, args: Vec<Value>, drive: &mut Drive) -> Result<Value, FsError> {
    drive.problem = None;
    parts::ask_with(part, function, args, drive).map_err(|why| {
        // (What the part says of itself, when it's not the drive's doing: a file that's
        // encrypted, a map too big to go through.)
        drive.problem.unwrap_or(if why.ends_with("it can't be read") {
            FsError::Io
        } else if why.ends_with("it's too big") {
            FsError::TooBig
        } else {
            FsError::Corrupt
        })
    })
}

fn whole(v: &Value, n: usize) -> i64 {
    v.field(n).map_or(0, Value::whole)
}

fn text(v: &Value, n: usize) -> String {
    String::from(v.field(n).map_or("", Value::text))
}

/// An `Entry` as the rest of Theos has a file or folder (its name taken as it is, not
/// copied).
fn entry_of(v: Value) -> DirEntry {
    let mut f = v.into_items();
    if f.len() < 6 {
        return DirEntry::dir(String::new(), 0);
    }
    // (A place that's only its number isn't written out by the part for every name.)
    let place = f[4].items();
    let loc = if place.is_empty() { vec![f[3].whole() as u64] } else { place.iter().map(|n| n.whole() as u64).collect() };
    DirEntry {
        name: core::mem::replace(&mut f[0], Value::Nothing).into_text(),
        is_dir: f[1].truth(),
        size: f[2].whole() as u64,
        first_cluster: f[3].whole() as u32,
        contiguous: false,
        loc,
        mtime: f[5].whole() as u32,
    }
}

/// How `io` reads a volume for this part: discs by their sectors of 2048 bytes, whatever the
/// drive's own blocks are (none: the drive's can't make those up).
fn sectors(dev: &dyn BlockDev, start: u64, disc: bool) -> Option<VolumeIo> {
    let bs = dev.block_size();
    if !disc {
        return Some(VolumeIo::new(start, bs));
    }
    (bs <= 2048 && 2048 % bs == 0).then(|| VolumeIo::new(start, 2048))
}

/// Whether the volume at device block `start` is one that `part` reads.
pub fn is_its(part: &'static str, disc: bool, dev: &mut dyn BlockDev, start: u64) -> bool {
    let Some(mut io) = sectors(dev, start, disc) else { return false };
    let mut drive = Drive { io: &mut io, dev, kept: &mut VecDeque::new(), disc, problem: None };
    ask(part, "recognised", Vec::new(), &mut drive).is_ok_and(|v| v.truth())
}

/// A question about a whole drive, from its first block on, asked of a part (the partition
/// tables': `fs::part`).
pub fn of_drive(part: &str, function: &str, args: Vec<Value>, dev: &mut dyn BlockDev) -> Result<Value, FsError> {
    let mut io = VolumeIo::new(0, dev.block_size());
    let mut drive = Drive { io: &mut io, dev, kept: &mut VecDeque::new(), disc: false, problem: None };
    ask(part, function, args, &mut drive)
}

impl Told {
    /// The volume at device block `start` (`blocks` of the drive's long, as far as is known)
    /// opened by `part`: the file system, how its sectors are read, its name and its bytes.
    pub fn mount(part: &'static str, disc: bool, dev: &mut dyn BlockDev, start: u64, blocks: u64) -> Option<(Told, VolumeIo, String, u64)> {
        let mut io = sectors(dev, start, disc)?;
        let long = (blocks as u128 * dev.block_size() as u128 / io.sector as u128) as i64;
        let mut kept = VecDeque::new();
        let mut drive = Drive { io: &mut io, dev, kept: &mut kept, disc, problem: None };
        let block = drive.dev.block_size() as i64;
        let m = ask(part, "mounted", vec![Value::Whole(long), Value::Whole(block)], &mut drive).ok().filter(|m| !matches!(m, Value::Nothing))?;
        let said = text(&m, 4);
        if !said.is_empty() {
            kprintln!("{}", said);
        }
        let told = Told { part, volume: m.field(0)?.clone(), root: entry_of(m.field(3)?.clone()), disc, last: None, piece: None, free: None, ahead: None, kept };
        Some((told, io, text(&m, 1), whole(&m, 2) as u64))
    }

    pub fn root(&self) -> DirEntry {
        self.root.clone()
    }

    fn ask(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, function: &str, of: Option<&DirEntry>, more: &[i64]) -> Result<Value, FsError> {
        let mut args = vec![self.volume.clone()];
        if let Some(e) = of {
            args.push(Value::of_items(e.loc.iter().map(|&n| Value::Whole(n as i64)).collect()));
            args.extend([Value::Whole(e.first_cluster as i64), Value::Whole(e.size as i64)]);
        }
        args.extend(more.iter().map(|&n| Value::Whole(n)));
        let mut drive = Drive { io, dev, kept: &mut self.kept, disc: self.disc, problem: None };
        ask(self.part, function, args, &mut drive)
    }

    /// How much of the volume is free.
    pub fn free_bytes(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Result<u64, FsError> {
        if self.free.is_none() {
            self.free = Some(self.ask(io, dev, "free", None, &[])?.whole() as u64);
        }
        Ok(self.free.unwrap_or(0))
    }

    /// A copy-protected DVD: its films aren't shown as whole files (they'd only be noise).
    pub fn hide_titles(&mut self) {
        if self.part != "iso" {
            return;
        }
        if let Some(v) = parts::ask_values(self.part, "without_titles", vec![self.volume.clone()]) {
            self.volume = v;
        }
    }

    pub fn list(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
        Ok(self.ask(io, dev, "entries", Some(dir), &[])?.into_items().into_iter().map(entry_of).collect())
    }

    /// Where a file's bytes are (the last file's kept: players read a piece at a time).
    fn lies(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry) -> Result<Lies, FsError> {
        match self.last.take() {
            Some((of, lies)) if of == which(file) => Ok(lies),
            _ => Ok(Lies::from(&self.ask(io, dev, "runs", Some(file), &[])?)),
        }
    }

    /// Bytes `at..at + len` of a file, which has them all.
    fn read(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry, lies: &Lies, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
        let mut out = Vec::new();
        out.try_reserve_exact(len).map_err(|_| FsError::TooBig)?;
        match lies {
            Lies::There(runs) => {
                let mut pos = 0u64;
                for &(place, long) in runs {
                    if out.len() == len {
                        break;
                    }
                    let from = at + out.len() as u64 - pos;
                    if from < long {
                        let n = (long - from).min((len - out.len()) as u64) as usize;
                        match place {
                            Some(p) => out.extend(bytes_at(io, dev, p.checked_add(from).ok_or(FsError::Corrupt)?, n, self.disc)?),
                            None => out.resize(out.len() + n, 0),
                        }
                    }
                    pos = pos.saturating_add(long);
                }
            }
            Lies::Asked { unit, .. } => {
                while out.len() < len {
                    let pos = at + out.len() as u64;
                    let k = pos / unit;
                    if !matches!(&self.piece, Some((of, had, _)) if *had == k && *of == which(file)) {
                        let bytes = self.ask(io, dev, "piece", Some(file), &[k as i64])?.into_bytes();
                        self.piece = Some((which(file), k, bytes));
                    }
                    let Some((_, _, bytes)) = &self.piece else { break };
                    let from = (pos - k * unit) as usize;
                    if from >= bytes.len() {
                        break;
                    }
                    out.extend_from_slice(&bytes[from..bytes.len().min(from + len - out.len())]);
                }
            }
        }
        Ok(out)
    }

    pub fn read_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry, offset: u64, len: usize) -> Result<Vec<u8>, FsError> {
        // (On a disc a folder's entry has a file's true length: past it there's nothing to look
        // for.)
        if self.disc && offset >= file.size {
            return Ok(Vec::new());
        }
        let lies = self.lies(io, dev, file)?;
        let out = self.read_there(io, dev, file, &lies, offset, len);
        self.last = Some((which(file), lies));
        out
    }

    fn read_there(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry, lies: &Lies, offset: u64, len: usize) -> Result<Vec<u8>, FsError> {
        // (The file's length as the file itself has it: a folder's entry may be behind.)
        let size = lies.size();
        if offset >= size {
            return Ok(Vec::new());
        }
        let len = (len as u64).min(size - offset) as usize;
        if !self.disc {
            return self.read(io, dev, file, lies, offset, len);
        }
        if let Some((of, at, buf)) = &self.ahead {
            if *of == which(file) && offset >= *at && offset + len as u64 <= at + buf.len() as u64 {
                let s = (offset - at) as usize;
                return Ok(buf[s..s + len].to_vec());
            }
        }
        // (On a little further than asked for, not past the file's end.)
        let want = (len as u64).max(AHEAD.min(size - offset)) as usize;
        let buf = self.read(io, dev, file, lies, offset, want)?;
        let out = buf[..len.min(buf.len())].to_vec();
        if buf.len() as u64 <= 4 * AHEAD {
            self.ahead = Some((which(file), offset, buf));
        }
        Ok(out)
    }

    pub fn read_file(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry) -> Result<Vec<u8>, FsError> {
        let lies = self.lies(io, dev, file)?;
        let size = lies.size();
        self.last = Some((which(file), lies));
        if size > super::MAX_FILE {
            return Err(FsError::TooBig);
        }
        self.read_part(io, dev, file, 0, size as usize)
    }
}
