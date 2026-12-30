//! FLAC files, as `src/media/audiofile.rs` read them until 30 December 2026, word for word,
//! with what that leaned on out of the FLAC decoder (`src/media/flac.rs`: what the file
//! says of its sound, a frame's header and where a frame ends), kept to hold the program in
//! Bravo to (`src/media/flac.bravo`). (The decoder's table of sums was made once behind the
//! kernel's own lock; here behind the standard library's.)

use super::songs::micros;
use super::{ACodec, AudioInfo, Demux, Info, Packet, Read};

/// What STREAMINFO says (the first metadata block).
#[derive(Clone, Copy, Default)]
pub struct StreamInfo {
    pub min_block: u32,
    pub max_block: u32,
    pub min_frame: u32,
    pub max_frame: u32,
    pub rate: u32,
    pub channels: u32,
    pub bits: u32,
    /// Samples per channel in the whole stream (0 = unknown).
    pub total: u64,
}

impl StreamInfo {
    /// From the 34 bytes of a STREAMINFO block.
    pub fn parse(b: &[u8]) -> Option<StreamInfo> {
        if b.len() < 18 {
            return None;
        }
        let be = |o: usize, n: usize| b[o..o + n].iter().fold(0u64, |a, &x| a << 8 | x as u64);
        let v = be(10, 8);
        Some(StreamInfo {
            min_block: be(0, 2) as u32,
            max_block: be(2, 2) as u32,
            min_frame: be(4, 3) as u32,
            max_frame: be(7, 3) as u32,
            rate: (v >> 44) as u32,
            channels: ((v >> 41) & 7) as u32 + 1,
            bits: ((v >> 36) & 31) as u32 + 1,
            total: v & 0xF_FFFF_FFFF,
        })
    }
}

const CRC8_POLY: u8 = 0x07;

fn crc8(d: &[u8]) -> u8 {
    let mut c = 0u8;
    for &b in d {
        c ^= b;
        for _ in 0..8 {
            c = if c & 0x80 != 0 { c << 1 ^ CRC8_POLY } else { c << 1 };
        }
    }
    c
}

/// CRC-16 (polynomial 0x8005) of a frame, as in its footer.
pub fn crc16(d: &[u8]) -> u16 {
    static TABLE: std::sync::OnceLock<[u16; 256]> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut t = [0u16; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = (i as u16) << 8;
            for _ in 0..8 {
                c = if c & 0x8000 != 0 { c << 1 ^ 0x8005 } else { c << 1 };
            }
            *e = c;
        }
        t
    });
    d.iter().fold(0u16, |c, &b| c << 8 ^ t[((c >> 8) as u8 ^ b) as usize])
}

/// A frame's header: block size, rate, channels and how they're stored, bits, and the
/// first sample's number (or the frame's number, with fixed block sizes).
#[derive(Clone, Copy)]
pub struct FrameHeader {
    pub block: u32,
    pub rate: u32,
    pub assign: u32,
    pub bits: u32,
    pub variable: bool,
    pub number: u64,
    /// Bytes in the header.
    pub len: usize,
}

impl FrameHeader {
    pub fn channels(&self) -> u32 {
        if self.assign < 8 {
            self.assign + 1
        } else {
            2
        }
    }
    /// The first sample's number, given the stream's fixed block size.
    pub fn first_sample(&self, fixed_block: u32) -> u64 {
        if self.variable {
            self.number
        } else {
            self.number * fixed_block.max(1) as u64
        }
    }
}

/// Parse (and check, by its CRC-8) a frame header at the start of `d`.
pub fn frame_header(d: &[u8], si: &StreamInfo) -> Option<FrameHeader> {
    if d.len() < 6 || d[0] != 0xFF || d[1] & 0xFE != 0xF8 {
        return None;
    }
    let variable = d[1] & 1 != 0;
    let bs_code = d[2] >> 4;
    let sr_code = d[2] & 15;
    let assign = (d[3] >> 4) as u32;
    let ss_code = (d[3] >> 1) & 7;
    if bs_code == 0 || sr_code == 15 || assign > 10 || ss_code == 3 || d[3] & 1 != 0 {
        return None;
    }
    // The coded number: UTF-8 style, up to 7 bytes.
    let first = d[4];
    let extra = match first.leading_ones() {
        0 => 0,
        n @ 2..=7 => n as usize - 1,
        _ => return None,
    };
    let mut number = if extra == 0 { first as u64 } else { (first & (0x7F >> (extra + 1))) as u64 };
    let mut p = 5;
    for _ in 0..extra {
        let b = *d.get(p)?;
        if b & 0xC0 != 0x80 {
            return None;
        }
        number = number << 6 | (b & 0x3F) as u64;
        p += 1;
    }
    let block = match bs_code {
        1 => 192,
        2..=5 => 576 << (bs_code - 2),
        6 => {
            p += 1;
            *d.get(p - 1)? as u32 + 1
        }
        7 => {
            p += 2;
            (*d.get(p - 2)? as u32) << 8 | *d.get(p - 1)? as u32 + 1
        }
        _ => 256 << (bs_code - 8),
    };
    let rate = match sr_code {
        0 => si.rate,
        1 => 88200,
        2 => 176400,
        3 => 192000,
        4 => 8000,
        5 => 16000,
        6 => 22050,
        7 => 24000,
        8 => 32000,
        9 => 44100,
        10 => 48000,
        11 => 96000,
        12 => {
            p += 1;
            *d.get(p - 1)? as u32 * 1000
        }
        13 => {
            p += 2;
            (*d.get(p - 2)? as u32) << 8 | *d.get(p - 1)? as u32
        }
        _ => {
            p += 2;
            ((*d.get(p - 2)? as u32) << 8 | *d.get(p - 1)? as u32) * 10
        }
    };
    let bits = match ss_code {
        0 => si.bits,
        1 => 8,
        2 => 12,
        4 => 16,
        5 => 20,
        6 => 24,
        _ => 32,
    };
    if crc8(d.get(..p)?) != *d.get(p)? || rate == 0 || bits == 0 {
        return None;
    }
    Some(FrameHeader { block, rate, assign, bits, variable, number, len: p + 1 })
}

/// Where the frame starting at `d[0]` ends, if the next frame's start is in `d` (checked by
/// the frame's CRC-16, so a sync pattern inside the audio data can't fool it). `at_end`: `d`
/// runs to the end of the file, so the frame may end with it.
pub fn frame_len(d: &[u8], si: &StreamInfo, at_end: bool) -> Option<usize> {
    let h = frame_header(d, si)?;
    let min = (si.min_frame as usize).max(h.len + 2);
    let mut i = min;
    while i + 2 <= d.len() {
        if d[i] == 0xFF && d[i + 1] & 0xFE == 0xF8 {
            let crc = u16::from_be_bytes([d[i - 2], d[i - 1]]);
            if crc16(&d[..i - 2]) == crc && frame_header(&d[i..], si).is_some() {
                return Some(i);
            }
        }
        i += 1;
    }
    if at_end && d.len() >= h.len + 2 {
        let n = d.len();
        if crc16(&d[..n - 2]) == u16::from_be_bytes([d[n - 2], d[n - 1]]) {
            return Some(n);
        }
    }
    None
}

// ---- FLAC ------------------------------------------------------------------------------------

/// The metadata blocks of a FLAC stream after "fLaC": (STREAMINFO bytes, where the frames
/// start, the seek table as (sample, offset from the first frame)).
fn flac_metadata(read: &mut Read, at: u64) -> Option<(Vec<u8>, u64, Vec<(u64, u64)>)> {
    let mut pos = at + 4;
    let mut info = Vec::new();
    let mut seek = Vec::new();
    loop {
        let h = read(pos, 4)?;
        if h.len() < 4 {
            return None;
        }
        let last = h[0] & 0x80 != 0;
        let kind = h[0] & 0x7F;
        let len = (h[1] as u64) << 16 | (h[2] as u64) << 8 | h[3] as u64;
        if kind == 0 {
            info = read(pos + 4, len as usize)?;
        } else if kind == 3 {
            let d = read(pos + 4, len as usize)?;
            for e in d.chunks_exact(18) {
                let s = u64::from_be_bytes(e[0..8].try_into().ok()?);
                if s != u64::MAX {
                    seek.push((s, u64::from_be_bytes(e[8..16].try_into().ok()?)));
                }
            }
        }
        pos += 4 + len;
        if last || kind == 127 {
            break;
        }
    }
    if info.len() < 34 {
        return None;
    }
    Some((info, pos, seek))
}

pub struct FlacFile {
    info: Info,
    si: StreamInfo,
    first: u64,
    size: u64,
    pos: u64,
    seek: Vec<(u64, u64)>,
}

impl FlacFile {
    pub fn open(read: &mut Read, size: u64, at: u64) -> Result<FlacFile, String> {
        let (info, first, seek) = flac_metadata(read, at).ok_or("This FLAC file can't be read")?;
        let si = StreamInfo::parse(&info).ok_or("This FLAC file can't be read")?;
        let duration_ms = if si.total > 0 { si.total * 1000 / si.rate.max(1) as u64 } else { 0 };
        let info = Info { duration_ms, video: None, audio: Some(AudioInfo { codec: ACodec::Flac { info }, rate: si.rate, channels: si.channels as u16 }) };
        Ok(FlacFile { info, si, first, size, pos: first, seek })
    }

    /// The first frame start at or after `pos`, and its first sample.
    fn frame_at(&self, read: &mut Read, pos: u64) -> Option<(u64, u64)> {
        let d = read(pos, 64 * 1024)?;
        for i in 0..d.len().saturating_sub(16) {
            if d[i] == 0xFF && d[i + 1] & 0xFE == 0xF8 {
                if let Some(h) = frame_header(&d[i..], &self.si) {
                    // Check the frame decodes to its end (the CRC) when the next one is near.
                    if frame_len(&d[i..], &self.si, false).is_some() || d.len() - i < 64 * 1024 / 2 {
                        return Some((pos + i as u64, h.first_sample(self.si.max_block)));
                    }
                }
            }
        }
        None
    }
}

impl Demux for FlacFile {
    fn info(&self) -> &Info {
        &self.info
    }
    fn next_video(&mut self, _read: &mut Read) -> Option<Packet> {
        None
    }
    fn next_audio(&mut self, read: &mut Read) -> Option<Packet> {
        if self.pos >= self.size {
            return None;
        }
        let want = (self.si.max_frame as usize).clamp(16 * 1024, 1 << 20) * 2 + 64;
        let d = read(self.pos, want)?;
        let at_end = self.pos + d.len() as u64 >= self.size;
        let h = frame_header(&d, &self.si);
        let len = match h.and_then(|_| frame_len(&d, &self.si, at_end)) {
            Some(l) => l,
            None => {
                // Lost (damaged data): find the next frame.
                let (p, _) = self.frame_at(read, self.pos + 1)?;
                self.pos = p;
                return self.next_audio(read);
            }
        };
        let h = h?;
        let pts = micros(h.first_sample(self.si.max_block), h.rate);
        let data = d[..len].to_vec();
        self.pos += len as u64;
        Some(Packet { pts: Some(pts), data, key: true })
    }
    fn seek_video(&mut self, _read: &mut Read, us: i64) -> i64 {
        us
    }
    fn seek_audio(&mut self, read: &mut Read, us: i64) {
        let target = us.max(0) as u64 * self.si.rate as u64 / 1_000_000;
        if target == 0 {
            self.pos = self.first;
            return;
        }
        // The seek table's last point at or before the target, else a guess by position;
        // then step back by halves until a frame starts at or before the target.
        let (mut lo, mut hi) = (self.first, self.size);
        if let Some(&(_, off)) = self.seek.iter().rev().find(|(s, _)| *s <= target) {
            lo = self.first + off;
        }
        if let Some(&(_, off)) = self.seek.iter().find(|(s, _)| *s > target) {
            hi = self.first + off;
        }
        // Bisect on frame positions.
        for _ in 0..24 {
            if hi <= lo + 64 * 1024 {
                break;
            }
            let mid = lo + (hi - lo) / 2;
            match self.frame_at(read, mid) {
                Some((p, s)) if s <= target => lo = p,
                Some((p, _)) => hi = p,
                None => hi = mid,
            }
        }
        self.pos = self.frame_at(read, lo).map(|f| f.0).unwrap_or(lo);
    }
}
