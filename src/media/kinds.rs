//! What a film or a song file is read into, whichever kind of file it is: how its pictures and
//! its sound are packed, a packet of either, and what a reader of one kind of file does
//! (`Demux`). The readers written in Bravo have the same (`film.bravo`), and `told.rs` makes
//! these of what they give.

use alloc::string::String;
use alloc::vec::Vec;

/// Read `len` bytes at `offset` (fewer at the end of the file).
pub type Read<'a> = dyn FnMut(u64, usize) -> Option<Vec<u8>> + 'a;

#[derive(Clone, Debug)]
pub enum VCodec {
    /// H.264 as in MP4/MKV (length-prefixed NAL units), with its avcC record.
    H264 { avcc: Vec<u8> },
    /// H.264 with start codes (MPEG streams, AVI).
    H264AnnexB,
    Hevc { hvcc: Vec<u8> },
    HevcAnnexB,
    /// MPEG-4 Part 2 (Xvid, DivX, older phones and cameras); `config` = headers stored
    /// outside the frames, if any.
    Mpeg4 { config: Vec<u8> },
    H263,
    /// MPEG-1 and MPEG-2 (DVDs, TV recordings).
    Mpeg2 { config: Vec<u8> },
    Mjpeg,
    /// DivX 3 (Microsoft MPEG-4 v3); the size comes from the container.
    Divx3,
    Vp8,
    Vp9,
    /// Theora, with its three headers laced the Xiph way.
    Theora { headers: Vec<u8> },
    Other(String),
}

#[derive(Clone, Debug)]
pub enum ACodec {
    Aac { asc: Vec<u8> },
    /// AAC with ADTS headers on every frame (MPEG transport streams).
    AacAdts,
    /// MPEG audio layer 1, 2 or 3 (MP3, MP2).
    MpegAudio,
    Ac3,
    Eac3,
    Pcm { bits: u16, big_endian: bool, float: bool },
    Vorbis { headers: Vec<u8> },
    Opus { head: Vec<u8> },
    /// AMR speech (old phones); `wide` = AMR-WB (16 kHz).
    Amr { wide: bool },
    /// DTS (core; DTS-HD streams play their core).
    Dts,
    /// FLAC, with its STREAMINFO block (34 bytes).
    Flac { info: Vec<u8> },
    /// Apple Lossless, with its settings (the "magic cookie").
    Alac { cookie: Vec<u8> },
    Other(String),
}

impl VCodec {
    pub fn name(&self) -> String {
        String::from(match self {
            VCodec::H264 { .. } | VCodec::H264AnnexB => "H.264",
            VCodec::Hevc { .. } | VCodec::HevcAnnexB => "HEVC (H.265)",
            VCodec::Mpeg4 { .. } => "MPEG-4 (Xvid/DivX)",
            VCodec::H263 => "H.263",
            VCodec::Mpeg2 { .. } => "MPEG-2",
            VCodec::Mjpeg => "Motion JPEG",
            VCodec::Divx3 => "DivX 3",
            VCodec::Vp8 => "VP8",
            VCodec::Vp9 => "VP9",
            VCodec::Theora { .. } => "Theora",
            VCodec::Other(s) => return s.clone(),
        })
    }
}

impl ACodec {
    pub fn name(&self) -> String {
        String::from(match self {
            ACodec::Aac { .. } | ACodec::AacAdts => "AAC",
            ACodec::MpegAudio => "MP3",
            ACodec::Ac3 => "AC-3 (Dolby Digital)",
            ACodec::Eac3 => "E-AC-3 (Dolby Digital Plus)",
            ACodec::Pcm { .. } => "PCM",
            ACodec::Vorbis { .. } => "Vorbis",
            ACodec::Opus { .. } => "Opus",
            ACodec::Amr { wide: false } => "AMR",
            ACodec::Amr { wide: true } => "AMR-WB",
            ACodec::Dts => "DTS",
            ACodec::Flac { .. } => "FLAC",
            ACodec::Alac { .. } => "Apple Lossless",
            ACodec::Other(s) => return s.clone(),
        })
    }
}

pub struct VideoInfo {
    pub codec: VCodec,
    pub width: u32,
    pub height: u32,
    /// Degrees clockwise to turn the picture (phones filming upright).
    pub rotation: u32,
}

pub struct AudioInfo {
    pub codec: ACodec,
    pub rate: u32,
    pub channels: u16,
}

pub struct Info {
    pub duration_ms: u64,
    pub video: Option<VideoInfo>,
    pub audio: Option<AudioInfo>,
}

pub struct Packet {
    /// Presentation time in microseconds from the start (None = the file doesn't say).
    pub pts: Option<i64>,
    pub data: Vec<u8>,
    pub key: bool,
}

/// A container reader. Picture and sound are read separately (each keeps its own place).
pub trait Demux {
    fn info(&self) -> &Info;
    fn next_video(&mut self, read: &mut Read) -> Option<Packet>;
    fn next_audio(&mut self, read: &mut Read) -> Option<Packet>;
    /// Go to the key frame at or before `us` (as near as the file allows); returns its time.
    fn seek_video(&mut self, read: &mut Read, us: i64) -> i64;
    fn seek_audio(&mut self, read: &mut Read, us: i64);
    /// Files with an index: the key frame at or before `us`, without reading anything.
    fn key_before(&self, _us: i64) -> Option<i64> {
        None
    }
}

pub(crate) fn be16(b: &[u8], o: usize) -> u16 {
    u16::from_be_bytes([b[o], b[o + 1]])
}
pub(crate) fn be32(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
pub(crate) fn le16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
pub(crate) fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
