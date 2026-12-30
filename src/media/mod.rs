//! Playing videos from phones and computers. A container reader (MP4/MOV, AVI, MKV/WebM,
//! MPEG program and transport streams, the sound files: all the films' program in Bravo,
//! `media.bravo`, asked through `told.rs`) turns the file into packets of picture and sound;
//! decoders turn those into pictures and sound; `Engine` puts it together for the Videos app.

// Some codec settings are only used by decoders still to come.
#![allow(dead_code)]

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;

pub mod ac3;
pub mod alac;
pub mod ac3tab;
pub mod amr;
pub mod audiofile;
pub mod dec;
pub mod dts;
pub mod engine;
pub mod flac;
pub mod mc;
pub mod mpa;
pub mod mpatab;
pub mod mpeg12tab;
pub mod hevc;
pub mod mpeg2;
pub mod mpeg4;
pub mod mpeg4tab;
pub mod msmpeg4;
pub mod msmpeg4tab;
pub mod idct;
mod kinds;
pub mod vlc;
pub mod opus;
pub mod vorbis;
pub mod vp8;
pub mod vp8tab;
pub mod vp9;
pub mod vorbistab;
pub mod tags;
pub mod theora;
pub mod told;

pub use engine::Engine;
pub use kinds::*;

/// Recognise the container from the first bytes (not the name: files are often misnamed).
pub fn open_demux(read: &mut Read, size: u64) -> Result<Box<dyn Demux>, String> {
    let head = read(0, 64).ok_or_else(|| String::from("Can't read the file"))?;
    // Sound files with a signature of their own (Ogg, FLAC, WAV, AIFF, AMR, an ID3 tag).
    if let Some(r) = audiofile::open(read, size, true) {
        return r;
    }
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"AVI " {
        return told::Told::open("avi_opened", read, size).map(|d| Box::new(d) as Box<dyn Demux>);
    }
    if head.len() >= 8 && [&b"ftyp"[..], b"moov", b"mdat", b"wide", b"free", b"skip", b"pnot"].contains(&&head[4..8]) {
        return told::Told::open("mp4_opened", read, size).map(|d| Box::new(d) as Box<dyn Demux>);
    }
    if head.len() >= 4 && head[0..4] == [0x1A, 0x45, 0xDF, 0xA3] {
        return told::Told::open("mkv_opened", read, size).map(|d| Box::new(d) as Box<dyn Demux>);
    }
    // Transport streams: a 0x47 sync byte every 188 bytes (192 in .m2ts).
    if let Some(more) = read(0, 600) {
        let sync = |s: usize, step: usize| (0..3).all(|k| more.get(s + k * step) == Some(&0x47));
        if sync(0, 188) || sync(4, 192) {
            return told::Told::open("ts_opened", read, size).map(|d| Box::new(d) as Box<dyn Demux>);
        }
    }
    if head.len() >= 4 && head[0..4] == [0, 0, 1, 0xBA] {
        return told::Told::open("ps_opened", read, size).map(|d| Box::new(d) as Box<dyn Demux>);
    }
    // MP3 and AAC files without a tag: frame after frame from the start.
    if let Some(r) = audiofile::open(read, size, false) {
        return r;
    }
    Err(format!("Theos can't read this kind of file yet"))
}
