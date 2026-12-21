//! What a song file says about itself: title, artist, album, year, track number, genre and
//! the cover picture, from ID3v2 (2.2, 2.3, 2.4) and ID3v1 tags (MP3, AAC, WAV, AIFF), Vorbis
//! comments (FLAC, Ogg Vorbis, Opus) with their pictures, MP4 metadata (M4A and videos, from
//! iTunes and phones), WAV LIST/INFO and CAF's information chunk. And what a photo's EXIF says:
//! when it was taken, and which way up it goes.
//!
//! All of it is read by the kernel's part in Bravo (`src/parts/tags.bravo`; an app asks it
//! through `call::PART`). A part reads no files: it's handed the pieces of the file it has
//! asked for, and says which it wants next, until it has what it needs. Here is the asking.
//! (Until 21 December 2026 it was this file's Rust; `tools/bravotest tags` holds the Bravo
//! against that.)

use alloc::string::String;
use alloc::vec::Vec;

use super::Read;
use crate::parts::Val;

#[derive(Default, Clone)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub year: Option<String>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    /// The cover picture: the file's bytes (JPEG or PNG).
    pub cover: Option<Vec<u8>>,
}

/// One of the part's functions asked again and again, a piece more of the file each time,
/// until it has what it needs: what it says then (None: it couldn't say, or kept asking).
/// `more`: where in what it says back "more wanted" is (the place and the count follow it).
pub fn asked(function: &str, more: usize, size: u64, read: &mut Read) -> Option<Val> {
    let mut pieces: Vec<Val> = Vec::new();
    let mut seen: Vec<(i64, i64)> = Vec::new();
    for _ in 0..2000 {
        let answer = crate::parts::ask("tags", function, alloc::vec![Val::Whole(size.min(i64::MAX as u64) as i64), Val::List(pieces.clone())])?;
        if !answer.field(more).truth() {
            return Some(answer);
        }
        let (at, n) = (answer.field(more + 1).whole(), answer.field(more + 2).whole());
        if at < 0 || n < 0 || seen.contains(&(at, n)) {
            return None;
        }
        seen.push((at, n));
        let got = read(at as u64, n as usize);
        pieces.push(Val::Record(String::from("Piece"), alloc::vec![Val::Whole(at), Val::Whole(n), Val::Truth(got.is_some()), Val::Bytes(got.unwrap_or_default())]));
    }
    None
}

/// Bytes in memory read as a file is: so many from a place, fewer at the end.
pub fn in_memory(b: &[u8]) -> impl FnMut(u64, usize) -> Option<Vec<u8>> + '_ {
    move |at, n| {
        let s = at.min(b.len() as u64) as usize;
        Some(b[s..s + n.min(b.len() - s)].to_vec())
    }
}

/// Read a song file's tags (the start, and the end for ID3v1).
pub fn read(read: &mut Read, size: u64) -> Tags {
    let Some(reading) = asked("song_tags", 1, size, read) else { return Tags::default() };
    let t = reading.field(0);
    let text = |k: usize| Some(t.field(k).text()).filter(|s| !s.is_empty());
    let number = |k: usize| Some(t.field(k).whole()).filter(|&n| n > 0).map(|n| n as u32);
    Tags {
        title: text(0),
        artist: text(1),
        album: text(2),
        album_artist: text(3),
        year: text(4),
        track: number(5),
        disc: number(6),
        genre: text(7),
        comment: text(8),
        cover: t.field(9).truth().then(|| t.field(10).byte_list()),
    }
}

/// When a JPEG photo was taken: (year, month, day) from its EXIF ("DateTimeOriginal", which
/// cameras and phones write; else "DateTime").
pub fn photo_date(d: &[u8]) -> Option<(u16, u8, u8)> {
    let seen = asked("photo_date", 0, d.len() as u64, &mut in_memory(d))?;
    let (y, m, day) = (seen.field(3).whole(), seen.field(4).whole(), seen.field(5).whole());
    (y > 0).then_some((y as u16, m as u8, day as u8))
}

/// Which way up a JPEG goes, from its EXIF (1 to 8; 1 when it doesn't say).
pub fn jpeg_turn(b: &[u8]) -> u8 {
    asked("photo_turn", 0, b.len() as u64, &mut in_memory(b)).map_or(1, |s| s.field(6).whole().clamp(1, 8) as u8)
}

/// Which way up a TIFF structure says the picture goes (a TIFF or camera raw file, or a WebP's
/// EXIF): 1 to 8, or None when it doesn't say.
pub fn tiff_turn(t: &[u8]) -> Option<u8> {
    let turn = asked("tiff_turn", 0, t.len() as u64, &mut in_memory(t))?.field(6).whole();
    (1..=8).contains(&turn).then_some(turn as u8)
}
