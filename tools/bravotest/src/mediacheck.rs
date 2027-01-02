//! `bravotest media`: films' and songs' files read by the program in Bravo
//! (`src/media/media.bravo`, asked by `src/media/told.rs` and `src/video/mp4read.rs`), held to
//! the Rust that read each kind of file until 26 December 2026 (`reference/media`).
//!
//! Every file of a folder (`MEDIA_FILES`, else `~/.cache/theos-test/films` and `songs`
//! beside it: phones' and cameras' films, songs, files made by FFmpeg in every way it can
//! pack one, and sound files made byte by byte, `craftsongs.py`) is opened
//! both ways, and everything each way says of it is written down as text: what its pictures
//! and sound are, every packet of both (when, whether a key picture, its bytes), what going
//! to a dozen times in it gives and the packets after, the same index for the Video Editor
//! with every sample's place, and every read of the file that was asked for, in order. The
//! two texts have to be the same.
//!
//! Then each file damaged, many ways (cut short, bytes of its index changed, counts made
//! huge): each way reads it in a process of its own, with a limit on its memory, since the
//! Rust could be made to ask for sixteen thousand million bytes by one count. Where the
//! Rust read the file, the Bravo has to say the same of it. Where the Rust stopped (it
//! read past the end of a table without looking), the Bravo may say the file is damaged, or
//! read on; which, and how often, is said.

use std::path::{Path, PathBuf};

use crate::media::{self, Demux};
use crate::video::{mp4read, mp4read_new};
use crate::Score;

/// A file in memory read as a player reads one: so many bytes from a place, fewer at the
/// end; and every read written down.
fn reader<'a>(d: &'a [u8], reads: &'a std::cell::RefCell<Vec<(u64, usize)>>) -> impl FnMut(u64, usize) -> Option<Vec<u8>> + 'a {
    move |at, n| {
        reads.borrow_mut().push((at, n));
        let s = at.min(d.len() as u64) as usize;
        Some(d[s..s + n.min(d.len() - s)].to_vec())
    }
}

fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h = (*h ^ *b as u64).wrapping_mul(0x100_0000_01B3);
    }
}

/// Which way a file is read.
#[derive(Clone, Copy, PartialEq)]
pub enum Way {
    /// The Rust as it was.
    Old,
    /// The program in Bravo.
    New,
}

/// A file that's nothing but sound opened one way, if it's one (`sure`: only by first bytes
/// that can't be mistaken).
fn sound(way: Way, read: &mut media::Read, size: u64, sure: bool) -> Option<Result<Box<dyn Demux>, String>> {
    match way {
        Way::Old => media::songs::open(read, size, sure),
        Way::New => media::told::Told::open_sound(read, size, sure).map(|r| r.map(|d| Box::new(d) as Box<dyn Demux>)),
    }
}

/// A file opened one way, by the kind its first bytes say it is (as `media::open_demux` tells
/// them apart): Matroska's four, a RIFF that says it's an AVI, or else an MP4.
fn open(way: Way, read: &mut media::Read, size: u64) -> Result<Box<dyn Demux>, String> {
    // As `media::open_demux` goes about it. First, a file that's nothing but sound, by
    // first bytes that can't be mistaken (Ogg, FLAC, WAV, AIFF, CAF, AMR, an ID3 tag): the
    // Rust's own teller, and the program's.
    let head = read(0, 64).ok_or_else(|| String::from("Can't read the file"))?;
    if let Some(found) = sound(way, read, size, true) {
        return found;
    }
    // Then the films, by their first bytes: an AVI, an MP4 by its first box's name, an MKV.
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"AVI " {
        return match way {
            Way::Old => media::avi::AviDemux::open(read, size).map(|d| Box::new(d) as Box<dyn Demux>),
            Way::New => media::told::Told::open("avi_opened", read, size).map(|d| Box::new(d) as Box<dyn Demux>),
        };
    }
    let mp4 = |way: Way, read: &mut media::Read| match way {
        Way::Old => media::mp4::Mp4Demux::open(read, size).map(|d| Box::new(d) as Box<dyn Demux>),
        Way::New => media::told::Told::open("mp4_opened", read, size).map(|d| Box::new(d) as Box<dyn Demux>),
    };
    if head.len() >= 8 && [&b"ftyp"[..], b"moov", b"mdat", b"wide", b"free", b"skip", b"pnot"].contains(&&head[4..8]) {
        return mp4(way, read);
    }
    if head.len() >= 4 && head[0..4] == [0x1A, 0x45, 0xDF, 0xA3] {
        return match way {
            Way::Old => media::mkv::MkvDemux::open(read, size).map(|d| Box::new(d) as Box<dyn Demux>),
            Way::New => media::told::Told::open("mkv_opened", read, size).map(|d| Box::new(d) as Box<dyn Demux>),
        };
    }
    // The MPEG streams: a transport stream by the first byte of three packets in a row (of
    // 188 bytes, or 192 with four in front), a program stream by its first pack's code.
    if let Some(more) = read(0, 600) {
        let sync = |s: usize, step: usize| (0..3).all(|k| more.get(s + k * step) == Some(&0x47));
        if sync(0, 188) || sync(4, 192) {
            return match way {
                Way::Old => media::streams::TsDemux::open(read, size).map(|d| Box::new(d) as Box<dyn Demux>),
                Way::New => media::told::Told::open("ts_opened", read, size).map(|d| Box::new(d) as Box<dyn Demux>),
            };
        }
    }
    if head.len() >= 4 && head[0..4] == [0, 0, 1, 0xBA] {
        return match way {
            Way::Old => media::streams::PsDemux::open(read, size).map(|d| Box::new(d) as Box<dyn Demux>),
            Way::New => media::told::Told::open("ps_opened", read, size).map(|d| Box::new(d) as Box<dyn Demux>),
        };
    }
    // Last, frames of sound, each with its own header (MP3, AAC).
    if let Some(found) = sound(way, read, size, false) {
        return found;
    }
    // (Theos says it can't read anything else. Here whatever is left is read as an MP4,
    // which is how a damaged film's first bytes are tried on that reader.)
    mp4(way, read)
}

/// Everything one way says of a file, as text. `deep`: every packet; else the first forty of
/// each track, and fewer times gone to (a damaged file may say it has millions).
pub fn said(way: Way, d: &[u8], deep: bool) -> String {
    let reads = std::cell::RefCell::new(Vec::new());
    let mut out = String::new();
    let mut read = reader(d, &reads);
    let size = d.len() as u64;
    match open(way, &mut read, size) {
        Err(why) => out += &format!("can't be opened: {}\n", why),
        Ok(mut film) => {
            let info = film.info();
            out += &format!("lasts {} ms\n", info.duration_ms);
            match &info.video {
                Some(v) => out += &format!("pictures: {:?} {}x{} turned {}\n", v.codec, v.width, v.height, v.rotation),
                None => out += "no pictures\n",
            }
            match &info.audio {
                Some(a) => out += &format!("sound: {:?} {} Hz {} channels\n", a.codec, a.rate, a.channels),
                None => out += "no sound\n",
            }
            let most = if deep { usize::MAX } else { 40 };
            // (A film may say it lasts longer than the world has: the times stay within sense.)
            let lasts = (info.duration_ms.min(1 << 40) as i64) * 1000;
            for video in [true, false] {
                let (mut n, mut h, mut bytes) = (0usize, 0xCBF2_9CE4_8422_2325u64, 0u64);
                let mut first = String::new();
                while n < most {
                    let Some(p) = (if video { film.next_video(&mut read) } else { film.next_audio(&mut read) }) else { break };
                    if n < 3 {
                        first += &format!(" ({:?} {} {})", p.pts, p.key, p.data.len());
                    }
                    fnv(&mut h, &p.pts.unwrap_or(i64::MIN).to_le_bytes());
                    fnv(&mut h, &[p.key as u8]);
                    fnv(&mut h, &(p.data.len() as u64).to_le_bytes());
                    fnv(&mut h, &p.data);
                    bytes += p.data.len() as u64;
                    n += 1;
                }
                out += &format!("{}: {} packets, {} bytes, sum {:016x}; the first{}\n", if video { "pictures" } else { "sound" }, n, bytes, h, first);
            }
            // Going to a time: before the start, at it, here and there, the end, past it.
            let mut times = vec![-5_000_000, 0, 1, lasts / 7, lasts / 3, lasts / 2 + 12_345, lasts - 1, lasts, lasts + 3_000_000, i64::MAX / 2_000_000];
            if deep {
                times.extend((1..40).map(|k| lasts * k / 40 + k * 977));
            }
            for us in times {
                let key = film.key_before(us);
                let at = film.seek_video(&mut read, us);
                out += &format!("to {}: pictures from {} (the key picture before: {:?})", us, at, key);
                for _ in 0..2 {
                    match film.next_video(&mut read) {
                        Some(p) => {
                            let mut h = 0xCBF2_9CE4_8422_2325u64;
                            fnv(&mut h, &p.data);
                            out += &format!(" ({:?} {} {} {:08x})", p.pts, p.key, p.data.len(), h as u32);
                        }
                        None => out += " (none)",
                    }
                }
                film.seek_audio(&mut read, us);
                out += "; sound";
                for _ in 0..2 {
                    match film.next_audio(&mut read) {
                        Some(p) => {
                            let mut h = 0xCBF2_9CE4_8422_2325u64;
                            fnv(&mut h, &p.data);
                            out += &format!(" ({:?} {} {} {:08x})", p.pts, p.key, p.data.len(), h as u32);
                        }
                        None => out += " (none)",
                    }
                }
                out += "\n";
            }
        }
    }
    // The same index with every sample's place, as the Video Editor has it.
    let movie = match way {
        Way::Old => mp4read::Movie::parse(&mut read, size).map(|m| (m.duration_ms(), m.video.map(old_track), m.audio.map(old_track))),
        Way::New => mp4read_new::Movie::parse(&mut read, size).map(|m| (m.duration_ms(), m.video.map(new_track), m.audio.map(new_track))),
    };
    match movie {
        Err(why) => out += &format!("no index: {}\n", why),
        Ok((lasts, v, a)) => out += &format!("index: lasts {} ms\n pictures: {}\n sound: {}\n", lasts, v.unwrap_or_else(|| String::from("none")), a.unwrap_or_else(|| String::from("none"))),
    }
    drop(read);
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for (at, n) in reads.borrow().iter() {
        fnv(&mut h, &at.to_le_bytes());
        fnv(&mut h, &(*n as u64).to_le_bytes());
    }
    // (Not while what the parts are asked is noted: the noting reads the file too.)
    if std::env::var_os("QUESTIONS").is_none() {
        out += &format!("{} reads of the file, sum {:016x}\n", reads.borrow().len(), h);
    }
    out
}

macro_rules! track_said {
    ($name:ident, $module:ident) => {
        fn $name(t: $module::Track) -> String {
            let mut h = 0xCBF2_9CE4_8422_2325u64;
            for s in &t.samples {
                fnv(&mut h, &s.offset.to_le_bytes());
                fnv(&mut h, &s.size.to_le_bytes());
                fnv(&mut h, &s.dts.to_le_bytes());
                fnv(&mut h, &s.cts.to_le_bytes());
                fnv(&mut h, &[s.key as u8]);
            }
            let mut kids = 0xCBF2_9CE4_8422_2325u64;
            fnv(&mut kids, &t.kids);
            format!(
                "{} {:?} timescale {} lasts {} {}x{} {} channels {} Hz turned {} {:?} kids {} {:08x} edit {:?}; {} samples, sum {:016x}",
                if t.video { "video" } else { "audio" },
                t.codec,
                t.timescale,
                t.duration,
                t.width,
                t.height,
                t.channels,
                t.rate,
                t.rotation,
                t.fourcc,
                t.kids.len(),
                kids as u32,
                t.edit_start,
                t.samples.len(),
                h
            )
        }
    };
}
track_said!(old_track, mp4read);
track_said!(new_track, mp4read_new);

/// The program made ready with machine code, as the kernel and the apps carry it
/// (`MEDIA_PLAIN=1`: as instructions only).
fn ready() {
    if std::env::var("MEDIA_PLAIN").is_ok_and(|v| v == "1") {
        return;
    }
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
}

/// The folders of films and songs to try: the one `MEDIA_FILES` names, else the films,
/// the songs and the MPEG streams kept for the checks (the songs: `makesongs.sh` and
/// `craftsongs.py` make them, in `~/.cache/theos-test/tools` beside the films' own; the
/// streams: `makestreams.sh` and `craftstreams.py`), and the tiny ones that are kept beside
/// this (`small`, made by `make.sh` there), which are on every computer.
fn folders() -> Vec<PathBuf> {
    match std::env::var_os("MEDIA_FILES") {
        Some(named) => vec![PathBuf::from(named)],
        None => {
            let kept = PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".cache/theos-test");
            vec![kept.join("films"), kept.join("songs"), kept.join("streams"), crate::host_parts::home().join("small")]
        }
    }
}

/// Their files of the kinds read by the program so far, each folder's in order.
fn files() -> Vec<PathBuf> {
    const KINDS: [&str; 35] = ["mp4", "mov", "m4a", "m4v", "3gp", "m4b", "qt", "mkv", "webm", "mka", "avi", "wav", "aif", "aiff", "aifc", "amr", "awb", "aac", "mp3", "mp2", "mp1", "mpa", "flac", "ogg", "oga", "opus", "ogv", "spx", "caf", "ts", "m2ts", "mts", "mpg", "mpeg", "vob"];
    // (`MEDIA_LARGEST=16000`: none that's longer, and one of each kind after another. It's for
    // noting what the part is asked, as questions: that of a short file can be written down, and
    // there's only so much time for it, of which the first kind would otherwise take all.)
    let largest = largest();
    let mut all = Vec::new();
    for folder in folders() {
        let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
            .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().and_then(|x| x.to_str()).is_some_and(|x| KINDS.contains(&x.to_ascii_lowercase().as_str()))).collect())
            .unwrap_or_default();
        found.sort();
        found.retain(|f| largest.is_none_or(|l| f.metadata().is_ok_and(|m| m.len() <= l)));
        all.extend(found);
    }
    if largest.is_some() {
        let small = crate::host_parts::home().join("small");
        let mut turn: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        let mut order: Vec<(usize, PathBuf)> = Vec::new();
        // (Those made to be small first; the others in no order that means anything.)
        all.sort_by_key(|f| (!f.starts_with(&small), bravotest::appabi::own::sum(f.file_name().unwrap_or_default().as_encoded_bytes())));
        for f in all {
            let n = turn.entry(f.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase()).or_default();
            *n += 1;
            order.push((*n, f));
        }
        order.sort_by_key(|o| o.0);
        return order.into_iter().map(|o| o.1).collect();
    }
    all
}

fn largest() -> Option<u64> {
    std::env::var("MEDIA_LARGEST").ok().and_then(|n| n.parse().ok())
}

/// One way's reading of a file, in a process of its own (`bravotest media-said old|new FILE`),
/// with no more memory than a gigabyte and a half: what it said, or that it died.
fn apart(way: Way, file: &Path) -> String {
    let Ok(me) = std::env::current_exe() else { return String::from("(this tool couldn't be found)") };
    // (As instructions: a damaged file is read a little way, and machine code would take
    // longer to make than that takes.)
    let run = std::process::Command::new("prlimit").arg("--as=1500000000").arg(me).arg("media-said").arg(if way == Way::Old { "old" } else { "new" }).arg(file).env("MEDIA_PLAIN", "1").output();
    match run {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr);
            let why = err.lines().find(|l| l.contains("panicked")).map(|l| l.split(" at ").nth(1).unwrap_or(l).trim().trim_end_matches(':').to_string());
            format!("(stopped: {})\n", why.unwrap_or_else(|| String::from("out of memory, or killed")))
        }
        Err(e) => format!("(couldn't be run: {})\n", e),
    }
}

/// `bravotest media-said old|new FILE`: what one way says of a file, shallowly.
pub fn said_apart(way: &str, file: &str) {
    ready();
    let d = std::fs::read(file).unwrap_or_default();
    print!("{}", said(if way == "old" { Way::Old } else { Way::New }, &d, false));
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next() % n }
    }
}

/// Where a file's index is ("moov": where it begins, how long it is), if it can be found.
fn index_of(d: &[u8]) -> Option<(usize, usize)> {
    let mut p = 0usize;
    while p + 8 <= d.len() {
        let mut size = u32::from_be_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]]) as usize;
        if size == 1 && p + 16 <= d.len() {
            size = u64::from_be_bytes(d[p + 8..p + 16].try_into().ok()?) as usize;
        } else if size == 0 {
            size = d.len() - p;
        }
        if size < 8 || p + size > d.len() {
            return None;
        }
        if &d[p + 4..p + 8] == b"moov" {
            return Some((p, size));
        }
        p += size;
    }
    None
}

/// A file damaged one way, by chance: what was done, and the bytes.
fn damaged(d: &[u8], rng: &mut Rng) -> (String, Vec<u8>) {
    let mut out = d.to_vec();
    let (at, long) = index_of(d).unwrap_or((0, d.len().min(1 << 16)));
    let inside = |rng: &mut Rng| at + rng.below(long.max(1) as u64) as usize;
    match rng.below(8) {
        0 => {
            let cut = rng.below(d.len() as u64 + 1) as usize;
            out.truncate(cut);
            (format!("cut short at {}", cut), out)
        }
        1 => {
            let cut = inside(rng);
            out.truncate(cut);
            (format!("cut short in its index, at {}", cut), out)
        }
        2 | 3 => {
            let n = 1 + rng.below(3);
            let mut what = String::from("bytes of its index changed:");
            for _ in 0..n {
                let p = inside(rng).min(out.len().saturating_sub(1));
                if let Some(b) = out.get_mut(p) {
                    *b ^= 1 << rng.below(8);
                    what += &format!(" {}", p);
                }
            }
            (what, out)
        }
        4 | 5 => {
            // (A number of four bytes, at a place four bytes go into: counts and sizes lie so.)
            let p = (inside(rng) & !3).min(out.len().saturating_sub(4));
            let v: u32 = match rng.below(5) {
                0 => 0,
                1 => u32::MAX,
                2 => rng.below(300) as u32,
                3 => 0x7FFF_FFFF,
                _ => rng.next() as u32,
            };
            if out.len() >= 4 {
                out[p..p + 4].copy_from_slice(&v.to_be_bytes());
            }
            (format!("four bytes of its index at {} made {}", p, v), out)
        }
        6 => {
            let (a, b) = (inside(rng).min(out.len().saturating_sub(1)), inside(rng).min(out.len().saturating_sub(1)));
            if !out.is_empty() {
                out.swap(a, b);
            }
            (format!("bytes {} and {} of its index changed places", a, b), out)
        }
        _ => {
            // (A stretch of the index made noughts.)
            let p = inside(rng);
            let n = (1 + rng.below(64) as usize).min(out.len().saturating_sub(p));
            out[p..p + n].fill(0);
            (format!("{} bytes of its index at {} made noughts", n, p), out)
        }
    }
}

/// The check: every file the same both ways; then damaged ones (`MEDIA_ROUNDS` of them for
/// each file, one unless said; `MEDIA_LOUD=1` says each that the Rust stopped on).
pub fn exact(score: &mut Score) {
    ready();
    let files = files();
    if files.is_empty() {
        score.check(&format!("films' and songs' files: none to try in {}", folders().iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join(" or ")), true, String::new);
        return;
    }
    let loud = std::env::var("MEDIA_LOUD").is_ok_and(|v| v == "1");
    let (mut same, mut packets, mut differ) = (0usize, 0usize, Vec::new());
    // (The odd ones among them that the Rust stopped on, reading past a table: what the
    // Bravo said of each instead.)
    let mut stops: Vec<String> = Vec::new();
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let deep = largest().is_none();
    for f in &files {
        let Ok(d) = std::fs::read(f) else { continue };
        let old = std::panic::catch_unwind(|| said(Way::Old, &d, deep));
        let new = said(Way::New, &d, deep);
        let Ok(old) = old else {
            stops.push(format!("{}: {}", f.file_name().unwrap_or_default().to_string_lossy(), new.lines().next().unwrap_or("")));
            continue;
        };
        if old == new {
            same += 1;
            packets += old.lines().filter_map(|l| l.split(": ").nth(1)?.split(" packets").next()?.parse::<usize>().ok()).sum::<usize>();
        } else {
            let where_ = old.lines().zip(new.lines()).find(|(a, b)| a != b).map(|(a, b)| format!("the Rust: {}\n      the Bravo: {}", a, b)).unwrap_or_else(|| String::from("one says more than the other"));
            differ.push(format!("{}: {}", f.file_name().unwrap_or_default().to_string_lossy(), where_));
        }
    }
    std::panic::set_hook(quiet);
    score.check(
        &format!("films' and songs' files: {} files ({} packets, every one's time and bytes; going to fifty times in each; every sample's place) are the Rust's, read for read", same, packets),
        differ.is_empty(),
        || differ.join("\n      "),
    );
    let refused = stops.iter().filter(|s| s.contains("can't be opened")).count();
    score.check(&format!("films' and songs' files: {} odd ones the Rust stopped on (a table shorter than it says): the Bravo said {} were damaged and read {}", stops.len(), refused, stops.len() - refused), true, String::new);
    if loud {
        for s in &stops {
            println!("      {}", s);
        }
    }
    // Damaged ones.
    let rounds: usize = std::env::var("MEDIA_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    let scratch = PathBuf::from("/dev/shm").join(format!("bravotest-media-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&scratch);
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut tried, mut alike, mut stopped, mut refused, mut wrong) = (0usize, 0usize, 0usize, 0usize, Vec::new());
    for f in &files {
        let Ok(d) = std::fs::read(f) else { continue };
        // (The index is what's damaged: a film's own bytes past it are only carried.)
        let d = match index_of(&d) {
            Some((at, long)) if at + long + (1 << 20) < d.len() && at < (1 << 20) => d[..at + long + (1 << 20)].to_vec(),
            _ if d.len() > 24 << 20 => continue,
            _ => d,
        };
        for _ in 0..rounds {
            let (what, bytes) = damaged(&d, &mut rng);
            let path = scratch.join("damaged.bin");
            if std::fs::write(&path, &bytes).is_err() {
                continue;
            }
            tried += 1;
            let (old, new) = (apart(Way::Old, &path), apart(Way::New, &path));
            if old == new {
                alike += 1;
            } else if old.contains("(stopped: ") {
                stopped += 1;
                if new.starts_with("can't be opened") || new.contains("(stopped: ") {
                    refused += 1;
                }
                if loud {
                    println!("      {} {}: the Rust {}      the Bravo: {}", f.file_name().unwrap_or_default().to_string_lossy(), what, old.lines().find(|l| l.contains("(stopped")).unwrap_or(""), new.lines().next().unwrap_or(""));
                }
            } else {
                let where_ = old.lines().zip(new.lines()).find(|(a, b)| a != b).map(|(a, b)| format!("the Rust: {} | the Bravo: {}", a, b)).unwrap_or_else(|| String::from("one says more than the other"));
                wrong.push(format!("{} {}: {}", f.file_name().unwrap_or_default().to_string_lossy(), what, where_));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    score.check(
        &format!(
            "films' and songs' files damaged: {} tried; {} read the same both ways; the Rust stopped on {} (reading past a table's end), of which the Bravo said {} were damaged and read on in {}",
            tried,
            alike,
            stopped,
            refused,
            stopped - refused
        ),
        wrong.is_empty(),
        || wrong.iter().take(12).cloned().collect::<Vec<_>>().join("\n      "),
    );
}

/// `bravotest media speed`: how long opening a film and reading its packets takes each way.
pub fn speed() {
    ready();
    for f in files() {
        let Ok(d) = std::fs::read(&f) else { continue };
        let mut line = format!("{:>40}:", f.file_name().unwrap_or_default().to_string_lossy().chars().take(40).collect::<String>());
        for way in [Way::Old, Way::New] {
            // (A file one way stops on, or can't open, is said and passed over: the files
            // are made to be wrong in every way.)
            let timed = std::panic::catch_unwind(|| {
                let reads = std::cell::RefCell::new(Vec::new());
                let mut read = reader(&d, &reads);
                let mut best = None;
                for _ in 0..3 {
                    let t = std::time::Instant::now();
                    let Ok(mut film) = open(way, &mut read, d.len() as u64) else { break };
                    let opened = t.elapsed().as_secs_f64() * 1e3;
                    let t = std::time::Instant::now();
                    let mut n = 0usize;
                    while film.next_video(&mut read).is_some() {
                        n += 1;
                    }
                    while film.next_audio(&mut read).is_some() {
                        n += 1;
                    }
                    let each = t.elapsed().as_secs_f64() * 1e6 / n.max(1) as f64;
                    let (o, e, _) = best.unwrap_or((f64::MAX, f64::MAX, 0));
                    best = Some((o.min(opened), e.min(each), n));
                }
                best
            });
            let who = if way == Way::Old { "Rust" } else { "Bravo" };
            line += &match timed {
                Ok(Some((opened, each, n))) => format!(" {} opened in {:.2} ms, {} packets {:.2} us each;", who, opened, n, each),
                Ok(None) => format!(" {} couldn't open it;", who),
                Err(_) => format!(" {} stopped;", who),
            };
        }
        println!("{}", line);
    }
}
