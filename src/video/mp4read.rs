//! MP4 / MOV files (phone and camera videos) for whoever wants every frame and sound
//! packet's place at once (the Video Editor, which goes to and fro among them): the picture
//! track, the sound track, and where each sample is. The index ("moov") is read by the
//! program in Bravo (`src/media/mp4.bravo`, asked for `mp4_indexed`), which writes the
//! samples out; here that's made the `Movie` the Rust that plays and edits goes by. (Until 26
//! December 2026 this file read the index itself; `tools/bravotest media` holds the Bravo to
//! that.)

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::mediapart::{self, Host, Value};

pub type ReadFn<'a> = dyn FnMut(u64, usize) -> Option<Vec<u8>> + 'a;

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub offset: u64,
    pub size: u32,
    /// Decode time and presentation time offset, in the track's timescale.
    pub dts: u64,
    pub cts: i32,
    pub key: bool,
}

#[derive(Clone, Debug)]
pub enum Codec {
    /// avcC record (SPS/PPS and the NAL length size).
    H264 { avcc: Vec<u8> },
    /// AudioSpecificConfig from esds.
    Aac { asc: Vec<u8> },
    Other(String),
}

// (Not every crate that builds this in reads every field: the Video Editor's tools and
// `tools/bravotest media` do.)
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct Track {
    pub video: bool,
    pub codec: Codec,
    pub timescale: u32,
    pub duration: u64,
    pub width: u32,
    pub height: u32,
    pub channels: u16,
    pub rate: u32,
    /// Rotation from the track matrix (phones filming upright): 0, 90, 180 or 270.
    pub rotation: u32,
    pub samples: Vec<Sample>,
    /// The sample entry's four-character code and the boxes inside it (codec settings),
    /// for formats this reader doesn't decode itself.
    pub fourcc: [u8; 4],
    pub kids: Vec<u8>,
    /// Where the track's edit list starts playing it (its timescale): sound tracks skip the
    /// encoder's priming samples this way (AAC: usually 1024).
    pub edit_start: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Movie {
    pub video: Option<Track>,
    pub audio: Option<Track>,
}

/// The file, for the program's `read_drive(place, bytes)`.
struct Reading<'a, 'b>(&'a mut ReadFn<'b>);

impl Host for Reading<'_, '_> {
    fn show(&mut self, line: &str) {
        kprintln!("media: {}", line);
    }

    fn kit(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        if (kit, function) != ("drive", "read_drive") {
            return Err(alloc::format!("`{}` isn't answered for a film's file", function));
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

/// A `Track` of the program's (pictures or sound; how it's packed, its settings, its name;
/// its units of time in a second and how many it lasts; width, height; channels, samples a
/// second; how far round it's turned; its sample entry's four letters and the boxes inside
/// it; whether it has an edit list and where that starts it), with its samples as the
/// program wrote them out: 25 bytes each, the lowest byte of each number first (where it
/// lies, 8; its size, 4; its time, 8; how much later it's shown, 4; a key picture or not, 1).
fn track(t: &Value, rows: &[u8]) -> Track {
    let whole = |k: usize| t.field(k).map_or(0, Value::whole);
    let truth = |k: usize| t.field(k).is_some_and(Value::truth);
    let bytes = |k: usize| t.field(k).map_or(Vec::new(), |b| b.bytes().to_vec());
    let codec = match whole(1) {
        1 => Codec::H264 { avcc: bytes(2) },
        2 => Codec::Aac { asc: bytes(2) },
        _ => Codec::Other(String::from(t.field(3).map_or("", Value::text))),
    };
    let samples = rows
        .chunks_exact(25)
        .map(|r| {
            let n = |at: usize, long: usize| {
                let mut all = [0u8; 8];
                all[..long].copy_from_slice(&r[at..at + long]);
                u64::from_le_bytes(all)
            };
            Sample { offset: n(0, 8), size: n(8, 4) as u32, dts: n(12, 8), cts: n(20, 4) as u32 as i32, key: r[24] != 0 }
        })
        .collect();
    Track {
        video: truth(0),
        codec,
        timescale: whole(4) as u32,
        duration: whole(5) as u64,
        width: whole(6) as u32,
        height: whole(7) as u32,
        channels: whole(8) as u16,
        rate: whole(9) as u32,
        rotation: whole(10) as u32,
        samples,
        fourcc: (whole(11) as u32).to_be_bytes(),
        kids: bytes(12),
        edit_start: truth(13).then(|| whole(14)),
    }
}

impl Movie {
    /// The film's index read (wherever its "moov" box is at the top of the file).
    pub fn parse(read: &mut ReadFn, file_len: u64) -> Result<Movie, &'static str> {
        let (said, _) = mediapart::run("mp4_indexed", vec![Value::Whole(file_len.min(i64::MAX as u64) as i64)], &mut Reading(read));
        let indexed = match said {
            Ok(v) => v,
            // (What the program said as it failed, in the words whoever opens a film goes by;
            // if it stopped at something that isn't where the file says it is, the file is
            // damaged, and what it stopped at goes in the log.)
            Err(stopped) => {
                let said = stopped.split_once(": ").map_or("", |s| s.1);
                let known = ["Can't read the file", "Damaged video file", "Video index too big", "Not an MP4 video (or not finished recording)", "No pictures or sound in this file"];
                return Err(match said.strip_prefix("the program failed: ").and_then(|words| known.iter().find(|k| **k == words)) {
                    Some(k) => k,
                    None => {
                        kprintln!("media: {}", stopped);
                        "Damaged video file"
                    }
                });
            }
        };
        let nothing = Value::Nothing;
        let movie = indexed.field(0).unwrap_or(&nothing);
        let rows = |k: usize| indexed.field(k).map_or(&[][..], Value::bytes);
        let seen = movie.field(0).is_some_and(Value::truth);
        let heard = movie.field(2).is_some_and(Value::truth);
        Ok(Movie {
            video: seen.then(|| track(movie.field(1).unwrap_or(&nothing), rows(1))),
            audio: heard.then(|| track(movie.field(3).unwrap_or(&nothing), rows(2))),
        })
    }

    pub fn duration_ms(&self) -> u64 {
        let d = |t: &Track| t.duration * 1000 / t.timescale.max(1) as u64;
        self.video.as_ref().map(d).or(self.audio.as_ref().map(d)).unwrap_or(0)
    }
}
