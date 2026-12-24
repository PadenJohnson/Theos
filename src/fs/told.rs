//! A file system that's one of the kernel's parts written in Bravo, whichever it is: CDs and
//! DVDs (`parts/iso.bravo`, `parts/udf.bravo`), FAT12, 16 and 32 (`parts/fatdrive.bravo`),
//! exFAT (`parts/exfat.bravo`: Theos's own storage too), Windows' drives
//! (`parts/ntfs.bravo`), the Mac's (`parts/mac.bravo`) and Linux's (`parts/linux.bravo`). Each has the same functions
//! (`parts/volume.bravo` says what they are and give), and reads and writes the volume
//! itself, by `drive`'s words, which are answered here. Here too: a file's bytes brought in
//! from where the part says they lie, or put there; what was read last kept for the next
//! asking; and reading ahead on discs.

use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::{BlockDev, CheckReport, DirEntry, FsError, VolumeIo};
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
/// The most a part is given in one go: it has no use for more, but a damaged volume's idea of a
/// length may be anything.
const MOST: u64 = 64 << 20;
/// The longest row of stretches that's kept.
const ROW_LONG: u64 = 4 << 20;

/// Which file it is: its number, its place and its length. (The length too: a DVD's film
/// shown whole begins where its first piece does.)
type Which = (u32, Vec<u64>, u64);

fn which(file: &DirEntry) -> Which {
    (file.first_cluster, file.loc.clone(), file.size)
}

/// The place of a file's bytes that nobody can say, because the drive couldn't be read.
const UNREAD: u64 = -3i64 as u64;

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
        // (-1: noughts. Below that: past where a damaged file could be followed, -3 because the
        // drive couldn't be read, `UNREAD`; no volume has those places.)
        Lies::There(n.chunks_exact(2).map(|r| ((r[0].whole() != -1).then_some(r[0].whole() as u64), r[1].whole() as u64)).collect())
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
    pub(super) volume: Value,
    root: DirEntry,
    /// Discs: read ahead, and at most 64 KiB in one command.
    disc: bool,
    /// Its folders have their files' true lengths (Windows' and the Mac's may be behind): past
    /// one there's nothing to look for.
    sure: bool,
    /// Where the last file's bytes are.
    last: Option<(Which, Lies)>,
    /// The last piece that was asked for: whose, which, and its bytes.
    piece: Option<(Which, u64, Vec<u8>)>,
    /// How many bytes are free, once counted (again after anything's written).
    free: Option<u64>,
    /// How many bytes long it is: nothing's written past it.
    size: u64,
    /// Why Theos won't add files to it, in the part's words (empty: it will).
    refusal: String,
    /// What was read ahead of a file, and from where in it.
    ahead: Option<(Which, u64, Vec<u8>)>,
    kept: Kept,
    /// Something's been written since the volume was last listed.
    written: bool,
}

/// What a part read last, kept for its next asking, and changed when it's written over.
#[derive(Default)]
struct Kept {
    /// Pieces of the volume (where each begins).
    pieces: VecDeque<(u64, Counted<Packed<u8>>)>,
    /// The last stretches read as one (a folder: every file added to it looks through it).
    row: Option<(Row, Counted<Packed<u8>>)>,
}

/// Stretches of the volume: where each begins (none: noughts), and how long it is.
type Row = Vec<(Option<u64>, u64)>;

impl Kept {
    /// These bytes were written at `at` (or, if not `done`, may have been in part): what's kept
    /// of there is changed with them, or let go of.
    fn written(&mut self, at: u64, d: &[u8], done: bool) {
        let end = at + d.len() as u64;
        // (What of a stretch from `place` on that's `long` was written over: from where in it,
        // to where, and from where in `d`.)
        let over = |place: u64, long: u64| {
            let (a, z) = (at.max(place), end.min(place + long));
            (a < z).then(|| ((a - place) as usize, (z - place) as usize, (a - at) as usize))
        };
        self.pieces.retain_mut(|(place, b)| match over(*place, b.0.len() as u64) {
            Some((a, z, from)) if done => {
                Counted::make_mut(b).0[a..z].copy_from_slice(&d[from..from + z - a]);
                true
            }
            other => other.is_none(),
        });
        let Some((row, b)) = &mut self.row else { return };
        let mut spoilt = false;
        let mut pos = 0;
        for &(place, long) in row.iter() {
            if let Some((a, z, from)) = place.and_then(|p| over(p, long)) {
                spoilt |= !done;
                if done {
                    Counted::make_mut(b).0[pos + a..pos + z].copy_from_slice(&d[from..from + z - a]);
                }
            }
            pos += long as usize;
        }
        if spoilt {
            self.row = None;
        }
    }
}

/// The volume, as a part reads it.
struct Drive<'a> {
    io: &'a mut VolumeIo,
    dev: &'a mut dyn BlockDev,
    kept: &'a mut Kept,
    disc: bool,
    /// Why the last reading or writing that went wrong did.
    problem: Option<FsError>,
    /// Up to where it may be written to (0: it's only being read), and the bytes of the
    /// file that's being added.
    writes: u64,
    data: &'a [u8],
}

/// A file being added a piece at a time (`Told::begin`): what the part keeps of it, and
/// where its bytes go (places and lengths, whole pieces of `unit` bytes).
pub struct Pending {
    len: u64,
    kept: Value,
    unit: u64,
    lies: Vec<(u64, u64)>,
}

/// How much is written in one go.
const AT_ONCE: usize = 1 << 20;

impl Drive<'_> {
    /// Whether the last thing done went well; if not, why is remembered.
    fn went(&mut self, r: Result<(), FsError>) -> Result<Value, String> {
        self.problem = r.err().or(self.problem);
        Ok(Value::Truth(r.is_ok()))
    }

    /// These bytes put on the volume; what's kept of what was there is changed with it.
    fn write(&mut self, at: u64, d: &[u8]) -> Result<(), FsError> {
        if !at.checked_add(d.len() as u64).is_some_and(|end| end <= self.writes) {
            return Err(if self.writes == 0 { FsError::ReadOnly } else { FsError::Corrupt });
        }
        let ss = self.io.sector;
        let r = if at % ss as u64 == 0 && d.len() % ss == 0 { self.io.write_sectors(self.dev, at / ss as u64, d) } else { self.io.write_at(self.dev, at, d) };
        self.kept.written(at, d, r.is_ok());
        r
    }

    /// Stretches of the volume read into one row of bytes (no more than are kept: the last row,
    /// if it's the same).
    fn read_row(&mut self, row: Row) -> Result<Option<Counted<Packed<u8>>>, FsError> {
        if let Some((had, b)) = &self.kept.row {
            if *had == row {
                return Ok(Some(b.clone()));
            }
        }
        let long = row.iter().fold(0u64, |a, r| a.saturating_add(r.1));
        if long > MOST {
            return Ok(None);
        }
        let ss = self.io.sector as u64;
        let mut out = Vec::with_capacity(long as usize);
        for &(place, n) in &row {
            let from = out.len();
            match place {
                None => out.resize(from + n as usize, 0),
                // (Whole sectors straight to where they're wanted.)
                Some(at) if at % ss == 0 && n % ss == 0 && !self.disc => {
                    at.checked_add(n).filter(|&e| e < 1 << 62).ok_or(FsError::Corrupt)?;
                    out.resize(from + n as usize, 0);
                    self.io.read_sectors(self.dev, at / ss, &mut out[from..])?;
                }
                Some(at) => out.extend(bytes_at(self.io, self.dev, at, n as usize, self.disc)?),
            }
        }
        let b = Counted::new(Packed(out));
        if long <= ROW_LONG {
            self.kept.row = Some((row, b.clone()));
        }
        Ok(Some(b))
    }

    /// The added file's bytes from `from` on put at `at`, `n` of them (noughts past its end).
    fn write_data(&mut self, at: u64, from: u64, n: u64) -> Result<(), FsError> {
        let data = self.data;
        let mut done = 0;
        while done < n {
            let piece = (n - done).min(AT_ONCE as u64) as usize;
            let rest = data.get((from + done) as usize..).unwrap_or(&[]);
            if rest.len() >= piece {
                self.write(at + done, &rest[..piece])?;
            } else {
                let mut buf = rest.to_vec();
                buf.resize(piece, 0);
                self.write(at + done, &buf)?;
            }
            done += piece as u64;
        }
        Ok(())
    }
}

impl Host for Drive<'_> {
    fn show(&mut self, line: &str) {
        kprintln!("{}", line);
    }

    fn kit(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        let number = |k: usize| args.get(k).map_or(0, Value::whole) as u64;
        match function {
            "read_drive" => {}
            "write_drive" => {
                let r = self.write(number(0), args.get(1).map_or(&[][..], Value::bytes));
                return self.went(r);
            }
            "write_data" => {
                let r = self.write_data(number(0), number(1), number(2));
                return self.went(r);
            }
            "read_stretches" => {
                let row = args.first().map_or(&[][..], Value::items).chunks_exact(2).map(|r| ((r[0].whole() != -1).then_some(r[0].whole() as u64), r[1].whole() as u64)).collect();
                return Ok(match self.read_row(row) {
                    Ok(b) => b.map_or(Value::Nothing, Value::Bytes),
                    Err(e) => {
                        self.problem = Some(e);
                        Value::Nothing
                    }
                });
            }
            "flush_drive" => {
                let r = self.dev.flush();
                return self.went(r);
            }
            _ => return Err(alloc::format!("`{}` is one of the `{}` sub-language's words, which a drive doesn't answer", function, kit)),
        }
        let (at, n) = (number(0), number(1) as usize);
        if let Some((_, b)) = self.kept.pieces.iter().find(|(place, b)| *place == at && b.0.len() == n) {
            return Ok(Value::Bytes(b.clone()));
        }
        if n as u64 > MOST {
            return Ok(Value::Nothing);
        }
        match bytes_at(self.io, self.dev, at, n, self.disc) {
            Ok(b) => {
                let b = Counted::new(Packed(b));
                if n <= KEPT_LONG {
                    if self.kept.pieces.len() == KEPT {
                        self.kept.pieces.pop_front();
                    }
                    self.kept.pieces.push_back((at, b.clone()));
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
    lost(args.first())?;
    drive.problem = None;
    parts::ask_with(part, function, args, drive).map_err(|why| wrong(&why, drive.problem))
}

/// A volume that a part couldn't give back after changing it (it ran out of memory) isn't asked
/// about again: there's nothing to ask about.
fn lost(volume: Option<&Value>) -> Result<(), FsError> {
    if matches!(volume, Some(Value::Nothing)) { Err(FsError::Io) } else { Ok(()) }
}

/// What went wrong, from what the part says of it: what it's sure of itself, then what the
/// drive said, and else that the volume isn't as it should be.
fn wrong(why: &str, problem: Option<FsError>) -> FsError {
    for (said, e) in [("it can't be written to", FsError::ReadOnly), ("it's full", FsError::Full), ("that name is there already", FsError::Exists), ("a name that can't be", FsError::Name), ("it's too big", FsError::TooBig)] {
        if why.ends_with(said) {
            return e;
        }
    }
    problem.unwrap_or(if why.ends_with("it can't be read") || why.ends_with("it can't be written") { FsError::Io } else { FsError::Corrupt })
}

fn text_value(t: &str) -> Value {
    Value::Text(Counted::new(String::from(t)))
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
    let loc = if place.is_empty() { vec![f[3].whole() as u64] } else { numbers(&f[4]) };
    let e = DirEntry::dir(core::mem::replace(&mut f[0], Value::Nothing).into_text(), f[3].whole() as u32);
    DirEntry { is_dir: f[1].truth(), size: f[2].whole() as u64, loc, mtime: f[5].whole() as u32, ..e }
}

fn numbers(v: &Value) -> Vec<u64> {
    v.items().iter().map(|n| n.whole() as u64).collect()
}

/// A file's or a folder's place, number and length, as the part's functions take them.
fn place_of(e: &DirEntry) -> Vec<Value> {
    vec![Value::of_items(e.loc.iter().map(|&n| Value::Whole(n as i64)).collect()), Value::Whole(e.first_cluster as i64), Value::Whole(e.size as i64)]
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
    let mut drive = Drive { io: &mut io, dev, kept: &mut Kept::default(), disc, problem: None, writes: 0, data: &[] };
    ask(part, "recognised", Vec::new(), &mut drive).is_ok_and(|v| v.truth())
}

/// A question about a whole drive, from its first block on, asked of a part (the partition
/// tables': `fs::part`).
pub fn of_drive(part: &str, function: &str, args: Vec<Value>, dev: &mut dyn BlockDev) -> Result<Value, FsError> {
    let mut io = VolumeIo::new(0, dev.block_size());
    let mut drive = Drive { io: &mut io, dev, kept: &mut Kept::default(), disc: false, problem: None, writes: 0, data: &[] };
    ask(part, function, args, &mut drive)
}

/// Make `blocks` of a drive's blocks from `start` on an empty exFAT volume.
pub fn format(dev: &mut dyn BlockDev, start: u64, blocks: u64, label: &str, serial: u32) -> Result<(), FsError> {
    let block = dev.block_size();
    let mut io = VolumeIo::new(start, block);
    let mut drive = Drive { io: &mut io, dev, kept: &mut Kept::default(), disc: false, problem: None, writes: blocks * block as u64, data: &[] };
    let args = vec![Value::Whole(start as i64), Value::Whole(blocks as i64), Value::Whole(block as i64), text_value(label), Value::Whole(serial as i64)];
    ask("exfat", "formatted", args, &mut drive).map(|_| ())
}

impl Told {
    /// The volume at device block `start` (`blocks` of the drive's long, as far as is known)
    /// opened by `part`: the file system, how its sectors are read, its name and its bytes.
    pub fn mount(part: &'static str, disc: bool, dev: &mut dyn BlockDev, start: u64, blocks: u64) -> Option<(Told, VolumeIo, String, u64)> {
        let mut io = sectors(dev, start, disc)?;
        let long = (blocks as u128 * dev.block_size() as u128 / io.sector as u128) as i64;
        let mut kept = Kept::default();
        let mut drive = Drive { io: &mut io, dev, kept: &mut kept, disc, problem: None, writes: 0, data: &[] };
        let block = drive.dev.block_size() as i64;
        let m = ask(part, "mounted", vec![Value::Whole(long), Value::Whole(block)], &mut drive).ok().filter(|m| !matches!(m, Value::Nothing))?;
        let said = text(&m, 4);
        if !said.is_empty() {
            kprintln!("{}", said);
        }
        let size = whole(&m, 2) as u64;
        let told = Told { part, volume: m.field(0)?.clone(), root: entry_of(m.field(3)?.clone()), disc, sure: !matches!(part, "ntfs" | "mac"), last: None, piece: None, free: None, size, refusal: String::new(), ahead: None, kept, written: false };
        Some((told, io, text(&m, 1), size))
    }

    pub fn root(&self) -> DirEntry {
        self.root.clone()
    }

    fn ask(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, function: &str, of: Option<&DirEntry>, more: &[i64]) -> Result<Value, FsError> {
        let mut args = vec![self.volume.clone()];
        if let Some(e) = of {
            args.extend(place_of(e));
        }
        args.extend(more.iter().map(|&n| Value::Whole(n)));
        self.said(io, dev, function, args)
    }

    /// Any of the part's functions that only read, handed just these.
    pub(super) fn said(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, function: &str, args: Vec<Value>) -> Result<Value, FsError> {
        let mut drive = Drive { io, dev, kept: &mut self.kept, disc: self.disc, problem: None, writes: 0, data: &[] };
        ask(self.part, function, args, &mut drive)
    }

    /// Which of a part's several kinds it is (Linux's: 2, 3 or 4).
    pub fn kind(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> i64 {
        self.ask(io, dev, "kind", None, &[]).map_or(0, |v| v.whole())
    }

    /// Whether Theos may add files here, asked of the part now (`refusal` has what it said).
    pub fn look_at_writing(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Option<&str> {
        self.refusal = self.ask(io, dev, "refused", None, &[]).map_or(String::from("can't be read"), |v| String::from(v.text()));
        self.refusal()
    }

    pub fn refusal(&self) -> Option<&str> {
        (!self.refusal.is_empty()).then_some(&self.refusal)
    }

    /// One of the part's functions that write: `more` after the volume, which may come back
    /// changed; `data`, the bytes of a file that's added.
    fn change(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, function: &str, more: Vec<Value>, data: &[u8]) -> Result<Value, FsError> {
        lost(Some(&self.volume))?;
        (self.last, self.piece, self.ahead, self.free) = (None, None, None, None);
        self.written = true;
        // (Handed over, not shared: what the volume keeps of itself, such as a map of what's in
        // use, is changed where it is.)
        let mut args = vec![core::mem::replace(&mut self.volume, Value::Nothing)];
        args.extend(more);
        let mut drive = Drive { io, dev, kept: &mut self.kept, disc: self.disc, problem: None, writes: self.size, data };
        let (said, volume) = parts::change_with(self.part, function, args, &mut drive);
        let problem = drive.problem;
        if let Some(v) = volume {
            self.volume = v;
        }
        if self.part == "exfat" {
            self.free = parts::ask_values(self.part, "free", vec![self.volume.clone()]).map(|v| v.whole() as u64);
        }
        said.map_err(|why| wrong(&why, problem))
    }

    /// Add a file (`data`), or with None a folder, called `name` to folder `dir`.
    pub fn create(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, data: Option<&[u8]>, now: u32) -> Result<DirEntry, FsError> {
        let mut more = place_of(dir);
        more.extend([text_value(name), Value::Whole(data.map_or(0, <[u8]>::len) as i64), Value::Truth(data.is_none()), Value::Whole(now as i64)]);
        Ok(entry_of(self.change(io, dev, "added", more, data.unwrap_or(&[]))?))
    }

    /// Start adding a file of `len` bytes a piece at a time: its space is taken now, its name
    /// put in its folder by `finish`.
    pub fn begin(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str, len: u64, now: u32) -> Result<Pending, FsError> {
        let mut more = place_of(dir);
        more.extend([text_value(name), Value::Whole(len as i64), Value::Whole(now as i64)]);
        let kept = self.change(io, dev, "begun", more, &[])?;
        let lies = kept.field(0).map_or(&[][..], Value::items).chunks_exact(2).map(|r| (r[0].whole() as u64, r[1].whole() as u64)).collect();
        Ok(Pending { len, unit: whole(&kept, 1) as u64, lies, kept })
    }

    /// Write `data` at `offset` (whole pieces) of a file started with `begin`.
    pub fn write_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: &Pending, offset: u64, data: &[u8]) -> Result<(), FsError> {
        let end = offset.saturating_add((data.len() as u64).next_multiple_of(p.unit.max(1)));
        if p.unit == 0 || offset % p.unit != 0 || offset + data.len() as u64 > p.len || end > p.lies.iter().map(|r| r.1).sum() {
            return Err(FsError::Io);
        }
        let mut drive = Drive { io, dev, kept: &mut self.kept, disc: false, problem: None, writes: self.size, data };
        let mut at = 0; // where in the file each stretch starts
        for &(place, long) in &p.lies {
            let (a, z) = (offset.max(at), end.min(at + long));
            if a < z {
                drive.write_data(place + (a - at), a - offset, z - a)?;
            }
            at += long;
        }
        Ok(())
    }

    /// Put a file started with `begin` into its folder; or give its space back.
    pub fn finish(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: Pending, now: u32) -> Result<DirEntry, FsError> {
        Ok(entry_of(self.change(io, dev, "finished", vec![p.kept, Value::Whole(now as i64)], &[])?))
    }

    pub fn abort(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, p: Pending) -> Result<(), FsError> {
        self.change(io, dev, "aborted", vec![p.kept], &[]).map(|_| ())
    }

    // (What follows only some of them do: exFAT, and the last two FAT.)

    /// What's needed before anything's changed read in (exFAT's map of what's in use).
    pub fn make_ready(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev) -> Result<(), FsError> {
        self.change(io, dev, "made_ready", Vec::new(), &[]).map(|_| ())
    }

    /// How much is free, as far as it's known without reading (0: it isn't).
    pub fn free_known(&self) -> u64 {
        self.free.unwrap_or(0)
    }

    /// How long the pieces are that a file's space is counted in.
    pub fn cluster_bytes(&self) -> u64 {
        parts::ask_values(self.part, "cluster_long", vec![self.volume.clone()]).map_or(0, |v| v.whole() as u64)
    }

    /// Delete a file or an empty folder; or (`all`) a folder with everything in it.
    pub fn delete(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, e: &DirEntry, all: bool) -> Result<(), FsError> {
        let mut more = place_of(e);
        more.push(Value::Truth(e.is_dir));
        self.change(io, dev, if all { "cleared" } else { "deleted" }, more, &[]).map(|_| ())
    }

    /// Rename an entry, or move it into another folder, or both.
    pub fn relink(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, e: &DirEntry, dest: &DirEntry, name: &str, now: u32) -> Result<DirEntry, FsError> {
        let mut more = place_of(e);
        more.push(Value::Truth(e.is_dir));
        more.extend(place_of(dest));
        more.extend([text_value(name), Value::Whole(now as i64)]);
        let loc = numbers(&self.change(io, dev, "relinked", more, &[])?);
        Ok(DirEntry { name: String::from(name), loc, ..e.clone() })
    }

    /// Look the volume over; `repair`: put right what can be.
    pub fn check(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, repair: bool) -> Result<CheckReport, FsError> {
        self.kept = Kept::default();
        let v = self.change(io, dev, "checked", vec![Value::Truth(repair)], &[])?;
        Ok(CheckReport {
            files: whole(&v, 0) as usize,
            folders: whole(&v, 1) as usize,
            leaked_bytes: whole(&v, 2) as u64,
            unmarked: whole(&v, 3) as usize,
            problems: v.field(4).map_or(&[][..], Value::items).iter().map(|p| String::from(p.text())).collect(),
            repaired: v.field(5).is_some_and(Value::truth),
        })
    }

    /// Write `data` over part of a file where it already lies (whole clusters from `offset`
    /// on): it keeps its length and its place, and nothing else on the volume is written. For
    /// a file that's kept to be written over.
    pub fn overwrite_part(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, file: &DirEntry, offset: u64, data: &[u8]) -> Result<(), FsError> {
        let unit = self.cluster_bytes().max(1);
        let end = offset + data.len() as u64;
        if offset % unit != 0 || data.len() as u64 % unit != 0 || end > file.size.next_multiple_of(unit) {
            return Err(FsError::Io);
        }
        let lies = self.lies(io, dev, file)?;
        let r = self.write_over(io, dev, &lies, unit, offset, data);
        self.last = Some((which(file), lies));
        r
    }

    fn write_over(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, lies: &Lies, unit: u64, offset: u64, data: &[u8]) -> Result<(), FsError> {
        let Lies::There(runs) = lies else { return Err(FsError::Corrupt) };
        let end = offset + data.len() as u64;
        let mut at = 0;
        // (Where all of it goes first: a file with some of it missing is left as it was.)
        let mut to = Vec::new();
        for &(place, long) in runs {
            // (The last may end part way through a cluster, all of which is the file's.)
            let past = (at + long).next_multiple_of(unit);
            let (a, z) = (offset.max(at), end.min(past));
            if a < z {
                if place == Some(UNREAD) {
                    return Err(FsError::Io);
                }
                let from = place.and_then(|p| p.checked_add(a - at)).filter(|p| p.checked_add(z - a).is_some_and(|e| e <= self.size)).ok_or(FsError::Corrupt)?;
                to.push((from, a - offset, z - a));
            }
            at = past;
        }
        let mut drive = Drive { io, dev, kept: &mut self.kept, disc: false, problem: None, writes: self.size, data };
        to.into_iter().try_for_each(|(place, from, n)| drive.write_data(place, from, n))
    }

    /// Delete a file by its name (false: there's none), and give one file another's bytes and
    /// be rid of the other: Theos's own boot files.
    pub fn delete_named(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, name: &str) -> Result<bool, FsError> {
        let mut more = place_of(dir);
        more.push(text_value(name));
        Ok(self.change(io, dev, "deleted", more, &[])?.truth())
    }

    pub fn swap_in(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry, target: &str, source: &str) -> Result<(), FsError> {
        let mut more = place_of(dir);
        more.extend([text_value(target), text_value(source)]);
        self.change(io, dev, "swapped", more, &[]).map(|_| ())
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

    /// What a folder has in it. (As it is on the drive: nothing that's kept from writing to it is
    /// taken for that, so who writes a file and looks for it sees what was written.)
    pub fn list(&mut self, io: &mut VolumeIo, dev: &mut dyn BlockDev, dir: &DirEntry) -> Result<Vec<DirEntry>, FsError> {
        if core::mem::take(&mut self.written) {
            self.kept = Kept::default();
        }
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
                            Some(UNREAD) => return Err(FsError::Io),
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
        if self.sure && offset >= file.size {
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
        if self.sure && file.size == 0 {
            return Ok(Vec::new());
        }
        let lies = self.lies(io, dev, file)?;
        let size = lies.size();
        self.last = Some((which(file), lies));
        if size > super::MAX_FILE {
            return Err(FsError::TooBig);
        }
        self.read_part(io, dev, file, 0, size as usize)
    }
}
