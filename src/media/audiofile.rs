//! Sound-only files: MP3 (and MP2), AAC with ADTS headers, FLAC, Ogg (Vorbis, Opus and FLAC
//! inside; and Ogg video, Theora with its sound), WAV, AIFF, CAF (Apple's: Apple Lossless,
//! AAC, MP3 or PCM inside) and AMR. Each is a `Demux` with sound and no pictures (but Ogg
//! video's). Tags (title, artist, cover...) are read separately, in `tags`.
//!
//! All of them are read by the films' program in Bravo since 30 December 2026 (`song.bravo`,
//! `flac.bravo`, `caf.bravo` and `ogg.bravo`, asked through `told.rs`), which tells them
//! apart by their first bytes too (`sound_opened` in `media.bravo`). This was 1,509 lines.

use alloc::boxed::Box;
use alloc::string::String;

use super::{Demux, Read};

/// Recognise a sound-only file from its first bytes. `strong`: only by a signature that
/// can't be mistaken (checked before video containers); otherwise also by frame syncs
/// (MP3, ADTS), checked last.
pub fn open(read: &mut Read, size: u64, strong: bool) -> Option<Result<Box<dyn Demux>, String>> {
    super::told::Told::open_sound(read, size, strong).map(|r| r.map(|d| Box::new(d) as Box<dyn Demux>))
}
