//! A film or a song file read by the program in Bravo (`src/media/media.bravo`), whichever
//! kind of file it is: every one has the same functions there, and this is the asking. The
//! program reads the file itself, by `drive`'s word, which is answered here from whoever
//! opened the file. What it keeps of an open file (`Film`) is held here between askings.
//! (Until 26 December 2026 each kind of file had its reader in Rust; `tools/bravotest media`
//! holds the Bravo to those.)

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::{ACodec, AudioInfo, Demux, Info, Packet, Read, VCodec, VideoInfo};
use crate::mediapart::{self, Host, Value};

/// The file, for the program's `read_drive(place, bytes)`: so many bytes from a place,
/// fewer at the end, or nothing if it can't be read.
struct Reading<'a, 'b>(&'a mut Read<'b>);

impl Host for Reading<'_, '_> {
    fn show(&mut self, line: &str) {
        kprintln!("media: {}", line);
    }

    fn kit(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        if (kit, function) != ("drive", "read_drive") {
            return Err(format!("`{}` isn't answered for a film's file", function));
        }
        let (at, n) = (args.first().map_or(0, Value::whole), args.get(1).map_or(0, Value::whole));
        // (A place is 64 bits without a sign for whoever reads the file: one past the top of
        // a whole number is asked for all the same, and comes back with nothing in it.)
        if n < 0 {
            return Ok(Value::Nothing);
        }
        Ok((self.0)(at as u64, n as usize).map_or(Value::Nothing, Value::of_bytes))
    }
}

/// Why a file couldn't be opened, for whoever is told: what the program said as it failed,
/// or, where it stopped at something that isn't where the file says it is, that the file is
/// damaged (what it stopped at goes in the log).
fn why(stopped: String, film: bool) -> String {
    match stopped.split_once(": ") {
        Some((_, said)) => match said.strip_prefix("the program failed: ") {
            Some(words) => String::from(words),
            None => {
                kprintln!("media: {}", stopped);
                String::from(if film { "Damaged video file" } else { "Damaged sound file" })
            }
        },
        None => stopped,
    }
}

fn whole(v: &Value, k: usize) -> i64 {
    v.field(k).map_or(0, Value::whole)
}

fn truth(v: &Value, k: usize) -> bool {
    v.field(k).is_some_and(Value::truth)
}

fn bytes(v: &Value, k: usize) -> Vec<u8> {
    v.field(k).map_or(Vec::new(), |b| b.bytes().to_vec())
}

fn text(v: &Value, k: usize) -> String {
    String::from(v.field(k).map_or("", Value::text))
}

/// A `Picture` of the program's (how it's packed, its settings, its name, its width and
/// height, how far round it's turned).
fn video(p: &Value) -> VideoInfo {
    let codec = match whole(p, 0) {
        1 => VCodec::H264 { avcc: bytes(p, 1) },
        2 => VCodec::H264AnnexB,
        3 => VCodec::Hevc { hvcc: bytes(p, 1) },
        4 => VCodec::HevcAnnexB,
        5 => VCodec::Mpeg4 { config: bytes(p, 1) },
        6 => VCodec::H263,
        7 => VCodec::Mpeg2 { config: bytes(p, 1) },
        8 => VCodec::Mjpeg,
        9 => VCodec::Divx3,
        10 => VCodec::Vp8,
        11 => VCodec::Vp9,
        12 => VCodec::Theora { headers: bytes(p, 1) },
        _ => VCodec::Other(text(p, 2)),
    };
    VideoInfo { codec, width: whole(p, 3) as u32, height: whole(p, 4) as u32, rotation: whole(p, 5) as u32 }
}

/// A `Sound` of the program's (how it's packed, its settings, its name, PCM's bits and
/// which way round and whether with a point, samples a second, channels).
fn audio(s: &Value) -> AudioInfo {
    let codec = match whole(s, 0) {
        1 => ACodec::Aac { asc: bytes(s, 1) },
        2 => ACodec::AacAdts,
        3 => ACodec::MpegAudio,
        4 => ACodec::Ac3,
        5 => ACodec::Eac3,
        6 => ACodec::Pcm { bits: whole(s, 3) as u16, big_endian: truth(s, 4), float: truth(s, 5) },
        7 => ACodec::Vorbis { headers: bytes(s, 1) },
        8 => ACodec::Opus { head: bytes(s, 1) },
        9 => ACodec::Amr { wide: truth(s, 4) },
        10 => ACodec::Dts,
        11 => ACodec::Flac { info: bytes(s, 1) },
        12 => ACodec::Alac { cookie: bytes(s, 1) },
        _ => ACodec::Other(text(s, 2)),
    };
    AudioInfo { codec, rate: whole(s, 6) as u32, channels: whole(s, 7) as u16 }
}

/// A file open: the program's `Film` (which kind of file, how long it lasts, whether it has
/// pictures, the pictures, whether it has sound, the sound, and where each is being read),
/// and what it says of the file.
pub struct Told {
    film: Value,
    info: Info,
}

impl Told {
    /// A file opened by one of the program's functions (one for each kind of file).
    pub fn open(function: &str, read: &mut Read, size: u64) -> Result<Told, String> {
        Told::open_given(function, read, vec![Value::Whole(size.min(i64::MAX as u64) as i64)])
    }

    /// A file that's sound and nothing else, if it's one (the program tells the kinds
    /// apart: `sound_opened`). `sure`: only by first bytes that can't be mistaken. None:
    /// it isn't one.
    pub fn open_sound(read: &mut Read, size: u64, sure: bool) -> Option<Result<Told, String>> {
        match Told::open_given("sound_opened", read, vec![Value::Whole(size.min(i64::MAX as u64) as i64), Value::Truth(sure)]) {
            Err(why) if why == "not this" => None,
            other => Some(other),
        }
    }

    fn open_given(function: &str, read: &mut Read, given: Vec<Value>) -> Result<Told, String> {
        let (said, _) = mediapart::run(function, given, &mut Reading(read));
        // (The kinds of file that can hold pictures; the rest are songs.)
        let film = said.map_err(|stopped| why(stopped, matches!(function, "mp4_opened" | "mkv_opened" | "avi_opened" | "ps_opened" | "ts_opened")))?;
        let nothing = Value::Nothing;
        let info = Info {
            duration_ms: whole(&film, 1) as u64,
            video: truth(&film, 2).then(|| video(film.field(3).unwrap_or(&nothing))),
            audio: truth(&film, 4).then(|| audio(film.field(5).unwrap_or(&nothing))),
        };
        Ok(Told { film, info })
    }

    /// One of the program's functions that's handed the open file to change, and whatever
    /// else: what it gives (None: it stopped, which goes in the log).
    fn asked(&mut self, function: &str, more: Option<Value>, read: &mut Read) -> Option<Value> {
        let mut args = vec![core::mem::replace(&mut self.film, Value::Nothing)];
        args.extend(more);
        let (said, film) = mediapart::run(function, args, &mut Reading(read));
        if let Some(film) = film {
            self.film = film;
        }
        match said {
            Ok(v) => Some(v),
            Err(stopped) => {
                kprintln!("media: {}", stopped);
                None
            }
        }
    }

    /// A `Packet` of the program's (whether it says when, when, its bytes, whether it's a
    /// key picture), or nothing.
    fn packet(v: Option<Value>) -> Option<Packet> {
        let v = v.filter(|v| !matches!(v, Value::Nothing))?;
        let (pts, key) = (truth(&v, 0).then(|| whole(&v, 1)), truth(&v, 3));
        let data = v.into_items().into_iter().nth(2).map_or(Vec::new(), Value::into_bytes);
        Some(Packet { pts, data, key })
    }
}

impl Demux for Told {
    fn info(&self) -> &Info {
        &self.info
    }

    fn next_video(&mut self, read: &mut Read) -> Option<Packet> {
        Told::packet(self.asked("next_video", None, read))
    }

    fn next_audio(&mut self, read: &mut Read) -> Option<Packet> {
        Told::packet(self.asked("next_audio", None, read))
    }

    fn seek_video(&mut self, read: &mut Read, us: i64) -> i64 {
        self.asked("seek_video", Some(Value::Whole(us)), read).map_or(0, |v| v.whole())
    }

    fn seek_audio(&mut self, read: &mut Read, us: i64) {
        self.asked("seek_audio", Some(Value::Whole(us)), read);
    }

    fn key_before(&self, us: i64) -> Option<i64> {
        /// (Nothing is read for this one.)
        struct Unread;
        impl Host for Unread {
            fn show(&mut self, _line: &str) {}
        }
        let (said, _) = mediapart::run("key_before", vec![self.film.clone(), Value::Whole(us)], &mut Unread);
        said.ok().filter(|v| !matches!(v, Value::Nothing)).map(|v| v.whole())
    }
}
